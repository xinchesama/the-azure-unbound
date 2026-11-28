#!/usr/bin/env python3
"""P1a deterministic two-market ledger prototype. No EU4 process is started."""
from __future__ import annotations

import os
from dataclasses import dataclass, field

# ADR-0056 的档序闸门；设 TIER_GATE=0 可关掉做对照实验（诊断件，不进默认路径）。
TIER_GATE = os.environ.get("TIER_GATE", "1") == "1"
# ADR-0062：阶梯消费。设 LADDER=0 回到旧的「单篮 + 档序闸门」路径，用于同一初始条件下做 A/B。
LADDER = os.environ.get("LADDER", "1") == "1"

from econ_params import (  # 唯一参数源：脚本与离线模型必须共用同一组数字
    GROUPS, TIERS, PRICE, NEEDS,
    TRADE_COST, TARIFF_RATE, TAX_DEFAULT,
    STOCK_CAP_YEARS, LOSS_RATE_PER_YEAR, INIT_STOCK_SHARE,
    PRICE_REF_SHARE, PRICE_TARGET_K, PRICE_SMOOTH, PRICE_HARD_MIN, PRICE_HARD_MAX,
    BASKET_PER_K, K_JOB_PER_DEV, TAX_REFUND_RATE,
    STEP_WEIGHTS, TOP, OVER_CAP,
)

CLASSES = tuple(NEEDS)
TAX = TAX_DEFAULT["lower"]
TARIFF = TARIFF_RATE
FREIGHT = TRADE_COST
# ADR-0074：TRADE_CAPACITY 已删除——成交量只受卖方余量 / 买方缺口 / 现金三重约束。


def clamp(value: float, low: float, high: float) -> float:
    return max(low, min(high, value))


def base_qty(p: "Province", cls: str, g: str) -> float:
    """某省某轨某组的**基础需求**（组量纲）。满足率的分母永远是它，不是阶梯目标。"""
    pop = p.market_lower() if cls == "lower" else p.pop[cls]
    return pop / 1000 * NEEDS[cls][GROUPS.index(g)]


def market_labor(pops: dict[str, float], dev: float) -> float:
    """接入市场的**就业人口**（千人）：先按岗位封顶，再按接入率折算（F17 / ADR-0050）。"""
    employed = min(pops["lower"], dev * K_JOB_PER_DEV)
    # ADR-0071：自给部门已删除，全体人口接入市场。
    return employed


@dataclass
class Province:
    name: str
    good: str
    pop: dict[str, float]
    dev: float = 0.0             # ADR-0046：开发度快照，决定自给容量
    rate: float = 0.012          # ADR-0045：产量系数（单位/千人·年），由 run() 按需求表校准
    wealth: dict[str, float] = field(default_factory=dict)
    subsistence_wealth: float = 0.0
    output: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    sub_used: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    satisfaction: dict[str, dict[str, float]] = field(default_factory=dict)
    bought: dict[str, dict[str, float]] = field(default_factory=dict)   # ADR-0062：本年各组实买量
    step_reached: dict[str, int] = field(default_factory=dict)         # 本年走到第几级台阶（0–4）
    spent: dict[str, float] = field(default_factory=lambda: dict.fromkeys(CLASSES, 0.0))
    wage: float = 0.0
    rent: float = 0.0
    profit: float = 0.0
    employed: float = 0.0
    sol: dict[str, float] = field(default_factory=dict)
    revenue: float = 0.0
    tax: float = 0.0

    @property
    def sub_share(self) -> float:
        """ADR-0071：自给部门已删除，恒为 0（保留属性只为少改调用点）。"""
        return 0.0

    def market_lower(self) -> float:
        """接入市场的下层人口（千人）。"""
        return self.pop["lower"]

    def __post_init__(self) -> None:
        if not self.wealth:
            for cls in CLASSES:
                annual = sum(self.pop[cls] / 1000 * NEEDS[cls][i] * PRICE[g] for i, g in enumerate(GROUPS))
                self.wealth[cls] = annual * 0.5

    def produce(self) -> None:
        self.output = dict.fromkeys(GROUPS, 0.0)
        # F17：产量按**就业人口**算（岗位 = 开发度 × K_JOB），不再按全部下层人口。
        employed = min(self.pop["lower"], self.dev * K_JOB_PER_DEV)
        self.employed = employed
        self.output[self.good] = employed * self.rate
        # ADR-0067：加工槽已删除（原「一省一商品需要第二槽」的理由随 ADR-0043 一起作废）。
        # ADR-0071：全部产量进入市场，不再有自给自食折算。


    def credit(self, amount: float) -> None:
        """ADR-0051 / **ADR-0072**：产值按要素分配——工资 → 市场下层，地租 → 上层，利润 = 剩余 → 中层。
        份额**按省派生**：pop(c) × 篮子额(c) ÷ 合计，不再是全国常数。
        ADR-0053：税只对正毛收入计征，并按人口全额回流（ADR-0072 第八轮改动）。"""
        v = {c: self.pop[c] * BASKET_PER_K[c] for c in ("lower", "middle", "upper")}
        v["lower"] *= max(0.0, 1 - self.sub_share)   # 自给人口不参与市场产值分配
        total = sum(v.values())
        if total > 1e-9:
            wage = amount * v["lower"] / total
            rent = amount * v["upper"] / total
        else:
            wage = rent = 0.0
        profit = amount - wage - rent
        self.wage += wage
        self.rent += rent
        self.profit += profit
        self.wealth["lower"] += wage
        self.wealth["middle"] += profit
        self.wealth["upper"] += rent
        tax = 0.0
        for cls, gross in (("lower", wage), ("middle", profit), ("upper", rent)):
            due = max(0.0, gross) * TAX
            tax += due
            self.wealth[cls] -= due
        self.tax += tax
        # ADR-0072：改为按人口回流（原按消费占比 → 不消费的省分不到，钱凭空消失）。
        total_pop = sum(max(0.0, self.pop[c]) for c in CLASSES)
        if tax > 0:
            if total_pop > 1e-9:
                for cls in CLASSES:
                    self.wealth[cls] += tax * max(0.0, self.pop[cls]) / total_pop * TAX_REFUND_RATE
            else:
                self.wealth["lower"] += tax * TAX_REFUND_RATE
        for cls in CLASSES:
            self.wealth[cls] = max(0.0, self.wealth[cls])


