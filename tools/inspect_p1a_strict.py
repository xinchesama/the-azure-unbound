#!/usr/bin/env python3
"""P1a strict ledger inspector: reads two EU4 saves, never launches or modifies the game.

用法：
    python tools/inspect_p1a_strict.py [当前存档] [--base 基线存档] [--tol 0.001]

输出的三本账（商品账 / 财富账 / 贸易账）都以两份存档之差计算，容差 = max(tol, 1% × 该账流量)。
未发生贸易时会明确打印「尚未证明贸易」，不会给出笼统的「健康」结论。
"""
from pathlib import Path
import argparse
import json
import re
import sys
import zipfile

def registry_scope():
    """与生成器共用注册表，避免三域实测仍按四省两域检查。"""
    path = Path(__file__).resolve().parent / "p1a_registry.json"
    if not path.exists():
        return (1816, 2138, 2141, 2144), {1816: 1816, 2138: 1816, 2141: 2141, 2144: 2141}, (1816, 2141)
    data = json.loads(path.read_text(encoding="utf-8"))
    anchor = {}
    anchors = []
    seen = set()
    for domain in data["domains"]:
        a = domain["anchor"]
        members = [a, *[p for p in domain["members"] if p != a]]
        for pid in members:
            if pid in seen:
                continue
            seen.add(pid)
            anchor[pid] = a
        if a not in anchors:
            anchors.append(a)
    return tuple(anchor), anchor, tuple(anchors)


PROVINCES, ANCHOR, ANCHORS = registry_scope()
GROUPS = ("food", "daily", "tool", "clothleather", "drink", "utensil", "treasure", "spice")
POPS = ("lower", "middle", "upper")
# 与 econ_params.TARIFF_RATE 同步。检查器故意不 import 生成器——它是独立复算口径的最后一道保险，
# 一旦共用同一份参数，「参数写错」就查不出来了。
TARIFF_RATE = 0.05
# ADR-0044：商品数量在存档里是千分单位（×1000）；读入时折回旧单位，
# 这样三本账公式、容差、面板核对单都保持原来的口径。dsp_* 已是旧单位，不在折算表里。
SCALE = 1000
QTY_PREFIXES = (
    "NE_ec_stock_", "NE_ec_used_", "NE_ec_import_", "NE_ec_export_", "NE_ec_paid_stock_",
    "NE_ec_unmet_", "NE_ec_out_", "NE_ec_prod_", "NE_ec_market_out_",
    "NE_ec_cum_out_", "NE_ec_cum_import_", "NE_ec_cum_export_", "NE_ec_cum_used_",
    # G-007 / F18：投料量（需要/实得/消耗）与 short 记账同为千分单位；ratio 是比例，不折算。
    "NE_ec_input_need_", "NE_ec_input_got_", "NE_ec_input_used_", "NE_ec_cum_input_used_",
    "NE_ec_short_need_", "NE_ec_short_got_",
    "NE_ec_loss_", "NE_ec_spoil_", "NE_ec_sub_used_",
    "NE_ec_cum_loss_", "NE_ec_cum_spoil_",
    "NE_ec_demand_",
    # ADR-0089：商人库存与买卖也是商品量（千分制），不折算会让商品账差 1000 倍。
    "NE_ec_mer_stock_", "NE_ec_mer_buy_", "NE_ec_mer_sell_", "NE_ec_mer_room_",
    "NE_ec_cum_mer_buy_", "NE_ec_cum_mer_sell_", "NE_ec_cum_mer_loss_",
)


def block_at(text, start):
    brace = text.index("{", start)
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[brace:i + 1]
    raise ValueError("Unclosed save block")


def province_values(block):
    """从**已经切好的**省块里取 NE_ec_ 变量与旗标。

    2026-11-02：旧签名是 province_values(text, pid)，对每个省都在整份 gamestate 上跑一次
    `^\s*-{pid}=\{` 正则，591 省 × 30 MB = 一次检查要 2 分 42 秒，16 域全量对账根本跑不动。
    现在由 load() 一次扫出所有省块的位置再按需切片，实测降到秒级。"""
    if not block:
        return {}, set()
    variables_match = re.search(r"(?m)^\s*variables=\{", block)
    variables = block_at(block, variables_match.start()) if variables_match else ""
    values = {k: float(v) for k, v in re.findall(r"(?m)^\s*(NE_ec_[A-Za-z0-9_]+)=(-?[0-9.]+)\s*$", variables)}
    # ADR-0044：存档里的商品数量是千分单位，读入即折回旧单位，下游账本公式/容差/显示全部沿用旧口径。
    for key in list(values):
        if key.startswith(QTY_PREFIXES) or key in ("NE_ec_input", "NE_ec_out2"):
            values[key] /= SCALE
    flags = set(re.findall(r"(?m)^\s*(NE_ec_[A-Za-z0-9_]+)=[0-9.]+\s*$", block))
    return values, flags


def province_blocks(text):
    """一次扫出 `-<pid>={ ... }` 的块（与 analyze_run.py 同一套切法），避免逐省全文搜索。"""
    heads = [(m.start(), int(m.group(1))) for m in re.finditer(r"(?m)^-(\d+)=\{", text)]
    blocks = {}
    for i, (pos, pid) in enumerate(heads):
        end = heads[i + 1][0] if i + 1 < len(heads) else len(text)
        if pid in PROVINCES:
            blocks[pid] = text[pos:end]
    return blocks


def load(path):
    with zipfile.ZipFile(path) as archive:
        text = archive.read("gamestate").decode("utf-8", errors="replace")
        meta = archive.read("meta").decode("utf-8", errors="replace") if "meta" in archive.namelist() else ""
    # 存档日期优先取 meta（权威）；gamestate 里第一个 date= 可能是某个子块的日期，
    # 早先版本据此报出 1439.10.27 这类错日期。
    meta_date = re.search(r"(?m)^\s*date\s*=\s*\"?([0-9]{4}\.[0-9]{1,2}\.[0-9]{1,2})", meta)
    dates = re.findall(r'\bdate="?([0-9]{4}\.[0-9]{1,2}\.[0-9]{1,2})', text)
    pulses = [float(v) for v in re.findall(r"\bNE_ec_pulse_count=([0-9.]+)", text)]
    blocks = province_blocks(text)
    return {
        "path": path,
        "date": meta_date.group(1) if meta_date else (dates[0] if dates else "未知"),
        # 没有计数器 = 一次年度脉冲都没跑过（新档开局存档），应按 0 处理而不是「未知」。
        "pulse": max(pulses) if pulses else 0.0,
        "provinces": {pid: province_values(blocks.get(pid, "")) for pid in PROVINCES},
    }


