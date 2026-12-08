use std::{
    collections::{HashMap, HashSet},
    fs::{self, File},
    io::{self, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::LazyLock,
};

use crate::{
    BUFFER, Chave, Colunas, Config, DocSummary, Informacoes, SpedError, SpedResult,
    adicionar_info_de_ctes_em_nfe, adicionar_info_de_nfes_em_cte,
};

/// Tipo alias para representar o mapa de relações entre chaves de CTe.
pub type KeyMap = HashMap<Chave, HashSet<Chave>>;

/// Limpar a tela.
pub fn clear_screen(clear_screen: bool) -> SpedResult<()> {
    if clear_screen {
        if cfg!(target_os = "windows") {
            // No Windows, 'cls' é um comando interno do 'cmd'.
            // Precisamos chamar o interpretador para executá-lo.
            Command::new("cmd").args(["/c", "cls"]).status()?;
        } else {
            // Em Linux/macOS, o comando 'clear' costuma ser um executável independente.
            Command::new("clear").status()?;
        }
    }

    Ok(())
}

/// Exibe descrição, autoria e versão (fonte única: Cargo.toml).
pub fn imprimir_versao_do_programa() {
    println!(" {}", env!("CARGO_PKG_DESCRIPTION"));
    println!(" Chaves dispostas em ordem decrescente dos valores na coluna <Chave de acesso>.");
    println!(
        "\n {}\n versão: {}\n",
        env!("CARGO_PKG_AUTHORS"),
        env!("CARGO_PKG_VERSION")
    );
}

pub fn fmt_milhares(n: usize) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut result = String::with_capacity(len + len / 3);

    bytes.iter().enumerate().for_each(|(i, &b)| {
        // Adiciona o ponto se:
        // 1. Não for o primeiro caractere (i > 0)
        // 2. A distância até o fim for múltipla de 3
        if i > 0 && (len - i).is_multiple_of(3) {
            result.push('.');
        }
        result.push(b as char);
    });

    result
}

/// Equivalente ao Sobrescrever_Arquivo do Perl
pub fn sobrescrever_arquivo(original: &Path, alterado: &Path) -> SpedResult<()> {
    if original.exists() && alterado.exists() {
        println!("Arquivo Original: '{}'", original.display());
        println!("Arquivo Alterado: '{}'", alterado.display());

        loop {
            println!("\nSobrescrever o Arquivo Original pelo Arquivo Alterado?");
            println!("\t'{}' --> '{}'", alterado.display(), original.display());
            print!("Digite s ou n (sim ou não): ");
            io::stdout().flush()?; // Garante que o print apareça antes do input

            let mut resposta = String::new();
            io::stdin().read_line(&mut resposta)?;
            let resposta = resposta.trim().to_lowercase();

            if resposta == "s" || resposta == "y" {
                println!("\n\tmv '{}' '{}'", alterado.display(), original.display());
                fs::rename(alterado, original)?;
                break;
            } else if resposta == "n" {
                break;
            }
        }
        println!();
    }
    Ok(())
}

static COLUNAS_ESPERADAS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .from_writer(Vec::new());
    wtr.serialize(Colunas::default())
        .expect("Falha ao serializar cabeçalho esperado de Colunas");
    let bytes = wtr
        .into_inner()
        .expect("Falha ao extrair buffer de cabeçalho de Colunas");

    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .from_reader(bytes.as_slice());

    rdr.headers()
        .expect("Falha ao ler cabeçalho gerado de Colunas")
        .iter()
        .map(String::from)
        .collect()
});

/// Verifica se o cabeçalho do CSV possui exatamente as mesmas colunas e na mesma ordem de `Colunas`.
pub fn validar_colunas_csv(headers: &csv::StringRecord, path: &Path) -> SpedResult<()> {
    if headers.is_empty() {
        return Err(SpedError::InvalidHeader {
            arquivo: path.to_path_buf(),
            detalhe: "Arquivo CSV vazio ou sem cabeçalho.".to_string(),
        });
    }

    let esperadas = &*COLUNAS_ESPERADAS;

    let mut vistas = HashSet::with_capacity(headers.len());
    for col in headers {
        if col.trim().is_empty() {
            return Err(SpedError::InvalidHeader {
                arquivo: path.to_path_buf(),
                detalhe: "Cabeçalho contém coluna com nome em branco.".to_string(),
            });
        }
        if !vistas.insert(col) {
            return Err(SpedError::InvalidHeader {
                arquivo: path.to_path_buf(),
                detalhe: format!("Cabeçalho contém coluna duplicada: '{col}'."),
            });
        }
    }

    let esperadas_set: HashSet<&str> = esperadas.iter().map(String::as_str).collect();
    let ausentes: Vec<&str> = esperadas
        .iter()
        .map(String::as_str)
        .filter(|c| !vistas.contains(c))
        .collect();
    let extras: Vec<&str> = headers
        .iter()
        .filter(|c| !esperadas_set.contains(c))
        .collect();

    if !ausentes.is_empty() || !extras.is_empty() || headers.len() != esperadas.len() {
        return Err(SpedError::InvalidHeader {
            arquivo: path.to_path_buf(),
            detalhe: format!(
                "Esperado: {} colunas, Encontrado: {} colunas. Ausentes: {:?}. Inesperadas: {:?}.",
                esperadas.len(),
                headers.len(),
                ausentes,
                extras
            ),
        });
    }

    for (i, (encontrada, esperada)) in headers.iter().zip(esperadas.iter()).enumerate() {
        if encontrada != esperada {
            return Err(SpedError::InvalidHeader {
                arquivo: path.to_path_buf(),
                detalhe: format!(
                    "Ordem das colunas diverge na posição {} (1-based): esperado '{}', encontrado '{}'.",
                    i + 1,
                    esperada,
                    encontrada
                ),
            });
        }
    }

    Ok(())
}

