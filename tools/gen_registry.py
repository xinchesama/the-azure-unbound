#!/usr/bin/env python3
"""生成 P1a/P2a 需求域注册表：贸易节点 → 域（锚点 + 成员 + 开发度快照）。

数据来源：
- 成员：主模组 `common/tradenodes/00_tradenodes.txt` 的 `members`
- 锚点：节点的 `location`
- 开发度：当前存档里每省的 base_tax + base_production + base_manpower（开局快照）

两种模式（T-108 / ADR-0105）：
- **不带 `--save`：只做拓扑自检，不写任何文件**（默认模式，CI 与开窗体检用）；
- 带 `--save`：自检通过后生成注册表。想顺带同步 `provincegroup.txt` 必须显式 `--sync-groups`
  ——那会改主模组原件（契约 §3.7-10），默认关闭。

用法：
    python tools/gen_registry.py                                   # 只读自检
    python tools/gen_registry.py --save "<autosave.eu4>"           # 全量 93 域 → p1a_registry.json
    python tools/gen_registry.py --save "<s>" --nodes beijing xian # 子集（切片/调试）
"""
from __future__ import annotations

import argparse
import json
import os
import re
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ASSETS_DIR = Path(os.environ.get("CW_ASSETS_DIR", str(ROOT.parent / "地图与资产")))
MAIN_MOD = Path(os.environ.get("CW_MAIN_MOD", str(ROOT)))

_SUB_NODES = ROOT / "common" / "tradenodes" / "00_tradenodes.txt"
_SUB_GROUPS = ROOT / "map" / "provincegroup.txt"
_ASSETS_GROUPS = ASSETS_DIR / "map" / "provincegroup.txt"
NODES = _SUB_NODES if _SUB_NODES.exists() else (MAIN_MOD / "common" / "tradenodes" / "00_tradenodes.txt")
GROUPS_FILE = _SUB_GROUPS if _SUB_GROUPS.exists() else (_ASSETS_GROUPS if _ASSETS_GROUPS.exists() else (MAIN_MOD / "map" / "provincegroup.txt"))
# ADR-0047 修订2：tradenodes 是唯一权威，provincegroup 只是运行时镜像。

# ADR-0105：这两个组在 provincegroup 里有定义，但没有同名贸易节点、全库 0 处引用——
# 作者的「湄公 / 朵甘」节点没建起来。它们的 51 省**已经**属于 gulf_of_siam / chengdu / xian /
# lhasa / canton，所以既不能删（要整份镜像 3,800 省的 provincegroup 进 submod），
# 也不能「并入相邻域」（会双属、一年结算两次）。只在这里登记成白名单。
ORPHAN_GROUPS = {"mekong", "do_kham"}
GROUP_PREFIX = "hf_trade_node_"


def parse_nodes(path: Path, wanted: list[str]) -> dict[str, dict]:
    # 2026-11-02：文件首行带 BOM，按 utf-8 读会让第一个节点名匹配不上（报「节点 xxx 不存在」）。
    text = path.read_text(encoding="utf-8-sig", errors="ignore")
    out: dict[str, dict] = {}
    for name in wanted:
        # 2026-11-02：文件里有的节点写成 `name = {`（带空格），原正则要求紧贴，会误报「节点不存在」。
        m = re.search(rf"(?m)^{name}\s*=\s*\{{", text)
        if not m:
            raise SystemExit(f"节点 {name} 不存在")
        blk = text[m.start(): text.find("\n}", m.start())]
        loc = re.search(r"location\s*=\s*(\d+)", blk)
        mem = re.search(r"members\s*=\s*\{([^}]*)\}", blk, re.S)
        ids = [int(x) for x in re.findall(r"\d+", mem.group(1))] if mem else []
        out[name] = {"anchor": int(loc.group(1)) if loc else None, "members": ids}
    return out


