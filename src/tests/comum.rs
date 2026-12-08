//! Helpers compartilhados pelos testes (dados 100% fictícios).

use crate::{Chave, Colunas, Config};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

static CONTADOR: AtomicUsize = AtomicUsize::new(0);

/// Caminhos temporários de teste, removidos automaticamente ao final.
pub(crate) struct ArquivosTemp(pub Vec<PathBuf>);

impl Drop for ArquivosTemp {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

/// Caminho único para CSV de teste, com limpeza automática.
pub(crate) fn arquivo_temp(nome: &str) -> (PathBuf, ArquivosTemp) {
    let id = CONTADOR.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "adicionar_info_{nome}_{}_{id}.csv",
        std::process::id()
    ));
    (path.clone(), ArquivosTemp(vec![path]))
}

pub(crate) fn mock_chave(prefixo: &str) -> Chave {
    Chave::new(&format!("{prefixo:0<44}")).expect("Chave fictícia inválida")
}

pub(crate) fn mock_colunas(chave: Chave) -> Colunas<'static> {
    Colunas {
        chave,
        cancelada: "Não".into(),
        ncm: "00000000".into(),
        ..Default::default()
    }
}

pub(crate) fn mock_config() -> Config {
    Config {
        max_char: 3000,
        max_info: 10,
        ..Default::default()
    }
}

pub(crate) fn escrever_csv(path: &Path, rows: &[Colunas<'_>]) {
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