def state_of(values, flags, production):
    if "NE_ec_inited" not in flags:
        return "未初始化"
    wealth = sum(values.get(f"NE_ec_w_{c}", 0) for c in POPS)
    spent = sum(values.get(f"NE_ec_spent_{c}", 0) for c in POPS)
    traded = sum(values.get(f"NE_ec_export_{g}", 0) + values.get(f"NE_ec_import_{g}", 0) for g in GROUPS)
    if wealth == 0 and spent == 0:
        return "已初始化但全零"
    if spent == 0:
        return "仅生产" if production > 0 else "已初始化但无流量"
    return "已贸易" if traded > 0.001 else "已消费（未贸易）"


def tol_of(flow, base_tol):
    return max(base_tol, abs(flow) * 0.01)


def goods_entry(cur_v, base_v, g, tol):
    """商品账单项：期末库存 = 期初 + 生产 + 进口 − 出口 − 消费 − 损耗 − 溢出（ADR-0052）。
    旧存档缺 loss/spoil 变量时按 0 处理，不得当成账错。"""
    d_stock = cur_v.get(f"NE_ec_stock_{g}", 0) - base_v.get(f"NE_ec_stock_{g}", 0)
    d_out = cur_v.get(f"NE_ec_cum_out_{g}", 0) - base_v.get(f"NE_ec_cum_out_{g}", 0)
    d_imp = cur_v.get(f"NE_ec_cum_import_{g}", 0) - base_v.get(f"NE_ec_cum_import_{g}", 0)
    d_exp = cur_v.get(f"NE_ec_cum_export_{g}", 0) - base_v.get(f"NE_ec_cum_export_{g}", 0)
    d_used = cur_v.get(f"NE_ec_cum_used_{g}", 0) - base_v.get(f"NE_ec_cum_used_{g}", 0)
    d_loss = cur_v.get(f"NE_ec_cum_loss_{g}", 0) - base_v.get(f"NE_ec_cum_loss_{g}", 0)
    d_spoil = cur_v.get(f"NE_ec_cum_spoil_{g}", 0) - base_v.get(f"NE_ec_cum_spoil_{g}", 0)
    d_seed = cur_v.get(f"NE_ec_cum_seed_{g}", 0) - base_v.get(f"NE_ec_cum_seed_{g}", 0)
    # ADR-0089：商人库存是**第二个商品持有者**。它和域库存分开记，所以商品账要并两边：
    #   商人库存：期末 = 期初 + 买入 − 卖出 − 损耗
    #   域库存  ：期末 = 期初 + 种子 + 产量 + 进口 + 商人卖出 − 出口 − 消费 − 损耗 − 溢出
    # 两式相加，商人卖出与域库存的 +卖出一项抵消，只剩「买入」与「商人损耗」两个新项。
    # 不并这一层，商人的货会表现为「凭空消失」（买走时减了域库存，却没进任何账）。
    d_mstock = cur_v.get(f"NE_ec_mer_stock_{g}", 0) - base_v.get(f"NE_ec_mer_stock_{g}", 0)
    d_mbuy = cur_v.get(f"NE_ec_cum_mer_buy_{g}", 0) - base_v.get(f"NE_ec_cum_mer_buy_{g}", 0)
    d_mloss = cur_v.get(f"NE_ec_cum_mer_loss_{g}", 0) - base_v.get(f"NE_ec_cum_mer_loss_{g}", 0)
    # G-007 / F18：投料消耗是域库存的**第四条出口**（域内加工吃掉中间品）。不单列，整笔会表现为
    # 「货凭空消失」。旧档没有该变量时按 0 处理，不得当成账错。
    d_input = cur_v.get(f"NE_ec_cum_input_used_{g}", 0) - base_v.get(f"NE_ec_cum_input_used_{g}", 0)
    # ADR-0060 的开局半仓库存：它是**一次性注入**，不是产量，也不会进 cum_out。
    # 不把它单列，跨过种子年的对账会整笔当成「凭空多出来的货」。
    #
    # T-103（2026-11-04）口径切换：本版起买方 `cum_import` **已含商人买入**（商人腿在
    # `NE_ec_transfer_one` 的买方 PREV 块里补记 import），再加 d_mbuy 就是同一批货算两次。
    # 判据用 `mer_import_<g>` 是否存在：老档没有这个变量，仍按「import 不含商人 + 单列买入」
    # 的旧口径对账，否则所有历史存档会一起报红（状态卡 §3 那三份档都还是旧口径）。
    merchant_in_import = f"NE_ec_mer_import_{g}" in cur_v
    expected = d_seed + d_out + d_imp - d_exp - d_used - d_loss - d_spoil - d_mloss - d_input
    if not merchant_in_import:
        expected += d_mbuy
    residual = (d_stock + d_mstock) - expected
    limit = tol_of(expected, tol)
    return {"group": g, "delta_stock": round(d_stock + d_mstock, 6), "expected": round(expected, 6),
            "residual": round(residual, 6), "limit": limit, "ok": abs(residual) <= limit,
            "loss": round(d_loss, 6), "spoil": round(d_spoil, 6)}


