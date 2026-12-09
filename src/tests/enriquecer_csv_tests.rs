use super::*;
use crate::{
    DocMetadata,
    comum::{arquivo_temp, escrever_csv, mock_chave, mock_colunas, mock_config},
    get_summaries,
};

#[test]
fn teste_regressao_cabecalho_sempre_na_primeira_linha() {
    // A primeira linha de dados é cancelada (write_record) e as seguintes são
    // modificadas (serialize). O cabeçalho deve permanecer apenas na linha 1.
    let (input_path, mut guard) = arquivo_temp("header_first");
    guard.0.push(input_path.with_extension("modificado.csv"));

    let chave_nfe = mock_chave("1111111111111111111155");
    let chave_cte = mock_chave("2222222222222222222257");

    let rows = vec![
        // Linha 1 de dados: cancelada -> write_record()
        Colunas {
            contribuinte_cnpj: "00.000.000/0001-01".into(),
            contribuinte_nome: "EMPRESA FICTICIA CANCELADA LTDA".into(),
            cancelada: "Sim".into(),
            valor_item: "100.00".into(),
            chave_de_acesso: "<N/D>".into(),
            ..mock_colunas(chave_cte)
        },
        // Linha 2 de dados: NF-e ativa -> serialize()
        Colunas {
            contribuinte_cnpj: "00.000.000/0002-02".into(),
            contribuinte_nome: "EMPRESA FICTICIA DESTINO LTDA".into(),
            valor_item: "1000.00".into(),
            ..mock_colunas(chave_nfe)
        },
        // Linha 3 de dados: CT-e ativo, referencia a NF-e no próprio CSV -> serialize()
        Colunas {
            contribuinte_cnpj: "00.000.000/0003-03".into(),
            contribuinte_nome: "TRANSPORTADORA FICTICIA SA".into(),
            remetente_cnpj1: "00.000.000/0004-04".into(),
            valor_item: "250.00".into(),
            chave_de_acesso: chave_nfe.as_str().into(),
            ..mock_colunas(chave_cte)
        },
        // Linha 4 de dados: cancelada -> write_record()
        Colunas {
            contribuinte_cnpj: "00.000.000/0005-05".into(),
            cancelada: "Sim".into(),
            valor_item: "50.00".into(),
            ..mock_colunas(chave_nfe)
        },
    ];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };

    let mut info = Informacoes::default();
    let (cte_info, nfe_info) = get_summaries(&input_path, &config, &mut info).unwrap();
    let (out, alteracoes) = enriquecer_arquivo(&config, &mut info, &cte_info, &nfe_info).unwrap();

    assert_eq!(alteracoes, 2);
    assert_eq!(info.numero_total_de_linhas, 5);

    let input_text = fs::read_to_string(&input_path).unwrap();
    let output_text = fs::read_to_string(&out).unwrap();
    let input_lines: Vec<&str> = input_text.lines().collect();
    let output_lines: Vec<&str> = output_text.lines().collect();

    assert_eq!(output_lines.len(), 5);
    assert!(output_lines[0].starts_with("CNPJ do Contribuinte : NF Item (Todos);"));
    assert_eq!(output_lines[0], input_lines[0]);
    assert_eq!(
        output_lines
            .iter()
            .filter(|l| l.starts_with("CNPJ do Contribuinte : NF Item (Todos);"))
            .count(),
        1
    );
    assert_eq!(output_lines[1], input_lines[1]);
    assert!(output_lines[2].contains("1 CTe:"));
    assert!(output_lines[2].contains("[Info do CT-e: 00.000.000/0004-04]"));
    assert!(output_lines[3].contains("1 NFe:"));
    assert_eq!(output_lines[4], input_lines[4]);
}

#[test]
fn teste_enriquecer_primeira_linha_modificada_nao_duplica_cabecalho() {
    let (input_path, mut guard) = arquivo_temp("no_duplicate_header");
    guard.0.push(input_path.with_extension("modificado.csv"));

    let chave_nfe = mock_chave("1111111111111111111155");
    let chave_cte = mock_chave("2222222222222222222257");

    let rows = vec![
        Colunas {
            contribuinte_cnpj: "00.000.000/0001-00".into(),
            valor_item: "500.00".into(),
            ..mock_colunas(chave_nfe)
        },
        Colunas {
            contribuinte_cnpj: "00.000.000/0002-00".into(),
            cancelada: "Sim".into(),
            valor_item: "100.00".into(),
            ..mock_colunas(chave_cte)
        },
    ];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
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

    let (out, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &cte_info, &HashMap::new()).unwrap();

    assert_eq!(alteracoes, 1);
    let output_text = fs::read_to_string(&out).unwrap();
    let output_lines: Vec<&str> = output_text.lines().collect();

    assert_eq!(output_lines.len(), 3);
    assert!(output_lines[0].starts_with("CNPJ do Contribuinte : NF Item (Todos);"));
    assert!(output_lines[1].contains("CIDADE FICTICIA"));
    assert!(output_lines[2].contains(";Sim;"));
}

