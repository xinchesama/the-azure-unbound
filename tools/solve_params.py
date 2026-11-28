#!/usr/bin/env python3
"""参数求解器（ADR-0066 / ADR-0068）：从 146 省注册表解出 `NEEDS / TOP / PRICE / 要素份额 / RATE`。

这不是拟合，是一组**闭式解**。稳态下有两条恒等式可用：

  ① 产量校准：`产量 = 顶端需求`  ⟹  `RATE(g) = D(g) ÷ 生产该组的人口`
  ② 收入 = 销售 = 消费     ⟹  `要素份额 = 该阶层顶端消费额 ÷ 全部顶端消费额`

第②条把要素份额从「拍一个 1/3」变成「由消费结构推出来」——这是 ADR-0065 与 ADR-0068
的分歧点：地租想占 1/3，就必须让上层真的消费掉 1/3 的产值，否则上层财富每年翻倍、A5 当场崩。

用法：
    python tools/solve_params.py                     # 打印报表
    python tools/solve_params.py --json out.json     # 另存机器可读结果
"""
from __future__ import annotations

import argparse
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from econ_params import (  # noqa: E402
    GROUPS, LABELS, K_SUB_PER_DEV, K_JOB_PER_DEV, STOCK_CAP_YEARS,
)

CLASSES = ("lower", "middle", "upper")
TIERS = ("food", "life", "comfort", "luxury")
TIER_GROUPS = {
    "food": ("food",),
    "life": ("daily", "tool"),
    "comfort": ("clothleather", "drink", "utensil"),
    "luxury": ("treasure", "spice"),
}
TIER_OF = {g: t for t, gs in TIER_GROUPS.items() for g in gs}
TIER_WEIGHT = {"food": 0.45, "life": 0.30, "comfort": 0.17, "luxury": 0.08}

# ---------------------------------------------------------------- 设计输入
# ADR-0069：价格改为**设计输入**（2026-11-01 用户拍定），不再由 A7 反解。
# 组人均 V(g) = 顶端需求(g) × 单价(g) ÷ 生产者人口(g)：生产人口与需求都由地图和需求表定死，
# 所以价格是唯一能拉开组间差距的旋钮，且是**线性映射**——给一组价就只有一组倍数，没有自由度。
# 于是 A7 从「反解靶子」降级为「验收判据」：只回答「非粮组是不是都比粮组富」。
PRICE_GIVEN = (3.0, 3.5, 2.5, 4.0, 4.0, 8.0, 18.0, 12.0)   # 粮 日用 工具 布革 饮品 器用 珍宝 香料

# ADR-0068 的设计阶梯，只作对照：实际倍数由价格决定，不再追它。
TARGET_RATIO = {
    "food": 1.00,
    "clothleather": 1.15,
    "daily": 1.20,
    "drink": 1.20,
    "utensil": 1.25,
    "tool": 1.45,
    "spice": 1.70,
    "treasure": 1.80,
}

# ADR-0068：顶端向量必须**逐层单调不增**（食 ≥ 生 ≥ 适 ≥ 奢），否则 ADR-0062 的
# 「后档不超前档」不变式会被打破——上一版把舒适抬到 0.50/1.20/1.80、奢侈抬到
# 0.35/0.90/1.40，下层就出现「适 0.50 > 生 0.35」的逆序，是错的。
# 下层奢侈品恒为 0（Q11 裁定，与 ADR-0063 一致）。
TOP_NEW = {
    "lower": {"food": 0.85, "life": 0.40, "comfort": 0.20, "luxury": 0.00},
    "middle": {"food": 1.00, "life": 0.65, "comfort": 0.45, "luxury": 0.20},
    "upper": {"food": 1.00, "life": 0.95, "comfort": 0.85, "luxury": 0.70},
}

# 粮食降 22%（6.0/7.0/8.0 → 4.5/5.5/6.5），其余七组整体翻倍（对应快照「升 50–200%」的中值）。
NEEDS_NEW = {
    "lower": (4.5, 1.2, 0.8, 0.8, 0.50, 0.6, 0.20, 0.06),
    "middle": (5.5, 1.8, 1.2, 1.4, 1.00, 1.2, 0.60, 0.16),
    "upper": (6.5, 2.4, 1.6, 2.4, 2.00, 2.0, 1.60, 0.40),
}

PRICE_FOOD = 4.0   # 归一化：粮食基准价。其余七组由 A7 目标解出。
K_SUB = 1.7        # ADR-0068（Q8）：A1 落在 60–75% 需 1.7


def load_registry(path: str) -> list[dict]:
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    rows = []
    for dom in data["domains"]:
        for pid, pops in dom["pops"].items():
            good = dom["goods"].get(pid, "unknown")
            if good == "unknown":
                continue          # ADR-0058：不可通行省不参与结算
            rows.append({
                "id": int(pid),
                "goods": good,
                "dev": dom["dev"].get(pid, 0.0),
                "pop": pops,
            })
    return rows