def wealth_entry(cur_v, base_v, cls, tol):
    """财富账单项：Δ财富 = Δ要素收入 − Δ消费 − Δ阶层税 − Δ进口付款 + Δ税回流（ADR-0051 / 0053）。"""
    d_w = cur_v.get(f"NE_ec_w_{cls}", 0) - base_v.get(f"NE_ec_w_{cls}", 0)
    d_gain = cur_v.get(f"NE_ec_cum_gain_{cls}", 0) - base_v.get(f"NE_ec_cum_gain_{cls}", 0)
    d_spent = cur_v.get(f"NE_ec_cum_spent_{cls}", 0) - base_v.get(f"NE_ec_cum_spent_{cls}", 0)
    d_tax = cur_v.get(f"NE_ec_cum_tax_{cls}", 0) - base_v.get(f"NE_ec_cum_tax_{cls}", 0)
    d_pay = cur_v.get(f"NE_ec_cum_pay_{cls}", 0) - base_v.get(f"NE_ec_cum_pay_{cls}", 0)
    d_transfer = cur_v.get(f"NE_ec_cum_transfer_{cls}", 0) - base_v.get(f"NE_ec_cum_transfer_{cls}", 0)
    # 2026-11-02：人口从 0 变成非 0 的省会一次性注资（NE_ec_seed_wealth），必须单列，
    # 否则四本账把它当成「凭空造钱」。实测 8 个省每省残差恒 0.170 = 注资额。
    d_seed_w = cur_v.get(f"NE_ec_cum_seed_w_{cls}", 0) - base_v.get(f"NE_ec_cum_seed_w_{cls}", 0)
    expected = d_seed_w + d_gain - d_spent - d_tax - d_pay + d_transfer
    residual = d_w - expected
    limit = tol_of(expected, tol)
    return {"class": cls, "delta_wealth": round(d_w, 6), "expected": round(expected, 6),
            "residual": round(residual, 6), "limit": limit, "ok": abs(residual) <= limit}


def import_delta(cur, base, g):
    """某组「进口增量」（锚点口径，两组存档做差）。

    T-103（2026-11-04）：商人买入现在记进买方的 `cum_import`，所以这里**只**读 cum_import；
    老档（没有 `mer_import_<g>`）仍要把 `cum_mer_buy` 加回来，否则会算出「进口少了商人那一截」。
    两处贸易账（主报告 + 逐组打印）共用这一个函数，避免口径分叉。
    """
    merchant_in_import = all(f"NE_ec_mer_import_{g}" in cur["provinces"][a][0] for a in ANCHORS)
    total = 0.0
    for a in ANCHORS:
        cur_v = cur["provinces"][a][0]
        base_v = base["provinces"][a][0]
        total += cur_v.get(f"NE_ec_cum_import_{g}", 0) - base_v.get(f"NE_ec_cum_import_{g}", 0)
        if not merchant_in_import:
            total += cur_v.get(f"NE_ec_cum_mer_buy_{g}", 0) - base_v.get(f"NE_ec_cum_mer_buy_{g}", 0)
    return total


def trade_entry(d_imp, d_exp, tol):
    """贸易账单项：某组进口量应等于出口量。"""
    residual = d_imp - d_exp
    limit = tol_of(d_exp, tol)
    return {"delta_import": round(d_imp, 6), "delta_export": round(d_exp, 6),
            "residual": round(residual, 6), "limit": limit, "ok": abs(residual) <= limit}


def payment_entry(cur, base):
    """第五本账（ADR-0077）：进口付款「实收 ≡ 应收」。

    成交时只把名义付款记进锚点的 `NE_ec_cum_pay_nominal`；实际扣款是年末按财富份额一次性
    摊到各省的 `NE_ec_cum_pay_{轨}`。两者必须逐位相等——不等就说明付款在摊派时被截断或夹逼掉了，
    而卖方是按名义付款入账的，差额直接变成「凭空多出来的钱」。

    旧口径（ADR-0074 逐笔摊派）实测 1447→1448：应收 27.560、实收 24.370，差 3.190，
    正好等于那一年的货币守恒 +2.610 加上税回流截断 0.920。
    """
    def nominal(state):
        return sum(state["provinces"][a][0].get("NE_ec_cum_pay_nominal", 0)
                   + state["provinces"][a][0].get("NE_ec_cum_mer_pay_nominal", 0) for a in ANCHORS)

    def tariff(state):
        return sum(state["provinces"][a][0].get("NE_ec_cum_tariff", 0) for a in ANCHORS)

    def paid(state):
        return sum(values.get(f"NE_ec_cum_pay_{c}", 0)
                   for values, _flags in state["provinces"].values() for c in POPS)

    d_paid = paid(cur) - paid(base)
    if any("NE_ec_cum_pay_nominal" in cur["provinces"][a][0] for a in ANCHORS):
        d_nominal = nominal(cur) - nominal(base)
        source = "cum_pay_nominal"
    else:
        # ADR-0077 之前的存档没有名义付款累加器，只能用「关税 ÷ 税率」倒推应收额。
        # 逐笔截断会让它偏 0.02 量级，但仍足以把「少收 12%」这种量级抓出来。
        d_nominal = (tariff(cur) - tariff(base)) / TARIFF_RATE
        source = "tariff/税率（旧档倒推）"
    residual = d_paid - d_nominal
    # 余数法下锚点吃「该轨应付 − Σ该轨成员」，所以理论上逐位相等。实测还剩 0.3% 的尾巴，
    # 来源已定位：成员逐省截断（每省每轨 ≤0.001）产生的零头全压给锚点，而锚点恰好是
    # 「上层财富只有 0.2」的那种穷省，夹到自身财富就吃不下（1446→1447 hangzhou 上层差 0.024）。
    # 这不是漏账，是分摊截断的物理下限，所以判据按「流量的 0.5%」给，域级定点误差做地板。
    # 参考：ADR-0074 逐笔摊派时这个差是 12%（3.19 / 27.56），远在判据之外，照样抓得到。
    limit = max(0.005 * abs(d_nominal), 0.001 * len(ANCHORS) * len(POPS))
    return {"nominal": round(d_nominal, 6), "paid": round(d_paid, 6), "source": source,
            "residual": round(residual, 6), "limit": round(limit, 6),
            "ok": abs(residual) <= limit}


def tax_gap_entry(cur, base):
    """税回流缺口：ΣΔ阶层税 − ΣΔ税回流。ADR-0077 之后应为 0（上层吃余数）。"""
    def pair(state):
        tax = sum(values.get(f"NE_ec_cum_tax_{c}", 0) for values, _ in state["provinces"].values() for c in POPS)
        ret = sum(values.get(f"NE_ec_cum_transfer_{c}", 0) for values, _ in state["provinces"].values() for c in POPS)
        return tax, ret

    t1, r1 = pair(cur)
    t0, r0 = pair(base)
    gap = (t1 - t0) - (r1 - r0)
    limit = 0.001 * len(PROVINCES) * len(POPS)
    return {"tax": round(t1 - t0, 6), "refund": round(r1 - r0, 6), "gap": round(gap, 6),
            "limit": round(limit, 6), "ok": abs(gap) <= limit}


