#!/usr/bin/env python3
"""人口十年变化分析（AC8 判据，L4 存档口径）。

用法：
    python analyze_population.py <起始档> <结束档> [更多档...]

只读存档，不启动游戏。判据（契约 §2.11.1 / ADR-0091）：
  ① 守恒    —— 三轨合计的变化必须能由「出生 − 死亡 + 附加外流」解释（这里只查总量单调性，不做逐省流水）
  ② 十年变化率落在 ±10% 内（≈±1%/年）
  ③ 死亡集中在本省空腹 > 0 的格子
  ④ 人口与 SoL 秩相关 ≥ 0.5
"""
import re
import sys
import zipfile
from bisect import bisect_right
from pathlib import Path

WANT = re.compile(
    r"(pop_tax|pop_production|pop_manpower|base_tax|base_production|base_manpower"
    r"|NE_ec_sat_food_lower|NE_ec_sat_food_middle|NE_ec_sat_food_upper"
    r"|NE_ec_sol_lower|NE_ec_sol_middle|NE_ec_sol_upper|NE_ec_in_dom)=(-?[0-9.]+)"
)
PROV = re.compile(r"\n-(\d+)=\{")
POPS = ("lower", "middle", "upper")
TRACK = {"lower": "pop_tax", "middle": "pop_production", "upper": "pop_manpower"}
TOP = {"lower": 0.85, "middle": 1.00, "upper": 1.00}
DEV = {"lower": "base_tax", "middle": "base_production", "upper": "base_manpower"}


def load(path):
    raw = zipfile.ZipFile(path).read("gamestate").decode("latin-1")
    start = raw.find("\nprovinces={")
    if start < 0:
        raise SystemExit(f"{path}: 找不到 provinces 段")
    section = raw[start:]
    starts, ids = [], []
    for m in PROV.finditer(section):
        starts.append(m.start())
        ids.append(int(m.group(1)))
    data = {}
    # 单次扫描 + 二分归属，比「逐块正则」快一个量级（28k 省 × 30KB 块）
    for m in WANT.finditer(section):
        k = bisect_right(starts, m.start()) - 1
        if k < 0:
            continue
        d = data.setdefault(ids[k], {})
        d[m.group(1)] = float(m.group(2))
    return data


def pct(xs, q):
    xs = sorted(xs)
    if not xs:
        return float("nan")
    i = min(len(xs) - 1, max(0, int(round(q * (len(xs) - 1)))))
    return xs[i]


def spearman(a, b):
    def rank(v):
        order = sorted(range(len(v)), key=lambda i: v[i])
        r = [0.0] * len(v)
        i = 0
        while i < len(v):
            j = i
            while j + 1 < len(v) and v[order[j + 1]] == v[order[i]]:
                j += 1
            avg = (i + j) / 2 + 1
            for k in range(i, j + 1):
                r[order[k]] = avg
            i = j + 1
        return r
    ra, rb = rank(a), rank(b)
    n = len(a)
    ma, mb = sum(ra) / n, sum(rb) / n
    num = sum((ra[i] - ma) * (rb[i] - mb) for i in range(n))
    da = sum((x - ma) ** 2 for x in ra) ** 0.5
    db = sum((x - mb) ** 2 for x in rb) ** 0.5
    return num / (da * db) if da and db else float("nan")