@dataclass
class Market:
    name: str
    provinces: list[Province]
    stock: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    paid_stock: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    price: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 1.0))
    demand: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    unmet: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    sales: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    imports: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    exports: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    consumed: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    opening_stock: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    loss: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    spoil: dict[str, float] = field(default_factory=lambda: dict.fromkeys(GROUPS, 0.0))
    tariff: float = 0.0

    def settle_stock(self) -> None:
        """ADR-0052：先扣损耗，再按容量溢出；两者都是账内流量，不得静默抹除。"""
        for g in GROUPS:
            loss = max(0.0, self.stock[g]) * LOSS_RATE_PER_YEAR[g]
            self.stock[g] -= loss
            cap = self.demand[g] * STOCK_CAP_YEARS
            spoil = max(0.0, self.stock[g] - cap)
            self.stock[g] -= spoil
            self.loss[g] = loss
            self.spoil[g] = spoil

    def aggregate_output(self) -> dict[str, float]:
        return {g: sum(p.output[g] for p in self.provinces) for g in GROUPS}

    def add_production(self) -> None:
        for g, amount in self.aggregate_output().items():
            self.stock[g] += amount

    def wealth_total(self) -> float:
        return sum(sum(p.wealth.values()) for p in self.provinces)

    def refresh_demand(self) -> None:
        """当期总需求，先于消费计算（与脚本 collect_one 的顺序一致）。"""
        for g in GROUPS:
            self.demand[g] = sum(
                (p.market_lower() if cls == "lower" else p.pop[cls]) / 1000 * NEEDS[cls][GROUPS.index(g)]
                for p in self.provinces for cls in CLASSES
            )

    # ---- ADR-0062 / ADR-0063：阶梯消费 ---------------------------------------
    def _price_of(self, g: str) -> float:
        """估算整篮总价用的单价：**取全价**，不用进口已付折扣。
        折扣只降低实际付款（_take 里算），按全价估算是保守的，保证不会透支财富。"""
        return PRICE[g] * self.price[g]

    def _take(self, p: Province, cls: str, g: str, qty: float) -> float:
        """扣库存、付款、记账。返回本次实际付款额。"""
        qty = min(qty, max(0.0, self.stock[g]))
        if qty <= 1e-12:
            return 0.0
        paid = min(qty, max(0.0, self.paid_stock[g]))
        unpaid = qty - paid
        charge = unpaid * PRICE[g] * self.price[g]
        self.stock[g] -= qty
        self.paid_stock[g] -= paid
        p.wealth[cls] -= charge
        p.spent[cls] += charge
        p.bought[cls][g] += qty
        self.sales[g] += charge
        self.consumed[g] += qty
        self.unmet[g] = max(0.0, self.unmet[g] - qty)
        return charge

    def _ladder_quotas(self, stock0: dict[str, float]) -> dict[str, dict[str, float]]:
        """Q13 选乙：库存按「阶梯顶端目标量」分，不按基础需求分。
        分子（各阶层要多少）与分母（各阶层一共要多少）同为顶端目标量——坑集 A10。"""
        quota: dict[str, dict[str, float]] = {cls: {} for cls in CLASSES}
        for g in GROUPS:
            i = GROUPS.index(g)
            want = {cls: sum(base_qty(p, cls, g) * TOP[cls][i] for p in self.provinces) for cls in CLASSES}
            denom = sum(want.values())
            for cls in CLASSES:
                quota[cls][g] = stock0[g] * (want[cls] / denom) if denom > 1e-12 else 0.0
        return quota

    def _ladder(self, p: Province, cls: str, quota: dict[str, float]) -> None:
        """四个台阶依次上。**能不能上台阶只由预算决定**，缺货只缩该组、不阻断台阶——
        否则「布革没货」会让富人连粮都买不到，一套整篮被一个短板锁死。"""
        remaining = p.wealth[cls]
        prev = 0.0
        for level, w in enumerate(STEP_WEIGHTS, start=1):
            inc = {}
            cost = 0.0
            for g in GROUPS:
                q = base_qty(p, cls, g) * TOP[cls][GROUPS.index(g)] * (w - prev)
                inc[g] = q
                # **缺货的组不计入篮价**：库存为 0 的组价格会被 F8 顶到 4.0，若照全价算，
                # 一个没有产地的商品就能把整篮的完成率压到 0，全阶层连粮都买不到——
                # 这正是 ADR-0062「缺货只缩该组、不阻断台阶」要防的那个失败模式。
                # 删掉加工槽之后玩具里没有饮品产地，这个洞第一次暴露出来。
                cost += min(q, max(0.0, self.stock[g])) * self._price_of(g)
            prev = w
            if cost <= 1e-12:
                p.step_reached[cls] = level
                continue
            ratio = min(1.0, remaining / cost)
            if ratio <= 1e-9:
                break
            for g in GROUPS:
                q = inc[g]
                if q <= 1e-12:
                    continue
                take = min(q * ratio, quota[g], self.stock[g])
                quota[g] = max(0.0, quota[g] - take)
                remaining -= self._take(p, cls, g, take)
            complete = ratio >= 1 - 1e-9
            p.step_reached[cls] = level if complete else level - 1
            if not complete:
                break
        p.wealth[cls] = max(0.0, p.wealth[cls])

    def _over(self, p: Province, cls: str) -> None:
        """ADR-0063：四步走完后剩余预算继续买，单组满足率顶到 OVER_CAP（**含粮食**，
        贵族的浪费要看得见）。本阶层顶端为 0 的组不参与——下层不因超额而买奢侈品。"""
        remaining = p.wealth[cls]
        if remaining <= 1e-12 or p.step_reached.get(cls, 0) < len(STEP_WEIGHTS):
            return
        inc = {}
        cost = 0.0
        for g in GROUPS:
            if TOP[cls][GROUPS.index(g)] <= 0:
                continue
            base = base_qty(p, cls, g)
            if base <= 1e-12:
                continue
            q = base * max(0.0, OVER_CAP - p.bought[cls][g] / base)
            if q <= 1e-12:
                continue
            inc[g] = q
            cost += q * self._price_of(g)
        if cost <= 1e-12:
            return
        ratio = min(1.0, remaining / cost)
        for g, q in inc.items():
            ratio = min(ratio, self.stock[g] / q)
        if ratio <= 1e-9:
            return
        for g, q in inc.items():
            self._take(p, cls, g, q * ratio)
        p.wealth[cls] = max(0.0, p.wealth[cls])

    def _consume_legacy(self) -> None:
        """旧路径（单一篮子 + ADR-0056 档序闸门）。只为 A/B 对照保留，产品路径不再使用。"""
        for p in self.provinces:
            for cls in CLASSES:
                remaining = p.wealth[cls]
                for tier in TIERS:
                    for g in tier:
                        desired = base_qty(p, cls, g)
                        quota = self.stock[g] * (desired / self.demand[g]) if self.demand[g] > 1e-9 else 0.0
                        cap = min(desired, quota)
                        bought = min(cap, self.stock[g], remaining / self._price_of(g))
                        paid = min(bought, self.paid_stock[g])
                        unpaid = bought - paid
                        affordable = min(unpaid, remaining / self._price_of(g))
                        bought = paid + affordable
                        self.stock[g] -= bought
                        self.paid_stock[g] -= paid
                        charge = affordable * self._price_of(g)
                        p.wealth[cls] -= charge
                        p.spent[cls] += charge
                        remaining -= charge
                        self.sales[g] += charge
                        self.consumed[g] += bought
                        p.bought[cls][g] += bought
                        self.unmet[g] = max(0.0, self.unmet[g] - bought)
                    if TIER_GATE and any(self.stock[g] > 1e-9 and p.bought[cls][g] < base_qty(p, cls, g) for g in tier):
                        remaining = 0.0
                p.wealth[cls] = max(0.0, p.wealth[cls])
                p.step_reached[cls] = 0

    def consume(self) -> None:
        self.unmet = self.demand.copy()
        for p in self.provinces:
            p.satisfaction = {cls: dict.fromkeys(GROUPS, 0.0) for cls in CLASSES}
            p.bought = {cls: dict.fromkeys(GROUPS, 0.0) for cls in CLASSES}
            p.step_reached = {cls: 0 for cls in CLASSES}
        if LADDER:
            quota = self._ladder_quotas(self.stock.copy())
            # **两个阶段，不是一趟**：先让三轨都走完各自能走的台阶，再允许超额。
            # 否则下层的超额会先把库存吃空，中上层连第一级都上不去（与 Q13 选乙同一个理由）。
            for p in self.provinces:
                for cls in CLASSES:
                    self._ladder(p, cls, quota[cls])
            for p in self.provinces:
                for cls in CLASSES:
                    self._over(p, cls)
        else:
            self._consume_legacy()
        for p in self.provinces:
            for cls in CLASSES:
                for g in GROUPS:
                    base = base_qty(p, cls, g)
                    p.satisfaction[cls][g] = p.bought[cls][g] / base if base > 1e-12 else 1.0
                food = p.satisfaction[cls]["food"]
                life = (p.satisfaction[cls]["daily"] + p.satisfaction[cls]["tool"]) / 2
                comfort = sum(p.satisfaction[cls][g] for g in ("clothleather", "drink", "utensil")) / 3
                luxury = (p.satisfaction[cls]["treasure"] + p.satisfaction[cls]["spice"]) / 2
                p.sol[cls] = 10 * (0.45 * food + 0.30 * life + 0.17 * comfort + 0.08 * luxury)

    def allocate_revenue(self) -> None:
        for p in self.provinces:
            p.revenue = 0.0
            p.tax = 0.0
        for g in GROUPS:
            producers = [p for p in self.provinces if p.output[g] > 0]
            total = sum(p.output[g] for p in producers)
            if not producers or total <= 0:
                continue
            for p in producers:
                income = self.sales[g] * p.output[g] / total
                p.revenue += income
                p.credit(income)

    def update_demand_and_price(self) -> None:
        for g in GROUPS:
            self.demand[g] = sum(
                (p.market_lower() if cls == "lower" else p.pop[cls]) / 1000 * NEEDS[cls][GROUPS.index(g)]
                for p in self.provinces for cls in CLASSES
            )
            sell = self.stock[g]
            # ADR-0059：以「半个容量」为参考库存，价格在此为 1.0；硬钳 0.25–4.0。
            # 旧式用 demand/stock，而容量只有 0.25 年需求，比值恒 ≥4 → 目标价恒被钳死。
            ref = self.demand[g] * STOCK_CAP_YEARS * PRICE_REF_SHARE
            target = (clamp(1 + PRICE_TARGET_K * (ref / sell - 1), PRICE_HARD_MIN, PRICE_HARD_MAX)
                      if sell > 1e-9 else PRICE_HARD_MAX)
            self.price[g] = clamp(self.price[g] * (1 - PRICE_SMOOTH) + target * PRICE_SMOOTH,
                                  PRICE_HARD_MIN, PRICE_HARD_MAX)


