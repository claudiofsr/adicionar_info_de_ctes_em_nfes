use std::{io, path::PathBuf};
use thiserror::Error;

/// Tipo de retorno conveniente para todo o projeto
pub type SpedResult<T> = Result<T, SpedError>;

#[derive(Error, Debug)]
pub enum SpedError {
    #[error("Erro no processamento CSV: {0}")]
    Csv(#[from] csv::Error),

    #[error(
        "Erro estrutural no CSV\n\
        Arquivo: <{arquivo}>\n\
        Linha: {linha_numero}\n\
        Erro: {erro}\nConteúdo: {conteudo}"
    )]
    CsvDetailed {
        arquivo: PathBuf,
        linha_numero: u64,
        conteudo: String,
        erro: String,
    },

    #[error(
        "Arquivo EFD não definido ou inválido!\n\
        Exemplo:\n\
        adicionar_info_de_ctes_em_nfes -d 'Info da Receita sobre o Contribuinte.csv'"
    )]
    EfdFileNotFound,

    #[error(
        "Cabeçalho CSV inválido ou fora de ordem!\n\
        Arquivo: <{arquivo}>\n\
        Detalhe: {detalhe}"
    )]
    InvalidHeader { arquivo: PathBuf, detalhe: String },

    #[error("Erro de I/O: {0}")]
    Io(#[from] io::Error),

    #[error(
        "Erro ao abrir arquivo!\n\
        Arquivo: {arquivo:?}\n\
        {source}"
    )]
    IoReader {
        #[source] // Indica que este é o erro original
        source: io::Error,
        arquivo: PathBuf,
    },
}
