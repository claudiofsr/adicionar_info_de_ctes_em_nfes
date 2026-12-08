use std::collections::{HashMap, HashSet};

use crate::{Chave, Colunas, KeyMap};

/// Relações entre documentos fiscais extraídas exclusivamente da coluna `chave_de_acesso`
/// ("Inf. NFe - Chave de acesso da NF-e") gerada pelo `read-xml`:
///
/// - CT-e -> NF-es: chaves de modelo `55`;
/// - CT-e <-> CT-es: chaves de modelo `57` correlacionadas.
#[derive(Debug, Default)]
pub struct Informacoes {
    pub nfe_ctes: KeyMap,
    pub cte_nfes: KeyMap,
    pub cte_complementar: KeyMap,
    pub numero_total_de_linhas: usize,
}

impl Informacoes {
    /// Coleta as relações de uma linha ativa (não cancelada) do CSV.
    ///
    /// Somente linhas de CT-e originam relações, lendo exclusivamente a coluna
    /// `chave_de_acesso` (modelos `55` e `57`), sem inferir texto livre de `observacoes_gerais`.
    pub fn coletar_relacoes(&mut self, row: &Colunas) {
        let cte = row.chave;
        if !cte.is_cte() {
            return;
        }

        for referenciada in chaves_referenciadas(&row.chave_de_acesso) {
            if referenciada.is_nfe() {
                self.cte_nfes.entry(cte).or_default().insert(referenciada);
            } else if referenciada.is_cte() && referenciada != cte {
                self.cte_complementar
                    .entry(cte)
                    .or_default()
                    .insert(referenciada);
                self.cte_complementar
                    .entry(referenciada)
                    .or_default()
                    .insert(cte);
            }
        }
    }

    /// Consolida as relações coletadas: transitividade dos complementares,
    /// propagação das NF-es e índice invertido NFe -> CT-es.
    pub fn consolidar(&mut self) {
        self.expandir_cte_complementar();
        self.propagar_nfes_para_cte_complementares();
        self.get_nfe_ctes();
    }

    /// Expande as relações de transitividade entre CT-es complementares.
    ///
    /// Cadeias de complementos (A -> B -> C) formam um componente conectado;
    /// ao final, cada membro referencia todos os demais (clique).
    /// Complexidade O(V + E) via busca em profundidade (DFS).
    ///
    /// ```
    /// use adicionar_info_de_ctes_em_nfes::{Chave, Informacoes};
    ///
    /// let c1 = Chave::new("11111111111111111111571111111111111111111111").unwrap();
    /// let c2 = Chave::new("22222222222222222222572222222222222222222222").unwrap();
    /// let c3 = Chave::new("33333333333333333333573333333333333333333333").unwrap();
    ///
    /// let mut info = Informacoes::default();
    /// info.cte_complementar.entry(c1).or_default().insert(c2);
    /// info.cte_complementar.entry(c2).or_default().insert(c3);
    ///
    /// info.expandir_cte_complementar();
    ///
    /// assert!(info.cte_complementar[&c1].contains(&c3));
    /// assert!(info.cte_complementar[&c3].contains(&c1));
    /// assert_eq!(info.cte_complementar[&c1].len(), 2);
    /// ```
    pub fn expandir_cte_complementar(&mut self) {
        // Simetrização do grafo (bidirecionalidade).
        let mut adj: HashMap<Chave, HashSet<Chave>> = HashMap::new();
        for (u, neighbors) in self.cte_complementar.drain() {
            for v in neighbors {
                adj.entry(u).or_default().insert(v);
                adj.entry(v).or_default().insert(u);
            }
        }

        let mut visited = HashSet::new();
        let keys: Vec<Chave> = adj.keys().copied().collect();

        for node in keys {
            if visited.contains(&node) {
                continue;
            }

            // Componente conectado via DFS.
            let mut group = Vec::new();
            let mut stack = vec![node];
            while let Some(current) = stack.pop() {
                if visited.insert(current) {
                    group.push(current);
                    if let Some(neighbors) = adj.get(&current) {
                        stack.extend(neighbors.iter().copied());
                    }
                }
            }

            // Clique: todos com todos, exceto si mesmos.
            if group.len() > 1 {
                let full_group_set: HashSet<Chave> = group.iter().copied().collect();
                for member in group {
                    let mut others = full_group_set.clone();
                    others.remove(&member);
                    if !others.is_empty() {
                        self.cte_complementar.insert(member, others);
                    }
                }
            }
        }
    }

    /// Propaga as NF-es de cada CT-e para os seus complementares.
    ///
    /// ```
    /// use adicionar_info_de_ctes_em_nfes::{Chave, Informacoes};
    ///
    /// let cte_pai = Chave::new("11111111111111111111571111111111111111111111").unwrap();
    /// let cte_comp = Chave::new("22222222222222222222572222222222222222222222").unwrap();
    /// let nfe = Chave::new("33333333333333333333553333333333333333333333").unwrap();
    ///
    /// let mut info = Informacoes::default();
    /// info.cte_nfes.entry(cte_pai).or_default().insert(nfe);
    /// info.cte_complementar.entry(cte_pai).or_default().insert(cte_comp);
    ///
    /// info.propagar_nfes_para_cte_complementares();
    ///
    /// assert!(info.cte_nfes[&cte_comp].contains(&nfe));
    /// ```
    pub fn propagar_nfes_para_cte_complementares(&mut self) {
        let mut updates: HashMap<Chave, HashSet<Chave>> = HashMap::new();
        for (cte, nfes) in &self.cte_nfes {
            if let Some(complements) = self.cte_complementar.get(cte) {
                for &comp in complements {
                    updates
                        .entry(comp)
                        .or_default()
                        .extend(nfes.iter().copied());
                }
            }
        }
        for (target_cte, new_nfes) in updates {
            self.cte_nfes
                .entry(target_cte)
                .or_default()
                .extend(new_nfes);
        }
    }