def ref_level(market: "Market", g: str) -> float:
    """参考库存 = 年需求 × STOCK_CAP_YEARS × PRICE_REF_SHARE，与 F8 的价格同一个锚（ADR-0059）。"""
    return market.demand[g] * STOCK_CAP_YEARS * PRICE_REF_SHARE


def trade(a: Market, b: Market, freight: float = FREIGHT, tariff: float = TARIFF) -> None:
    """单遍付费双边交换；成交量按「参考库存水位差」，不是 unmet（ADR-0074）。

    旧口径的两个错误：① 缺口用 unmet（= 原始需求 − 实买，而阶梯只要求下层做到顶端，
    于是它恒为需求的 58%–83%）；② 卖方余量取全部库存（等于允许把自家口粮卖光）。
    """
    for g in GROUPS:
        ref_a = ref_level(a, g)
        ref_b = ref_level(b, g)
        gap_a = max(0.0, ref_a - a.stock[g])
        gap_b = max(0.0, ref_b - b.stock[g])
        surplus_a = max(0.0, a.stock[g] - ref_a)
        surplus_b = max(0.0, b.stock[g] - ref_b)
        if a.price[g] + freight < b.price[g] and surplus_a > 1e-9 and gap_b > 1e-9:
            exporter, importer, surplus, gap = a, b, surplus_a, gap_b
        elif b.price[g] + freight < a.price[g] and surplus_b > 1e-9 and gap_a > 1e-9:
            exporter, importer, surplus, gap = b, a, surplus_b, gap_a
        else:
            continue
        # ADR-0074：不再有 TRADE_CAPACITY。三重约束（余量 / 缺口 / 现金）已天然有界。
        amount = min(surplus, gap)
        unit_cost = PRICE[g] * exporter.price[g]
        cost = amount * unit_cost
        wealth = importer.wealth_total()
        if wealth <= 0:
            continue
        amount *= min(1.0, wealth / cost) if cost else 1.0
        cost = amount * unit_cost
        # Importer classes pay immediately in proportion to current wealth.
        for p in importer.provinces:
            for cls in CLASSES:
                share = p.wealth[cls] / wealth if wealth else 0.0
                p.wealth[cls] -= cost * share
        exporter.stock[g] -= amount
        importer.stock[g] += amount
        importer.paid_stock[g] += amount
        exporter.exports[g] += amount
        importer.imports[g] += amount
        fee = cost * tariff
        importer.tariff += fee
        # Revenue net of tariff goes to producers in the exporting market.
        for p in exporter.provinces:
            if p.output[g] > 0:
                share = p.output[g] / max(1e-9, exporter.aggregate_output()[g])
                income = cost * (1 - tariff) * share
                p.revenue += income
                p.credit(income)