def market_share(p: dict) -> float:
    """接入率 = 1 − 自给份额（F1）。"""
    lower = p["pop"]["lower"]
    if lower <= 1e-9:
        return 0.0
    return 1.0 - min(1.0, p["dev"] * K_SUB / lower)


def solve(rows: list[dict], verbose: bool = True, prices: list[float] | None = None) -> dict:
    # ---- ① 生产者人口（ADR-0064 两层生产）----------------------------------
    prod = dict.fromkeys(GROUPS, 0.0)
    for p in rows:
        ms = market_share(p)
        # F17 / ADR-0064 §3：粮侧的劳动人口是**市场就业人口** = min(下层人口, dev × K_JOB) × 接入率，
        # 不是全部市场下层。漏掉岗位上限会让分母偏大、RATE 偏小（实测差 3.5%，粮差 12.7%）。
        employed = min(p["pop"]["lower"], p["dev"] * K_JOB_PER_DEV) * ms
        midup = p["pop"]["middle"] + p["pop"]["upper"]
        prod["food"] += employed                # 下层一律产粮
        if p["goods"] == "food":
            prod["food"] += midup               # 粮省合并：中上层也产粮
        else:
            prod[p["goods"]] += midup           # 其余省：中上层产本地产物

    # ---- ② 顶端需求（阶梯走完后的稳态消费量）-------------------------------
    demand_cls = {cls: dict.fromkeys(GROUPS, 0.0) for cls in CLASSES}
    for p in rows:
        ms = market_share(p)
        for cls in CLASSES:
            pop = p["pop"]["lower"] * ms if cls == "lower" else p["pop"][cls]
            for i, g in enumerate(GROUPS):
                demand_cls[cls][g] += pop / 1000 * NEEDS_NEW[cls][i] * \
                    TOP_NEW[cls][TIER_OF[g]]
    demand = {g: sum(demand_cls[c][g] for c in CLASSES) for g in GROUPS}

    # ---- ③ 价格：设计输入（ADR-0069），只评估后果，不反解 -------------------
    if prices is not None:
        price = {g: float(prices[i]) for i, g in enumerate(GROUPS)}
    else:
        price = {g: float(PRICE_GIVEN[i]) for i, g in enumerate(GROUPS)}

    # ---- ④ 要素份额 = 各阶层顶端消费额占比（收入 = 销售 = 消费）------------
    spend_cls = {c: sum(demand_cls[c][g] * price[g] for g in GROUPS) for c in CLASSES}
    gdp = sum(spend_cls.values())
    share = {c: spend_cls[c] / gdp for c in CLASSES}

    # ---- ⑤ 校核量 ---------------------------------------------------------
    rate = {g: demand[g] / max(prod[g], 1e-12) for g in GROUPS}
    v = {g: demand[g] * price[g] / max(prod[g], 1e-12) for g in GROUPS}
    ratio = {g: v[g] / v["food"] for g in GROUPS}
    sol_top = {}
    for c in CLASSES:
        t = TOP_NEW[c]
        sol_top[c] = 10 * sum(TIER_WEIGHT[k] * t[k] for k in TIERS)

    market_lower_total = sum(min(p["pop"]["lower"], p["dev"] * K_JOB_PER_DEV) * market_share(p) for p in rows)
    total_pop = sum(sum(p["pop"].values()) for p in rows)
    sub_pop = sum(min(p["pop"]["lower"], p["dev"] * K_SUB) for p in rows)
    a1 = (total_pop - sub_pop) / total_pop

    # ---- ⑥ 省口径人均收入（面板给人看的那一列）-----------------------------
    # 与「组人均」不是一回事：粮省 64.5% 的人口都在种地，组间差距会被人口结构摊薄
    # （省际比 ≈ 0.563 + 0.437 × 组均价比，见 ADR-0064）。
    prov = {}
    for p in rows:
        ms = market_share(p)
        midup = p["pop"]["middle"] + p["pop"]["upper"]
        out = {"food": p["pop"]["lower"] * ms}
        if p["goods"] == "food":
            out["food"] += midup
        else:
            out[p["goods"]] = midup
        value = sum(q * rate[g] * price[g] for g, q in out.items())
        prov.setdefault(p["goods"], []).append(value / (sum(p["pop"].values()) / 1000))
    prov_avg = {g: sum(v) / len(v) for g, v in prov.items()}
    food_prov = prov_avg["food"]

    result = {
        "assumptions": {"K_SUB": K_SUB, "K_JOB": K_JOB_PER_DEV, "PRICE_FOOD": PRICE_FOOD,
                        "STOCK_CAP_YEARS": STOCK_CAP_YEARS},
        "producers": prod,
        "demand": demand,
        "price": price,
        "rate": rate,
        "value_per_producer": v,
        "ratio": ratio,
        "target_ratio": TARGET_RATIO,
        "province_per_capita": prov_avg,
        "province_ratio_to_food": {g: prov_avg[g] / food_prov for g in prov_avg},
        "factor_share": share,
        "spend_by_class": spend_cls,
        "gdp": gdp,
        "sol_at_top": sol_top,
        "a1_market_access": a1,
        "market_lower": market_lower_total,
        "total_pop": total_pop,
    }

    if verbose:
        _report(result)
    return result


