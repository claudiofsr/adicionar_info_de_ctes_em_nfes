use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
};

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

    /// Consolida as relações coletadas: componentes conexas de CT-es (Union-Find),
    /// propagação das NF-es por componente e índice invertido NF-e -> CT-es.
    ///
    /// ```
    /// use adicionar_info_de_ctes_em_nfes::{Chave, Informacoes};
    ///
    /// let a = Chave::new("11111111111111111111571111111111111111111111").unwrap();
    /// let b = Chave::new("22222222222222222222572222222222222222222222").unwrap();
    /// let c = Chave::new("33333333333333333333573333333333333333333333").unwrap();
    /// let nfe = Chave::new("44444444444444444444554444444444444444444444").unwrap();
    ///
    /// let mut info = Informacoes::default();
    /// info.cte_nfes.entry(a).or_default().insert(nfe);
    /// info.cte_complementar.entry(a).or_default().insert(b);
    /// info.cte_complementar.entry(b).or_default().insert(c);
    ///
    /// info.consolidar();
    ///
    /// // A NF-e do primeiro CT-e alcança toda a cadeia A -> B -> C.
    /// assert!(info.cte_nfes[&c].contains(&nfe));
    /// assert_eq!(info.nfe_ctes[&nfe].len(), 3);
    /// ```
    pub fn consolidar(&mut self) {
        let componentes = self.componentes_cte();
        self.propagar_nfes_por_componentes(&componentes);
        self.get_nfe_ctes();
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

    /// Componentes conexas de CT-es correlacionados via Union-Find (DSU).
    ///
    /// Tempo `O(V + E * α(V))` e memória `O(V)`: substitui a materialização de
    /// cliques completos (`O(k²)`), que explodia em cadeias longas de
    /// complementares, redespachos e subcontratações.
    fn componentes_cte(&self) -> Vec<Vec<Chave>> {
        fn intern(
            chave: Chave,
            ids: &mut HashMap<Chave, usize>,
            chaves: &mut Vec<Chave>,
            dsu: &mut DisjointSet,
        ) -> usize {
            if let Some(&id) = ids.get(&chave) {
                return id;
            }
            let id = dsu.make_set();
            ids.insert(chave, id);
            chaves.push(chave);
            id
        }

        let mut ids: HashMap<Chave, usize> = HashMap::new();
        let mut chaves: Vec<Chave> = Vec::new();
        let mut dsu = DisjointSet::default();

        // A união é simétrica por natureza: basta declarar a aresta uma vez.
        for (&cte, relacionados) in &self.cte_complementar {
            let u = intern(cte, &mut ids, &mut chaves, &mut dsu);
            for &outro in relacionados {
                let v = intern(outro, &mut ids, &mut chaves, &mut dsu);
                dsu.union(u, v);
            }
        }

        let mut grupos: HashMap<usize, Vec<Chave>> = HashMap::new();
        for (id, &chave) in chaves.iter().enumerate() {
            grupos.entry(dsu.find(id)).or_default().push(chave);
        }

        let mut componentes: Vec<Vec<Chave>> = grupos
            .into_values()
            .filter(|membros| membros.len() > 1)
            .map(|mut membros| {
                membros.sort_unstable();
                membros
            })
            .collect();
        componentes.sort_unstable();
        componentes
    }

    /// Cada CT-e da componente passa a referenciar a união das NF-es de todos os membros.
    fn propagar_nfes_por_componentes(&mut self, componentes: &[Vec<Chave>]) {
        for membros in componentes {
            let mut nfes: HashSet<Chave> = HashSet::new();
            for cte in membros {
                if let Some(do_cte) = self.cte_nfes.get(cte) {
                    nfes.extend(do_cte.iter().copied());
                }
            }
            if nfes.is_empty() {
                continue;
            }
            for cte in membros {
                self.cte_nfes
                    .entry(*cte)
                    .or_default()
                    .extend(nfes.iter().copied());
            }
        }
    }
}

/// Union-Find (DSU) com compressão iterativa de caminho e união por rank.
///
/// `find` é iterativo (sem recursão), portanto seguro contra estouro de pilha
/// em cadeias de dezenas de milhares de CT-es.
#[derive(Debug, Default)]
struct DisjointSet {
    parent: Vec<usize>,
    rank: Vec<u8>,
}

impl DisjointSet {
    fn make_set(&mut self) -> usize {
        let id = self.parent.len();
        self.parent.push(id);
        self.rank.push(0);
        id
    }

    fn find(&mut self, i: usize) -> usize {
        let mut raiz = i;
        while raiz != self.parent[raiz] {
            raiz = self.parent[raiz];
        }
        let mut atual = i;
        while atual != raiz {
            let proximo = self.parent[atual];
            self.parent[atual] = raiz;
            atual = proximo;
        }
        raiz
    }