GOOD2GROUP = {
    "grain": "food", "fish": "food", "livestock": "food",
    "wool": "daily", "cotton": "daily", "salt": "daily",
    "iron": "tool", "copper": "tool", "tropical_wood": "tool", "naval_supplies": "tool", "slaves": "tool",
    "cloth": "clothleather", "fur": "clothleather",
    "wine": "drink", "tea": "drink", "coffee": "drink", "sugar": "drink",
    "glass": "utensil", "paper": "utensil", "chinaware": "utensil", "coal": "utensil", "tobacco": "utensil", "incense": "utensil",
    "silk": "treasure", "dyes": "treasure", "gems": "treasure", "ivory": "treasure",
    "spices": "spice", "cloves": "spice", "cocoa": "spice",
}


def parse_groups(path: Path, wanted: list[str]) -> dict[str, list[int]]:
    """从 map/provincegroup.txt 读主模组自己维护的贸易域分组（比 tradenodes 更贴近作者意图）。"""
    # 2026-11-02：文件首行带 BOM，按 utf-8 读会让第一个节点名匹配不上（报「节点 xxx 不存在」）。
    text = path.read_text(encoding="utf-8-sig", errors="ignore")
    out: dict[str, list[int]] = {}
    for name in wanted:
        m = re.search(rf"(?m)^{name}\s*=\s*\{{", text)
        if not m:
            raise SystemExit(f"省份组 {name} 不存在")
        blk = text[m.end(): text.find("\n}", m.end())]
        out[name] = [int(x) for x in re.findall(r"\b(\d{1,4})\b", blk)]
    return out


def all_node_names(path: Path) -> list[str]:
    """读 `00_tradenodes.txt` 里全部节点名（顶层 `name = {`）。

    2026-11-03（T-108）：原默认值只有 beijing/xian，谁要是不带参跑一次，
    注册表就从 93 域变成 2 域。改成默认全量，`--nodes` 只用于切片/调试。
    """
    text = path.read_text(encoding="utf-8-sig", errors="ignore")
    return re.findall(r"(?m)^([A-Za-z_][A-Za-z0-9_]*)\s*=\s*\{", text)


def all_groups(path: Path) -> dict[str, list[int]]:
    """读 `provincegroup.txt` 里全部 `hf_trade_node_*` 组（不要求节点存在）。"""
    text = path.read_text(encoding="utf-8-sig", errors="ignore")
    out: dict[str, list[int]] = {}
    for m in re.finditer(rf"(?m)^{GROUP_PREFIX}([A-Za-z0-9_]*)\s*=\s*\{{", text):
        blk = text[m.end(): text.find("}", m.end())]
        out[m.group(1)] = [int(x) for x in re.findall(r"\b(\d{1,4})\b", blk)]
    return out


def check_topology(nodes: dict[str, dict], groups: dict[str, list[int]], full: bool = True) -> bool:
    """三条不变量（ADR-0105）：对齐 / 唯一 / 差集白名单。返回是否全 PASS。"""
    print("\n拓扑自检（ADR-0105）")
    print(f"  节点 {len(nodes)} / 组 {len(groups)} / 白名单 {sorted(ORPHAN_GROUPS)}")
    ok = True

    # ① 对齐：每个域都有同名组，且 组 == 锚点 ∪ 成员
    bad = []
    for name, node in nodes.items():
        g = groups.get(name)
        expect = {node["anchor"], *node["members"]} if node["anchor"] else set(node["members"])
        if g is None:
            bad.append(f"{name}: 组缺失")
        elif set(g) != expect:
            bad.append(f"{name}: 组 {len(g)} 省 vs 期望 {len(expect)} 省"
                       f"（多 {sorted(set(g) - expect)[:3]}，少 {sorted(expect - set(g))[:3]}）")
    print(("[PASS] " if not bad else "[FAIL] ")
          + f"对齐：每个域的组 == 锚点 ∪ 成员（{len(nodes) - len(bad)}/{len(nodes)}）")
    for b in bad[:5]:
        print("        " + b)
    ok = ok and not bad

    if not full:
        print("[SKIP] 唯一 / 差集：只给了节点子集，全局判据不适用")
        return ok

    # ② 唯一：组合计省次 == 去重省数（任何省双属 → 一年被结算两次）
    inc = sum(len(groups[n]) for n in nodes if n in groups)
    uniq = len({p for n in nodes if n in groups for p in groups[n]})
    dup_ok = inc == uniq
    print(("[PASS] " if dup_ok else "[FAIL] ") + f"唯一：组合计 {inc} 省次 = 去重 {uniq} 省")
    if not dup_ok:
        from collections import Counter
        cnt = Counter(p for n in nodes if n in groups for p in groups[n])
        print("        双属样例：" + ", ".join(f"{p}×{c}" for p, c in cnt.most_common(5) if c > 1))
    ok = ok and dup_ok

    # ③ 差集：组 − 域 必须等于白名单（新增孤儿组 / 节点漏建都会在这里炸）
    extra = set(groups) - set(nodes)
    diff_ok = extra == ORPHAN_GROUPS
    print(("[PASS] " if diff_ok else "[FAIL] ")
          + f"差集：组 − 域 = {sorted(extra) or '∅'}，白名单 = {sorted(ORPHAN_GROUPS)}")
    ok = ok and diff_ok

    return ok


