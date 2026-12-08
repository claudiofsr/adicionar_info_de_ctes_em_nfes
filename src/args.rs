use clap::Parser;
use std::{borrow::Cow, path::PathBuf};

/// Configuração do programa, obtida diretamente da linha de comando.
#[derive(Parser, Debug, Default)]
#[command(author, version, about, long_about = None)]
pub struct Config {
    /// Atualizar arquivo CSV original
    #[arg(short, long)]
    pub atualizar_origem: bool,

    /// Clear screen
    #[arg(short, long)]
    pub clear: bool,

    /// Arquivo de Documentos Fiscais.
    ///
    /// Exemplo de arquivo esperado:
    ///
    /// - `ZZZ-000000-Info da Receita sobre o Contribuinte.csv`
    #[arg(short, long)]
    pub doc_path: PathBuf,

    /// Imprimir configuração
    #[arg(short, long)]
    pub exibir_config: bool,

    /// Máximo de caracteres por coluna
    #[arg(long, default_value_t = 3000)]
    pub max_char: usize,

    /// Máximo de informações de docs fiscais adicionados
    #[arg(long, default_value_t = 10)]
    pub max_info: usize,

    /// Não perguntar se deseja sobrescrever o original (apenas gera o arquivo modificado)
    #[arg(short, long)]
    pub no_prompt: bool,

    /// Ativar modo detalhado (verbose)
    #[arg(short, long)]
    pub verbose: bool,
}

impl Config {
    /// Adiciona informações a um campo de texto respeitando o limite de caracteres.
    ///
    /// - `field`: coluna que receberá o texto.
    /// - `value`: dado a ser injetado (ignorado se vazio).
    /// - `label`: prefixo da informação (ex: "CT-e" ou "NF-e").
    #[inline]
    pub fn append(&self, field: &mut Cow<'_, str>, value: &str, label: &str) {
        let value = value.trim();
        if value.is_empty() || value == "<N/D>" {
            return;
        }

        let artigo = if label == "NF-e" { 'a' } else { 'o' };

        // " [Info dX YYY: ZZZ]" -> 13 caracteres fixos + label + valor.
        let tamanho_atual = field.chars().count();
        let tamanho_sufixo = 13 + label.chars().count() + value.chars().count();

        if tamanho_atual + tamanho_sufixo <= self.max_char {
            use std::fmt::Write;
            let _ = write!(field.to_mut(), " [Info d{} {}: {}]", artigo, label, value);
        }
    }
}

pub fn get_config() -> Config {
    Config::parse()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn append_respeita_artigo_vazio_e_limite() {
        let cfg = Config {
            max_char: 40,
            ..Default::default()
        };

        let mut campo = Cow::Borrowed("Base");
        cfg.append(&mut campo, "   ", "NF-e");
        assert_eq!(campo, "Base");

        cfg.append(&mut campo, "<N/D>", "CT-e");
        assert_eq!(campo, "Base");

        cfg.append(&mut campo, "Valor", "NF-e");
        assert_eq!(campo, "Base [Info da NF-e: Valor]");

        cfg.append(&mut campo, "MuitoGrandeParaCaber", "CT-e");
        assert_eq!(campo, "Base [Info da NF-e: Valor]");
    }
}
