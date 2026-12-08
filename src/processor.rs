use crate::{
    Chave, Colunas, Config, CteMetadata, Informacoes, NfeMetadata, SpedResult, build_csv_reader,
    deserialize_colunas, fmt_milhares,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
};

/// 0.00005 é a metade da quarta casa.
///
/// Qualquer valor absoluto menor será desconsiderado
/// na soma de número de itens de NFe.
const DELTA: f64 = 0.00005;

pub fn f64_to_str(valor: f64) -> String {
    // 1. Formata com 2 casas decimais e arredondamento (ex: 1234.706 -> "1234.71")
    format!("{:.2}", valor.abs())
}

#[derive(Debug, Clone)]
pub enum DocMetadata {
    Cte(Box<CteMetadata<'static>>),
    Nfe(Box<NfeMetadata<'static>>),
}

/// Sumarizar informações de Documentos Fiscais.
///
/// Armazena (considera apenas itens de valores não nulos):
/// - número de itens;
/// - valor total;
/// - valor máximo do item;
/// - metadata do item de maior valor da chave.
#[derive(Debug, Default)]
pub struct DocSummary {
    pub num_de_itens: usize,
    pub item_valor_total: f64,
    pub item_valor_maximo: f64,
    pub metadata: Option<DocMetadata>,
}

/// Sumarizar informações de Documentos Fiscais e coletar as relações
/// NFe <-> CTe diretamente do CSV (sem arquivos externos).
///
/// Armazena (considera apenas itens de valores não nulos):
/// - número de itens;
/// - valor total;
/// - valor máximo do item;
/// - metadata do item de maior valor da chave.
///
/// As relações são coletadas de todas as linhas ativas, independentemente
/// do valor do item, e consolidadas ao final (transitividade + índice invertido).
pub fn get_summaries(
    path: &Path,
    config: &Config,
    info: &mut Informacoes,
) -> SpedResult<(HashMap<Chave, DocSummary>, HashMap<Chave, DocSummary>)> {
    let mut cte_summaries: HashMap<Chave, DocSummary> = HashMap::new();
    let mut nfe_summaries: HashMap<Chave, DocSummary> = HashMap::new();

    let mut rdr = build_csv_reader(path)?;
    let mut record = csv::StringRecord::new();

    while rdr.read_record(&mut record)? {
        let mut row = deserialize_colunas(&record, path)?;

        if row.chave_cancelada() {
            continue;
        }

        // Relações não dependem do valor do item.
        info.coletar_relacoes(&row);

        let valor = match row.get_valor_do_item() {
            Some(v) if v.abs() >= DELTA => v.abs(),
            _ => continue,
        };

        let chave = row.chave;
        let map = match (chave.is_cte(), chave.is_nfe()) {
            (true, _) => &mut cte_summaries,
            (_, true) => &mut nfe_summaries,
            _ => continue,
        };

        let doc_summary = map.entry(chave).or_default();
        doc_summary.item_valor_total += valor;
        doc_summary.num_de_itens += 1;

        if doc_summary.metadata.is_none() || valor > doc_summary.item_valor_maximo {
            doc_summary.item_valor_maximo = valor;

            if chave.is_nfe() {
                Colunas::sanitizar_campo(&mut row.descricao_mercadoria);
                doc_summary.metadata = Some(DocMetadata::Nfe(Box::new(row.extrair_nfe_metadata())));
            } else {
                Colunas::sanitizar_campo(&mut row.descricao_natureza);
                Colunas::sanitizar_campo(&mut row.observacoes_gerais);
                doc_summary.metadata = Some(DocMetadata::Cte(Box::new(row.extrair_cte_metadata())));
            }
        }
    }

    info.consolidar();

    if config.verbose {
        println!(
            " -> CT-es Processados: {}",
            fmt_milhares(cte_summaries.len())
        );
        println!(
            " -> NF-es Processadas: {}",
            fmt_milhares(nfe_summaries.len())
        );
    }

    Ok((cte_summaries, nfe_summaries))
}

fn coletar_resumos_ordenados<'a>(
    relacionados: &HashSet<Chave>,
    summary_map: &'a HashMap<Chave, DocSummary>,
) -> Vec<(&'a Chave, &'a DocSummary)> {
    let mut valid_docs: Vec<(&'a Chave, &'a DocSummary)> = relacionados
        .iter()
        .filter_map(|c| summary_map.get_key_value(c))
        .collect();

    // 1º Valor Máximo (Desc), 2º Valor Total (Desc), 3º Chave (Asc)
    valid_docs.sort_unstable_by(|a, b| {
        b.1.item_valor_maximo
            .partial_cmp(&a.1.item_valor_maximo)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                b.1.item_valor_total
                    .partial_cmp(&a.1.item_valor_total)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.0.cmp(b.0))
    });