def sync_groups(nodes: dict[str, dict]) -> None:
    """把当前节点的 location+members 写回同名省份组，消除两份拓扑漂移。"""
    # ADR-0110 / 契约 §3.7-10：主模组原件一个字都不许改。
    # 副本缺失时 GROUPS_FILE 会回落到主模组，这时 --sync-groups 必须 **fail-closed**——
    # 悄悄把主模组写掉是最坏的事故形态（改完还看不出来，因为 git 里主模组是只读约定不是权限）。
    _dst = GROUPS_FILE.resolve()
    if ROOT.resolve() not in _dst.parents and ASSETS_DIR.resolve() not in _dst.parents:
        raise SystemExit(
            f"[ABORT] sync_groups 的目标不在 submod 内：{_dst}\n"
            f"        先建副本 {ROOT / 'map' / 'provincegroup.txt'}（ADR-0110），再跑 --sync-groups。")
    text = GROUPS_FILE.read_text(encoding="utf-8", errors="ignore")
    for name, node in nodes.items():
        group = f"hf_trade_node_{name}"
        ids = list(dict.fromkeys([node["anchor"], *node["members"]]))
        body = " ".join(str(pid) for pid in ids)
        replacement = f"{group} = {{\n\t{body}\n}}"
        pattern = rf"(?ms)^{re.escape(group)}\s*=\s*\{{.*?^\}}"
        text, count = re.subn(pattern, lambda _m: replacement, text, count=1)
        if count != 1:
            # 2026-11-02：扩到全世界时，77 个节点在 provincegroup.txt 里还没有同名组。
            # 原实现直接 SystemExit，等于「只有扩过的域才能扩」——改成缺失就追加。
            text = text.rstrip("\n") + "\n\n" + replacement + "\n"
            print(f"  新增 {group}: {len(ids)} 省")
        else:
            print(f"  同步 {group}: {len(ids)} 省")
    GROUPS_FILE.write_text(text, encoding="utf-8", newline="\n")


def read_province(save: Path, ids: set[int]) -> dict[int, dict]:
    """一次读齐：开发度、物产分组、三轨人口（都取存档快照）。"""
    g = zipfile.ZipFile(save).read("gamestate").decode("utf-8", "ignore")
    out: dict[int, dict] = {}
    for pid in ids:
        start = g.find(f"-{pid}={{")
        if start < 0:
            continue
        nxt = g.find("\n-", start + 1)
        blk = g[start:nxt if nxt > 0 else start + 300000]

        def num(key: str) -> float:
            m = re.search(rf"(?m)^\s*{key}=(-?[\d.]+)", blk)
            return float(m.group(1)) if m else 0.0

        tg = re.search(r"(?m)^\s*trade_goods=(\w+)", blk)
        good = GOOD2GROUP.get(tg.group(1) if tg else "", "unknown")
        out[pid] = {
            "dev": num("base_tax") + num("base_production") + num("base_manpower"),
            "good": good,
            "pops": {"lower": num("pop_tax"), "middle": num("pop_production"), "upper": num("pop_manpower")},
        }
    return out


