use adicionar_info_de_ctes_em_nfes::{
    Informacoes, SpedResult, clear_screen, enriquecer_arquivo, get_config, get_summaries,
    imprimir_versao_do_programa, sobrescrever_arquivo,
};
use execution_time::ExecutionTime;
use std::{fs, process};

fn main() {
    if let Err(err) = run() {
        eprintln!("\n[ERRO CRÍTICO]: {err}");
        process::exit(1);
    }
}

fn run() -> SpedResult<()> {
    let timer = ExecutionTime::start();

    let config = get_config();

    clear_screen(config.clear)?;
    imprimir_versao_do_programa();

    if config.exibir_config {
        println!("{:#?}\n", config);
    }

    // Passagem 1: resumos e relações extraídos do próprio CSV.
    println!("--- Passagem 1: Coletando resumos e relações ---");
    let mut info = Informacoes::default();
    let (cte_info, nfe_info) = get_summaries(&config.doc_path, &config, &mut info)?;

    if config.verbose {
        println!("\n--- Primeiros 10 CTes encontrados ---\n");
        for (chave, doc_summary) in cte_info.iter().take(10) {
            println!("chave_cte: {chave} ; doc_summary: {doc_summary:?}\n");
        }

        println!("\n--- Primeiras 10 NFes encontradas ---\n");
        for (chave, doc_summary) in nfe_info.iter().take(10) {
            println!("chave_nfe: {chave} ; doc_summary: {doc_summary:?}\n");
        }
    }

    // Passagem 2: enriquecimento.
    let (output_path, alteracoes) = enriquecer_arquivo(&config, &mut info, &cte_info, &nfe_info)?;

    println!("Arquivo: {:?}", output_path.display());
    println!("Número total de linhas: {}\n", info.numero_total_de_linhas);

    timer.print_elapsed_time();
    println!();

    if alteracoes == 0 {
        println!(" -> ATENÇÃO: Nenhuma correspondência encontrada. Removendo arquivo temporário.");
        fs::remove_file(&output_path)?;
    } else if config.atualizar_origem {
        fs::rename(&output_path, &config.doc_path)?;
        println!(" -> Arquivo original atualizado automaticamente.");
    } else if config.no_prompt {
        println!(
            " -> Arquivo modificado gerado com sucesso em: '{}'",
            output_path.display()
        );
        println!(" -> Encerrando sem sobrescrever o original (--no-prompt ativado).");
    } else {
        sobrescrever_arquivo(&config.doc_path, &output_path)?;
    }

    Ok(())
}