def main(argv):
    if len(argv) < 3:
        raise SystemExit(__doc__)
    first, last = load(argv[1]), load(argv[2])
    common = sorted(set(first) & set(last))
    print(f"起始 {Path(argv[1]).name}  结束 {Path(argv[2]).name}  共同省 {len(common)}")

    tot = {p: [0.0, 0.0] for p in POPS}
    rows = []
    for pid in common:
        a, b = first[pid], last[pid]
        if b.get("NE_ec_in_dom", 0) < 0.5 and a.get("NE_ec_in_dom", 0) < 0.5:
            continue  # 不在任何贸易域（不可通行/未注册）
        pa = sum(a.get(TRACK[p], 0) for p in POPS)
        pb = sum(b.get(TRACK[p], 0) for p in POPS)
        if pa <= 0:
            continue
        rows.append((pid, pa, pb, a, b))
        for p in POPS:
            tot[p][0] += a.get(TRACK[p], 0)
            tot[p][1] += b.get(TRACK[p], 0)

    print("\n== 三轨总量 ==")
    for p in POPS:
        a, b = tot[p]
        print(f"  {p:7s} {a:10.1f} → {b:10.1f}   {b/a-1:+.1%}")
    ta = sum(v[0] for v in tot.values())
    tb = sum(v[1] for v in tot.values())
    print(f"  {'合计':7s} {ta:10.1f} → {tb:10.1f}   {tb/ta-1:+.1%}")

    ch = [b / a - 1 for _, a, b, _, _ in rows]
    print(f"\n== 逐省十年变化率（n={len(ch)}）==")
    print(f"  中位 {pct(ch,0.5):+.1%}   p10 {pct(ch,0.1):+.1%}   p90 {pct(ch,0.9):+.1%}")
    print(f"  最小 {min(ch):+.1%}   最大 {max(ch):+.1%}")
    inside = sum(1 for x in ch if abs(x) <= 0.10)
    print(f"  ② 落在 ±10% 内：{inside}/{len(ch)} = {inside/len(ch):.1%}")

    # ③ 死亡是否集中在空腹 > 0 的省：用起始档的空腹分组，比较其后的变化率
    hungry, fed = [], []
    for pid, a, b, ds, _ in rows:
        h = max(0.0, TOP["lower"] - ds.get("NE_ec_sat_food_lower", 0.0)) if ds.get("NE_ec_in_dom", 0) > 0.5 else 0.0
        (hungry if h > 0.01 else fed).append(b / a - 1)
    print(f"\n== ③ 空腹分组（起始档）==")
    print(f"  空腹>0  n={len(hungry):5d}  中位 {pct(hungry,0.5):+.1%}")
    print(f"  空腹=0  n={len(fed):5d}  中位 {pct(fed,0.5):+.1%}")

    # ④ 人口与 SoL 秩相关（横截面：期末 SoL vs 期末人口）
    xs = [sum(b.get(TRACK[p], 0) for p in POPS) for _, _, _, _, b in rows]
    ys = [b.get("NE_ec_sol_lower", 0.0) for _, _, _, _, b in rows]
    print(f"\n== ④ 期末：人口 vs 下层 SoL 的秩相关 {spearman(xs, ys):+.3f} ==")

    # 极值样本
    rows_sorted = sorted(rows, key=lambda r: r[2] / r[1] - 1)
    print("\n== 最差 5 省 ==")
    for pid, a, b, ds, de in rows_sorted[:5]:
        print(f"  {pid:5d} {a:8.1f} → {b:8.1f} ({b/a-1:+.1%})  空腹 {max(0,TOP['lower']-ds.get('NE_ec_sat_food_lower',0)):.2f}→"
              f"{max(0,TOP['lower']-de.get('NE_ec_sat_food_lower',0)):.2f}  dev {ds.get('base_tax',0):.0f}→{de.get('base_tax',0):.0f}")
    print("== 最好 5 省 ==")
    for pid, a, b, ds, de in rows_sorted[-5:]:
        print(f"  {pid:5d} {a:8.1f} → {b:8.1f} ({b/a-1:+.1%})  空腹 {max(0,TOP['lower']-ds.get('NE_ec_sat_food_lower',0)):.2f}→"
              f"{max(0,TOP['lower']-de.get('NE_ec_sat_food_lower',0)):.2f}  dev {ds.get('base_tax',0):.0f}→{de.get('base_tax',0):.0f}")
    for probe in (679,):
        if probe in first and probe in last:
            a, b = first[probe], last[probe]
            pa = sum(a.get(TRACK[p], 0) for p in POPS)
            pb = sum(b.get(TRACK[p], 0) for p in POPS)
            print(f"\n== 锚点 {probe} == {pa:.1f} → {pb:.1f} ({pb/pa-1:+.1%})"
                  f"  下层 sat {a.get('NE_ec_sat_food_lower',0):.3f}→{b.get('NE_ec_sat_food_lower',0):.3f}")


if __name__ == "__main__":
    main(sys.argv)