    /// Gera o índice invertido NFe -> CT-es.
    pub fn get_nfe_ctes(&mut self) {
        self.nfe_ctes.clear();
        for (&cte, nfes) in &self.cte_nfes {
            for &nfe in nfes {
                self.nfe_ctes.entry(nfe).or_default().insert(cte);
            }
        }
    }
}

#[inline]
const fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Chaves de acesso (44 dígitos isolados) citadas em um texto, sem regex.
fn chaves_referenciadas(texto: &str) -> Vec<Chave> {
    let bytes = texto.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            let start = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            let prev_ok = start == 0 || !is_word_byte(bytes[start - 1]);
            let next_ok = i == bytes.len() || !is_word_byte(bytes[i]);
            if i - start == 44
                && prev_ok
                && next_ok
                && let Some(slice) = texto.get(start..i)
                && let Some(chave) = Chave::new(slice)
            {
                out.push(chave);
            }
        } else {
            i += 1;
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comum::{mock_chave, mock_colunas};

    #[test]
    fn coletar_relacoes_extrai_nfes_com_ruido() {
        let cte = mock_chave("1111111111111111111157");
        let nfe1 = mock_chave("2222222222222222222255");
        let nfe2 = mock_chave("3333333333333333333355");
        let ruido = "9".repeat(45); // 45 dígitos: não é chave válida

        let row = Colunas {
            chave_de_acesso: format!("'{}', [{}] {}", nfe1, nfe2, ruido).into(),
            ..mock_colunas(cte)
        };

        let mut info = Informacoes::default();
        info.coletar_relacoes(&row);

        assert_eq!(info.cte_nfes[&cte], HashSet::from([nfe1, nfe2]));
        assert!(info.cte_complementar.is_empty());
    }

    #[test]
    fn coletar_relacoes_complementares_bidirecional_ignora_proprio() {
        let cte = mock_chave("1111111111111111111157");
        let comp = mock_chave("2222222222222222222257");

        let row = Colunas {
            chave_de_acesso: format!("{cte}, {comp}").into(),
            ..mock_colunas(cte)
        };

        let mut info = Informacoes::default();
        info.coletar_relacoes(&row);

        assert_eq!(info.cte_complementar[&cte], HashSet::from([comp]));
        assert_eq!(info.cte_complementar[&comp], HashSet::from([cte]));
        assert!(info.cte_nfes.is_empty());
    }

    #[test]
    fn coletar_relacoes_nao_inventa_de_observacoes_gerais() {
        let cte = mock_chave("1111111111111111111157");
        let comp = mock_chave("2222222222222222222257");
        let nfe = mock_chave("3333333333333333333355");

        let row = Colunas {
            observacoes_gerais: format!("CTe {comp} e NFe {nfe} em texto livre").into(),
            ..mock_colunas(cte)
        };

        let mut info = Informacoes::default();
        info.coletar_relacoes(&row);

        assert!(info.cte_complementar.is_empty());
        assert!(info.cte_nfes.is_empty());
    }

    #[test]
    fn coletar_relacoes_ignora_linhas_de_nfe() {
        let nfe = mock_chave("1111111111111111111155");
        let cte = mock_chave("2222222222222222222257");

        let row = Colunas {
            chave_de_acesso: cte.as_str().into(),
            observacoes_gerais: cte.as_str().into(),
            ..mock_colunas(nfe)
        };

        let mut info = Informacoes::default();
        info.coletar_relacoes(&row);

        assert!(info.cte_nfes.is_empty());
        assert!(info.cte_complementar.is_empty());
    }

    #[test]
    fn consolidar_propaga_transitividade_e_indice_invertido() {
        let cte_a = mock_chave("1111111111111111111157");
        let cte_b = mock_chave("2222222222222222222257");
        let cte_c = mock_chave("3333333333333333333357");
        let nfe = mock_chave("4444444444444444444455");

        let mut info = Informacoes::default();
        info.cte_nfes.entry(cte_a).or_default().insert(nfe);
        info.cte_complementar
            .entry(cte_a)
            .or_default()
            .insert(cte_b);
        info.cte_complementar
            .entry(cte_b)
            .or_default()
            .insert(cte_c);

        info.consolidar();

        assert!(info.cte_nfes[&cte_c].contains(&nfe));
        assert_eq!(info.nfe_ctes[&nfe], HashSet::from([cte_a, cte_b, cte_c]));
    }

    #[test]
    fn coletar_relacoes_le_cte_correlacionado_de_chave_de_acesso() {
        let cte_a = mock_chave("1111111111111111111157");
        let cte_b = mock_chave("2222222222222222222257");
        let nfe = mock_chave("3333333333333333333355");

        // Layout padrão emitido pelo read-xml sem --diversos: NF-es e CT-es em chave_de_acesso.
        let row = Colunas {
            chave_de_acesso: format!("{nfe}, {cte_b}").into(),
            ..mock_colunas(cte_a)
        };

        let mut info = Informacoes::default();
        info.coletar_relacoes(&row);

        assert_eq!(info.cte_nfes[&cte_a], HashSet::from([nfe]));
        assert_eq!(info.cte_complementar[&cte_a], HashSet::from([cte_b]));
        assert_eq!(info.cte_complementar[&cte_b], HashSet::from([cte_a]));
    }
}
