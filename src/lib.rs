mod args;
mod chave;
mod colunas;
mod error;
mod informacoes;
mod processor;
mod regex;
mod utils;

#[cfg(test)]
#[path = "tests/comum.rs"]
mod comum;

pub use self::{
    args::*, chave::*, colunas::*, error::*, informacoes::*, processor::*, regex::*, utils::*,
};

pub const BUFFER: usize = 1024 * 1024; // 1MB