#[test]
fn teste_enriquecer_sem_alteracoes_preserva_cabecalho() {
    let (input_path, mut guard) = arquivo_temp("no_changes");
    guard.0.push(input_path.with_extension("modificado.csv"));

    let chave_nfe = mock_chave("1111111111111111111155");
    let rows = vec![Colunas {
        contribuinte_cnpj: "00.000.000/0001-00".into(),
        cancelada: "Sim".into(),
        valor_item: "100.00".into(),
        ..mock_colunas(chave_nfe)
    }];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path,
        ..mock_config()
    };

    let mut info = Informacoes::default();
    let (out, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &HashMap::new(), &HashMap::new()).unwrap();

    assert_eq!(alteracoes, 0);
    let output_text = fs::read_to_string(&out).unwrap();
    let output_lines: Vec<&str> = output_text.lines().collect();

    assert_eq!(output_lines.len(), 2);
    assert!(output_lines[0].starts_with("CNPJ do Contribuinte : NF Item (Todos);"));
}

/// Regressão principal: todo o pipeline funciona apenas com o CSV,
/// sem cte_nfes.txt nem transporte_subcontratado-...txt.
#[test]
fn teste_relacoes_derivadas_do_csv_sem_arquivos_externos() {
    let (input_path, mut guard) = arquivo_temp("sem_txt");
    guard.0.push(input_path.with_extension("modificado.csv"));

    let nfe = mock_chave("1111111111111111111155");
    let cte_pai = mock_chave("2222222222222222222257");
    let cte_comp = mock_chave("3333333333333333333357");

    let rows = vec![
        Colunas {
            valor_item: "1000.00".into(),
            ..mock_colunas(nfe)
        },
        Colunas {
            valor_item: "250.00".into(),
            chave_de_acesso: format!("'{}'", nfe).into(),
            remetente_cnpj1: "00.000.000/0001-01".into(),
            ..mock_colunas(cte_pai)
        },
        Colunas {
            valor_item: "80.00".into(),
            chave_de_acesso: cte_pai.as_str().into(),
            ..mock_colunas(cte_comp)
        },
    ];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };

    let mut info = Informacoes::default();
    let (cte_info, nfe_info) = get_summaries(&input_path, &config, &mut info).unwrap();

    // Relações derivadas apenas do CSV, com transitividade e índice invertido.
    assert_eq!(info.cte_nfes[&cte_pai], HashSet::from([nfe]));
    assert_eq!(info.cte_nfes[&cte_comp], HashSet::from([nfe]));
    assert_eq!(info.nfe_ctes[&nfe], HashSet::from([cte_pai, cte_comp]));

    let (out, alteracoes) = enriquecer_arquivo(&config, &mut info, &cte_info, &nfe_info).unwrap();
    assert_eq!(alteracoes, 3);

    let texto = fs::read_to_string(&out).unwrap();
    assert!(texto.contains("2 CTes:"));
    assert!(texto.contains("[Info do CT-e: 00.000.000/0001-01]"));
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
    let (input_path, _guard) = arquivo_temp("ordem_errada");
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
    let (input_path, _guard) = arquivo_temp("coluna_ausente");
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
    let (input_path, _guard) = arquivo_temp("coluna_duplicada");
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
    let (input_path, _guard) = arquivo_temp("coluna_branco");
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
    let (input_path, _guard) = arquivo_temp("arquivo_vazio");
    fs::write(&input_path, "").unwrap();

    assert!(matches!(
        build_csv_reader(&input_path),
        Err(SpedError::InvalidHeader { .. })
    ));
}