def population_feedback(p: Province) -> None:
    for cls, variable in (("lower", "pop_tax"), ("middle", "pop_production"), ("upper", "pop_manpower")):
        del variable  # Names document the EU4 mapping.
        food = p.satisfaction[cls]["food"]
        sol = p.sol[cls]
        if LADDER:
            # ADR-0062：死亡基准改「本阶层顶端粮食目标」，不再对基础需求。
            # 下层顶端是 0.85，若仍按 (1 − 满足率) 罚，最富的下层也每年 −3%、十年 −26%。
            base = TOP[cls][GROUPS.index("food")]
            hunger = max(0.0, base - food)
        else:
            hunger = max(0.0, 1 - food)
        rate = -min(0.10, hunger * 0.20) + clamp((sol - 5) * 0.002, -0.01, 0.01)
        p.pop[cls] = max(1.0, p.pop[cls] * (1 + rate))


def migrate(a: Province, b: Province, cls: str) -> None:
    """同需求域内按 SoL 差迁移：人口流向 SoL 更高的一侧，迁出=迁入。"""
    rate = (b.sol[cls] - a.sol[cls]) * 0.002
    if rate <= 0.001:
        return
    rate = min(rate, 0.01)
    moved = a.pop[cls] * rate
    a.pop[cls] -= moved
    b.pop[cls] += moved