    fn union(&mut self, i: usize, j: usize) {
        let (a, b) = (self.find(i), self.find(j));
        if a == b {
            return;
        }
        match self.rank[a].cmp(&self.rank[b]) {
            Ordering::Less => self.parent[a] = b,
            Ordering::Greater => self.parent[b] = a,
            Ordering::Equal => {
                self.parent[a] = b;
                self.rank[b] = self.rank[b].saturating_add(1);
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

    /// Regressão O(k²): cadeia longa de complementares propaga a NF-e a todos os
    /// membros sem materializar o clique (que teria N*(N-1) entradas de adjacência).
    #[test]
    fn cadeia_longa_de_complementares_nao_materializa_clique() {
        const N: usize = 300;
        let ctes: Vec<Chave> = (0..N)
            .map(|i| mock_chave(&format!("1111111111111111111157{i:022}")))
            .collect();
        let nfe = mock_chave("3333333333333333333355");

        let mut info = Informacoes::default();
        for par in ctes.windows(2) {
            info.cte_complementar
                .entry(par[0])
                .or_default()
                .insert(par[1]);
        }
        info.cte_nfes.entry(ctes[0]).or_default().insert(nfe);

        info.consolidar();

        for cte in &ctes {
            assert_eq!(info.cte_nfes[cte], HashSet::from([nfe]));
        }
        assert_eq!(info.nfe_ctes[&nfe].len(), N);

        // A adjacência declarada permanece linear: N-1 arestas, não N*(N-1).
        let arestas: usize = info.cte_complementar.values().map(HashSet::len).sum();
        assert_eq!(arestas, N - 1);
    }

    /// Componentes independentes e singleton não trocam NF-es entre si.
    #[test]
    fn componentes_independentes_nao_compartilham_nfes() {
        let a1 = mock_chave("1111111111111111111157");
        let a2 = mock_chave("2222222222222222222257");
        let b1 = mock_chave("3333333333333333333357");
        let b2 = mock_chave("4444444444444444444457");
        let isolado = mock_chave("5555555555555555555557");
        let nfe_a = mock_chave("1111111111111111111155");
        let nfe_b = mock_chave("2222222222222222222255");
        let nfe_iso = mock_chave("3333333333333333333355");

        let mut info = Informacoes::default();
        info.cte_complementar.entry(a1).or_default().insert(a2);
        info.cte_complementar.entry(b1).or_default().insert(b2);
        info.cte_complementar.insert(isolado, HashSet::new());
        info.cte_nfes.entry(a1).or_default().insert(nfe_a);
        info.cte_nfes.entry(b2).or_default().insert(nfe_b);
        info.cte_nfes.entry(isolado).or_default().insert(nfe_iso);

        info.consolidar();

        assert_eq!(info.cte_nfes[&a1], HashSet::from([nfe_a]));
        assert_eq!(info.cte_nfes[&a2], HashSet::from([nfe_a]));
        assert_eq!(info.cte_nfes[&b1], HashSet::from([nfe_b]));
        assert_eq!(info.cte_nfes[&b2], HashSet::from([nfe_b]));
        assert_eq!(info.cte_nfes[&isolado], HashSet::from([nfe_iso]));
        assert_eq!(info.nfe_ctes[&nfe_a], HashSet::from([a1, a2]));
        assert_eq!(info.nfe_ctes[&nfe_b], HashSet::from([b1, b2]));
        assert_eq!(info.nfe_ctes[&nfe_iso], HashSet::from([isolado]));
    }

    /// Oráculo ingênuo: fecho transitivo por busca em pilha sobre a adjacência declarada.
    fn alcance(arestas: &KeyMap, inicio: Chave) -> HashSet<Chave> {
        let mut vizinhos: HashMap<Chave, Vec<Chave>> = HashMap::new();
        for (&de, paras) in arestas {
            for &para in paras {
                vizinhos.entry(de).or_default().push(para);
                vizinhos.entry(para).or_default().push(de);
            }
        }
        let mut visitados = HashSet::from([inicio]);
        let mut pilha = vec![inicio];
        while let Some(atual) = pilha.pop() {
            for &v in vizinhos.get(&atual).into_iter().flatten() {
                if visitados.insert(v) {
                    pilha.push(v);
                }
            }
        }
        visitados
    }

    /// Guarda ampla: em 200 grafos pseudoaleatórios, o resultado do DSU coincide
    /// com o do oráculo, e o índice invertido é consistente com o direto.
    #[test]
    fn propriedade_componentes_coincidem_com_busca_ingenua() {
        const N: usize = 12;
        let ctes: Vec<Chave> = (0..N)
            .map(|i| mock_chave(&format!("1111111111111111111157{i:022}")))
            .collect();
        let nfes: Vec<Chave> = (0..6)
            .map(|i| mock_chave(&format!("3333333333333333333355{i:022}")))
            .collect();

        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut proximo = |limite: usize| {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng % limite as u64) as usize
        };

        for _ in 0..200 {
            let mut info = Informacoes::default();
            for _ in 0..proximo(14) {
                let (a, b) = (proximo(N), proximo(N));
                if a != b {
                    info.cte_complementar
                        .entry(ctes[a])
                        .or_default()
                        .insert(ctes[b]);
                }
            }
            for _ in 0..proximo(10) {
                let (c, n) = (proximo(N), proximo(6));
                info.cte_nfes.entry(ctes[c]).or_default().insert(nfes[n]);
            }

            let declarado = info.cte_complementar.clone();
            let originais = info.cte_nfes.clone();
            info.consolidar();

            for &cte in &ctes {
                let componente = alcance(&declarado, cte);
                let esperado: HashSet<Chave> = componente
                    .iter()
                    .filter_map(|c| originais.get(c))
                    .flatten()
                    .copied()
                    .collect();
                let obtido = info.cte_nfes.get(&cte).cloned().unwrap_or_default();
                assert_eq!(obtido, esperado, "NF-es de {cte}");
            }

            let direto: usize = info.cte_nfes.values().map(HashSet::len).sum();
            let inverso: usize = info.nfe_ctes.values().map(HashSet::len).sum();
            assert_eq!(direto, inverso);
        }
    }
}