def _report(r: dict) -> None:
    print("=" * 78)
    print("参数求解（146 省注册表 / 两层生产 / 阶梯顶端稳态）")
    print("=" * 78)
    print(f"人口 {r['total_pop']:.1f} 千　市场下层 {r['market_lower']:.1f} 千　A1 接入率 {r['a1_market_access']:.1%}")
    print()
    print(f"{'组':6s}{'生产人口':>10s}{'顶端需求':>10s}{'基准价':>8s}{'组人均':>10s}{'倍数':>7s}{'参考':>7s}")
    for g in GROUPS:
        print(f"{LABELS[g]:6s}{r['producers'][g]:10.1f}{r['demand'][g]:10.3f}"
              f"{r['price'][g]:8.2f}{r['value_per_producer'][g]:10.4f}"
              f"{r['ratio'][g]:7.2f}{TARGET_RATIO[g]:7.2f}")
    print()
    print("要素份额（= 各阶层顶端消费额占比，稳态下收入等于它）：")
    for c in CLASSES:
        print(f"  {c:7s} 消费额 {r['spend_by_class'][c]:8.2f}  占 GDP {r['factor_share'][c]:6.2%}")
    print(f"  GDP {r['gdp']:.2f}")
    print()
    print("省口径人均收入（面板那一列，组内取省均值）：")
    for g in GROUPS:
        if g in r["province_per_capita"]:
            print(f"  {LABELS[g]:6s} {r['province_per_capita'][g]:7.4f}"
                  f"   ÷ 粮省 {r['province_ratio_to_food'][g]:5.3f}")
    print()
    print("顶端 SoL：" + "  ".join(f"{c} {r['sol_at_top'][c]:.2f}" for c in CLASSES))


def check(r: dict) -> None:
    """硬约束。任何一条不成立都必须报错停下，不许退回手调（ADR-0066 / 0069）。"""
    for c in CLASSES:
        t = TOP_NEW[c]
        seq = [t[k] for k in TIERS]
        assert all(a + 1e-12 >= b for a, b in zip(seq, seq[1:])), \
            f"{c} 的顶端向量不是逐层单调不增：{seq}（会打破 ADR-0062 的档间不变式）"
    assert TOP_NEW["lower"]["luxury"] == 0.0, "下层奢侈品顶端必须为 0（ADR-0063 / Q11）"
    assert all(r["ratio"][g] > 1.0 for g in GROUPS if g != "food"), \
        "存在非粮组不高于粮食组，违反「非产粮省人均收入更高」"
    assert 0.60 <= r["a1_market_access"] <= 0.75, f"A1 接入率 {r['a1_market_access']:.1%} 越界"
    for g in GROUPS:
        assert r["price"][g] > 0, f"{g} 基准价为负"
    worst = min(r["ratio"][g] for g in GROUPS if g != "food")
    best = max(r["ratio"][g] for g in GROUPS)
    print(f"PASS: 顶端单调、非粮组全部高于粮食组（{worst:.2f}–{best:.2f} 倍）、A1 在带内")


if __name__ == "__main__":
    ap = argparse.ArgumentParser()
    ap.add_argument("--registry", default=os.path.join(os.path.dirname(__file__), "p1a_registry.json"))
    ap.add_argument("--json", default="")
    ap.add_argument("--prices", default="",
                    help="给定基准价（8 个，按 GROUPS 顺序：粮 日用 工具 布革 饮品 器用 珍宝 香料），"
                         "给了就不再反解，只评估后果")
    args = ap.parse_args()
    rows = load_registry(args.registry)
    given = [float(x) for x in args.prices.replace(" ", "").split(",")] if args.prices else None
    if given and len(given) != len(GROUPS):
        ap.error(f"--prices 需要 {len(GROUPS)} 个数，收到 {len(given)}")
    res = solve(rows, prices=given)
    check(res)
    if given:
        print("\n（价格由 --prices 覆盖，仅供试算；写进经济规则的以 ADR-0069 的定值为准）")
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(res, f, ensure_ascii=False, indent=2)
        print(f"\n已写出 {args.json}")