def money_entry(cur, base, tol, pay_residual=0.0, tax_gap=0.0):
    """第四本账：货币守恒。消费/税/税回流都是域内转账，只有关税真正离开系统，
    因此 `ΣΔ财富 + Δ关税 = 0`。这是唯一能抓「凭空造钱」的账。

    ADR-0077 改判据：三位定点下 591 省无法逐位相等，理论截断下限
    = 0.0005 × 省数 × 组数 × 2（收入分摊 + 付款分摊），沿用会把「真漏」和「截断」混成一团。
    所以分两道门：
      ① 残差 ≤ 截断下限（上面那个公式）——量级上「像不像截断」；
      ② 扣掉可解释项（付款实收差、税回流缺口）后的**未解释残差** ≈ 0——这才是「有没有漏」。
    只有①没有②，等于放宽到看不见；只有②没有①，会把正常截断报成 FAIL。
    """
    def total(state):
        return sum(sum(values.get(f"NE_ec_w_{c}", 0) for c in POPS)
                   for values, _flags in state["provinces"].values())

    def seeded(state):
        return sum(sum(values.get(f"NE_ec_cum_seed_w_{c}", 0) for c in POPS)
                   for values, _flags in state["provinces"].values())

    d_wealth = total(cur) - total(base)
    d_seed = seeded(cur) - seeded(base)      # 新增人口的注资不算造钱
    d_tariff = sum(
        cur["provinces"][a][0].get("NE_ec_cum_tariff", 0) - base["provinces"][a][0].get("NE_ec_cum_tariff", 0)
        for a in ANCHORS
    )
    residual = d_wealth - d_seed + d_tariff
    # 符号：欠付 X 会让残差 +X（pay_residual = 实收 − 应收 = −X）；税回流少还会残差 −(税−回流)。
    explained = -pay_residual - tax_gap
    unexplained = residual - explained
    floor = 0.0005 * len(PROVINCES) * len(GROUPS) * 2
    limit = max(tol, floor)
    tight = max(tol, 0.001 * len(PROVINCES))
    return {"delta_wealth": round(d_wealth, 6), "delta_seed": round(d_seed, 6), "delta_tariff": round(d_tariff, 6),
            "residual": round(residual, 6), "explained": round(explained, 6),
            "unexplained": round(unexplained, 6), "limit": round(limit, 6), "tight": round(tight, 6),
            "ok": abs(residual) <= limit and abs(unexplained) <= tight}


def income_denom_entry(cur):
    """G-009：逐格收入份额不变式——成员+锚点分到的收入不得超过该域该组销售额。

    分子 `prod` 不随投料比例缩；分母 `x_mout` 若也不除回 ratio，短缺域 Σ成员收入 = sales ÷ ratio > sales，
    超出部分被锚点余数夹成 0 → 表现为「凭空造钱」，只有货币账能看见。这里每格直接拦。
    零行为档（无 ratio）与 ratio=1 的格恒成立；修前 0.15 档会在 1041/2526 两格报红。
    """
    rows = []
    for anchor in ANCHORS:
        v = cur["provinces"][anchor][0]
        for g in GROUPS:
            xs = v.get(f"NE_ec_x_sales_{g}", 0.0)
            isum = v.get(f"NE_ec_income_sum_{g}", 0.0)
            anchor_inc = v.get(f"NE_ec_x_income_{g}", 0.0)
            ratio = v.get(f"NE_ec_input_ratio_{g}")
            total_gap = (anchor_inc + isum - xs) if xs > 1e-6 else 0.0
            rows.append({"anchor": anchor, "group": g,
                         "x_sales": round(xs, 6), "income_sum": round(isum, 6),
                         "anchor_income": round(anchor_inc, 6), "total_gap": round(total_gap, 6),
                         "ratio": None if ratio is None else round(ratio, 6),
                         "ok": isum <= xs + 1e-6 and abs(total_gap) <= 0.002})
    return rows


