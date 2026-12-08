#!/usr/bin/env python3
"""
diagnostico.py — audita diferenças entre o CSV "antes" (referência) e "depois" (pós-fix).
Foco: verificar se o resultado pós-fix preserva ou melhora o anterior, localizando
relações perdidas/novas, metadados divergentes, NCM e alterações inesperadas.
Quando houver diferença, imprime os 5 primeiros campos distintos com a janela da
1ª divergência (causa). Dados sigilosos são mascarados por padrão (mandamento 01);
use --exibir-valores somente em máquina local para ver o texto real.
Uso:
  ./diagnostico.py ANTES.csv DEPOIS.csv [--csv dif.csv] [--json rel.json]
                   [--exibir-valores] [--tolerancia 0.01] [--max-exemplos 5]
                   [--alinhar auto|indice|identidade]
"""
from __future__ import annotations

import argparse
import csv
import hashlib
import json
import re
import sys
from collections import Counter, defaultdict, deque

csv.field_size_limit(10_000_000)

RE_KEY = re.compile(r"\b\d{44}\b")
RE_TOKEN = re.compile(r"\[Info d[ao] (CT-e|NF-e): ([^\]]*)\]")
RE_TOTAL = re.compile(r"valor total\s*=\s*([0-9]+(?:[.,][0-9]+)?)")
RE_BASE = re.compile(r" \[Info d[ao] ")
WS = re.compile(r"\s+")

ROLES = {
    "chave": ("Chave da Nota Fiscal Eletrônica",),
    "chave_acesso": ("Inf. NFe", "Chave de acesso"),
    "ncm": ("Código NCM",),
    "numero_item": ("Número do Item",),
    "num_doc": ("Número da Nota",),
}


# ----------------------------- máscaras (01) ----------------------------- #
def fp(v: str) -> str:
    return hashlib.sha1(v.encode("utf-8")).hexdigest()[:10]


def mk(chave: str, show: bool) -> str:
    if show or not chave:
        return chave
    return f"{chave[20:22]}#{fp(chave)}"


def mv(v: str, show: bool) -> str:
    if show or not v:
        return v
    return f"<{fp(v)}>"


# ----------------------------- leitura/colunas ----------------------------- #
def carregar(path: str):
    with open(path, newline="", encoding="utf-8-sig") as f:
        rows = list(csv.reader(f, delimiter=";", quotechar='"', doublequote=True))
    if not rows:
        sys.exit(f"[ERRO] CSV vazio: {path}")
    headers, data = rows[0], rows[1:]
    n, ragged, norm = len(headers), 0, []
    for r in data:
        if len(r) != n:
            ragged += 1
        r = r + [""] * (n - len(r)) if len(r) < n else r[:n]
        norm.append(r)
    return headers, norm, ragged


def mapa_headers(headers):
    d = {}
    for i, h in enumerate(headers):
        d.setdefault(h, i)
    return d


def achar(headers, *trechos):
    for i, h in enumerate(headers):
        hl = h.lower()
        if all(t.lower() in hl for t in trechos):
            return i
    return None


def papeis(headers):
    return {k: achar(headers, *t) for k, t in ROLES.items()}


def val(row, idxmap, h):
    i = idxmap.get(h)
    return row[i] if i is not None and i < len(row) else ""


def identidade(row, roles):
    out = []
    for k in ("chave", "numero_item", "num_doc"):
        i = roles.get(k)
        out.append(row[i].strip() if i is not None else "")
    return tuple(out)


def detectar_enriquecidas(headers, rows):
    found = set()
    for r in rows:
        for i, h in enumerate(headers):
            if h not in found and i < len(r) and "[Info d" in r[i]:
                found.add(h)
    return found


# ----------------------------- alinhamento ----------------------------- #
def alinhar(ar, aroles, br, broles, modo):
    usar = modo == "identidade" or (
        modo == "auto"
        and len(ar) != len(br)
        and aroles.get("chave") is not None
        and broles.get("chave") is not None
    )
    if modo == "indice":
        usar = False
    pares, so_a, so_b = [], [], []
    if usar:
        mapa = defaultdict(deque)
        for ib, r in enumerate(br):
            mapa[identidade(r, broles)].append(ib)
        usados = set()
        for ia, r in enumerate(ar):
            fila = mapa[identidade(r, aroles)]
            if fila:
                ib = fila.popleft()
                usados.add(ib)
                pares.append((ia, ib))
            else:
                so_a.append(ia)
        so_b = [ib for ib in range(len(br)) if ib not in usados]
    else:
        n = min(len(ar), len(br))
        pares = [(i, i) for i in range(n)]
        so_a, so_b = list(range(n, len(ar))), list(range(n, len(br)))
    return pares, so_a, so_b, usar