def demand_units(pop: dict[str, float], good: str) -> float:
    """某组人口的年度需求（与脚本同一张 NEEDS 表）。"""
    i = GROUPS.index(good)
    return sum(pop[c] * NEEDS[c][i] for c in CLASSES) / 1000


def ladder_units(pop: dict[str, float], good: str) -> float:
    """ADR-0062：**阶梯期望消费量** = Σ 市场人口 × NEEDS × 本阶层顶端满足率。
    产量按它派生（不是基础需求 × 统一 CONSUME_RATE），八组因此各有各的规模。"""
    i = GROUPS.index(good)
    return sum(pop[c] * NEEDS[c][i] * TOP[c][i] for c in CLASSES) / 1000


def run(years: int = 10, freight: float = FREIGHT, tariff: float = TARIFF, ladder: bool | None = None):
    global LADDER
    if ladder is not None:
        LADDER = ladder
    # ADR-0045：系数逐省校准，使全球供给≈需求；粮食按域分配（顺天域靠武定、开封域靠阜阳）。
    bj = {"lower": 130, "middle": 21, "upper": 6.25}
    wd = {"lower": 54, "middle": 6, "upper": 1}
    xz = {"lower": 54, "middle": 10, "upper": 1}
    fy = {"lower": 40, "middle": 3, "upper": 1}
    def merged(entries):
        """按 ADR-0046 只计市场接入的下层人口。"""
        out = {c: 0.0 for c in CLASSES}
        for pops, _dev in entries:
            for c in CLASSES:
                out[c] += pops[c]
        return out

    allp = merged([(bj, 27), (wd, 7), (xz, 13), (fy, 8)])
    # ADR-0050 / F17：分母必须是**市场就业人口**——产量 = 就业 × 系数 × 接入率，
    # 若仍除以全部下层人口，供给会系统性小于需求（与脚本同一处坑）。
    # ADR-0060：分子再乘 CONSUME_RATE，按「可实现消费」而不是「理想需求」校准。
    # ADR-0062：改为**逐组**反解——分子换成阶梯期望消费量，八组各有各的消费率，
    # 不再一条 0.35 打天下（0.35 会让非粮五组缺货 40%、珍宝香料过剩 4 倍）。
    def _num(pop, g):
        # LADDER=0 是 A/B 对照件，沿用当年那条统一 0.35 的旧口径（产品路径已不用它）。
        return ladder_units(pop, g) if LADDER else demand_units(pop, g) * 0.35

    r_utensil = _num(allp, "utensil") / market_labor(bj, 27)
    r_tool = _num(allp, "tool") / market_labor(xz, 13)
    r_wd = _num(merged([(bj, 27), (wd, 7)]), "food") / market_labor(wd, 7)
    r_fy = _num(merged([(xz, 13), (fy, 8)]), "food") / market_labor(fy, 8)
    beijing = Market("顺天", [Province("顺天", "utensil", bj, dev=27, rate=r_utensil), Province("武定", "food", wd, dev=7, rate=r_wd)])
    kaifeng = Market("开封", [Province("徐州", "tool", xz, dev=13, rate=r_tool), Province("阜阳", "food", fy, dev=8, rate=r_fy)])
    markets = [beijing, kaifeng]
    history = []
    totals = {"export": dict.fromkeys(GROUPS, 0.0), "import": dict.fromkeys(GROUPS, 0.0), "tariff": 0.0}
    for year in range(1, years + 1):
        for market in markets:
            market.sales = dict.fromkeys(GROUPS, 0.0)
            market.imports = dict.fromkeys(GROUPS, 0.0)
            market.exports = dict.fromkeys(GROUPS, 0.0)
            market.consumed = dict.fromkeys(GROUPS, 0.0)
            market.tariff = 0.0
            for p in market.provinces:
                p.produce()
            opening = market.stock.copy()
            market.add_production()
            market.refresh_demand()
            if year == 1:
                # ADR-0060：开局半仓库存，一次性（对应 NE_ec_stock_seeded 闸门）。
                # 没有它库存恒为 0，目标价恒为上界，两个域同价，贸易永远不启动。
                # 必须同时记进期初库存，否则商品账会多出一笔无来源的货。
                for g in GROUPS:
                    seeded = market.demand[g] * STOCK_CAP_YEARS * INIT_STOCK_SHARE
                    market.stock[g] += seeded
                    opening[g] += seeded
            market.opening_stock = opening
        # ADR-0074：贸易移到消费之前。排在消费之后时，本年消费已把三轨钱包花光，
        # 现金夹逼会把成交量压到 0.05 量级（实测 trade_cash 0.000–0.003，而年末财富 1.9–6.0）。
        trade(beijing, kaifeng, freight, tariff)
        for market in markets:
            market.consume()
            market.allocate_revenue()
            market.update_demand_and_price()
        for market in markets:
            # ADR-0052：期末存量结算在贸易之后（与脚本 NE_ec_stock_settle 的位置一致）
            market.settle_stock()
            for p in market.provinces:
                population_feedback(p)
            # 同域迁移：迁出=迁入，域内总人口不变
            before = {cls: sum(p.pop[cls] for p in market.provinces) for cls in CLASSES}
            first, second = market.provinces
            for cls in CLASSES:
                migrate(first, second, cls)
                migrate(second, first, cls)
            for cls in CLASSES:
                after = sum(p.pop[cls] for p in market.provinces)
                assert abs(after - before[cls]) < 1e-9, f"{market.name}/{cls} 迁移不守恒 {after - before[cls]:.9f}"
            assert all(v >= -1e-8 for v in market.stock.values())
            assert all(PRICE_HARD_MIN <= v <= PRICE_HARD_MAX for v in market.price.values())
            assert all(v >= -1e-8 for p in market.provinces for v in p.wealth.values())
            # 商品账：期末库存 = 期初 + 生产 + 进口 − 出口 − 消费 − 损耗 − 溢出
            produced = market.aggregate_output()
            for g in GROUPS:
                expected = (market.opening_stock[g] + produced[g] + market.imports[g]
                            - market.exports[g] - market.consumed[g]
                            - market.loss[g] - market.spoil[g])
                assert abs(market.stock[g] - expected) < 1e-6, f"{market.name}/{g} 商品账残差 {market.stock[g] - expected:.6f}"
        for market in markets:
            for g in GROUPS:
                totals["export"][g] += market.exports[g]
                totals["import"][g] += market.imports[g]
            totals["tariff"] += market.tariff
        cum_bj = sum(m.exports[g] for m in [beijing] for g in GROUPS) + history[-1]["cum_export_beijing"] if history else sum(beijing.exports.values())
        cum_kf = sum(kaifeng.exports.values()) + (history[-1]["cum_export_kaifeng"] if history else 0.0)
        all_provs = [p for m in markets for p in m.provinces]
        popsum = {cls: sum(p.pop[cls] for p in all_provs) for cls in CLASSES}
        history.append({
            "year": year,
            "beijing_wealth": beijing.wealth_total(),
            "kaifeng_wealth": kaifeng.wealth_total(),
            "beijing_food": beijing.stock["food"],
            "kaifeng_food": kaifeng.stock["food"],
            "beijing_utensil_price": beijing.price["utensil"],
            "kaifeng_utensil_price": kaifeng.price["utensil"],
            "utensil_export_beijing": beijing.exports["utensil"],
            "food_export_kaifeng": kaifeng.exports["food"],
            "cum_export_beijing": cum_bj,
            "cum_export_kaifeng": cum_kf,
            # ADR-0062 观察量：阶梯走到的级数、三轨 SoL（人口加权）、产出/消费/溢出
            "step_lower": sum(p.step_reached.get("lower", 0) * p.pop["lower"] for p in all_provs) / max(1e-9, popsum["lower"]),
            "sol_lower": sum(p.sol["lower"] * p.pop["lower"] for p in all_provs) / max(1e-9, popsum["lower"]),
            "sol_middle": sum(p.sol["middle"] * p.pop["middle"] for p in all_provs) / max(1e-9, popsum["middle"]),
            "sol_upper": sum(p.sol["upper"] * p.pop["upper"] for p in all_provs) / max(1e-9, popsum["upper"]),
            "out": sum(sum(m.aggregate_output().values()) for m in markets),
            "used": sum(sum(m.consumed.values()) for m in markets),
            "spoil": sum(sum(m.spoil.values()) for m in markets),
        })
    return markets, history, totals