def build_report(cur, base, tol):
    """机读版报告：供多轮存档批量比对，不改变任何判定口径。"""
    report = {
        "date": cur["date"],
        "pulse": cur["pulse"],
        "base_date": base["date"] if base else None,
        "provinces": {},
        "markets": {},
        "violations": [],
        "ledger": {"goods": [], "income_denom": [], "wealth": [], "trade": [], "money": []},
        "failures": [],
        "traded": False,
    }
    for pid in PROVINCES:
        values, flags = cur["provinces"][pid]
        production = sum(values.get(f"NE_ec_prod_{g}", 0) for g in GROUPS)
        report["provinces"][str(pid)] = {
            "state": state_of(values, flags, production),
            "production": round(production, 6),
            "subsistence_wealth": round(values.get("NE_ec_w_subsistence", 0), 6),
            "classes": {
                cls: {
                    "wealth": round(values.get(f"NE_ec_w_{cls}", 0), 6),
                    "spent": round(values.get(f"NE_ec_spent_{cls}", 0), 6),
                    "sol": round(values.get(f"NE_ec_sol_{cls}", 0), 6),
                    "sat_food": round(values.get(f"NE_ec_sat_food_{cls}", 0), 6),
                }
                for cls in POPS
            },
            "goods": {
                g: {
                    "stock": round(values.get(f"NE_ec_stock_{g}", 0), 6),
                    "price": round(values.get(f"NE_ec_price_{g}", 0), 6),
                    "used": round(values.get(f"NE_ec_used_{g}", 0), 6),
                    "import": round(values.get(f"NE_ec_import_{g}", 0), 6),
                    "export": round(values.get(f"NE_ec_export_{g}", 0), 6),
                }
                for g in GROUPS
            },
        }
    for anchor in ANCHORS:
        values, _ = cur["provinces"][anchor]
        report["markets"][str(anchor)] = {
            "tariff": round(values.get("NE_ec_tariff", 0), 6),
            "cum_tariff": round(values.get("NE_ec_cum_tariff", 0), 6),
            "trade_cost": round(values.get("NE_ec_trade_cost", 0), 6),
            # ADR-0074：单笔容量已删除，改看域级钱包（授权额度来自全域三轨财富之和）。
            "dom_w": round(sum(values.get(f"NE_ec_dom_w_{c}", 0) for c in POPS), 6),
            "cum_export": {g: round(values.get(f"NE_ec_cum_export_{g}", 0), 6) for g in GROUPS},
        }

    for pid in PROVINCES:
        values, _ = cur["provinces"][pid]
        for cls in POPS:
            if values.get(f"NE_ec_w_{cls}", 0) < -1e-9:
                report["violations"].append(f"{pid}/{cls} 财富为负")
        for g in GROUPS:
            if values.get(f"NE_ec_stock_{g}", 0) < -1e-9:
                report["violations"].append(f"{pid}/{g} 库存为负")
    for anchor in ANCHORS:
        values, _ = cur["provinces"][anchor]
        for g in GROUPS:
            price = values.get(f"NE_ec_price_{g}", 0)
            if not (0.25 - 1e-9 <= price <= 4.0 + 1e-9):
                report["violations"].append(f"{anchor}/{g} 价格越界 {price:.4f}")

    report["traded"] = any(
        cur["provinces"][a][0].get(f"NE_ec_cum_export_{g}", 0) > 0.001 for a in ANCHORS for g in GROUPS
    )

    if base is None:
        report["failures"] = list(report["violations"])
        return report

    for anchor in ANCHORS:
        cur_v = cur["provinces"][anchor][0]
        base_v = base["provinces"][anchor][0]
        for g in GROUPS:
            item = {"anchor": anchor, **goods_entry(cur_v, base_v, g, tol)}
            report["ledger"]["goods"].append(item)
            if not item["ok"]:
                report["failures"].append(f"商品账 {anchor}/{g}: 残差 {item['residual']:.4f} > {item['limit']:.4f}")

    for item in income_denom_entry(cur):
        report["ledger"]["income_denom"].append(item)
        if not item["ok"]:
            report["failures"].append(
                f"收入分母 {item['anchor']}/{item['group']}: Σ成员 {item['income_sum']:.4f} > 销售额 {item['x_sales']:.4f}"
                f"（差额 {item['total_gap']:.4f}，ratio {item['ratio']}）")

    for pid in PROVINCES:
        cur_v = cur["provinces"][pid][0]
        base_v = base["provinces"][pid][0]
        for cls in POPS:
            item = {"province": pid, **wealth_entry(cur_v, base_v, cls, tol)}
            report["ledger"]["wealth"].append(item)
            if not item["ok"]:
                report["failures"].append(f"财富账 {pid}/{cls}: 残差 {item['residual']:.4f} > {item['limit']:.4f}")

    for g in GROUPS:
        d_imp = import_delta(cur, base, g)
        d_exp = sum(cur["provinces"][a][0].get(f"NE_ec_cum_export_{g}", 0) - base["provinces"][a][0].get(f"NE_ec_cum_export_{g}", 0) for a in ANCHORS)
        item = {"group": g, **trade_entry(d_imp, d_exp, tol)}
        report["ledger"]["trade"].append(item)
        if not item["ok"]:
            report["failures"].append(f"贸易账 {g}: 进口 {d_imp:.3f} ≠ 出口 {d_exp:.3f}")

    pay = payment_entry(cur, base)
    report["ledger"]["payment"] = [pay]
    if not pay["ok"]:
        report["failures"].append(f"付款实收≠应收: 应收 {pay['nominal']:.4f} 实收 {pay['paid']:.4f} 差 {pay['residual']:.4f} > {pay['limit']:.4f}")

    gap = tax_gap_entry(cur, base)
    report["ledger"]["tax_refund"] = [gap]
    if not gap["ok"]:
        report["failures"].append(f"税回流缺口: 税 {gap['tax']:.4f} 回流 {gap['refund']:.4f} 缺口 {gap['gap']:.4f} > {gap['limit']:.4f}")

    item = money_entry(cur, base, tol, pay["residual"], gap["gap"])
    report["ledger"]["money"].append(item)
    if not item["ok"]:
        report["failures"].append(
            f"货币守恒: ΣΔ财富 {item['delta_wealth']:.4f} + Δ关税 {item['delta_tariff']:.4f} = {item['residual']:.4f} "
            f"（可解释 {item['explained']:.4f}，未解释 {item['unexplained']:.4f}，上限 {item['limit']:.4f}/{item['tight']:.4f}）")

    report["failures"] = list(report["violations"]) + report["failures"]
    return report


def trend_records(paths):
    """把多份存档压成一条时间序列，供人读或机读。"""
    records = []
    for path in paths:
        if not path.exists():
            records.append({"path": str(path), "error": "not found"})
            continue
        data = load(path)
        wealth = 0.0
        sols = []
        exports = 0.0
        tariffs = 0.0
        states = []
        for pid in PROVINCES:
            values, flags = data["provinces"][pid]
            production = sum(values.get(f"NE_ec_prod_{g}", 0) for g in GROUPS)
            wealth += sum(values.get(f"NE_ec_w_{c}", 0) for c in POPS)
            sols.append(values.get("NE_ec_sol_lower", 0))
            states.append(state_of(values, flags, production))
        for anchor in ANCHORS:
            values, _ = data["provinces"][anchor]
            exports += sum(values.get(f"NE_ec_cum_export_{g}", 0) for g in GROUPS)
            tariffs += values.get("NE_ec_cum_tariff", 0)
        records.append(
            {
                "file": path.name,
                "date": data["date"],
                "pulse": data["pulse"],
                "wealth": round(wealth, 6),
                "mean_sol_lower": round(sum(sols) / len(sols), 6),
                "cum_export": round(exports, 6),
                "cum_tariff": round(tariffs, 6),
                "states": sorted(set(states)),
            }
        )
    return records


def trend_alerts(records):
    """相邻存档比对：只报会让人误判的三类问题，不做统计推断。"""
    alerts = []
    prev = None
    for rec in records:
        if "error" in rec:
            continue
        if prev is not None:
            # 累计量必须单调不减，倒退说明变量被重置或迁移逻辑写坏
            if rec["cum_export"] + 1e-9 < prev["cum_export"]:
                alerts.append(f"{prev['date']} → {rec['date']} 累计出口倒退（{prev['cum_export']:.3f} → {rec['cum_export']:.3f}）")
            if rec["cum_tariff"] + 1e-9 < prev["cum_tariff"]:
                alerts.append(f"{prev['date']} → {rec['date']} 累计关税倒退（{prev['cum_tariff']:.3f} → {rec['cum_tariff']:.3f}）")
            # 财富腰斩：可能是破产，也可能是补种/覆写 bug，必须人看一眼
            if prev["wealth"] > 0.01 and rec["wealth"] < prev["wealth"] * 0.5:
                alerts.append(f"{prev['date']} → {rec['date']} 总财富腰斩（{prev['wealth']:.3f} → {rec['wealth']:.3f}）")
            if prev["pulse"] is not None and rec["pulse"] is not None and rec["pulse"] <= prev["pulse"]:
                alerts.append(f"{prev['date']} → {rec['date']} pulse 未增长（{prev['pulse']} → {rec['pulse']}），该存档可能没跨年")
        prev = rec
    return alerts


