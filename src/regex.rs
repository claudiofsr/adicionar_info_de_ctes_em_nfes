use regex::Regex;
use std::sync::LazyLock;

// Regex para limpeza e validação
pub static RE_MULTISPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());
pub static RE_ESCAPES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\\[nrt]").unwrap());
pub static RE_CHAVE_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b\d{44}\b").unwrap());
