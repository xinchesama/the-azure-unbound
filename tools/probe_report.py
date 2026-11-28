#!/usr/bin/env python3
"""S1-02：组内 PREV 探针报告（只读存档，不启动游戏）。

用法：
    python tools/probe_report.py "…/save games/autosave.eu4"

探针约定（见 build_p1a.py 顶部 PROBE_* 常量）：
    锚点自身写 NE_ec_probe_src = 7
    成员先写自己的 1，再读 PREV → NE_ec_probe_read
    国家作用域写 3（on_startup 与每年脉冲各写一次）

判读：
    read = 7 → PREV 指向锚点（组作用域可用，第一阶段设计成立）
    read = 1 → PREV 指向成员自身（跨作用域读不到锚点）
    read = 3 → PREV 折到国家（与坑 E4 同源）
    缺失/0  → 变量根本没读到
写入单测：成员执行 `PREV = { change NE_ec_probe_writes }`，锚点计数应等于其成员数。

探针每年重测一次（锚点每年清零计数），所以任何一份跨过年份的存档都能读；
读 PREV 的语句刻意不放在 if 里，条件块可能改变作用域链，会让测量本身失真。
"""
from pathlib import Path
import sys
from collections import Counter, defaultdict

sys.path.insert(0, str(Path(__file__).resolve().parent))
import inspect_p1a_strict as strict  # noqa: E402

MEANING = {
    7: "PREV = 锚点（期望）",
    1: "PREV = 成员自身",
    3: "PREV = 国家",
    0: "未读到（变量 0 或缺失）",
}


def main(argv):
    if not argv:
        print("用法: probe_report.py <save.eu4>")
        return 2
    data = strict.load(argv[0])
    provinces = data["provinces"]
    anchors = set(strict.ANCHORS)

    reads = Counter()
    per_domain = defaultdict(Counter)
    for pid, (values, _flags) in provinces.items():
        if pid in anchors:
            continue
        if "NE_ec_probe_read" not in values:
            reads["缺失"] += 1
            per_domain[strict.ANCHOR.get(pid, 0)]["缺失"] += 1
            continue
        value = round(values.get("NE_ec_probe_read", 0), 3)
        reads[value] += 1
        per_domain[strict.ANCHOR.get(pid, 0)][value] += 1

    print(f"存档：{data['path']}")
    print(f"日期：{data['date']}　pulse：{data['pulse']:g}")
    print(f"成员省：{sum(reads.values())}\n")

    print("== 读取结果分布 ==")
    for key, count in reads.most_common():
        label = MEANING.get(key, "其它值") if isinstance(key, (int, float)) else key
        print(f"  {str(key):>6}  × {count:<4}  {label}")

    print("\n== 写入结果（锚点计数 vs 成员数）==")
    for anchor in sorted(anchors):
        values, _flags = provinces.get(anchor, ({}, set()))
        writes = values.get("NE_ec_probe_writes")
        members = sum(1 for pid in provinces if strict.ANCHOR.get(pid) == anchor and pid != anchor)
        shown = "缺失" if writes is None else f"{writes:g}"
        mark = ""
        if writes is not None:
            mark = "  ✔ 写入生效" if abs(writes - members) < 1e-6 else "  ✘ 与成员数不符"
        print(f"  {anchor}: writes={shown} / 成员 {members}{mark}")

    print("\n== 分域读取 ==")
    for anchor in sorted(anchors):
        if not per_domain.get(anchor):
            continue
        detail = "，".join(
            f"{k}×{v}" for k, v in sorted(per_domain[anchor].items(), key=lambda kv: str(kv[0]))
        )
        print(f"  {anchor}: {detail}")

    print("\n== 结论 ==")
    total = sum(reads.values())
    ok = reads.get(7, 0)
    if total == 0:
        print("  没有探针数据：要么没跑过开局/年度脉冲，要么这份存档不含本 submod。")
        return 1
    if ok == total:
        print(f"  PREV 指向锚点，{ok}/{total} 成员读取正确 → 第一阶段组作用域成立，可继续第二阶段组化。")
        return 0
    # 混合结果先报通过率，再按分支给方向，避免「只有 1 个省读到 3」就把整份判定说成国家作用域。
    print(f"  通过率 {ok}/{total}，**不得**据此启用第二阶段。")
    if ok:
        print("  有成员读到锚点、也有成员没读到：说明组作用域有时成立，先看分域明细找差异"
              "（常见原因是该省被前一个域排除、或没进 provincegroup）。")
    if reads.get(3):
        print("  读到 3 的成员说明 PREV 折到了国家（与坑 E4 同源）：这些省无法读锚点。")
    if reads.get(1):
        print("  读到 1 的成员说明 PREV 指向自身：等于没有跨作用域。")
    if not (reads.get(3) or reads.get(1) or ok):
        print("  读数既非 7 也非 1/3：变量不可见，先查 NE_ec_probe_* 是否真的写入存档。")
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