def multi(paths, tol=1e-3, as_json=False):
    """多基线两两对账。

    为什么不能只比首尾：某一年多记了、下一年又少记了，首尾相减恰好抵消，
    中间的错会被平滑掉。逐对比较让每个区间都必须自洽。
    """
    loaded = []
    for path in paths:
        if not path.exists():
            print(f"{path.name}: 不存在")
            return 2
        loaded.append(load(path))

    rows = []
    for i in range(len(loaded)):
        for j in range(i + 1, len(loaded)):
            report = build_report(loaded[j], loaded[i], tol)
            counts = {"goods": 0, "wealth": 0, "trade": 0}
            for key, prefix in (("goods", "商品账"), ("wealth", "财富账"), ("trade", "贸易账")):
                counts[key] = sum(1 for item in report["ledger"][key] if not item["ok"])
            delta = None if (loaded[i]["pulse"] is None or loaded[j]["pulse"] is None) else loaded[j]["pulse"] - loaded[i]["pulse"]
            # pulse 缺失或不增长，说明这两份存档不是同一局的前后关系，对账没有意义
            suspect = delta is None or delta <= 0
            rows.append(
                {
                    "from": loaded[i]["date"],
                    "to": loaded[j]["date"],
                    "pulse_delta": delta,
                    "suspect": suspect,
                    "violations": len(report["violations"]),
                    "goods_fail": counts["goods"],
                    "wealth_fail": counts["wealth"],
                    "trade_fail": counts["trade"],
                    "ok": (not report["failures"]) and not suspect,
                }
            )

    if as_json:
        print(json.dumps(rows, ensure_ascii=False, indent=2))
        return 0 if all(r["ok"] for r in rows) else 1

    print("区间                         pulse 增量 | 硬约束 | 商品 财富 贸易 | 结论")
    for r in rows:
        print(
            f"{r['from']} → {r['to']:<11} {str(r['pulse_delta']):>5} | {r['violations']:>6} |"
            f" {r['goods_fail']:>4} {r['wealth_fail']:>4} {r['trade_fail']:>4} |"
            f" {'区间可疑' if r['suspect'] else ('ok' if r['ok'] else 'FAIL')}"
        )
    bad = [r for r in rows if not r["ok"]]
    suspect = [r for r in rows if r["suspect"]]
    print()
    if suspect:
        print(f"提示：{len(suspect)} 个区间的 pulse 缺失或不增长，可能不是同一局的前后存档，对账结果无意义。")
    if bad:
        print(f"{len(bad)}/{len(rows)} 个区间未通过——逐对比较能暴露首尾相减抵消掉的中间错误。")
        return 1
    print(f"全部 {len(rows)} 个区间在容差内。")
    return 0


def trend(paths, as_json=False):
    """多存档趋势：人读表 + 异常扫描；--json 时输出机读序列。"""
    records = trend_records(paths)
    if as_json:
        print(json.dumps(records, ensure_ascii=False, indent=2))
        return 0

    print("日期        pulse | 总财富   下层SoL均值 累计出口 累计关税 | 状态")
    for rec in records:
        if "error" in rec:
            print(f"{rec['path']}: 不存在")
            continue
        print(
            f"{rec['date']:<11} {str(rec['pulse']):>5} | {rec['wealth']:8.3f} {rec['mean_sol_lower']:11.3f}"
            f" {rec['cum_export']:8.3f} {rec['cum_tariff']:8.3f} | {'/'.join(rec['states'])}"
        )

    alerts = trend_alerts(records)
    print("\n== 异常扫描 ==")
    if alerts:
        for item in alerts:
            print("  ALERT " + item)
        return 1
    print("  相邻存档之间无累计倒退、无财富腰斩、pulse 均增长")
    return 0