def ladder_selftest() -> None:
    """ADR-0062/0063 的公式级自检：库存充足、只有预算在变，验「台阶是钱买出来的」。
    四省玩具里五个组没有产地，测不出阶梯的形状；这个用例把库存拉满，单独验规则。"""
    pops = {"lower": 100.0, "middle": 10.0, "upper": 2.0}
    rows = []
    for budget in (0.05, 0.2, 0.5, 1.0, 3.0, 50.0):
        p = Province("阶梯", "food", dict(pops), dev=10, rate=0.0)
        m = Market("阶梯", [p])
        for g in GROUPS:
            m.stock[g] = 100.0
            m.paid_stock[g] = 0.0
        m.refresh_demand()
        p.bought = {cls: dict.fromkeys(GROUPS, 0.0) for cls in CLASSES}
        p.step_reached = {cls: 0 for cls in CLASSES}
        p.wealth = {"lower": budget, "middle": budget, "upper": budget}
        quota = m._ladder_quotas(m.stock.copy())
        m._ladder(p, "lower", quota["lower"])
        before = dict(p.bought["lower"])
        m._over(p, "lower")
        sat = {g: p.bought["lower"][g] / base_qty(p, "lower", g) for g in GROUPS}
        life = (sat["daily"] + sat["tool"]) / 2
        comfort = sum(sat[g] for g in ("clothleather", "drink", "utensil")) / 3
        luxury = (sat["treasure"] + sat["spice"]) / 2
        # ADR-0062 的核心不变式：库存充足时，后档满足率永远不高于前档（闸门的替代品）。
        assert sat["food"] + 1e-9 >= life >= comfort - 1e-9 >= luxury - 1e-9, \
            f"档间序被打乱 budget={budget}: 食{sat['food']:.3f} 生{life:.3f} 适{comfort:.3f} 奢{luxury:.3f}"
        rows.append((budget, p.step_reached["lower"], sat["food"], sat["daily"], sat["treasure"],
                     p.bought["lower"]["food"] - before["food"]))
    print("预算 | 走到第几级 | 食满足 | 生满足 | 奢满足 | 超额买粮")
    for b, step, f, l, t, over in rows:
        print(f"{b:5.2f} | {step:^10d} | {f:6.3f} | {l:6.3f} | {t:6.3f} | {over:6.3f}")

    steps = [r[1] for r in rows]
    assert steps == sorted(steps), f"钱越多台阶反而越低：{steps}"
    assert steps[-1] == len(STEP_WEIGHTS), f"预算 50 也走不完阶梯：{steps[-1]}"
    # 满预算时八组都该顶到 OVER_CAP，包括粮食（Q11：让贵族的浪费看得见）。
    last = rows[-1]
    assert abs(last[2] - OVER_CAP) < 1e-6, f"粮食没顶到 {OVER_CAP}：{last[2]:.4f}"
    assert abs(last[3] - OVER_CAP) < 1e-6, f"日用没顶到 {OVER_CAP}：{last[3]:.4f}"
    # 下层顶端为 0 的组不参与超额：奢侈品满足率必须仍是 0。
    assert last[4] == 0.0, f"下层超额买了奢侈品：{last[4]:.4f}"
    # 台阶之间必须严格递增（少给钱就该少买）。
    for a, b in zip(rows, rows[1:]):
        assert b[2] >= a[2] - 1e-9, f"预算增加但粮食买得更少：{a} → {b}"
    print("PASS: 阶梯单调、满预算顶到 2.0、下层不因超额买奢侈品")