/// Regressão (Mandamento 06): chaves na saída não podem ter aspas nem apóstrofos,
/// mesmo quando o CSV de entrada legado traz apóstrofos em linhas não modificadas.
#[test]
fn teste_chave_sem_aspas_e_sem_apostrofos_mesmo_em_entrada_legada() {
    let (input_path, mut guard) = arquivo_temp("chave_sem_apostrofos");
    let out = input_path.with_extension("modificado.csv");
    guard.0.push(out.clone());

    let chave = mock_chave("1111111111111111111155");
    let col = Colunas {
        cancelada: "Sim".into(),
        valor_item: "100.00".into(),
        ..mock_colunas(chave)
    };
    escrever_csv(&input_path, &[col]);

    // Simula entrada legada com chave envolvida por apóstrofos.
    let raw = fs::read_to_string(&input_path).unwrap();
    fs::write(
        &input_path,
        raw.replace(chave.as_str(), &format!("'{chave}'")),
    )
    .unwrap();

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };
    let mut info = Informacoes::default();
    let (out_path, _alt) =
        enriquecer_arquivo(&config, &mut info, &HashMap::new(), &HashMap::new()).unwrap();

    let texto = fs::read_to_string(&out_path).unwrap();
    assert!(texto.contains(chave.as_str()));
    assert!(!texto.contains(&format!("'{chave}'")));
    assert!(!texto.contains(&format!("\"{chave}\"")));
}

/// Regressão: a higienização de espaços e caracteres de controle é responsabilidade
/// exclusiva do `read-xml --collapse-spaces`; campos originais são preservados intactos.
#[test]
fn teste_campos_originais_preservados_sem_alteracao() {
    let (input_path, mut guard) = arquivo_temp("preserva_campos");
    let out = input_path.with_extension("modificado.csv");
    guard.0.push(out.clone());

    let chave = mock_chave("1111111111111111111155");
    let texto_obs = "Texto  com   espacos\te\nquebra";
    let col = Colunas {
        observacoes: texto_obs.into(),
        valor_item: "100.00".into(),
        ..mock_colunas(chave)
    };
    escrever_csv(&input_path, &[col]);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };
    let mut info = Informacoes::default();
    let (out_path, _alt) =
        enriquecer_arquivo(&config, &mut info, &HashMap::new(), &HashMap::new()).unwrap();

    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b';')
        .from_path(&out_path)
        .unwrap();
    let row: Colunas = rdr.deserialize().next().unwrap().unwrap();
    assert_eq!(row.observacoes, texto_obs);
}

/// Regressão (Mandamento 06): chave isolada legada em `chave_de_acesso` tem apóstrofos
/// removidos; lista de várias chaves permanece intacta.
#[test]
fn teste_chave_isolada_normalizada_sem_apostrofos_e_lista_preservada() {
    let (input_path, mut guard) = arquivo_temp("chave_isolada");
    let out = input_path.with_extension("modificado.csv");
    guard.0.push(out.clone());

    let k1 = mock_chave("1111111111111111111155");
    let k2 = mock_chave("2222222222222222222255");
    let isolada = mock_chave("3333333333333333333355");
    let lista = format!("{}, {}", k1, k2);

    let rows = vec![
        Colunas {
            chave_de_acesso: format!("'{isolada}'").into(),
            valor_item: "100.00".into(),
            ..mock_colunas(k1)
        },
        Colunas {
            chave_de_acesso: lista.clone().into(),
            valor_item: "100.00".into(),
            ..mock_colunas(k2)
        },
    ];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };
    let mut info = Informacoes::default();
    let (out_path, _alt) =
        enriquecer_arquivo(&config, &mut info, &HashMap::new(), &HashMap::new()).unwrap();

    let texto = fs::read_to_string(&out_path).unwrap();
    assert!(texto.contains(isolada.as_str()));
    assert!(!texto.contains(&format!("'{isolada}'")));
    assert!(texto.contains(&lista));
}

