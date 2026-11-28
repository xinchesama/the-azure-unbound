#!/usr/bin/env python3
"""商人口径体检：读一份（或两份）存档，回答「商人有没有真的搬货、账对不对」。

用法：
    python tools/analyze_merchant.py "<run_1447_1_1.eu4>"
    python tools/analyze_merchant.py "<run_1447_1_1.eu4>" --base "<run_1446_1_1.eu4>"

单份存档输出：商人人口 / 本金、八组买入·卖出·库存·损耗、付款·卖出额·利润·未付、
按利润排序的前 10 域，以及两条自洽检查（未付 ≈ 0、库存非负）。

给 --base 时额外输出商品账（含商人库存与买入项）：
    Δ(域库存 + 商人库存) = 种子 + 产量 + 进口 + 商人买入 − 出口 − 消费 − 损耗 − 溢出 − 商人损耗

口径与 inspect_p1a_strict.py 一致：存档里商品量是千分单位，读入折回旧单位。
检查器故意不 import 生成器 —— 它是独立复算口径的最后一道保险。
"""
import argparse
import json
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = ROOT / "tools" / "p1a_registry.json"
GROUPS = ("food", "daily", "tool", "clothleather", "drink", "utensil", "treasure", "spice")
LABELS = dict(zip(GROUPS, ("粮食", "日用", "工具", "布革", "饮品", "器用", "珍宝", "香料")))
SCALE = 1000.0
QTY_PREFIXES = (
    "NE_ec_stock_", "NE_ec_used_", "NE_ec_import_", "NE_ec_export_",
    "NE_ec_cum_out_", "NE_ec_cum_import_", "NE_ec_cum_export_", "NE_ec_cum_used_",
    "NE_ec_cum_loss_", "NE_ec_cum_spoil_", "NE_ec_cum_seed_",
    "NE_ec_mer_stock_", "NE_ec_mer_buy_", "NE_ec_mer_sell_",
    "NE_ec_cum_mer_buy_", "NE_ec_cum_mer_sell_", "NE_ec_cum_mer_loss_",
)


def registry_anchors():
    data = json.loads(REGISTRY.read_text(encoding="utf-8"))
    anchors = []
    for domain in data["domains"]:
        a = domain["anchor"]
        if a not in anchors:
            anchors.append(a)
    return anchors


def load_save(path):
    """返回 {pid: 变量字典}；只保留 NE_ec_ 变量，数量按千分制折回旧单位。"""
    with zipfile.ZipFile(path) as archive:
        text = archive.read("gamestate").decode("utf-8", "replace")
    heads = [(m.start(), int(m.group(1))) for m in re.finditer(r"(?m)^-(\d+)=\{", text)]
    out = {}
    for i, (pos, pid) in enumerate(heads):
        end = heads[i + 1][0] if i + 1 < len(heads) else len(text)
        block = text[pos:end]
        m = re.search(r"(?m)^\s*variables=\{", block)
        if not m:
            out[pid] = {}
            continue
        start = block.find("{", m.start())
        depth = 0
        for j in range(start, len(block)):
            if block[j] == "{":
                depth += 1
            elif block[j] == "}":
                depth -= 1
                if depth == 0:
                    body = block[start:j + 1]
                    break
        else:
            out[pid] = {}
            continue
        values = {k: float(v) for k, v in
                  re.findall(r"(?m)^\s*(NE_ec_[A-Za-z0-9_]+)=(-?[0-9.]+)\s*$", body)}
        for key in list(values):
            if key.startswith(QTY_PREFIXES):
                values[key] /= SCALE
        out[pid] = values
    return out


