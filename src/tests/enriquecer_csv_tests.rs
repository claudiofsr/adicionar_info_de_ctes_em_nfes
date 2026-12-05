use super::*;
use crate::{DocMetadata, get_summaries};
use std::sync::atomic::{AtomicUsize, Ordering};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct CsvTestGuard {
    input: PathBuf,
    output: PathBuf,
}

impl Drop for CsvTestGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.input);
        let _ = fs::remove_file(&self.output);
    }
}

fn new_temp_csv_path(nome: &str) -> (PathBuf, CsvTestGuard) {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let input = std::env::temp_dir().join(format!(
        "enriquecer_test_{nome}_{}_{id}.csv",
        std::process::id()
    ));
    let output = input.with_extension("modificado.csv");
    let guard = CsvTestGuard {
        input: input.clone(),
        output,
    };
    (input, guard)
}

fn mock_chave(prefixo: &str) -> Chave {
    let s = format!("{prefixo:0<44}");
    Chave::new(&s).expect("Chave fictícia inválida")
}

fn mock_colunas(chave: Chave) -> Colunas<'static> {
    Colunas {
        chave,
        cancelada: "Não".into(),
        ncm: "00000000".into(),
        ..Default::default()
    }
}

fn escrever_csv_ficticio(path: &Path, rows: &[Colunas<'_>]) {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .quote_style(csv::QuoteStyle::Necessary)
        .double_quote(true)
        .from_path(path)
        .expect("Falha ao criar CSV de teste");

    for row in rows {
        wtr.serialize(row)
            .expect("Falha ao serializar linha de teste");
    }
    wtr.flush().unwrap();
}

#[test]
fn teste_regressao_cabecalho_sempre_na_primeira_linha() {
    // Reproduz exatamente o bug original:
    // A primeira linha de dados é cancelada (passa por write_record),
    // e as linhas seguintes são modificadas (passam por serialize).
    // O cabeçalho DEVE permanecer exclusivamente na linha 1.
    let (input_path, _guard) = new_temp_csv_path("header_first");

    let chave_nfe = mock_chave("1111111111111111111155");
    let chave_cte = mock_chave("2222222222222222222257");

    let rows = vec![
        // Linha 1 de dados: Cancelada -> write_record()
        Colunas {
            contribuinte_cnpj: "00.000.000/0001-01".into(),
            contribuinte_nome: "EMPRESA FICTICIA CANCELADA LTDA".into(),
            cancelada: "Sim".into(),
            valor_item: "100,00".into(),
            chave_de_acesso: "<N/D>".into(),
            ..mock_colunas(chave_cte)
        },
        // Linha 2 de dados: NF-e ativa -> serialize()
        Colunas {
            contribuinte_cnpj: "00.000.000/0002-02".into(),
            contribuinte_nome: "EMPRESA FICTICIA DESTINO LTDA".into(),
            valor_item: "1000,00".into(),
            ..mock_colunas(chave_nfe)
        },
        // Linha 3 de dados: CT-e ativo -> serialize()
        Colunas {
            contribuinte_cnpj: "00.000.000/0003-03".into(),
            contribuinte_nome: "TRANSPORTADORA FICTICIA SA".into(),
            remetente_cnpj1: "00.000.000/0004-04".into(),
            valor_item: "250,00".into(),
            ..mock_colunas(chave_cte)
        },
        // Linha 4 de dados: Cancelada -> write_record()
        Colunas {
            contribuinte_cnpj: "00.000.000/0005-05".into(),
            cancelada: "Sim".into(),
            valor_item: "50,00".into(),
            ..mock_colunas(chave_nfe)
        },
    ];

    escrever_csv_ficticio(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        max_char: 3000,
        max_info: 10,
        ..Default::default()
    };

    let mut info = Informacoes {
        nfe_ctes: HashMap::from([(chave_nfe, HashSet::from([chave_cte]))]),
        cte_nfes: HashMap::from([(chave_cte, HashSet::from([chave_nfe]))]),
        ..Default::default()
    };

    let (cte_info, nfe_info) = get_summaries(&config.doc_path, &config).unwrap();
    let (output_path, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &cte_info, &nfe_info).unwrap();

    assert_eq!(alteracoes, 2);
    assert_eq!(info.numero_total_de_linhas, 5);

    let input_text = fs::read_to_string(&input_path).unwrap();
    let output_text = fs::read_to_string(&output_path).unwrap();
    let input_lines: Vec<&str> = input_text.lines().collect();
    let output_lines: Vec<&str> = output_text.lines().collect();

    assert_eq!(output_lines.len(), 5);
    assert!(
        output_lines[0].starts_with("CNPJ do Contribuinte : NF Item (Todos);"),
        "Cabeçalho ausente na primeira linha: {}",
        output_lines[0]
    );
    assert_eq!(output_lines[0], input_lines[0]);

    // Garante que o cabeçalho não aparece repetido nas linhas seguintes
    assert_eq!(
        output_lines
            .iter()
            .filter(|l| l.starts_with("CNPJ do Contribuinte : NF Item (Todos);"))
            .count(),
        1
    );

    // Linha 1 (cancelada) permanece intocada na posição correta
    assert_eq!(output_lines[1], input_lines[1]);
    // Linha 2 (NF-e) e Linha 3 (CT-e) foram enriquecidas
    assert!(output_lines[2].contains("1 CTe:"));
    assert!(output_lines[2].contains("[Info do CT-e: 00.000.000/0004-04]"));
    assert!(output_lines[3].contains("1 NFe:"));
    // Linha 4 (cancelada) permanece intocada
    assert_eq!(output_lines[4], input_lines[4]);
}

#[test]
fn teste_enriquecer_primeira_linha_modificada_nao_duplica_cabecalho() {
    let (input_path, _guard) = new_temp_csv_path("no_duplicate_header");

    let chave_nfe = mock_chave("1111111111111111111155");
    let chave_cte = mock_chave("2222222222222222222257");

    let rows = vec![
        // Primeira linha modificada -> serialize()
        Colunas {
            contribuinte_cnpj: "00.000.000/0001-00".into(),
            valor_item: "500,00".into(),
            ..mock_colunas(chave_nfe)
        },
        // Segunda linha não modificada (cancelada) -> write_record()
        Colunas {
            contribuinte_cnpj: "00.000.000/0002-00".into(),
            cancelada: "Sim".into(),
            valor_item: "100,00".into(),
            ..mock_colunas(chave_cte)
        },
    ];

    escrever_csv_ficticio(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        max_char: 3000,
        max_info: 10,
        ..Default::default()
    };

    let mut info = Informacoes {
        nfe_ctes: HashMap::from([(chave_nfe, HashSet::from([chave_cte]))]),
        ..Default::default()
    };

    let cte_info = HashMap::from([(
        chave_cte,
        DocSummary {
            num_de_itens: 1,
            item_valor_total: 200.0,
            item_valor_maximo: 200.0,
            metadata: Some(DocMetadata::Cte(Box::new(
                Colunas {
                    inicio_municipio: "CIDADE FICTICIA".into(),
                    ..mock_colunas(chave_cte)
                }
                .extrair_cte_metadata(),
            ))),
        },
    )]);

    let (output_path, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &cte_info, &HashMap::new()).unwrap();

    assert_eq!(alteracoes, 1);
    let output_text = fs::read_to_string(&output_path).unwrap();
    let output_lines: Vec<&str> = output_text.lines().collect();

    assert_eq!(output_lines.len(), 3);
    assert!(output_lines[0].starts_with("CNPJ do Contribuinte : NF Item (Todos);"));
    assert!(output_lines[1].contains("CIDADE FICTICIA"));
    assert!(output_lines[2].contains(";Sim;"));
}

#[test]
fn teste_enriquecer_sem_alteracoes_preserva_cabecalho() {
    let (input_path, _guard) = new_temp_csv_path("no_changes");

    let chave_nfe = mock_chave("1111111111111111111155");
    let rows = vec![Colunas {
        contribuinte_cnpj: "00.000.000/0001-00".into(),
        cancelada: "Sim".into(),
        valor_item: "100,00".into(),
        ..mock_colunas(chave_nfe)
    }];

    escrever_csv_ficticio(&input_path, &rows);

    let config = Config {
        doc_path: input_path,
        max_char: 3000,
        max_info: 10,
        ..Default::default()
    };

    let mut info = Informacoes::default();
    let (output_path, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &HashMap::new(), &HashMap::new()).unwrap();

    assert_eq!(alteracoes, 0);
    let output_text = fs::read_to_string(&output_path).unwrap();
    let output_lines: Vec<&str> = output_text.lines().collect();

    assert_eq!(output_lines.len(), 2);
    assert!(output_lines[0].starts_with("CNPJ do Contribuinte : NF Item (Todos);"));
}

fn extrair_headers_padrao() -> Vec<String> {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .from_writer(Vec::new());
    wtr.serialize(Colunas::default()).unwrap();
    let bytes = wtr.into_inner().unwrap();
    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .from_reader(bytes.as_slice());
    rdr.headers().unwrap().iter().map(String::from).collect()
}

fn escrever_header_personalizado(path: &Path, cols: &[String]) {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(b';')
        .has_headers(false)
        .from_path(path)
        .unwrap();
    wtr.write_record(cols).unwrap();
    wtr.flush().unwrap();
}

#[test]
fn teste_validar_colunas_csv_rejeita_ordem_diferente() {
    let (input_path, _guard) = new_temp_csv_path("ordem_errada");
    let mut cols = extrair_headers_padrao();
    cols.swap(0, 1);
    escrever_header_personalizado(&input_path, &cols);

    let err = build_csv_reader(&input_path).unwrap_err();
    match err {
        SpedError::InvalidHeader { detalhe, .. } => {
            assert!(detalhe.contains("Ordem das colunas diverge na posição 1"));
        }
        other => panic!("Erro inesperado: {other:?}"),
    }
}

#[test]
fn teste_validar_colunas_csv_rejeita_coluna_ausente() {
    let (input_path, _guard) = new_temp_csv_path("coluna_ausente");
    let mut cols = extrair_headers_padrao();
    cols.pop();
    escrever_header_personalizado(&input_path, &cols);

    let err = build_csv_reader(&input_path).unwrap_err();
    match err {
        SpedError::InvalidHeader { detalhe, .. } => {
            assert!(detalhe.contains("Ausentes:"));
        }
        other => panic!("Erro inesperado: {other:?}"),
    }
}

#[test]
fn teste_validar_colunas_csv_rejeita_coluna_duplicada() {
    let (input_path, _guard) = new_temp_csv_path("coluna_duplicada");
    let mut cols = extrair_headers_padrao();
    cols[1] = cols[0].clone();
    escrever_header_personalizado(&input_path, &cols);

    let err = build_csv_reader(&input_path).unwrap_err();
    match err {
        SpedError::InvalidHeader { detalhe, .. } => {
            assert!(detalhe.contains("duplicada"));
        }
        other => panic!("Erro inesperado: {other:?}"),
    }
}

#[test]
fn teste_validar_colunas_csv_rejeita_coluna_em_branco() {
    let (input_path, _guard) = new_temp_csv_path("coluna_branco");
    let mut cols = extrair_headers_padrao();
    cols[0] = String::new();
    escrever_header_personalizado(&input_path, &cols);

    let err = build_csv_reader(&input_path).unwrap_err();
    match err {
        SpedError::InvalidHeader { detalhe, .. } => {
            assert!(detalhe.contains("em branco"));
        }
        other => panic!("Erro inesperado: {other:?}"),
    }
}

#[test]
fn teste_validar_colunas_csv_rejeita_arquivo_vazio() {
    let (input_path, _guard) = new_temp_csv_path("arquivo_vazio");
    fs::write(&input_path, "").unwrap();

    assert!(matches!(
        build_csv_reader(&input_path),
        Err(SpedError::InvalidHeader { .. })
    ));
}
