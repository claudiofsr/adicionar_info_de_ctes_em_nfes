# adicionar_info_de_ctes_em_nfes

Ferramenta em Rust que **enriquece o CSV consolidado de Documentos Fiscais** (gerado pelo [`read-xml`](https://github.com/claudiofsr/read_xml) e filtrado pelo [`reter_linhas_com_info_das_chaves`](https://github.com/claudiofsr/reter_linhas_com_info_das_chaves)), cruzando **CT-es e NF-es** em duas passagens para agregar resumos, valores totais e metadados entre documentos correlacionados.

## Pipeline Integrado

```text
  XMLs (.zip / .xml)
        │
        ▼
  1. read-xml -catbr --collapse-spaces
        │  gera documentos_fiscais-{ctes,nfes}.csv (56 colunas, higienizado e sem apóstrofos)
        ▼
  2. reter_linhas_com_info_das_chaves -e EFD.csv
        │  filtra e consolida linhas da EFD + correlacionados em ZZZ-...csv
        ▼
  3. adicionar_info_de_ctes_em_nfes -d ZZZ-...csv
        │  enriquece NF-es com dados dos CT-es e CT-es com dados das NF-es
        ▼
     ZZZ-...modificado.csv
```

## Como Funciona (2 Passagens)

1. **Passagem 1 (`get_summaries` + `Informacoes::consolidar`)**:
   - Valida as 56 colunas esperadas na ordem exata do layout padrão.
   - Ignora documentos cancelados (`Cancelada : NF (Todos)` = `Sim`).
   - Extrai as correlações diretamente do CSV (sem arquivos `.txt` externos):
     - **CT-e → NF-es**: chaves modelo `55` citadas em `Inf. NFe - Chave de acesso da NF-e`.
     - **CT-e ↔ CT-es**: chaves modelo `57` citadas exclusivamente em `Inf. NFe - Chave de acesso da NF-e` (extraídas das tags XML pelo `read-xml`, sem inferência de texto livre).
   - Calcula as componentes conexas de CT-es complementares/relacionados com **Union-Find (DSU)** em `O(V + E·α(V))` e memória `O(V)` (sem materializar cliques `O(k²)`), propaga as NF-es para toda a componente e constrói o índice invertido **NF-e → CT-es**.
   - Resume cada chave ativa: quantidade de itens, valor total (`Valor da Nota Proporcional`, no formato numérico nativo `1234.56` emitido pelo `read-xml`) e os metadados do item de maior valor.

2. **Passagem 2 (`enriquecer_arquivo`)**:
   - Preserva os campos textuais originais (a limpeza de espaços múltiplos, `\n` e `\t` é responsabilidade exclusiva do `read-xml --collapse-spaces`).
   - **Em linhas de NF-e**: atualiza `Inf. NFe - Chave de acesso` com o resumo dos CT-es relacionados (ordenados pelo maior valor) e anexa até `--max-info` ocorrências das **16 colunas de CT-e** (`[Info do CT-e: ...]`), ignorando campos `<N/D>` e respeitando `--max-char`.
   - **Em linhas de CT-e**: atualiza `Inf. NFe - Chave de acesso` com o resumo das NF-es transportadas e anexa até `--max-info` ocorrências das **10 colunas de NF-e** (`[Info da NF-e: ...]`), além de sobrescrever `Código NCM` quando o CT-e estiver zerado (`00000000`) e a NF-e possuir NCM válido.
   - Garante chaves de 44 dígitos **sem aspas e sem apóstrofos** na saída.

## Uso

```bash
cargo build --release
adicionar_info_de_ctes_em_nfes -d "ZZZ-000000-Info da Receita sobre o Contribuinte.csv"
```

| Opção | Padrão | Descrição |
| :--- | :--- | :--- |
| `-d, --doc-path <ARQUIVO>` | *(obrigatório)* | CSV consolidado de Documentos Fiscais (56 colunas, `;`) |
| `-a, --atualizar-origem` | `false` | Substitui o arquivo original automaticamente após concluir |
| `-n, --no-prompt` | `false` | Gera `*.modificado.csv` sem perguntar se deve sobrescrever o original |
| `--max-char <N>` | `3000` | Limite máximo de caracteres por coluna ao anexar metadados |
| `--max-info <N>` | `10` | Quantidade máxima de CT-es/NF-es anexados por linha |
| `-c, --clear` | `false` | Limpa a tela antes da execução |
| `-e, --exibir-config` | `false` | Exibe a configuração carregada |
| `-v, --verbose` | `false` | Exibe totais e amostras dos resumos coletados |

## Auditoria e Qualidade

```bash
# Formatação, lint estrito e suíte de testes
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test

# Comparar CSV antes/depois do enriquecimento (dados sigilosos mascarados por padrão)
./diagnostico.py ANTES.csv DEPOIS.csv
```

Todos os testes utilizam exclusivamente dados **100% fictícios** (chaves, CNPJs e razões sociais simulados).