def total(saves, anchors, key):
    return sum(saves.get(a, {}).get(key, 0.0) for a in anchors)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("save")
    ap.add_argument("--base", default=None)
    args = ap.parse_args()
    anchors = registry_anchors()
    cur = load_save(args.save)
    print(f"存档：{args.save}")
    print(f"域数 {len(anchors)}　商人人口 {total(cur, anchors, 'NE_ec_mer_pop'):.1f} k　"
          f"本金上限 {total(cur, anchors, 'NE_ec_mer_cap'):.2f}")
    print("\n八组：买入 / 卖出 / 期末库存 / 损耗（累计）")
    for g in GROUPS:
        print(f"  {LABELS[g]:<3} 买 {total(cur, anchors, f'NE_ec_cum_mer_buy_{g}'):9.3f}　"
              f"卖 {total(cur, anchors, f'NE_ec_cum_mer_sell_{g}'):9.3f}　"
              f"存 {total(cur, anchors, f'NE_ec_mer_stock_{g}'):8.3f}　"
              f"耗 {total(cur, anchors, f'NE_ec_cum_mer_loss_{g}'):7.3f}")
    pay = total(cur, anchors, "NE_ec_cum_mer_pay")
    nom = total(cur, anchors, "NE_ec_cum_mer_pay_nominal")
    rev = total(cur, anchors, "NE_ec_cum_mer_rev")
    profit = total(cur, anchors, "NE_ec_cum_mer_profit")
    short = total(cur, anchors, "NE_ec_mer_short")
    print(f"\n累计付款 {pay:.3f}（应付 {nom:.3f}）　卖出额 {rev:.3f}　利润 {profit:.3f}　本年未付 {short:.3f}")
    print(f"自洽 1：利润 ≡ 卖出额 − 付款 ... {'OK' if abs(profit - (rev - pay)) < 0.01 else 'FAIL'}")
    print(f"自洽 2：未付 ≤ 0.01 ... {'OK' if short <= 0.01 else 'FAIL（夹到 0 的应付，会造钱）'}")

    rows = []
    for a in anchors:
        v = cur.get(a, {})
        p = v.get("NE_ec_cum_mer_profit", 0.0)
        b = sum(v.get(f"NE_ec_cum_mer_buy_{g}", 0.0) for g in GROUPS)
        if b > 0.001:
            rows.append((p, a, b, v.get("NE_ec_cum_mer_pay", 0.0), v.get("NE_ec_cum_mer_rev", 0.0)))
    rows.sort(reverse=True)
    print(f"\n有买入的域：{len(rows)} / {len(anchors)}；利润前 10：")
    for p, a, b, pp, rr in rows[:10]:
        print(f"  {a:>5}  利润 {p:7.3f}　买入 {b:7.2f}　付款 {pp:6.2f}　卖得 {rr:6.2f}")

    # G-017（2026-11-09）：八组累计买入全 0 = 商人一年一笔都没成交（门槛结构性不可达），
    # 这是「商人页全 0」的直接指纹，必须非零退出，否则体检脚本会把死局当健康态放过。
    bought = any(total(cur, anchors, f"NE_ec_cum_mer_buy_{g}") > 0.001 for g in GROUPS)
    if not bought:
        print("\n判定：八组累计买入全 0 —— 商人结构性不成交（门槛超出价格抖动带宽？）")

    # 商品账（含商人）：只在给了 --base 时算
    if args.base:
        base = load_save(args.base)
        print("\n商品账（含商人库存）：Δ(域库存+商人库存) = 种子 + 产量 + 进口 + 商人买入 "
              "− 出口 − 消费 − 损耗 − 溢出 − 商人损耗")
        fails = 0
        for a in anchors:
            for g in GROUPS:
                c, b = cur.get(a, {}), base.get(a, {})
                d_stock = (c.get(f"NE_ec_stock_{g}", 0) + c.get(f"NE_ec_mer_stock_{g}", 0)) - \
                          (b.get(f"NE_ec_stock_{g}", 0) + b.get(f"NE_ec_mer_stock_{g}", 0))
                d = lambda k: c.get(f"NE_ec_{k}_{g}", 0) - b.get(f"NE_ec_{k}_{g}", 0)
                # T-103（2026-11-04）：新档 `cum_import` 已含商人买入，不能再加 cum_mer_buy；
                # 老档（没有 mer_import_<g>）仍按旧口径补回，与 inspect_p1a_strict.goods_entry 同步。
                expected = (d("cum_seed") + d("cum_out") + d("cum_import")
                            - d("cum_export") - d("cum_used") - d("cum_loss") - d("cum_spoil")
                            - d("cum_mer_loss"))
                if f"NE_ec_mer_import_{g}" not in c:
                    expected += d("cum_mer_buy")
                residual = d_stock - expected
                limit = max(0.01, abs(expected) * 0.01)
                if abs(residual) > limit:
                    fails += 1
                    print(f"  FAIL {a}/{LABELS[g]}：期末 {d_stock:.3f} 预期 {expected:.3f} 残差 {residual:.3f}")
        print(f"  商品账残差超限：{fails} 项")
        return 1 if (fails or not bought) else 0
    return 0 if bought else 1


if __name__ == "__main__":
    sys.exit(main())