# ----------------------------- parsing de conteúdo ----------------------------- #
def relacionadas(cell, own):
    seen, out = set(), []
    for k in RE_KEY.findall(cell):
        if k != own and k not in seen:
            seen.add(k)
            out.append(k)
    return out


def total(cell):
    m = RE_TOTAL.search(cell)
    if not m:
        return None
    try:
        return float(m.group(1).replace(",", "."))
    except ValueError:
        return None


def base_de(cell):
    m = RE_BASE.search(cell)
    return cell[: m.start()] if m else cell


def primeira_divergencia(a, b):
    for j, (x, y) in enumerate(zip(a, b)):
        if x != y:
            return j
    return min(len(a), len(b))


def janela(s, i, show, w=30):
    """Janela em torno da 1ª divergência. Mascarada preserva a estrutura de
    espaços (revela a causa) sem expor conteúdo; com show, mostra o texto real."""
    trecho = s[max(0, i - w):i + w]
    if show:
        return repr(trecho)
    vis = {" ": "␣", "\t": "→", "\n": "¶", "\r": "⏎"}
    return "".join(vis.get(ch, "?" if ch.isspace() else "·") for ch in trecho)


# ----------------------------- auditor ----------------------------- #
class Auditor:
    def __init__(self, show, tol, maxex):
        self.show, self.tol, self.maxex = show, tol, maxex
        self.cont = Counter()
        self.ex = defaultdict(list)
        self.diff = []
        self.col_inesp = Counter()
        self.ruido = Counter()

    def ruidoso(self, cat, h):
        self.cont[cat] += 1
        self.ruido[(cat, h)] += 1

    def add(self, cat, exemplo=None):
        self.cont[cat] += 1
        if exemplo is not None:
            if len(self.ex[cat]) < self.maxex:
                self.ex[cat].append(exemplo)
            self.diff.append({"categoria": cat, **exemplo})

    def resumo(self, va, vb, own, loc, h):
        ka, kb = relacionadas(va, own), relacionadas(vb, own)
        sa, sb = set(ka), set(kb)
        if not sa and not sb:
            return
        if sa and not sb:
            self.add("enriquecimento_perdido", {**loc, "coluna": h,
                     "antes": [mk(k, self.show) for k in ka]})
            return
        if sb and not sa:
            self.add("enriquecimento_novo", {**loc, "coluna": h,
                     "depois": [mk(k, self.show) for k in kb]})
            return
        perdidas, novas = sa - sb, sb - sa
        if perdidas:
            self.add("relacoes_perdidas", {**loc, "coluna": h,
                     "faltam": [mk(k, self.show) for k in sorted(perdidas)]})
        if novas:
            self.add("relacoes_novas", {**loc, "coluna": h,
                     "novas": [mk(k, self.show) for k in sorted(novas)]})
        if not perdidas and not novas and ka != kb:
            self.add("ordem_diferente", {**loc, "coluna": h,
                     "antes": [mk(k, self.show) for k in ka],
                     "depois": [mk(k, self.show) for k in kb]})
        ta, tb = total(va), total(vb)
        if ta is not None and tb is not None and abs(ta - tb) > self.tol:
            self.add("total_divergente", {**loc, "coluna": h,
                     "total_antes": ta, "total_depois": tb})

    def metadata(self, va, vb, loc, h):
        ba, bb = base_de(va).strip(), base_de(vb).strip()
        if ba != bb:
            self.add("base_divergente", {**loc, "coluna": h,
                     "antes": mv(ba, self.show), "depois": mv(bb, self.show),
                     "len_antes": len(ba), "len_depois": len(bb),
                     "prefixo": ba.startswith(bb) or bb.startswith(ba)})
        ca, cb = Counter(RE_TOKEN.findall(va)), Counter(RE_TOKEN.findall(vb))
        faltam, sobram = ca - cb, cb - ca
        if faltam:
            self.add("metadata_perdido", {**loc, "coluna": h,
                     "faltam": [f"{lab}:{mv(v, self.show)}"
                                for (lab, v), n in faltam.items() for _ in range(n)]})
        if sobram:
            self.add("metadata_novo", {**loc, "coluna": h,
                     "novos": [f"{lab}:{mv(v, self.show)}"
                               for (lab, v), n in sobram.items() for _ in range(n)]})