def main():
    default_dir = Path.home() / "Documents/Paradox Interactive/Europa Universalis IV/save games"
    parser = argparse.ArgumentParser()
    parser.add_argument("save", nargs="?", type=Path, default=default_dir / "autosave.eu4")
    parser.add_argument("--base", type=Path, help="基线存档；给出时才计算三本账差额")
    parser.add_argument("--tol", type=float, default=1e-3)
    parser.add_argument("--json", action="store_true", help="输出机读 JSON，供多轮存档批量比对")
    parser.add_argument("--trend", nargs="+", type=Path, help="按时间顺序给出多个存档，打印趋势表")
    parser.add_argument("--multi", nargs="+", type=Path, help="多基线两两对账（同一局、按时间排序）")
    args = parser.parse_intermixed_args()

    if args.trend:
        return trend(args.trend, args.json)

    if args.multi:
        return multi(args.multi, args.tol, args.json)

    cur = load(args.save)
    base = None
    if args.base:
        if not args.base.exists():
            print(f"基线存档不存在：{args.base}")
            return 2
        base = load(args.base)

    if args.json:
        report = build_report(cur, base, args.tol)
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 1 if report["failures"] else 0

    print(f"当前存档：{args.save.name}　日期 {cur['date']}　NE_ec_pulse_count={cur['pulse']}")
    if base is not None:
        dp = None if (base["pulse"] is None or cur["pulse"] is None) else cur["pulse"] - base["pulse"]
        print(f"基线存档：{args.base.name}　日期 {base['date']}　pulse 增量={dp}")

    print("\n== 省级：三轨财富 / 本期支出 / SoL / 食物满足率 ==")
    for pid in PROVINCES:
        values, flags = cur["provinces"][pid]
        production = sum(values.get(f"NE_ec_prod_{g}", 0) for g in GROUPS)
        parts = []
        for cls in POPS:
            parts.append(
                f"{cls} 财富 {values.get(f'NE_ec_w_{cls}', 0):.3f}"
                f" 支出 {values.get(f'NE_ec_spent_{cls}', 0):.3f}"
                f" SoL {values.get(f'NE_ec_sol_{cls}', 0):.3f}"
                f" 食满足 {values.get(f'NE_ec_sat_food_{cls}', 0):.3f}"
            )
        print(f"{pid} 生产合计 {production:.3f}｜状态：{state_of(values, flags, production)}")
        for line in parts:
            print("    " + line)

    print("\n== 锚点市场：八组库存 / 价格 / 本期消费量 / 进口 / 出口 ==")
    # 坑集 P11：EU4 只在进程启动时加载脚本，进程内重新开局不重读。判据就是本版新写的变量在不在。
    if not any("NE_ec_dom_wt" in cur["provinces"][a][0] for a in ANCHORS):
        print("  !! 警告：这份存档没有 NE_ec_dom_wt —— 它是旧脚本（ADR-0074 之前）跑出来的，")
        print("     不能用来判读贸易改动。请完全退出 EU4 重启后开新局，或用 auto_year_test.py。")
    for anchor in ANCHORS:
        values, _ = cur["provinces"][anchor]
        print(f"{anchor}（锚点）关税累计 {values.get('NE_ec_cum_tariff', 0):.3f}")
        for g in GROUPS:
            print(
                f"    {g:<13} 库存 {values.get(f'NE_ec_stock_{g}', 0):8.3f}"
                f"  价格 {values.get(f'NE_ec_price_{g}', 0):6.3f}"
                f"  消费 {values.get(f'NE_ec_used_{g}', 0):7.3f}"
                f"  进口 {values.get(f'NE_ec_import_{g}', 0):7.3f}"
                f"  出口 {values.get(f'NE_ec_export_{g}', 0):7.3f}"
            )

    print("\n== 硬约束：库存/财富非负、价格在 0.25–4.0（ADR-0059）==")
    violations = []
    for pid in PROVINCES:
        values, _ = cur["provinces"][pid]
        for cls in POPS:
            w = values.get(f"NE_ec_w_{cls}", 0)
            if w < -1e-9:
                violations.append(f"{pid}/{cls} 财富为负 {w:.4f}")
        for g in GROUPS:
            st = values.get(f"NE_ec_stock_{g}", 0)
            if st < -1e-9:
                violations.append(f"{pid}/{g} 库存为负 {st:.4f}")
    for anchor in ANCHORS:
        values, _ = cur["provinces"][anchor]
        for g in GROUPS:
            p = values.get(f"NE_ec_price_{g}", 0)
            if not (0.25 - 1e-9 <= p <= 4.0 + 1e-9):
                violations.append(f"{anchor}/{g} 价格越界 {p:.4f}")
    if violations:
        for item in violations:
            print("  FAIL " + item)
    else:
        print("  全部在界内")

    traded = any(cur["provinces"][a][0].get(f"NE_ec_cum_export_{g}", 0) > 0.001 for a in ANCHORS for g in GROUPS)
    if not traded:
        print("\n贸易：尚未证明贸易（本期没有任何出口记录）")

    if base is None:
        print("\n未提供 --base，无法对平三本账（单份存档只有存量，没有期间流量）。")
        return 1 if violations else 0

    print("\n== 三本账（两份存档之差） ==")
    failures = list(violations)

    print("商品账：Δ库存 = Δ生产 + Δ进口 + Δ商人买入 − Δ出口 − Δ消费 − Δ投料 − Δ损耗 − Δ溢出 − Δ商人损耗")
    for anchor in ANCHORS:
        cur_v = cur["provinces"][anchor][0]
        base_v = base["provinces"][anchor][0]
        for g in GROUPS:
            d_stock = cur_v.get(f"NE_ec_stock_{g}", 0) - base_v.get(f"NE_ec_stock_{g}", 0)
            d_out = cur_v.get(f"NE_ec_cum_out_{g}", 0) - base_v.get(f"NE_ec_cum_out_{g}", 0)
            d_imp = cur_v.get(f"NE_ec_cum_import_{g}", 0) - base_v.get(f"NE_ec_cum_import_{g}", 0)
            d_exp = cur_v.get(f"NE_ec_cum_export_{g}", 0) - base_v.get(f"NE_ec_cum_export_{g}", 0)
            d_used = cur_v.get(f"NE_ec_cum_used_{g}", 0) - base_v.get(f"NE_ec_cum_used_{g}", 0)
            d_loss = cur_v.get(f"NE_ec_cum_loss_{g}", 0) - base_v.get(f"NE_ec_cum_loss_{g}", 0)
            d_spoil = cur_v.get(f"NE_ec_cum_spoil_{g}", 0) - base_v.get(f"NE_ec_cum_spoil_{g}", 0)
            d_seed = cur_v.get(f"NE_ec_cum_seed_{g}", 0) - base_v.get(f"NE_ec_cum_seed_{g}", 0)
            # ADR-0089：商人库存是第二个商品持有者，商品账要并两边（见 goods_entry 的推导）。
            d_mstock = cur_v.get(f"NE_ec_mer_stock_{g}", 0) - base_v.get(f"NE_ec_mer_stock_{g}", 0)
            d_mbuy = cur_v.get(f"NE_ec_cum_mer_buy_{g}", 0) - base_v.get(f"NE_ec_cum_mer_buy_{g}", 0)
            d_mloss = cur_v.get(f"NE_ec_cum_mer_loss_{g}", 0) - base_v.get(f"NE_ec_cum_mer_loss_{g}", 0)
            # G-007 / F18：投料消耗（域内加工吃掉中间品），与 goods_entry 同口径。
            d_input = cur_v.get(f"NE_ec_cum_input_used_{g}", 0) - base_v.get(f"NE_ec_cum_input_used_{g}", 0)
            # T-103：新档 cum_import 已含商人买入，不再加 d_mbuy；老档按旧口径补回。
            expected = d_seed + d_out + d_imp - d_exp - d_used - d_loss - d_spoil - d_mloss - d_input
            if f"NE_ec_mer_import_{g}" not in cur_v:
                expected += d_mbuy
            residual = (d_stock + d_mstock) - expected
            limit = tol_of(expected, args.tol)
            mark = "ok" if abs(residual) <= limit else "FAIL"
            if mark == "FAIL":
                failures.append(f"商品账 {anchor}/{g}: 残差 {residual:.4f} > {limit:.4f}")
            print(f"    {anchor}/{g:<13} Δ库存 {d_stock + d_mstock:8.3f}  预期 {expected:8.3f}  残差 {residual:8.3f}  {mark}")

    print("收入分母：逐格 Σ成员收入 ≤ 域销售额（G-009；短缺缩产时分母必须除回 ratio）")
    _dn = income_denom_entry(cur)
    _dn_bad = [r for r in _dn if not r["ok"]]
    for r in _dn_bad:
        failures.append(f"收入分母 {r['anchor']}/{r['group']}: Σ成员 {r['income_sum']:.4f} > 销售额 {r['x_sales']:.4f}"
                        f"（差额 {r['total_gap']:.4f}，ratio {r['ratio']}）")
        print(f"    {r['anchor']}/{r['group']:<13} Σ成员 {r['income_sum']:8.3f}  Σ销售 {r['x_sales']:8.3f}  "
              f"差额 {r['total_gap']:8.3f}  ratio {r['ratio']}  FAIL")
    print(f"    {len(_dn) - len(_dn_bad)}/{len(_dn)} 格 ok" + (f"，{len(_dn_bad)} 格 FAIL" if _dn_bad else ""))

    print("财富账：Δ财富 = Δ要素收入 − Δ消费支出 − Δ阶层税 − Δ进口付款 + Δ税回流")
    for pid in PROVINCES:
        cur_v = cur["provinces"][pid][0]
        base_v = base["provinces"][pid][0]
        for cls in POPS:
            d_w = cur_v.get(f"NE_ec_w_{cls}", 0) - base_v.get(f"NE_ec_w_{cls}", 0)
            d_gain = cur_v.get(f"NE_ec_cum_gain_{cls}", 0) - base_v.get(f"NE_ec_cum_gain_{cls}", 0)
            d_spent = cur_v.get(f"NE_ec_cum_spent_{cls}", 0) - base_v.get(f"NE_ec_cum_spent_{cls}", 0)
            d_tax = cur_v.get(f"NE_ec_cum_tax_{cls}", 0) - base_v.get(f"NE_ec_cum_tax_{cls}", 0)
            d_pay = cur_v.get(f"NE_ec_cum_pay_{cls}", 0) - base_v.get(f"NE_ec_cum_pay_{cls}", 0)
            d_transfer = cur_v.get(f"NE_ec_cum_transfer_{cls}", 0) - base_v.get(f"NE_ec_cum_transfer_{cls}", 0)
            expected = d_gain - d_spent - d_tax - d_pay + d_transfer
            residual = d_w - expected
            limit = tol_of(expected, args.tol)
            mark = "ok" if abs(residual) <= limit else "FAIL"
            if mark == "FAIL":
                failures.append(f"财富账 {pid}/{cls}: 残差 {residual:.4f} > {limit:.4f}")
            print(f"    {pid}/{cls:<7} Δ财富 {d_w:8.3f}  预期 {expected:8.3f}  残差 {residual:8.3f}  {mark}")

    # 第五本账（ADR-0077）：付款实收 ≡ 应收。它比守恒更早、更准地定位「少收」，
    # 因为卖方是按名义付款入账的——少收多少，就造多少钱。
    print("付款结算：实收 应等于 应收（ADR-0077）")
    pay = payment_entry(cur, base)
    if not pay["ok"]:
        failures.append(f"付款实收≠应收: 应收 {pay['nominal']:.4f} 实收 {pay['paid']:.4f} 差 {pay['residual']:.4f} > {pay['limit']:.4f}")
    print(f"    应收 {pay['nominal']:8.3f}  实收 {pay['paid']:8.3f}  差 {pay['residual']:8.3f}  {'ok' if pay['ok'] else 'FAIL'}")
    gap = tax_gap_entry(cur, base)
    if not gap["ok"]:
        failures.append(f"税回流缺口: 税 {gap['tax']:.4f} 回流 {gap['refund']:.4f} 缺口 {gap['gap']:.4f} > {gap['limit']:.4f}")
    print(f"    税 {gap['tax']:8.3f}  回流 {gap['refund']:8.3f}  缺口 {gap['gap']:8.3f}  {'ok' if gap['ok'] else 'FAIL'}")

    # 第四本账（2026-11-01 新增）：货币守恒。域内消费、税、税回流都是转账，不创造也不销毁钱；
    # 只有关税真正离开系统。因此 ΣΔ财富 应等于 −Δ关税。
    # 这条能抓住「收入的分子分母口径不一致」这类造钱 bug——前三本账都发现不了它们。
    print("货币守恒：ΣΔ财富 应等于 −Δ关税（其余都是域内转账）")
    money = money_entry(cur, base, args.tol, pay["residual"], gap["gap"])
    if not money["ok"]:
        failures.append(
            f"货币守恒: ΣΔ财富 {money['delta_wealth']:.4f} + Δ关税 {money['delta_tariff']:.4f} = {money['residual']:.4f} "
            f"（可解释 {money['explained']:.4f}，未解释 {money['unexplained']:.4f}，上限 {money['limit']:.4f}/{money['tight']:.4f}）")
    print(f"    ΣΔ财富 {money['delta_wealth']:8.3f}  Δ关税 {money['delta_tariff']:8.3f}  残差 {money['residual']:8.3f}  "
          f"（可解释 {money['explained']:7.3f}　未解释 {money['unexplained']:7.3f}）  {'ok' if money['ok'] else 'FAIL'}")

    print("贸易账：每组的出口量应等于进口量（同一批货只走一次）")
    for g in GROUPS:
        d_imp = import_delta(cur, base, g)
        d_exp = sum(cur["provinces"][a][0].get(f"NE_ec_cum_export_{g}", 0) - base["provinces"][a][0].get(f"NE_ec_cum_export_{g}", 0) for a in ANCHORS)
        residual = d_imp - d_exp
        limit = tol_of(d_exp, args.tol)
        mark = "ok" if abs(residual) <= limit else "FAIL"
        if mark == "FAIL":
            failures.append(f"贸易账 {g}: 进口 {d_imp:.3f} ≠ 出口 {d_exp:.3f}")
        print(f"    {g:<13} Δ进口 {d_imp:8.3f}  Δ出口 {d_exp:8.3f}  残差 {residual:8.3f}  {mark}")

    print("\n== 结论 ==")
    if failures:
        print("未通过：")
        for item in failures:
            print("  - " + item)
        return 1
    print("三本账均在容差内。" + ("（本期已有贸易）" if traded else "（但仍尚未证明贸易，不得据此判贸易门通过）"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
