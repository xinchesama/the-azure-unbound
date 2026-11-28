#!/usr/bin/env python3
"""按 `common/tradenodes/00_tradenodes.txt` 的 `outgoing` 生成稀疏贸易对（S4-09）。

为什么不能全对（ADR-0070）：每对 × 8 组 × 约 20 行，93 节点全对是 8,556 有序对 →
约 137 万行，物理上装不进 EU4（20 万行就卡在校验码）。

拓扑口径（对齐 MT 的 `TN_SetReach`「sector 内全通 + 跨 sector 限跳」）：
- 以 `outgoing` 为**无向**邻接（A→B 记作 A 与 B 相邻）；
- 取 `--hop` 跳以内的节点为可交易对（默认 1 跳）；
- **补边保连通**：`outgoing` 是有向流量图，1 跳常常是几个连通分量（93 节点实测 5 个分量），
  分量之间无法套利，价格会永久分叉。所以按「分量间最短边」补 `分量数−1` 条边。

用法：
    python tools/gen_topology.py [--hop 1] [--nodes beijing xian ...] [--out tools/trade_topology.json]
不给 `--nodes` 时使用 `tools/p1a_registry.json` 里的域。
"""
import argparse
import itertools
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# ADR-0110（T-0128）：与 gen_registry 同一「副本优先」规则。它只读 outgoing，
# 但两份文件必须同源——否则拓扑（graph）与锚点（registry）会各自基于不同版本的 tradenodes 漂移。
_SUB_NODES = ROOT / "common" / "tradenodes" / "00_tradenodes.txt"
NODES = _SUB_NODES if _SUB_NODES.exists() else (
    ROOT.parent / "canglongweifu" / "common" / "tradenodes" / "00_tradenodes.txt")


def parse_nodes(path):
    text = path.read_text(encoding="utf-8-sig")
    out = {}
    for name, body in re.findall(r"(?ms)^([A-Za-z0-9_]+)\s*=\s*\{(.*?)^\}", text):
        o = re.search(r"(?ms)outgoing\s*=\s*\{(.*?)\}", body)
        out[name] = re.findall(r"[A-Za-z0-9_]+", o.group(1)) if o else []
    return out


def adjacency(raw):
    adj = {n: set() for n in raw}
    for a, bs in raw.items():
        for b in bs:
            if b in adj and b != a:
                adj[a].add(b)
                adj[b].add(a)
    return adj


def reach(adj, nodes, hop):
    """nodes 内、跳数 ≤ hop 的连边（无向，去重）。"""
    nodes = list(nodes)
    pairs = set()
    for n in nodes:
        seen = {n}
        frontier = {n}
        for _ in range(hop):
            nxt = set()
            for m in frontier:
                nxt |= adj.get(m, set())
            nxt -= seen
            seen |= nxt
            frontier = nxt
        for m in seen:
            if m in nodes and m != n:
                pairs.add(frozenset((n, m)))
    return pairs


def components(adj, nodes):
    seen, comps = set(), []
    for n in nodes:
        if n in seen:
            continue
        stack, comp = [n], set()
        while stack:
            x = stack.pop()
            if x in seen:
                continue
            seen.add(x)
            comp.add(x)
            stack.extend(adj.get(x, set()) - seen)
        comps.append(comp)
    return comps


def repair(adj, nodes, pairs):
    """把互不相连的分量接起来：每个分量取一条到其他分量「最短」的边（用邻接距离近似 1 跳优先）。"""
    nodes = set(nodes)
    comps = components({k: {m for m in v if m in nodes} for k, v in adj.items()}, nodes)
    if len(comps) <= 1:
        return pairs, 0

    def dist(a, b, limit=6):
        seen, frontier, d = {a}, {a}, 0
        while frontier and d < limit:
            d += 1
            nxt = set()
            for x in frontier:
                nxt |= adj.get(x, set())
            nxt -= seen
            if b in nxt:
                return d
            seen |= nxt
            frontier = nxt
        return 99

    added = 0
    for i in range(len(comps)):
        for j in range(i + 1, len(comps)):
            if any(len(p & comps[i]) and len(p & comps[j]) for p in pairs):
                continue
            best = min(itertools.product(comps[i], comps[j]), key=lambda ab: dist(*ab))
            pairs.add(frozenset(best))
            added += 1
    return pairs, added


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--hop", type=int, default=1)
    ap.add_argument("--nodes", nargs="*", default=None)
    ap.add_argument("--out", default=str(ROOT / "tools" / "trade_topology.json"))
    args = ap.parse_args()

    raw = parse_nodes(NODES)
    adj = adjacency(raw)
    if args.nodes:
        nodes = [n for n in args.nodes if n in adj]
    else:
        reg = json.loads((ROOT / "tools" / "p1a_registry.json").read_text(encoding="utf-8"))
        nodes = [d["name"] for d in reg["domains"]]
    missing = [n for n in (args.nodes or []) if n not in adj]
    if missing:
        print(f"⚠ 这些节点在 00_tradenodes.txt 里找不到：{missing}")

    pairs = reach(adj, set(nodes), args.hop)
    pairs, added = repair(adj, set(nodes), pairs)
    ordered = [[a, b] for p in sorted(pairs, key=lambda s: sorted(s)) for a, b in (sorted(p), sorted(p)[::-1])]

    payload = {"hop": args.hop, "nodes": sorted(nodes), "undirected": len(pairs), "ordered": len(ordered),
               "repair_edges": added,
               "pairs_undirected": sorted([sorted(p) for p in pairs])}
    Path(args.out).write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"{len(nodes)} 节点 · {args.hop} 跳 · 无向 {len(pairs)}（补边 {added}）· 有序 {len(ordered)} "
          f"→ 贸易块 {len(ordered) * 8} → 约 {len(ordered) * 8 * 20} 行")
    print(f"已写出 {args.out}")


if __name__ == "__main__":
    main()
