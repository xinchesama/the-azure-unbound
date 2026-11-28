#!/usr/bin/env python3
"""按 AC3a–AC3d 给世界档打分（ADR-0082 / ADR-0083）。只读存档。

用法：
    python tools/analyze_price_gate.py "<run 目录或单个 .eu4>" [--json 输出.json]

判据（契约 §1.4.1）：
    AC3a  自给率 ≥0.9 的格子：≥80% 的（格子×年）观测落在 0.75–1.4
    AC3b  同组跨域 Spearman(价格, 1/自给率) ≤ −0.6（逐组逐年，取中位）
    AC3c  贴硬钳（≤0.2501 或 ≥3.999）的格子 ≤10%
    AC3d  同一连通分量内、两端自给率都 ≥0.9 时，同组极差 ≤0.30 的域对占比
"""
import argparse
import json
import re
import statistics
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
GROUPS = ("food", "daily", "tool", "clothleather", "drink", "utensil", "treasure", "spice")
SELF_SUFF = 0.9
BAND = (0.75, 1.4)
CLAMP = (0.2501, 3.999)


def load_registry():
    data = json.loads((ROOT / "tools" / "p1a_registry.json").read_text(encoding="utf-8"))
    return [d["anchor"] for d in data["domains"]], {d["name"]: d["anchor"] for d in data["domains"]}


def components(node2anchor):
    """拓扑里的 pairs 用**节点名**，账本用**锚点省 ID**；先按节点求连通分量，再映射成锚点集合。"""
    topo = json.loads((ROOT / "tools" / "trade_topology.json").read_text(encoding="utf-8"))
    pairs = topo.get("pairs_undirected") or topo.get("pairs") or []
    parent = {}

    def find(x):
        parent.setdefault(x, x)
        while parent[x] != x:
            parent[x] = parent[parent[x]]
            x = parent[x]
        return x

    def union(a, b):
        ra, rb = find(a), find(b)
        if ra != rb:
            parent[rb] = ra

    for a, b in pairs:
        union(a, b)
    comp = {}
    for x in list(parent):
        comp.setdefault(find(x), []).append(node2anchor.get(x, x))
    return [c for c in comp.values() if len(c) >= 2]


def block_at(text, start):
    brace = text.index("{", start)
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[brace:i + 1]
    raise ValueError("unclosed block")


def load_save(path, anchors):
    with zipfile.ZipFile(path) as z:
        text = z.read("gamestate").decode("utf-8", errors="replace")
    heads = [(m.start(), int(m.group(1))) for m in re.finditer(r"(?m)^-(\d+)=\{", text)]
    want = set(anchors)
    out = {}
    for i, (pos, pid) in enumerate(heads):
        if pid not in want:
            continue
        end = heads[i + 1][0] if i + 1 < len(heads) else len(text)
        blk = text[pos:end]
        m = re.search(r"(?m)^\s*variables=\{", blk)
        var = block_at(blk, m.start()) if m else ""
        out[pid] = {k: float(v) for k, v in
                    re.findall(r"(?m)^\s*(NE_ec_[A-Za-z0-9_]+)=(-?[0-9.]+)\s*$", var)}
    return out


def spearman(xs, ys):
    def rank(v):
        order = sorted(range(len(v)), key=lambda i: v[i])
        r = [0.0] * len(v)
        i = 0
        while i < len(order):
            j = i
            while j + 1 < len(order) and v[order[j + 1]] == v[order[i]]:
                j += 1
            avg = (i + j) / 2 + 1
            for k in range(i, j + 1):
                r[order[k]] = avg
            i = j + 1
        return r
    rx, ry = rank(xs), rank(ys)
    n = len(xs)
    mx, my = sum(rx) / n, sum(ry) / n
    num = sum((a - mx) * (b - my) for a, b in zip(rx, ry))
    dx = sum((a - mx) ** 2 for a in rx) ** 0.5
    dy = sum((b - my) ** 2 for b in ry) ** 0.5
    return num / (dx * dy) if dx and dy else 0.0


