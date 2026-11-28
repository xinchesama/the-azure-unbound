#!/usr/bin/env python3
"""人口月率回路的离线核对（L1，不起游戏）。

用途：改 ADR-0091 的任何一个参数前，先在这里看它把「年增率 → 十年累积」推到哪，
不必先花 16 分钟跑十年档。**这里只是算术，不是验收**——验收仍要 L4/L5。

公式（契约 §2.11.1）：
    出生率 = G × (1 + 0.10 × clamp((SoL − SOL_TARGET)/2, ±1))
    空腹   = max(0, TOP − sat_food)
    死亡率 = D × (1 + K × 空腹² × 权重)      上限 25%/年
    月净率 = 出生率 − 死亡率
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from econ_params import (  # noqa: E402
    POP_BIRTH_MONTH, POP_DEATH_MONTH, POP_HUNGER_K, POP_DEATH_MONTH_MAX,
    POP_SOL_SENS, POP_SOL_SPAN, POP_HUNGER_W, K_LAND_ELASTICITY, SOL_TARGET, TIER_TOP,
)
from econ_params import POPS  # noqa: E402

TOP_FOOD = {c: TIER_TOP[c]["food"] for c in POPS}


def rates(cls, sat, sol=None):
    """返回 (月净率, 年率, 十年累积)，sol 缺省用该阶层目标值（中性）。"""
    sol = SOL_TARGET[cls] if sol is None else sol
    dev = max(-1.0, min(1.0, (sol - SOL_TARGET[cls]) / POP_SOL_SPAN))
    birth = POP_BIRTH_MONTH * (1 + POP_SOL_SENS * dev)
    hunger = max(0.0, TOP_FOOD[cls] - sat)
    death = min(POP_DEATH_MONTH_MAX, POP_DEATH_MONTH * (1 + POP_HUNGER_K * hunger ** 2 * POP_HUNGER_W[cls]))
    monthly = birth - death
    annual = (1 + monthly) ** 12 - 1
    ten = (1 + annual) ** 10 - 1
    return monthly, annual, ten


def main():
    print("参数：G=%.4f/月 D=%.4f/月 K=%.1f 上限=%.4f/月 弹性κ=%.2f"
          % (POP_BIRTH_MONTH, POP_DEATH_MONTH, POP_HUNGER_K, POP_DEATH_MONTH_MAX, K_LAND_ELASTICITY))
    print("满粮稳态（sat = 顶端目标）：")
    for c in POPS:
        m, a, t = rates(c, TOP_FOOD[c])
        print(f"  {c:9s} TOP={TOP_FOOD[c]:.2f}  月 {m*100:+.3f}%  年 {a*100:+.2f}%  十年 {t*100:+.1f}%")

    print("\n下层（TOP=0.85）随粮食满足率：")
    print("  sat    空腹   年增率    十年累积")
    for i in range(0, 11):
        sat = round(TOP_FOOD["lower"] * i / 10, 3)
        _, a, t = rates("lower", sat)
        h = max(0.0, TOP_FOOD["lower"] - sat)
        print(f"  {sat:5.2f}  {h:5.2f}  {a*100:+7.2f}%  {t*100:+8.1f}%")

    lo, hi = 0.0, TOP_FOOD["lower"]
    for _ in range(60):
        mid = (lo + hi) / 2
        if rates("lower", mid)[1] < 0:
            lo = mid
        else:
            hi = mid
    print(f"\n下层净增为零的平衡点：sat = {(lo+hi)/2:.3f}（顶端 {TOP_FOOD['lower']:.2f}，"
          f"即吃到顶端的 {(lo+hi)/2/TOP_FOOD['lower']*100:.0f}% 时人口才不涨不跌）")

    print("\n粮食产量弹性（κ 固定，看就业率对人均产量的影响）：")
    print("  就业/岗位   产量/满产   人均/满产人均")
    for r in (1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4, 0.3):
        out = r * (1 + K_LAND_ELASTICITY * (1 - r))
        print(f"  {r:8.2f}   {out:9.3f}   {out/r:12.3f}")


if __name__ == "__main__":
    main()
