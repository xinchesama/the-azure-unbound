#!/usr/bin/env python3
"""快速对比两份存档的 NE_ec 变量（一次性解析，不做四本账）。

四本账用 `inspect_p1a_strict.py`；那个工具按省逐次正则、在 146 省 × 10 MB 上要跑几分钟。
这里只做「组化后有没有哪一省静默变成 0」的体检：一次扫描建索引，然后按省取数。

    python tools/fast_ec_compare.py <cur.eu4> <base.eu4> [--provinces 1816 700 2141 5252]
"""
import argparse
import re
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_p1a as B  # noqa: E402

VAR = re.compile(r"(NE_ec_[A-Za-z0-9_]+)=(-?[0-9.]+)")
GROUPS = B.GROUPS
POPS = ("lower", "middle", "upper")


def blocks(text, pids):
    """返回 {pid: 变量字典}。只对目标省做括号匹配，一次扫描定位。"""
    out = {}
    for pid in pids:
        # EU4 存档里省份条目写成 `-1816={ … }`（`-` 是列表标记），也有不带负号的版本。
        pos = text.find(f"-{pid}={{")
        if pos < 0:
            pos = text.find(f"\n{pid}={{")
        if pos < 0:
            continue
        key_len = len(f"-{pid}={{") if text[pos] == "-" else len(f"\n{pid}={{")
        j = pos + key_len
        depth = 1
        while j < len(text) and depth > 0:
            ch = text[j]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
            j += 1
        body = text[pos:j]
        # flags 里的值可能是日期（`NE_ec_inited=1444.11.11`），跳过两个点以上的。
        out[pid] = {k: float(v) for k, v in VAR.findall(body) if v.count(".") <= 1}
    return out


def load(path, pids):
    with zipfile.ZipFile(path) as z:
        text = z.read("gamestate").decode("utf-8", errors="replace")
        meta = z.read("meta").decode("utf-8", errors="replace") if "meta" in z.namelist() else ""
    date = re.search(r'(?m)^\s*date\s*=\s*"?([0-9.]+)', meta)
    pulse = re.findall(r"\bNE_ec_pulse_count=([0-9.]+)", text)
    return {
        "date": date.group(1) if date else "?",
        "pulse": float(pulse[0]) if pulse else 0.0,
        "vars": blocks(text, pids),
    }


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("cur", type=Path)
    ap.add_argument("base", nargs="?", type=Path)
    ap.add_argument("--provinces", nargs="*", type=int, default=None)
    args = ap.parse_args()

    pids = args.provinces or [a for a, _m in B.DOMAINS]
    cur = load(args.cur, pids)
    base = load(args.base, pids) if args.base else None
    print(f"当前 {args.cur.name}  date={cur['date']} pulse={cur['pulse']:g}")
    if base:
        print(f"基线 {args.base.name}  date={base['date']} pulse={base['pulse']:g}")

    hdr = f"{'省':>6} {'食满足下':>8} {'中':>6} {'上':>6} {'↓花费':>8} {'↓财富':>8} {'↓gain':>8} {'中财富':>8} {'上财富':>8} {'粮库存':>8} {'粮价':>6}"
    print(hdr)
    for pid in pids:
        v = cur["vars"].get(pid)
        if not v:
            print(f"{pid:>6}   —— 存档里没有该省 ——")
            continue
        print(f"{pid:>6} {v.get('NE_ec_sat_food_lower', 0):8.3f} {v.get('NE_ec_sat_food_middle', 0):6.3f} "
              f"{v.get('NE_ec_sat_food_upper', 0):6.3f} {v.get('NE_ec_spent_lower', 0):8.3f} "
              f"{v.get('NE_ec_w_lower', 0):8.3f} {v.get('NE_ec_gain_lower', 0):8.3f} "
              f"{v.get('NE_ec_w_middle', 0):8.3f} {v.get('NE_ec_w_upper', 0):8.3f} "
              f"{v.get('NE_ec_stock_food', 0):8.3f} {v.get('NE_ec_price_food', 0):6.3f}")

    if base:
        print("\n与基线相比的增量（Δ）：")
        for pid in pids:
            a, b = cur["vars"].get(pid), base["vars"].get(pid)
            if not a or not b:
                continue
            d = {k: a.get(k, 0) - b.get(k, 0) for k in
                 ("NE_ec_w_lower", "NE_ec_w_middle", "NE_ec_w_upper", "NE_ec_cum_spent_lower", "NE_ec_cum_gain_lower")}
            print(f"{pid:>6} Δw_下 {d['NE_ec_w_lower']:8.3f} Δw_中 {d['NE_ec_w_middle']:8.3f} "
                  f"Δw_上 {d['NE_ec_w_upper']:8.3f} Δcum_spent_下 {d['NE_ec_cum_spent_lower']:8.3f} "
                  f"Δcum_gain_下 {d['NE_ec_cum_gain_lower']:8.3f}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