def grade(save, anchors, comps):
    cells = []
    for a in anchors:
        v = save.get(a, {})
        for g in GROUPS:
            td = v.get(f"NE_ec_topdem_{g}", 0.0)
            if td <= 0:
                continue
            cells.append(dict(a=a, g=g, td=td,
                              price=v.get(f"NE_ec_price_{g}", 1.0),
                              target=v.get(f"NE_ec_target_price_{g}", 1.0),
                              out=v.get(f"NE_ec_market_out_{g}", 0.0),
                              stock=v.get(f"NE_ec_stock_{g}", 0.0),
                              imp=v.get(f"NE_ec_import_{g}", 0.0)))
    suff = [c for c in cells if c["out"] / c["td"] >= SELF_SUFF]
    if not cells:
        return dict(n=0)
    a3a = sum(1 for c in suff if BAND[0] <= c["price"] <= BAND[1]) / len(suff) if suff else float("nan")
    # AC3c 看的是**目标价**：价格是平滑输出，第一年可能还没走到钳位，但尺子已经被钳死了。
    a3c = sum(1 for c in cells if c["target"] <= CLAMP[0] or c["target"] >= CLAMP[1]) / len(cells)
    a3a_level = statistics.median([c["price"] for c in suff]) if suff else float("nan")
    rhos = []
    for g in GROUPS:
        cs = [c for c in cells if c["g"] == g]
        if len(cs) >= 8:
            # 稀缺度越高（自给率越低）价格应越高 → 与自给率负相关。
            rhos.append(spearman([c["price"] for c in cs],
                                 [c["out"] / c["td"] for c in cs]))
    by = {(c["a"], c["g"]): c for c in cells}
    spreads = []
    for comp in comps:
        for g in GROUPS:
            elig = [by[(a, g)] for a in comp
                    if (a, g) in by and by[(a, g)]["out"] / by[(a, g)]["td"] >= SELF_SUFF]
            for i in range(len(elig)):
                for j in range(i + 1, len(elig)):
                    spreads.append(abs(elig[i]["price"] - elig[j]["price"]))
    a3d = sum(1 for s in spreads if s <= 0.30) / len(spreads) if spreads else float("nan")
    return dict(n=len(cells), n_suff=len(suff), a3a=a3a, a3a_level=a3a_level, a3c=a3c,
                a3b=statistics.median(rhos) if rhos else float("nan"),
                a3d=a3d, n_pairs=len(spreads),
                med_price=statistics.median([c["price"] for c in cells]),
                med_stock=statistics.median([c["stock"] / c["td"] for c in cells]),
                med_self=statistics.median([c["out"] / c["td"] for c in cells]))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("path")
    ap.add_argument("--json")
    args = ap.parse_args()
    p = Path(args.path)
    files = sorted(p.glob("*.eu4")) if p.is_dir() else [p]
    if not files:
        sys.exit("没有找到 .eu4 存档")
    anchors, node2anchor = load_registry()
    comps = components(node2anchor)
    rows = []
    for f in files:
        r = grade(load_save(f, anchors), anchors, comps)
        if not r["n"]:
            print(f"{f.name:22s} 跳过：没有已初始化的格子（开局档，未跑过脉冲）")
            continue
        r["save"] = f.name
        rows.append(r)
        print(f"{f.name:22s} 格 {r['n']:3d} | 价格中位 {r['med_price']:5.3f} | "
              f"AC3a {r['a3a']:5.1%} (n={r['n_suff']}, 中位 {r['a3a_level']:5.3f}) | AC3b {r['a3b']:+.2f} | "
              f"AC3c {r['a3c']:5.1%} | AC3d {r['a3d']:5.1%} (对 {r['n_pairs']}) | "
              f"库存/顶端 {r['med_stock']:5.3f} | 自给中位 {r['med_self']:5.2f}")
    if rows:
        r = rows[-1]
        verdict = [
            ("AC3a-1 自给域带内占比 ≥80%", r["a3a"] >= 0.80, f"{r['a3a']:.1%}"),
            ("AC3a-2 自给域价格中位 ∈[0.90,1.10]", 0.90 <= r["a3a_level"] <= 1.10, f"{r['a3a_level']:.3f}"),
            ("AC3b Spearman(价格,自给率) ≤ −0.6", r["a3b"] <= -0.60, f"{r['a3b']:+.2f}"),
            ("AC3c 目标价贴硬钳 ≤10%", r["a3c"] <= 0.10, f"{r['a3c']:.1%}"),
            ("AC3d 连通域对极差 ≤0.30 占比 ≥95%", r["a3d"] >= 0.95, f"{r['a3d']:.1%}"),
        ]
        print(f"\n判定年：{r['save']}")
        for name, ok, val in verdict:
            print(f"  {'PASS' if ok else 'FAIL'}  {name:38s} 实测 {val}")
    if args.json:
        Path(args.json).write_text(json.dumps(rows, ensure_ascii=False, indent=2), encoding="utf-8")
        print(f"已写出 {args.json}")


if __name__ == "__main__":
    main()
