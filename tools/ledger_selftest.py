#!/usr/bin/env python3
"""账本门容差自检：证明 1% 容差不会把数量级错误当成浮点误差放过去。

容差公式 `max(1e-3, 1% × 流量)` 有一个天然风险：流量越大，容差越宽。
这个脚本用构造数据把边界钉死，避免「账错了但被判 ok」或「差一点就判过」的争议。
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import inspect_p1a_strict as strict  # noqa: E402

TOL = 1e-3


def case(name, entry, expect_ok):
    status = "ok" if entry["ok"] else "FAIL"
    want = "ok" if expect_ok else "FAIL"
    flag = "PASS" if entry["ok"] == expect_ok else "MISMATCH"
    print(
        f"{flag:<9} {name:<34} 残差 {entry['residual']:>8.3f}  容差 {entry['limit']:>7.4f}"
        f"  判定 {status:<4} 期望 {want}"
    )
    return entry["ok"] == expect_ok


def main() -> int:
    results = []

    # 商品账：Δ库存 = Δ生产 + Δ进口 − Δ出口 − Δ消费
    base = {"NE_ec_stock_food": 0.0}
    cur_exact = {"NE_ec_stock_food": 5.0, "NE_ec_cum_out_food": 5.0}
    results.append(case("商品账 完全对平（流量 5）", strict.goods_entry(cur_exact, base, "food", TOL), True))

    # 真正的零流量：库存凭空多了 0.05，没有任何来源 → 容差退回 1e-3，必须抓
    cur_zero = {"NE_ec_stock_food": 0.05}
    results.append(case("商品账 零流量凭空多 0.05（必须抓）", strict.goods_entry(cur_zero, base, "food", TOL), False))

    # 1% 容差是公开选择：流量 5 时允许 0.05，流量 100 时允许 1.0
    cur_flow = {"NE_ec_stock_food": 100.05, "NE_ec_cum_out_food": 100.0}
    results.append(case("商品账 流量 100 差 0.05（1% 内，放过）", strict.goods_entry(cur_flow, base, "food", TOL), True))

    cur_big = {"NE_ec_stock_food": 101.5, "NE_ec_cum_out_food": 100.0}
    results.append(case("商品账 流量 100 差 1.5（超 1%，必须抓）", strict.goods_entry(cur_big, base, "food", TOL), False))

    cur_old = {"NE_ec_stock_food": 5.0}
    results.append(case("商品账 旧档无 cum_*（应判失败）", strict.goods_entry(cur_old, base, "food", TOL), False))

    # 财富账：Δ财富 = Δ收入分配 − Δ消费 − Δ税 − Δ进口付款
    wbase = {"NE_ec_w_lower": 1.0}
    w_exact = {"NE_ec_w_lower": 2.0, "NE_ec_cum_gain_lower": 1.0}
    results.append(case("财富账 完全对平", strict.wealth_entry(w_exact, wbase, "lower", TOL), True))

    w_tiny = {"NE_ec_w_lower": 2.0}  # 财富多了 1.0，却没有任何收入来源
    results.append(case("财富账 零来源凭空多 1.0（必须抓）", strict.wealth_entry(w_tiny, wbase, "lower", TOL), False))

    w_flow = {"NE_ec_w_lower": 11.05, "NE_ec_cum_gain_lower": 10.0}
    results.append(case("财富账 流量 10 差 0.05（1% 内）", strict.wealth_entry(w_flow, wbase, "lower", TOL), True))

    # 贸易账：某组进口量应等于出口量
    results.append(case("贸易账 进口=出口", strict.trade_entry(1.0, 1.0, TOL), True))
    results.append(case("贸易账 有进口无出口（必须抓）", strict.trade_entry(1.0, 0.0, TOL), False))
    results.append(case("贸易账 1.0 vs 1.05（必须抓）", strict.trade_entry(1.05, 1.0, TOL), False))

    print("\n== 结论 ==")
    failed = results.count(False)
    if failed:
        print(f"  {failed} 项与预期不符：容差判定逻辑需要修正")
        return 1
    print("  全部用例与预期一致：零来源的增量必被抓、1% 内的浮点误差放过、旧档缺累加器直接判失败。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