/// Constrói o leitor CSV padrão do projeto com buffer otimizado e valida o cabeçalho.
pub fn build_csv_reader(path: &Path) -> SpedResult<csv::Reader<BufReader<File>>> {
    let file = File::open(path).map_err(|e| SpedError::IoReader {
        source: e,
        arquivo: path.to_path_buf(),
    })?;

    let mut rdr = csv::ReaderBuilder::new()
        .delimiter(b';')
        .has_headers(true)
        .flexible(false)
        .trim(csv::Trim::All)
        .quoting(true)
        .double_quote(true)
        .buffer_capacity(BUFFER)
        .from_reader(BufReader::new(file));

    validar_colunas_csv(rdr.headers()?, path)?;

    Ok(rdr)
}

/// Deserializa um `StringRecord` para `Colunas` com contexto detalhado de erro.
pub fn deserialize_colunas<'a>(
    record: &'a csv::StringRecord,
    path: &Path,
) -> SpedResult<Colunas<'a>> {
    record
        .deserialize(None)
        .map_err(|e| SpedError::CsvDetailed {
            arquivo: path.to_path_buf(),
            linha_numero: record.position().map(|p| p.line()).unwrap_or(0),
            conteudo: record.iter().collect::<Vec<_>>().join(";"),
            erro: e.to_string(),
        })
}

/// Processa o enriquecimento do arquivo CSV (Passagem 2).
pub fn enriquecer_arquivo(
    config: &Config,
    info: &mut Informacoes,
    cte_info: &HashMap<Chave, DocSummary>,
    nfe_info: &HashMap<Chave, DocSummary>,
) -> SpedResult<(PathBuf, usize)> {
    println!("--- Passagem 2: Gravando arquivo enriquecido ---");

    let input_path = &config.doc_path;
    let output_path = input_path.with_extension("modificado.csv");

    let mut rdr = build_csv_reader(input_path)?;
    let headers = rdr.headers()?.clone();

    // Inicializa contador (considerando header se existir)
    info.numero_total_de_linhas = if headers.is_empty() { 0 } else { 1 };

    // Importante: has_headers(false) porque o cabeçalho é escrito explicitamente antes do loop.
    // Com has_headers(true), csv::Writer só emitiria o cabeçalho na primeira chamada a serialize(),
    // fazendo linhas anteriores gravadas via write_record() aparecerem antes do cabeçalho.
    let file_out = File::create(&output_path)?;
    let mut wtr = csv::WriterBuilder::new()
        .delimiter(b';')
        .has_headers(false)
        .quote_style(csv::QuoteStyle::Necessary)
        .double_quote(true)
        .buffer_capacity(BUFFER)
        .from_writer(BufWriter::new(file_out));

    if !headers.is_empty() {
        wtr.write_record(&headers)?;
    }

    let mut alteracoes_realizadas = 0;

    // Reutilizamos o buffer do StringRecord para evitar alocações a cada linha
    let mut record = csv::StringRecord::new();

    while rdr.read_record(&mut record)? {
        info.numero_total_de_linhas += 1;

        let mut row = deserialize_colunas(&record, input_path)?;

        let mut mudou = false;

        // Notas canceladas são apenas escritas de volta sem alteração de correlação
        if !row.chave_cancelada() {
            let chave = row.chave;

            if chave.is_nfe() {
                mudou = adicionar_info_de_ctes_em_nfe(&mut row, config, info, cte_info);
            } else if chave.is_cte() {
                mudou = adicionar_info_de_nfes_em_cte(&mut row, config, info, nfe_info);
            }
        }

        // Mandamento 06: chaves isoladas ou em lista sem aspas e sem apóstrofos.
        if let Some(k) = Chave::new(&row.chave_de_acesso) {
            if row.chave_de_acesso.as_ref() != k.as_str() {
                row.chave_de_acesso = k.as_str().to_string().into();
            }
        } else if !mudou && let Some(limpo) = remover_apostrofos_de_chaves(&row.chave_de_acesso) {
            row.chave_de_acesso = limpo.into();
        }

        // Serializa sempre: chave uniformemente entre aspas simples e quoting
        // consistente em todas as linhas (evita aspas mistas no arquivo).
        wtr.serialize(row)?;
        if mudou {
            alteracoes_realizadas += 1;
        }
    }

    // Garante que tudo foi gravado no disco
    wtr.flush()?;

    println!(
        " -> Total de linhas enriquecidas: {}",
        fmt_milhares(alteracoes_realizadas)
    );

    Ok((output_path, alteracoes_realizadas))
}

/// Remove apóstrofos simples que envolvam exatamente 44 dígitos ASCII (`'0123...44...'`),
/// retornando `None` quando não houver alteração necessária (zero alocação).
fn remover_apostrofos_de_chaves(s: &str) -> Option<String> {
    if !s.contains('\'') {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut alterado = false;

    while i < bytes.len() {
        if bytes[i] == b'\''
            && i + 45 < bytes.len()
            && bytes[i + 45] == b'\''
            && bytes[i + 1..i + 45].iter().all(u8::is_ascii_digit)
        {
            out.push_str(&s[i + 1..i + 45]);
            i += 46;
            alterado = true;
        } else if let Some(ch) = s[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    alterado.then_some(out)
}

#[cfg(test)]
#[path = "tests/enriquecer_csv_tests.rs"]
mod enriquecer_csv_tests;