def _report(tag: str, markets, rows) -> None:
    out = sum(r["out"] for r in rows)
    used = sum(r["used"] for r in rows)
    spoil = sum(r["spoil"] for r in rows)
    last = rows[-1]
    print(f"[{tag}] 十年产出 {out:7.2f}  消费 {used:7.2f}（{used / max(out, 1e-9):5.0%}）"
          f"  溢出 {spoil:6.2f}（{spoil / max(out, 1e-9):5.0%}）")
    print(f"          末年末：下层走到第 {last['step_lower']:.2f} 级 / 4"
          f"  SoL 下 {last['sol_lower']:.2f} · 中 {last['sol_middle']:.2f} · 上 {last['sol_upper']:.2f}"
          f"  域财富 {last['beijing_wealth']:.3f} / {last['kaifeng_wealth']:.3f}")
    print(f"          价格 器用 {last['beijing_utensil_price']:.2f}/{last['kaifeng_utensil_price']:.2f}"
          f"  粮库存 {last['beijing_food']:.2f}/{last['kaifeng_food']:.2f}"
          f"  累计出口 顺天 {last['cum_export_beijing']:.3f} 开封 {last['cum_export_kaifeng']:.3f}")


if __name__ == "__main__":
    probe = Province("分账探针", "food", {"lower": 100, "middle": 10, "upper": 5}, dev=10, rate=0.01)
    probe_market = Market("分账测试", [probe])
    probe.produce()
    probe_market.sales["food"] = 1.0
    lower_before = probe.wealth["lower"]
    probe_market.allocate_revenue()
    assert probe.sub_share == 0.0, "ADR-0071：自给部门应已删除，自给份额必须恒为 0"
    assert probe.wealth["lower"] > lower_before, "市场下层未获得应得收入"
    print("PASS: 自给部门已删除（sub_share=0），市场下层正常入账")

    ladder_selftest()

    # ADR-0062：同一初始条件下跑两次，看阶梯把结构改成了什么样。
    markets_on, rows_on, _ = run(ladder=True)
    _report("阶梯 LADDER=1", markets_on, rows_on)
    markets_off, rows_off, _ = run(ladder=False)
    _report("旧路径 LADDER=0", markets_off, rows_off)

    for markets, tag in ((markets_on, "阶梯"), (markets_off, "旧路径")):
        for m in markets:
            for p in m.provinces:
                for cls in CLASSES:
                    for g in GROUPS:
                        v = p.satisfaction[cls][g]
                        assert -1e-9 <= v <= OVER_CAP + 1e-6, f"{tag} {m.name}/{p.name}/{cls}/{g} 满足率越界 {v:.4f}"
                    assert all(w >= -1e-9 for w in p.wealth.values())
    # 四省玩具只覆盖粮/器用/工具/饮品四组，日用、布革、珍宝、香料**没有产地**，
    # 所以这里的档间逆序来自「缺货」，不是机制问题（机制的单调性已由 ladder_selftest 验过）。
    worst = 0.0
    for m in markets_on:
        for p in m.provinces:
            for cls in CLASSES:
                s = p.satisfaction[cls]
                pairs = ((s["food"], (s["daily"] + s["tool"]) / 2),
                         ((s["daily"] + s["tool"]) / 2, sum(s[g] for g in ("clothleather", "drink", "utensil")) / 3),
                         (sum(s[g] for g in ("clothleather", "drink", "utensil")) / 3, (s["treasure"] + s["spice"]) / 2))
                for hi, lo in pairs:
                    worst = max(worst, lo - hi)
    print(f"PASS: 满足率上限 {OVER_CAP}；玩具档间最大逆序 {worst:+.4f}（玩具缺 4 个商品产地，非机制证据）")
    assert any(row["utensil_export_beijing"] > 0 for row in rows_on), "阶梯路径下没有器用出口"
    print("PASS: 10-year stock, wealth and price invariants; bilateral trade executed")
