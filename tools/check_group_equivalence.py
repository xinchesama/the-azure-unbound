#!/usr/bin/env python3
"""ADR-0070 第一步的等价性检查：**组化前的逐省块** 与 **组化后的域块** 是否只差作用域写法。

做法：把组化产出的每个 `{锚点} = { hf_trade_node_x = { limit … body } }`
按成员省展开成 N 个 `{锚点} = { {省} = { body } }`，再与逐省版本逐行比对。
展开后完全一致 ⇒ 变换只动了作用域，没动任何一条指令。

用法（两次生成 → 一次比对）：
    python tools/build_p1a.py                                  # 组化版
    cp common/scripted_effects/NE_ec_transactions.txt /tmp/group.txt
    NE_EC_LEGACY_PROVINCE_BLOCKS=1 python tools/build_p1a.py    # 逐省版
    cp common/scripted_effects/NE_ec_transactions.txt /tmp/legacy.txt
    python tools/build_p1a.py                                  # 还原组化版
    python tools/check_group_equivalence.py /tmp/group.txt /tmp/legacy.txt
"""
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_p1a as B  # noqa: E402  —— 只为拿 DOMAINS / domain_group / DOMAIN_EXCLUDES

GROUP_OF = {B.domain_group(a): a for a, _m in B.DOMAINS}
MEMBERS = {a: m for a, m in B.DOMAINS}


def expand_group_blocks(lines):
    """把组作用域块展开成逐省块；返回 (新行列表, 展开次数)。"""
    out, i, expanded = [], 0, 0
    while i < len(lines):
        line = lines[i]
        m = re.match(r"^(\s*)(hf_trade_node_\w+) = \{$", line)
        if not m or not re.match(r"^\s*\d+ = \{$", lines[i - 1].rstrip()):
            out.append(line)
            i += 1
            continue
        indent, group = m.group(1), m.group(2)
        anchor = GROUP_OF[group]
        # 结构：{锚点} = {            ← i-2
        #       \thf_trade_node_x = {
        #       \t\tlimit = { … }      ← 可能没有
        #       \t\t<body…>
        #       \t}
        #       }
        assert lines[i - 1].rstrip().endswith("= {"), lines[i - 1]
        open_line = lines[i - 1]
        j = i + 1
        if lines[j].lstrip().startswith("limit ="):
            j += 1
        body = []
        depth = 1                      # 组块自身已开
        while j < len(lines) and depth > 0:
            ln = lines[j]
            depth += ln.count("{") - ln.count("}")
            if depth == 0:
                break
            body.append(ln)
            j += 1
        assert depth == 0, "组块大括号不配对"
        anchor_indent = indent[:-1]
        assert lines[j] == indent + "}", "组块收尾不符预期"
        assert lines[j + 1] == anchor_indent + "}", "锚点收尾不符预期"
        first = True
        for p in MEMBERS[anchor]:
            if p in B.DOMAIN_EXCLUDES.get(anchor, []):
                continue
            if not first:            # 锚点开行在上一轮已被原样输出，只有第 2 个成员起才需要补
                out.append(open_line)
            first = False
            out.append(f"{indent}{p} = {{")
            out.extend(body)
            out.append(indent + "}")
            out.append(anchor_indent + "}")
            expanded += 1
        i = j + 2
    return out, expanded


def main():
    group_path, legacy_path = Path(sys.argv[1]), Path(sys.argv[2])
    g = group_path.read_text(encoding="utf-8").splitlines()
    l = legacy_path.read_text(encoding="utf-8").splitlines()
    exp, n = expand_group_blocks(g)
    if exp == l:
        print(f"PASS  组化等价：{len(g)} 行 → 展开 {n} 个成员块后与逐省版 {len(l)} 行逐行一致")
        return 0
    for idx, (x, y) in enumerate(zip(exp, l)):
        if x != y:
            print(f"FAIL  首个差异在第 {idx + 1} 行：\n  组化展开: {x!r}\n  逐省原始: {y!r}")
            break
    else:
        print(f"FAIL  行数不同：展开 {len(exp)} 行 vs 逐省 {len(l)} 行")
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
