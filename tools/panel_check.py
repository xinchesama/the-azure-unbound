#!/usr/bin/env python3
"""面板核对单：从存档里导出「面板此刻应当显示的数字」，供人逐行对照。

面板无法自动截图，所以 B 门（面板门）永远需要人看；
但只要把「该看到什么」从存档里算出来，人就不必在三个页签里找数，
只需确认屏幕上的数与本单一致。

用法：
    python tools/panel_check.py autosave.eu4 [--province 1816]
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import inspect_p1a_strict as strict  # noqa: E402

POPS = ("lower", "middle", "upper")
CLASS_LABEL = {"lower": "下层", "middle": "中层", "upper": "上层"}
LABELS = dict(zip(strict.GROUPS, ("粮食", "日用", "工具", "布革", "饮品", "器用", "珍宝", "香料")))
ANCHOR = strict.ANCHOR


def show(data, pid):
    values, flags = data["provinces"][pid]
    role = "市场锚点" if ANCHOR[pid] == pid else f"成员省（锚点 {ANCHOR[pid]}）"
    inited = "已初始化" if "NE_ec_inited" in flags else "未初始化（面板不会出现）"
    print(f"=== {pid}  {role}  {inited} ===")

    print("生产页")
    print(
        f"    岗位 {values.get('NE_ec_jobs', 0):.3f}   开工 {values.get('NE_ec_employment', 0):.3f}"
        f"   收入 {values.get('NE_ec_revenue', 0):.3f}"
    )
    print(
        f"    加工扣料 {values.get('NE_ec_input', 0):.3f}   加工产出 {values.get('NE_ec_out2', 0):.3f}"
        f"   税 {values.get('NE_ec_tax', 0):.3f}"
    )

    print("人口页")
    for cls in POPS:
        print(
            f"    {CLASS_LABEL[cls]}  财富 {values.get(f'NE_ec_w_{cls}', 0):.3f}"
            f"   收入 {values.get(f'NE_ec_gain_{cls}', 0):.3f}"
            f"   支出 {values.get(f'NE_ec_spent_{cls}', 0):.3f}"
            f"   SoL {values.get(f'NE_ec_sol_{cls}', 0):.3f}"
        )
    # ADR-0051 / 0053：人口页「要素」行 + 税与回流（回流按三轨消费占比返还）
    print(
        f"    要素  工资 {values.get('NE_ec_wage', 0):.3f}"
        f"   利润 {values.get('NE_ec_profit', 0):.3f}"
        f"   地租 {values.get('NE_ec_rent', 0):.3f}"
        f"   ｜ 税 {values.get('NE_ec_tax', 0):.3f}"
        f"   回流 {'/'.join(f'{values.get(f"NE_ec_transfer_{c}", 0):.3f}' for c in POPS)}"
    )
    print(
        f"    下层满足  食 {values.get('NE_ec_sat_food_lower', 0):.3f}"
        f"  生 {values.get('NE_ec_sat_tool_lower', 0):.3f}"
        f"  适 {values.get('NE_ec_sat_utensil_lower', 0):.3f}"
    )
    # ADR-0046：自给区块——口粮在市场之外，只进满足率与 SoL，不进商品账。
    print(
        f"    自给份额 {values.get('NE_ec_sub_share', 0):.3f}"
        f"  自给人口 {values.get('NE_ec_sub_pop', 0):.1f} 千"
        f"  自给口粮 {values.get('NE_ec_sub_food', 0):.3f}"
        f"  自给财富 {values.get('NE_ec_w_subsistence', 0):.3f}（不领市场收入）"
    )

    print("市场页（读 dsp_* 显示副本：成员省显示的是锚点值，这是设计）")
    for g in strict.GROUPS:
        print(
            f"    {LABELS[g]:<4} 库存 {values.get(f'NE_ec_dsp_stock_{g}', 0):7.3f}"
            f"  价格 {values.get(f'NE_ec_dsp_price_{g}', 0):.3f}"
            f"  进口 {values.get(f'NE_ec_dsp_import_{g}', 0):.3f}"
            f"  出口 {values.get(f'NE_ec_dsp_export_{g}', 0):.3f}"
        )
    print(
        f"    关税 {values.get('NE_ec_tariff', 0):.3f} / 累计 {values.get('NE_ec_cum_tariff', 0):.3f}"
        f"   运费 {values.get('NE_ec_trade_cost', 0):.3f}   域钱包 {values.get('NE_ec_dom_w_lower', 0):.3f}"
    )

    # ---------------- T-0129：货币口径四组（ADR-0112：数量 1:1、货币 ×1000） ----------------
    # 单价 = 基准价 × 指数，一个数两义：既是「货币/单位」，又是「面板货币/面板数量」，
    # 所以「库存 × 单价 = 市值」应当逐位闭合——这里直接把残差打出来，供人一眼判。
    print("市场页 · 金额（面板货币；÷1000 = 真实货币）")
    print(f"    {'组':<4}{'单价':>8}{'库存':>12}{'库存市值':>13}{'进口额':>11}{'出口额':>11}{'实付':>11}{'闭合残差':>11}")
    worst = 0.0
    sampled = 0
    for g in strict.GROUPS:
        stock = values.get(f"NE_ec_dsp_stock_{g}", 0.0)
        unit = values.get(f"NE_ec_dsp_unit_{g}", 0.0)
        sv = values.get(f"NE_ec_dsp_stockval_{g}", 0.0)
        # 旧档没有这批变量时 sv 恒 0——不能把「没数据」印成 0.00% 绿，那会让人以为闭合已验证。
        if sv > 0:
            resid = abs(sv - stock * unit) / sv
            worst = max(worst, resid)
            res_s = f"{resid:>10.2%}"
            sampled += 1
        else:
            res_s = f"{'—':>10}"
        print(
            f"    {LABELS[g]:<4}{unit:>8.3f}{stock:>12.3f}{sv:>13.1f}"
            f"{values.get(f'NE_ec_dsp_imval_{g}', 0.0):>11.1f}"
            f"{values.get(f'NE_ec_dsp_exval_{g}', 0.0):>11.1f}"
            f"{values.get(f'NE_ec_dsp_gpay_{g}', 0.0):>11.1f}"
            f"{res_s}"
        )
    if sampled:
        print(f"    闭合校验：|市值 − 库存×单价| / 市值 最大 {worst:.2%}（判据 ±0.1%，{sampled}/8 组有样本）")
    else:
        print("    闭合校验：本档 8 组市值全为 0 —— T-0129 的变量还没进过这一档，换新跑的档再看")

    print("消费页 · 阶层消费额（买到量 × 单价，面板货币）／本域该组实付")
    for g in strict.GROUPS:
        cells = "  ".join(
            f"{CLASS_LABEL[c]} {values.get(f'NE_ec_dsp_cval_{g}_{c}', 0.0):>10.1f}" for c in POPS)
        print(f"    {LABELS[g]:<4}{cells}   实付 {values.get(f'NE_ec_dsp_gpay_{g}', 0.0):>10.1f}")

    print("控制行（只读，P1b 前无按钮）")
    print(
        f"    方法 {values.get('NE_ec_method2', 0):.0f}（0 单槽 / 1 加工）"
        f"   下期生效 {values.get('NE_ec_method_desired', 0):.0f}"
    )
    print(
        f"    税率 下 {values.get('NE_ec_tax_rate_lower', 0):.3f}"
        f"   中 {values.get('NE_ec_tax_rate_middle', 0):.3f}"
        f"   上 {values.get('NE_ec_tax_rate_upper', 0):.3f}"
    )
    print(
        f"    政策 {values.get('NE_ec_policy', 0):.0f}（0 自由 / 1 均衡 / 2 保护）"
        f"   运费 {values.get('NE_ec_trade_cost', 0):.3f}   关税 {values.get('NE_ec_tariff_rate', 0):.3f}"
    )
    print()


def main() -> int:
    default_dir = Path.home() / "Documents/Paradox Interactive/Europa Universalis IV/save games"
    parser = argparse.ArgumentParser()
    parser.add_argument("save", nargs="?", type=Path, default=default_dir / "autosave.eu4")
    parser.add_argument("--province", type=int, choices=strict.PROVINCES, help="只看某一个省")
    args = parser.parse_args()

    if not args.save.exists():
        print(f"存档不存在：{args.save}")
        return 2

    data = strict.load(args.save)
    print(f"存档 {args.save.name}　日期 {data['date']}　pulse={data['pulse']}")
    print("面板显示可能有 ±0.001 的取整差异；以下为存档中的真实值。\n")

    targets = [args.province] if args.province else list(strict.PROVINCES)
    for pid in targets:
        show(data, pid)

    print("核对要点：")
    print(f"  1. 注册表 {len(strict.PROVINCES)} 省都应能打开、关闭；切省后需重新点击入口。")
    print("  2. 三页签可切换，且市场页的八组数值与上面逐行一致。")
    print("  3. 成员省的市场页显示其锚点的库存与价格，这是设计如此。")
    print("  4. 确认无误后再给 p1a_gate.py 加 --panel-ok。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