    valid_docs
}

fn formatar_resumo_chaves(
    rotulo_origem: &str,
    chave_origem: Chave,
    rotulo_destino: &str,
    valid_docs: &[(&Chave, &DocSummary)],
) -> String {
    let soma_total: f64 = valid_docs.iter().map(|d| d.1.item_valor_total).sum();
    let lista_chaves = valid_docs
        .iter()
        .map(|d| d.0.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let num_docs = valid_docs.len();
    let plural = if num_docs > 1 { "s" } else { "" };

    format!(
        "{rotulo_origem}: {chave_origem}, {num_docs} {rotulo_destino}{plural}: [{lista_chaves}] de valor total = {}",
        f64_to_str(soma_total)
    )
}

/// Adiciona informações de CT-es relacionados diretamente na struct Colunas da NF-e.
pub fn adicionar_info_de_ctes_em_nfe(
    row_nfe: &mut Colunas,
    config: &Config,
    info: &Informacoes,
    cte_info: &HashMap<Chave, DocSummary>,
) -> bool {
    let chave_nfe = row_nfe.chave;
    let Some(ctes_relacionados) = info.nfe_ctes.get(&chave_nfe) else {
        return false;
    };

    let valid_ctes = coletar_resumos_ordenados(ctes_relacionados, cte_info);
    if valid_ctes.is_empty() {
        return false;
    }

    row_nfe.chave_de_acesso = formatar_resumo_chaves("NFe", chave_nfe, "CTe", &valid_ctes).into();

    for (_, summary) in valid_ctes.iter().take(config.max_info) {
        if let Some(DocMetadata::Cte(c)) = &summary.metadata {
            row_nfe.injetar_metadata_cte(config, c);
        }
    }

    true
}

/// Adiciona informações de NF-es relacionadas em um CT-e seguindo estritamente
/// as 10 colunas de interesse na ordem definida.
pub fn adicionar_info_de_nfes_em_cte(
    row_cte: &mut Colunas,
    config: &Config,
    info: &Informacoes,
    nfe_info: &HashMap<Chave, DocSummary>,
) -> bool {
    let chave_cte = row_cte.chave;
    let Some(nfes_relacionadas) = info.cte_nfes.get(&chave_cte) else {
        return false;
    };

    let valid_nfes = coletar_resumos_ordenados(nfes_relacionadas, nfe_info);
    if valid_nfes.is_empty() {
        return false;
    }

    row_cte.chave_de_acesso = formatar_resumo_chaves("CTe", chave_cte, "NFe", &valid_nfes).into();

    for (_, summary) in valid_nfes.iter().take(config.max_info) {
        if let Some(DocMetadata::Nfe(n)) = &summary.metadata {
            row_cte.injetar_metadata_nfe(config, n);
        }
    }

    true
}

//----------------------------------------------------------------------------//
//                                   Tests                                    //
//----------------------------------------------------------------------------//
#[cfg(test)]
#[path = "tests/info_adicionadas.rs"]
mod info_adicionadas;