# ----------------------------- main ----------------------------- #
def main():
    ap = argparse.ArgumentParser(description="Audita diferenças antes/depois do fix.")
    ap.add_argument("antes", help="CSV de referência (antes do fix)")
    ap.add_argument("depois", help="CSV gerado após o fix")
    ap.add_argument("--exibir-valores", action="store_true",
                    help="mostra valores reais (apenas local; desativa máscara)")
    ap.add_argument("--tolerancia", type=float, default=0.01)
    ap.add_argument("--max-exemplos", type=int, default=5)
    ap.add_argument("--alinhar", choices=["auto", "indice", "identidade"], default="auto")
    ap.add_argument("--json", help="grava relatório JSON")
    ap.add_argument("--csv", help="grava diferenças linha a linha em CSV")
    args = ap.parse_args()
    show = args.exibir_valores

    ah, ar, arag = carregar(args.antes)
    bh, br, brag = carregar(args.depois)
    amap, bmap = mapa_headers(ah), mapa_headers(bh)
    aroles, broles = papeis(ah), papeis(bh)

    aset, bset = set(ah), set(bh)
    comuns = list(dict.fromkeys(h for h in ah if h in bset))
    so_a_h = [h for h in ah if h not in bset]
    so_b_h = [h for h in bh if h not in aset]

    def nome(role):
        i = aroles.get(role)
        return ah[i] if i is not None else None

    chave_name, acesso_name, ncm_name, item_name = (
        nome("chave"), nome("chave_acesso"), nome("ncm"), nome("numero_item"))

    enriquecidas = (detectar_enriquecidas(ah, ar) | detectar_enriquecidas(bh, br)) & set(comuns)
    pares, so_a, so_b, usar_ident = alinhar(ar, aroles, br, broles, args.alinhar)

    cobertura = len(pares) / max(1, max(len(ar), len(br)))
    diverg_ident = Counter()
    if not usar_ident:
        for ia, ib in pares:
            for role in ("chave", "numero_item", "num_doc"):
                i, j = aroles.get(role), broles.get(role)
                x = ar[ia][i].strip() if i is not None else ""
                y = br[ib][j].strip() if j is not None else ""
                if x != y:
                    diverg_ident[role] += 1
    print(f"  cobertura={cobertura:.2%} | diverg_identidade={dict(diverg_ident)}")

    aud = Auditor(show, args.tolerancia, args.max_exemplos)
    campos = {}  # 5 primeiros campos (colunas) distintos, com 1º exemplo
    for ia, ib in pares:
        ra, rb = ar[ia], br[ib]
        chave_val = val(ra, amap, chave_name) if chave_name else ""
        loc = {"chave": mk(chave_val, show), "item": val(ra, amap, item_name) if item_name else ""}
        own = chave_val.strip().strip("'")
        for h in comuns:
            va, vb = val(ra, amap, h), val(rb, bmap, h)
            if va == vb:
                continue
            if va.strip() == vb.strip():
                aud.ruidoso("so_espacos", h)
                continue
            if h in (chave_name, acesso_name) and va.replace("'", "") == vb.replace("'", ""):
                aud.ruidoso("so_aspas_chave", h)
                continue
            if h not in campos and len(campos) < 5:
                campos[h] = (loc, va, vb)
            if h == acesso_name:
                aud.resumo(va, vb, own, loc, h)
            elif h == ncm_name:
                aud.add("ncm_divergente", {**loc, "coluna": h,
                        "antes": mv(va.strip(), show), "depois": mv(vb.strip(), show)})
            elif h in enriquecidas:
                aud.metadata(va, vb, loc, h)
            else:
                aud.col_inesp[h] += 1
                aud.add("inesperado", {**loc, "coluna": h,
                        "antes": mv(va, show), "depois": mv(vb, show)})

    # ----------------------------- relatório ----------------------------- #
    print("== Estrutura ==")
    print(f"  antes: {len(ar)} linhas, {len(ah)} colunas (ragged={arag})")
    print(f"  depois: {len(br)} linhas, {len(bh)} colunas (ragged={brag})")
    print(f"  colunas comuns: {len(comuns)} | só-antes: {len(so_a_h)} | só-depois: {len(so_b_h)}")
    print(f"  alinhamento: {'identidade' if usar_ident else 'índice'} | "
          f"pareadas={len(pares)} só-antes={len(so_a)} só-depois={len(so_b)}")
    if so_a_h:
        print(f"  cabeçalhos só-antes: {so_a_h[:5]}")
    if so_b_h:
        print(f"  cabeçalhos só-depois: {so_b_h[:5]}")

    grupos = [
        ("Relações (chave_de_acesso)",
         ["enriquecimento_perdido", "relacoes_perdidas", "enriquecimento_novo",
          "relacoes_novas", "ordem_diferente", "total_divergente"]),
        ("Metadados injetados", ["metadata_perdido", "metadata_novo", "base_divergente"]),
        ("NCM", ["ncm_divergente"]),
        ("Inesperado (possível bug)", ["inesperado"]),
        ("Ruído", ["so_espacos", "so_aspas_chave"]),
    ]
    for titulo, cats in grupos:
        print(f"\n== {titulo} ==")
        for c in cats:
            print(f"  {c}: {aud.cont.get(c, 0)}")
            for e in aud.ex[c]:
                print(f"     - {e}")
    if aud.ruido:
        print("\n  ruído por coluna (top 10):")
        for (cat, h), n in aud.ruido.most_common(10):
            print(f"     {n:>8}  {cat}  {h}")

    if aud.col_inesp:
        print("\n  colunas com diff inesperado (top 10):")
        for h, n in aud.col_inesp.most_common(10):
            print(f"     {n:>6}  {h}")

    if campos:
        print("\n== Primeiros campos distintos (causa) ==")
        for h, (loc, va, vb) in campos.items():
            i = primeira_divergencia(va, vb)
            so_esp = WS.sub("", va) == WS.sub("", vb)
            print(f"  coluna: {h}")
            print(f"    local: {loc} | pos={i} | len_antes={len(va)} "
                  f"len_depois={len(vb)} | só_espaços={so_esp}")
            print(f"    antes : {janela(va, i, show)}")
            print(f"    depois: {janela(vb, i, show)}")

    perdidas = (aud.cont["relacoes_perdidas"] + aud.cont["enriquecimento_perdido"]
                + aud.cont["metadata_perdido"])
    novas = (aud.cont["relacoes_novas"] + aud.cont["enriquecimento_novo"]
             + aud.cont["metadata_novo"])
    inesp = sum(aud.col_inesp.values()) + aud.cont["base_divergente"]
    print("\n== Veredito ==")
    print(f"  perdas={perdidas}  ganhos={novas}  inesperados={inesp}  "
          f"totais_divergentes={aud.cont['total_divergente']}")
    if cobertura < 0.99 or diverg_ident.get("chave", 0) > 0:
        print("  ALINHAMENTO INSUFICIENTE: veredito de equivalência NÃO confiável.")
    elif perdidas or inesp or aud.cont["total_divergente"]:
        print("  ATENÇÃO: há perdas/inesperados — investigar antes de aceitar o pós-fix.")
    elif novas:
        print("  Pós-fix superset do anterior (ganhos sem perdas) — conferir se ganhos são verossímeis.")
    else:
        print("  Resultados equivalentes (sem perdas nem diffs inesperados).")

    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump({"contadores": dict(aud.cont),
                       "colunas_inesperadas": dict(aud.col_inesp),
                       "exemplos": {k: v for k, v in aud.ex.items()},
                       "alinhamento": {"pareadas": len(pares), "so_antes": len(so_a),
                                       "so_depois": len(so_b)}},
                      f, ensure_ascii=False, indent=2)
        print(f"\nJSON gravado em {args.json}")
    if args.csv and aud.diff:
        keys = list(dict.fromkeys(k for d in aud.diff for k in d))
        with open(args.csv, "w", newline="", encoding="utf-8") as f:
            w = csv.DictWriter(f, fieldnames=keys, extrasaction="ignore")
            w.writeheader()
            for d in aud.diff:
                w.writerow({k: ("; ".join(map(str, v)) if isinstance(v, list) else v)
                            for k, v in d.items()})
        print(f"CSV gravado em {args.csv}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