def read_dev(save: Path, ids: set[int]) -> dict[int, float]:
    g = zipfile.ZipFile(save).read("gamestate").decode("utf-8", "ignore")
    dev: dict[int, float] = {}
    for pid in ids:
        start = g.find(f"-{pid}={{")
        if start < 0:
            continue
        nxt = g.find("\n-", start + 1)
        blk = g[start:nxt if nxt > 0 else start + 300000]
        total = 0.0
        for key in ("base_tax", "base_production", "base_manpower"):
            m = re.search(rf"(?m)^\s*{key}=(-?[\d.]+)", blk)
            total += float(m.group(1)) if m else 0.0
        dev[pid] = total
    return dev


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--save", default=None, help="存档；不给则只做拓扑自检、不写任何文件")
    ap.add_argument("--nodes", nargs="+", default=None, help="节点子集；默认读 tradenodes 全部节点")
    ap.add_argument("--out", default=str(ROOT / "tools" / "p1a_registry.json"))
    ap.add_argument("--sync-groups", action="store_true",
                    help="把 location+members 写回 submod 的 map/provincegroup.txt 副本"
                         "（默认关闭，见契约 §3.7-10；副本不存在则拒绝执行）")
    args = ap.parse_args()

    names = args.nodes or all_node_names(NODES)
    nodes = parse_nodes(NODES, names)

    # ADR-0110：迁锚点后省份组必然没跟上，check_topology 的①对齐会必 FAIL。
    # 所以「同步」必须前置，且同步之后要**重读组文件**再校验 —— 不重读就是在校验旧内容，自欺。
    if args.sync_groups:
        print(f"\n[!] --sync-groups：即将改写省份组副本\n    {GROUPS_FILE}")
        sync_groups(nodes)
    groups = all_groups(GROUPS_FILE)

    ok = check_topology(nodes, groups, full=args.nodes is None)
    if not ok:
        print("\n[ABORT] 拓扑自检未通过，不生成任何文件")
        return 1
    if not args.save:
        print("\n[OK] 只读自检完成，未写任何文件" if not args.sync_groups
              else "\n[OK] 省份组已同步，自检通过；未生成 registry（没给 --save）")
        return 0
    all_ids = {pid for n in nodes.values() for pid in n["members"]}
    all_ids |= {n["anchor"] for n in nodes.values() if n["anchor"]}
    info = read_province(Path(args.save), all_ids)

    domains = []
    for name, n in nodes.items():
        anchor = n["anchor"]
        members = [pid for pid in n["members"] if pid != anchor]
        missing = [pid for pid in [anchor, *members] if pid not in info]
        domains.append({
            "name": name,
            "anchor": anchor,
            "members": members,
            "dev": {str(pid): info.get(pid, {}).get("dev", 0.0) for pid in [anchor, *members]},
            "goods": {str(pid): info.get(pid, {}).get("good", "unknown") for pid in [anchor, *members]},
            "pops": {str(pid): info.get(pid, {}).get("pops", {}) for pid in [anchor, *members]},
            "missing_dev": missing,
        })

    payload = {
        "source": str(NODES).replace("\\", "/"),
        "save": str(args.save).replace("\\", "/"),
        "provinces": len(all_ids),
        "domains": domains,
    }
    Path(args.out).write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"{len(domains)} 域 / {len(all_ids)} 省 → {args.out}")
    for d in domains:
        print(f"  {d['name']}: 锚点 {d['anchor']}，成员 {len(d['members'])}，缺开发度 {len(d['missing_dev'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