/// Integração completa com layout real emitido pelo `read-xml -catbr --collapse-spaces`:
/// valores numéricos nativos (1000.00), chaves sem apóstrofos e CT-e complementar
/// correlacionado na coluna `chave_de_acesso`.
#[test]
fn teste_compatibilidade_pipeline_read_xml_e_reter_linhas() {
    let (input_path, mut guard) = arquivo_temp("compat_pipeline");
    let out = input_path.with_extension("modificado.csv");
    guard.0.push(out.clone());

    let nfe = mock_chave("1111111111111111111155");
    let cte_a = mock_chave("2222222222222222222257");
    let cte_b = mock_chave("3333333333333333333357");

    let rows = vec![
        Colunas {
            valor_item: "1000.00".into(),
            chave_de_acesso: format!("{cte_a}, {cte_b}").into(),
            ..mock_colunas(nfe)
        },
        Colunas {
            valor_item: "200.00".into(),
            chave_de_acesso: format!("{nfe}, {cte_b}").into(),
            remetente_cnpj1: "00.000.000/0001-01".into(),
            ..mock_colunas(cte_a)
        },
        Colunas {
            valor_item: "50.00".into(),
            chave_de_acesso: cte_a.as_str().into(),
            remetente_cnpj1: "00.000.000/0002-02".into(),
            ..mock_colunas(cte_b)
        },
    ];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };

    let mut info = Informacoes::default();
    let (cte_info, nfe_info) = get_summaries(&input_path, &config, &mut info).unwrap();
    let (out_path, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &cte_info, &nfe_info).unwrap();

    assert_eq!(alteracoes, 3);
    assert_eq!(info.nfe_ctes[&nfe], HashSet::from([cte_a, cte_b]));

    let texto = fs::read_to_string(&out_path).unwrap();
    assert!(texto.contains("2 CTes:"));
    assert!(texto.contains("de valor total = 250.00"));
    assert!(!texto.contains(&format!("'{nfe}'")));
    assert!(!texto.contains(&format!("'{cte_a}'")));
}

/// Regressão: valores `<N/D>` do `read-xml` não devem ser injetados como `[Info d*: <N/D>]`
/// e listas legadas com apóstrofos em `chave_de_acesso` devem sair sem apóstrofos.
#[test]
fn teste_nd_nao_e_injetado_e_lista_legada_remove_apostrofos() {
    let (input_path, mut guard) = arquivo_temp("nd_e_lista_legada");
    let out = input_path.with_extension("modificado.csv");
    guard.0.push(out.clone());

    let nfe = mock_chave("1111111111111111111155");
    let cte = mock_chave("2222222222222222222257");
    let ref1 = mock_chave("3333333333333333333355");
    let ref2 = mock_chave("4444444444444444444455");

    let rows = vec![
        Colunas {
            valor_item: "1000.00".into(),
            numero_di: "<N/D>".into(),
            observacoes: "<N/D>".into(),
            chave_de_acesso: format!("'{ref1}', '{ref2}'").into(),
            ..mock_colunas(nfe)
        },
        Colunas {
            valor_item: "200.00".into(),
            local_entrega: "<N/D>".into(),
            observacoes_gerais: "<N/D>".into(),
            chave_de_acesso: nfe.as_str().into(),
            remetente_cnpj1: "00.000.000/0001-01".into(),
            ..mock_colunas(cte)
        },
    ];
    escrever_csv(&input_path, &rows);

    let config = Config {
        doc_path: input_path.clone(),
        ..mock_config()
    };
    let mut info = Informacoes::default();
    let (cte_info, nfe_info) = get_summaries(&input_path, &config, &mut info).unwrap();
    let (out_path, alteracoes) =
        enriquecer_arquivo(&config, &mut info, &cte_info, &nfe_info).unwrap();

    assert_eq!(alteracoes, 2);
    let texto = fs::read_to_string(&out_path).unwrap();
    assert!(!texto.contains("[Info do CT-e: <N/D>]"));
    assert!(!texto.contains("[Info da NF-e: <N/D>]"));
    assert!(texto.contains("[Info do CT-e: 00.000.000/0001-01]"));

    let (leg_path, mut leg_guard) = arquivo_temp("lista_legada");
    leg_guard.0.push(leg_path.with_extension("modificado.csv"));
    escrever_csv(
        &leg_path,
        &[Colunas {
            valor_item: "100.00".into(),
            chave_de_acesso: format!("'{ref1}', '{ref2}'").into(),
            ..mock_colunas(ref1)
        }],
    );
    let cfg_leg = Config {
        doc_path: leg_path.clone(),
        ..mock_config()
    };
    let mut info_leg = Informacoes::default();
    let (out_leg, _) =
        enriquecer_arquivo(&cfg_leg, &mut info_leg, &HashMap::new(), &HashMap::new()).unwrap();
    let texto_leg = fs::read_to_string(&out_leg).unwrap();
    assert!(texto_leg.contains(&format!("{ref1}, {ref2}")));
    assert!(!texto_leg.contains(&format!("'{ref1}'")));
}
