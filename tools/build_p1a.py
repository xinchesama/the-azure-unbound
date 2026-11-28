#!/usr/bin/env python3
"""Build the P1a NE_ec vertical slice. Never starts EU4."""
import json
import os
from pathlib import Path
import json

from gen_registry import GOOD2GROUP

from econ_params import (  # noqa: F401  —— 唯一参数源，见 econ_params.py 头注释
    GROUPS, LABELS, PRICE, NEEDS, POPS, INIT_RATE, INIT_WEALTH_PER_K,
    STEP_WEIGHTS, TOP, TIER_TOP, OVER_CAP, TIER_ORDER, TIER_GROUPS, FOOD_TARGET,
    STOCK_CAP_YEARS, LOSS_RATE_PER_YEAR, INIT_STOCK_SHARE,
    PRICE_REF_SHARE, PRICE_REF_AVG_SHARE, PRICE_TARGET_K, PRICE_SMOOTH, PRICE_HARD_MIN, PRICE_HARD_MAX, PRICE_STOCK_AVG_HALF,
    TRADE_REF_SHARE, TRADE_BUY_SHARE,
    TRADE_COST, TRADE_COST_PER_HOP, TRADE_OFFER_MIN, TRADE_OFFER_MAX, TRADE_OFFER_FLOOR, TRADE_OFFER_SLOPE,
    TARIFF_RATE, NET_RATE,
    POLICIES, POLICY_DEFAULT, POLICY_INDEX,
    MER_POP_SHARE, MER_CAPITAL_SHARE, MER_STOCK_YEARS, MER_LOCAL_CAP_YEARS, MER_MARGIN, MER_PROD_SHARE,
    BASKET_PER_K, K_JOB_PER_DEV, JOB_DEV_CHANNEL,
    POP_BIRTH_MONTH, POP_DEATH_MONTH, POP_HUNGER_K, POP_DEATH_MONTH_MAX, POP_RATE_SCALE,
    POP_SOL_SENS, POP_SOL_SPAN, POP_FLOOR, POP_HUNGER_W, K_LAND_ELASTICITY,
    SOL_GROUP_W, SOL_TARGET,
    SHARE_ADJ_LOWER_M, SHARE_ADJ_LOWER_MAX,
    MIGRATE_MIN_SOL_DELTA, MIGRATE_RATE, MIGRATE_CAP, MIGRATE_ENABLE,
    MIGRATE_POLE_CAP, MIGRATE_POLE_FLOOR,
    TAX_DEFAULT, TAX_RANGE, TAX_REFUND_RATE, TREASURY_SHARE,
    INPUT_RATE, GOOD2MIX,
    SCALE, QTY_EPS, MONEY_EPS,
)

ROOT = Path(__file__).resolve().parents[1]
PROVINCES = (1816, 2138, 2141, 2144)
GOOD = {1816: "utensil", 2138: "food", 2141: "tool", 2144: "food"}
OTHER = {1816: 2138, 2141: 2144}
ANCHOR = {1816: 1816, 2138: 1816, 2141: 2141, 2144: 2141}

# ---- 作用域（ADR-0047）：slice4 四省切片 / beijing100 注册表驱动 ----
SCOPE = "beijing100"
REGISTRY = ROOT / "tools" / "p1a_registry.json"
TRADE_PAIRS = [(1816, 2141), (2141, 1816)]

# ---- ADR-0070 第一步：成员块组化 ----
# 逐省块 `{锚点} = { {省} = { … } }` 换成组作用域 `{锚点} = { hf_trade_node_x = { … } }`，
# 块数从「省数 × 5」降到「域数 × 5」。产出等价性依赖两条已证事实（`NE_ec_collect_member` 同款写法，
# S1-02 用 1448 存档验过：锚点 `market_out_*` = 成员 `prod_*` 之和，三域六值比值全 1.00）：
#   ① 省份组作用域内 `PREV` 指向锚点；② 组作用域内的 `limit` 可按 province_id 排除。
# 置 `NE_EC_LEGACY_PROVINCE_BLOCKS=1` 退回逐省块——不依赖 git 的回退开关。
GROUP_SCOPE = os.environ.get("NE_EC_LEGACY_PROVINCE_BLOCKS") != "1"

if SCOPE != "slice4":
    _reg = json.loads(REGISTRY.read_text(encoding="utf-8"))
    GOOD, ANCHOR, DOMAINS, _info = {}, {}, [], {}
    DOMAIN_NAMES = {}
    DOMAIN_EXCLUDES = {}
    _devmap = {}
    _seen = set()
    for _d in _reg["domains"]:
        _a = _d["anchor"]
        DOMAIN_NAMES[_a] = _d["name"]
        # 同一个省只归属一个域：组作用域里显式排除此前已分配的省，防止重复结算。
        _raw = [_a, *_d["members"]]
        DOMAIN_EXCLUDES[_a] = sorted(_seen.intersection(_raw))
        _mem = [m for m in _d["members"] if m != _a and m not in _seen]
        _seen.add(_a)
        _seen.update(_mem)
        DOMAINS.append((_a, _mem))
        for _p in [_a, *_mem]:
            GOOD[_p] = _d["goods"][str(_p)]
            ANCHOR[_p] = _a
            _info[_p] = _d["pops"][str(_p)]
            _devmap[_p] = _d["dev"].get(str(_p), 0.0)
    PROVINCES = tuple(GOOD)
    OTHER = {_a: _mem[0] for _a, _mem in DOMAINS if _mem}
    _anchors = [a for a, _ in DOMAINS]
    TRADE_PAIRS = [(a, b) for i, a in enumerate(_anchors) for b in _anchors[i + 1:] for (a, b) in ((a, b), (b, a))]
    # S4-09（ADR-0070）：拓扑稀疏化。`tools/gen_topology.py` 按 `00_tradenodes.txt` 的 outgoing
    # 生成「相邻 + 补边保连通」的贸易对。全对在 93 节点是 8,556 有序对 ≈ 137 万行，物理装不进。
    # 只有文件里的节点**全部**落在当前域集合里才启用，否则退回全对（避免拿旧拓扑配新域）。
    TOPOLOGY_SOURCE = "full-mesh"
    # ADR-0118（T-0206）：距离运费。拓扑只有 hop=1 相邻关系、无距离量 → 用**跳数**作代理；
    # 每对的有效运费 = TRADE_COST(每跳) × hops。当前 98 对全 1 跳 → 逐对 hops=1，零行为。
    TRADE_PAIR_HOPS = {}
    _topo = ROOT / "tools" / "trade_topology.json"
    if _topo.exists():
        try:
            _t = json.loads(_topo.read_text(encoding="utf-8"))
            _name2anchor = {d["name"]: d["anchor"] for d in _reg["domains"]}
            _pairs = []
            _hop = int(_t.get("hop") or 1)
            for a, b in _t.get("pairs_undirected", []):
                if a in _name2anchor and b in _name2anchor:
                    _pairs += [(_name2anchor[a], _name2anchor[b]), (_name2anchor[b], _name2anchor[a])]
                    TRADE_PAIR_HOPS[(_name2anchor[a], _name2anchor[b])] = _hop
                    TRADE_PAIR_HOPS[(_name2anchor[b], _name2anchor[a])] = _hop
            if _pairs and len({p for pair in _pairs for p in pair}) == len(_anchors):
                TRADE_PAIRS = _pairs
                TOPOLOGY_SOURCE = f"sparse:{_t.get('hop')}hop/{len(_pairs)//2}对"
        except Exception:
            pass
    # 产量系数按组校准（ADR-0045 / ADR-0050 / **ADR-0060**）：
    # 分子 = 顶端需求（Σ 市场人口 × NEEDS × TOP），分母 = 生产该组的市场就业人口。
    # 2026-11-01（ADR-0060）：改用「可实现消费」而不是「理想需求」。原因：1448 存档三年
    # 产出 173.4、只消费 54.0（31%）、溢出 95.9（55%）——产量是购买力的三倍，全部顶到库存上限后销毁。
    # 收入恒等于销售额（只算卖掉的部分），所以减产不减收入，只是不再生产注定被扔掉的东西；
    # 域间相对差额（顺天粮 1.41 : 开封 0.62）完整保留，贸易的成因还在。
    def _mshare(_p):
        # ADR-0071：自给部门已删除，全体人口接入市场 → 市场份额恒为 1。
        # 这个函数保留只是为了少改调用点，返回 1.0；下次重构可直接删掉。
        return 1.0

    _demand, _topdem, _prodpop = {}, {}, {}
    for _p, _g in GOOD.items():
        # ADR-0058：不可通行省不属于任何域，既不生产也不消费，产量校准里必须一并跳过。
        # 只跳生产不跳需求会让分子的需求多大一截（实测 RATE 全体偏高 3.5%）。
        if _g == "unknown":
            continue
        _pops = _info.get(_p) or {"lower": 0, "middle": 0, "upper": 0}
        _ms = _mshare(_p)

        def _pop_of(_c):
            return _pops.get(_c, 0) * _ms if _c == "lower" else _pops.get(_c, 0)

        for _i, _gg in enumerate(GROUPS):
            _demand[_gg] = _demand.get(_gg, 0.0) + sum(_pop_of(c) * NEEDS[c][_i] for c in POPS) / 1000
            # ADR-0066：产量校准的分子改成**顶端需求**（Σ 市场人口 × NEEDS × TOP），
            # 手填的 CONSUME_RATE 已删除。这样「产量 = 阶梯走完能买走的量」，库存不增不减。
            _topdem[_gg] = _topdem.get(_gg, 0.0) + sum(
                _pop_of(c) * NEEDS[c][_i] * TOP[c][_i] for c in POPS) / 1000
        # ADR-0064 两层生产：生产者分母按层算，不再一律用「市场下层」。
        _emp = min(_pops.get("lower", 0), _devmap.get(_p, 0.0) * K_JOB_PER_DEV)
        _midup = _pops.get("middle", 0.0) + _pops.get("upper", 0.0)
        # 粮：每省的市场下层都产粮；`goods = food` 的省，中上层也产粮（粮省合并，不重复计）。
        _prodpop["food"] = _prodpop.get("food", 0.0) + _emp * _ms + (_midup if _g == "food" else 0.0)
        # 本地产物：只有该组各省的中上层生产，不设岗位上限（ADR-0064 §3）。
        if _g != "food":
            _prodpop[_g] = _prodpop.get(_g, 0.0) + _midup
    RATE = {p: (_topdem.get(g, 0) / _prodpop[g] if _prodpop.get(g, 0) > 1e-9 else 0.0)
            for p, g in GOOD.items()}
else:
    DOMAINS = [(1816, [2138]), (2141, [2144])]
    DOMAIN_NAMES = {1816: "beijing", 2141: "kaifeng"}
    DOMAIN_EXCLUDES = {1816: [], 2141: []}
    RATE = dict(PROD_COEFF)   # 四省切片：直接用标定系数（ADR-0066 之后不再乘消费率）

# ---- G-008 / F16：域内极点（生成期静态选一次，运行期不再比较）----
# 旧实现是 4 省硬编码有序对，闸门 `len(PROVINCES) <= 4` 在 93 域（3,800 省）下恒 False
# → 迁移一次都没跑过。铺全图若按静态有序对是 227,700 行调用（文件闸门 90,000 的 2.5 倍），
# 所以改成「成员 → 本域极点」O(n) 单向：每域选 dev 最大且 goods != unknown 的省作极点，
# 成员只与极点比一次 SoL（3,800 × 3 = 11,400 次/年），生成物最多 93 × 3 = 279 行。
_devmap_all = globals().get("_devmap", {})
POLE = {}      # anchor -> 极点省 ID
NO_POLE = []   # 无合格成员的域（全 unknown / 无主海锚），跳过迁移
for _a, _mem in DOMAINS:
    _cands = [_p for _p in [_a, *_mem] if GOOD.get(_p) != "unknown"]
    if _cands:
        POLE[_a] = max(_cands, key=lambda _p: _devmap_all.get(_p, 0.0))
    else:
        NO_POLE.append(_a)
# G-008 d：极点下限在**运行期**判（`NE_ec_mig_scale_one` 里读极点三轨 pop 求和）。
# 不能在生成期用 registry 人口判：registry 对 4 个极点（2927/880/4632/2537）记的是 0，
# 而 1446 存档里都是 13.25–14.0——生成期一刀会把 amazonas / mississippi / rio_grande /
# chesapeake_bay 四个域错杀（chesapeake 恰是 V1 的 27.38% 超限域）。

GOOD_TOKENS = {g: tuple(token for token, mapped in GOOD2GROUP.items() if mapped == g) for g in GROUPS}
# ADR-0080：按组取生成期系数，作为运行期自校准的**初值**（之后每年按「实需求 ÷ 实产量」修正一次）。
# RATE 以省为键，但值只取决于该省的物产组，所以每组取一个代表省即可。
RATE_BY_GROUP = {}
for _p, _g in GOOD.items():
    if _g in GROUPS and _g not in RATE_BY_GROUP:
        RATE_BY_GROUP[_g] = RATE.get(_p, 0.0)
for _g in GROUPS:
    RATE_BY_GROUP.setdefault(_g, 0.0)
# ADR-0080：用存档实测标定覆盖生成期系数（`tools/calibrate_rate.py` 产出）。
# 生成期系数是从**注册表快照**算的，而游戏里的需求按运行期人口算——实测粮食偏 18%，
# 直接把 13/16 个域的粮仓顶到容量。标定文件把两边对齐；缺文件时退回注册表口径。
RATE_CAL = dict(RATE_BY_GROUP)
_cal_path = ROOT / "tools" / "rate_calibration.json"
if _cal_path.exists():
    try:
        RATE_CAL.update(json.loads(_cal_path.read_text(encoding="utf-8"))["rate"])
    except Exception:
        pass


def domain_group(anchor):
    return f"hf_trade_node_{DOMAIN_NAMES[anchor]}"


def domain_limit(anchor, exclude_anchor=False, extra=""):
    excluded = [anchor] if exclude_anchor else []
    excluded += DOMAIN_EXCLUDES.get(anchor, [])
    if not excluded and not extra:
        return ""
    inner = " ".join(f"NOT = {{ province_id = {p} }}" for p in excluded)
    if extra:
        return "limit = { " + inner + (" " if inner else "") + extra + "} "
    return "limit = { " + inner + " } "


def effect(name, lines):
    return name + " = {\n" + "\n".join("\t" + x for x in lines) + "\n}\n\n"


def setv(var, value):
    return f"set_variable = {{ which = {var} value = {value} }}"


def num(value):
    """EU4 script numbers must be fixed-point, never scientific notation."""
    return f"{value:.8f}".rstrip("0").rstrip(".")


def zeros(prefix, names=GROUPS):
    return [setv(f"{prefix}{g}", 0) for g in names]


# T-114（D-51/D-52 施工订正，2026-11-08）：dsp_* 显示副本只给玩家省与锚点省创建。
# 三处必须一起门控（init / display_one / accumulate）：set_variable 的语义是「不存在则创建」，
# 只门控其中一处，其余两处会把变量建回来 ⇒ 变量数不变（卡面订正 §一/§六实测：display 独家 = 0）。
# 锚点坑（§九）：93 个锚点大多属 AI，按 owner 一刀切会把 AI 锚点清掉、玩家在那些域读到全零
# ⇒ 双谓词：owner = { ai = no } 或 NE_ec_is_anchor 旗（init 时按 93 锚点静态清单置旗）。
DSP_GATE_LIMIT = "OR = { owner = { ai = no } has_province_flag = NE_ec_is_anchor }"


def dsp_gate(lines):
    """把一段 dsp_* 写入包进双谓词门控（T-114）。"""
    return [f"if = {{ limit = {{ {DSP_GATE_LIMIT} }}"] + ["\t" + x for x in lines] + ["}"]


# ADR-0064 / ADR-0067：两层生产。加工槽随 ADR-0043 一起删除——「一省一商品需要第二槽」
# 这个理由在「一省两商品」之后已不成立，留着只会给饮品省 7.5% 的隐形补贴。
# ---- PREV 探针（S1-02，ADR-0047 的未决前提）----
# 锚点写 7，成员先写自己的 1 再读 PREV，据此区分四种可能：
#   read = 7 → PREV 指向锚点（期望值，全部组作用域依赖它）
#   read = 1 → PREV 指向成员自身（等于没跨作用域）
#   read = 3 → PREV 折到国家作用域（与 E4 的旧坑同源）
#   read = 0 或缺失 → 变量根本没读到
# 写入能力另测：成员执行 `PREV = { change NE_ec_probe_writes }`，锚点上的计数应等于成员数。
PROBE_ANCHOR = 7
PROBE_MEMBER = 1
PROBE_COUNTRY = 3

# ADR-0045/0046：产量系数（单位/千人·年）。1816 保持原规模，靠低价走量养顺天的市场人口。
PROD_COEFF = {1816: 0.012, 2138: 0.0356, 2141: 0.0012, 2144: 0.0134}

def prod_reset_effect(name):
    """每省每年一次：清空产量，并算好就业与市场人口口径（与具体物产无关，不必逐组重算）。"""
    # G-006：读者分两支，由 JOB_DEV_CHANNEL 决定。
    #   False（默认）= 岗位仍取下层人口 —— 与 ADR-0104 的暂停态**逐位一致**（零行为）；
    #   True         = 岗位 = dev_snapshot × K_JOB_PER_DEV，先过 F17 三闸才许翻（见 econ_params）。
    # 传感器（dev_snapshot）两条支路都走 bootstrap 的 export_to_variable，与开关无关。
    jobs_lines = ([
        # ADR-0051 / F17：岗位来自开发度，就业 = min(劳动人口, 岗位)，产量按**就业人口**算。
        "set_variable = { which = NE_ec_jobs which = NE_ec_dev_snapshot }",
        f"multiply_variable = {{ which = NE_ec_jobs value = {num(K_JOB_PER_DEV)} }}",
        # 兜底：开发度快照缺失（老档未 bootstrap、或存档里 dev 为 0）时退化为「全部就业」。
        # 否则 jobs=0 → 就业 0 → 整省静默停产，是比缺数据更糟的失败模式（P4 老档自愈要求）。
        f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_jobs value = {num(QTY_EPS)} }} }} }} set_variable = {{ which = NE_ec_jobs which = pop_tax }} }}",
    ] if JOB_DEV_CHANNEL else [
        # 零行为支路：频道关闭时岗位就是下层人口，不读 dev_snapshot、也不留兜底 if。
        "set_variable = { which = NE_ec_jobs which = pop_tax }",
    ])
    lines = (zeros("NE_ec_out_") + zeros("NE_ec_prod_")
             + zeros("NE_ec_market_out_") + jobs_lines + [
        "set_variable = { which = NE_ec_employed which = pop_tax }",
        "if = { limit = { check_variable = { which = NE_ec_employed which = NE_ec_jobs } } set_variable = { which = NE_ec_employed which = NE_ec_jobs } }",
        # 开工率 = 就业率；原料约束（F18）落地前不再另乘一次。
        setv("NE_ec_employment", 0),
        f"if = {{ limit = {{ check_variable = {{ which = pop_tax value = {num(QTY_EPS)} }} }}",
        "\tset_variable = { which = NE_ec_employment which = NE_ec_employed }",
        "\tdivide_variable = { which = NE_ec_employment which = pop_tax }",
        "}",
    ])
    for cls, pop in POPS.items():
        # ADR-0048：pop_* 只存本省真实人口，mpop_* 存「接入市场」口径并用于域聚合。
        # ADR-0071 后全体人口接入市场，两者本省口径相同；mpop 仍保留，因为它在锚点上会累加成域合计。
        lines += [f"set_variable = {{ which = NE_ec_pop_{cls} which = {pop} }}",
                  f"set_variable = {{ which = NE_ec_mpop_{cls} which = {pop} }}"]
    return effect(name, lines)


def produce_food_effect(name):
    """粮 = 下层（市场口径）那一份 + 粮省中上层那一份（ADR-0064 粮省合并，不重复计）。
    $G$ 恒为 food，$R$ = 粮的产量系数（单位/千人·年，已乘千分制 SCALE）。

    全组执行、**不带物产过滤**——每个省的下层都产粮；中上层那份在效果内部按物产判断。"""
    food_filter = "OR = { " + " ".join(f"trade_goods = {t}" for t in GOOD_TOKENS["food"]) + " }"
    lines = [
        # 下层：就业人口 × 系数 × **空闲岗位弹性**（ADR-0091）。
        # 弹性 = 1 + κ × (岗位 − 就业)/岗位：标定点（就业 = 岗位）分毫不动，
        # 但人口掉到岗位一半时产量 = 0.75 满产、人均 ×1.5 —— 这是马尔萨斯回路。
        # 没有它，min(劳动, 岗位) 是硬顶，人口跌破岗位线后产量与人口等比下降，
        # 人均不再改善，人口会卡在岗位线上、饥荒后不回升。
        "set_variable = { which = NE_ec_spare which = NE_ec_jobs }",
        "subtract_variable = { which = NE_ec_spare which = NE_ec_employed }",
        "if = { limit = { check_variable = { which = NE_ec_jobs value = 0.001 } } divide_variable = { which = NE_ec_spare which = NE_ec_jobs } }",
        "else = { set_variable = { which = NE_ec_spare value = 0 } }",
        f"multiply_variable = {{ which = NE_ec_spare value = {num(K_LAND_ELASTICITY)} }}",
        "change_variable = { which = NE_ec_spare value = 1 }",
        "set_variable = { which = NE_ec_out_$G$ which = NE_ec_employed }",
        "multiply_variable = { which = NE_ec_out_$G$ which = NE_ec_spare }",
        "multiply_variable = { which = NE_ec_out_$G$ value = $R$ }",
        "set_variable = { which = NE_ec_prod_$G$ which = NE_ec_out_$G$ }",
        # 中上层：只在粮省产粮，全额进入市场。
        f"if = {{ limit = {{ {food_filter} }}",
        "\tset_variable = { which = NE_ec_midup_out which = pop_production }",
        "\tchange_variable = { which = NE_ec_midup_out which = pop_manpower }",
        # ADR-0098：抽走 5% 去做商人的机会成本。只扣**产量**，需求侧仍按全额人口。
        # 粮省的中上层这一份同样扣；下层那一份（就业 × 弹性）一个字节都不动。
        f"\tmultiply_variable = {{ which = NE_ec_midup_out value = {num(MER_PROD_SHARE)} }}",
        "\tmultiply_variable = { which = NE_ec_midup_out value = $R$ }",
        "\tchange_variable = { which = NE_ec_out_$G$ which = NE_ec_midup_out }",
        "\tchange_variable = { which = NE_ec_prod_$G$ which = NE_ec_midup_out }",
        "}",
        "set_variable = { which = NE_ec_market_out_$G$ which = NE_ec_prod_$G$ }",
    ]
    return effect(name, lines)


def produce_goods_effect(name):
    """本地产物 = 该省中上层人口 × 系数，不设岗位上限（ADR-0064 §3），全额进入市场。
    由调用处按物产过滤后执行，$G$ / $R$ 逐组传入。"""
    lines = [
        "set_variable = { which = NE_ec_out_$G$ which = pop_production }",
        "change_variable = { which = NE_ec_out_$G$ which = pop_manpower }",
        # ADR-0098：本地产物全部由中上层生产，所以这一乘就是「商人抽走 5%」的全部成本。
        f"multiply_variable = {{ which = NE_ec_out_$G$ value = {num(MER_PROD_SHARE)} }}",
        "multiply_variable = { which = NE_ec_out_$G$ value = $R$ }",
        "set_variable = { which = NE_ec_prod_$G$ which = NE_ec_out_$G$ }",
        "set_variable = { which = NE_ec_market_out_$G$ which = NE_ec_prod_$G$ }",
    ]
    return effect(name, lines)


def demand_rate(cls, g):
    """每 1 千人口的需求系数，单位=千分商品单位（ADR-0044：原 /1000 已并入量纲）。"""
    return NEEDS[cls][GROUPS.index(g)]


def prepare_consume(cls):
    lines = []
    for g in GROUPS:
        lines += [
            f"set_variable = {{ which = NE_ec_demand_{cls}_{g} which = {POPS.get(cls, '$POP$')} }}",
            f"multiply_variable = {{ which = NE_ec_demand_{cls}_{g} value = {num(demand_rate(cls, g))} }}",
        ]
    return lines


def _buy_block(cls, g, factor, demand_var):
    """买一篮子里的某一组：按 factor（=档位目标，T-0208 串行；或超额缺口）算出应买量，
    再依次夹「配额 → 库存 → 可负担」，最后记账。

    demand_var 决定分母：阶梯用基础需求，超额用「剩余到 OVER_CAP 的差额」。
    精度纪律（坑集 A12）：所有比例一律**先乘后除**。"""
    price = PRICE[g]
    return [
        f"set_variable = {{ which = NE_ec_want which = {demand_var} }}",
        f"multiply_variable = {{ which = NE_ec_want value = {num(factor)} }}",
        "multiply_variable = { which = NE_ec_want which = NE_ec_ratio }",
        # 配额：库存按「本阶层顶端目标量 ÷ 域基础需求」分（ADR-0063 Q13）。
        # G-026（2026-11-09）：**先除后乘**，不能沿用 A12 的「先乘后除」——那条纪律的前提是
        # 中间量不溢出，而这里 stock × demand 会撞上 EU4 脚本变量的 32 位定点上限
        # 2,147,483.647（2^31/1000）。实测 1821(hangzhou)：27,475.699 × 589.698 = 1.62e7
        # 被夹到 2,147,483.647 ⇒ q2 = 2,147,483.647×0.9÷26,054.726 = 74.180（而不是 559.7），
        # 域内每省都被压到同一个「常量配額」≈74，sat 塌到 0.05–0.30（大域全饿、小域没事）。
        # 现在顺序：q2 = stock × factor ÷ 域需求 × 本省需求 ⇒ 中间量 ≤ stock×factor（~6e4），
        # 结果仍等于 stock×factor×demand/dom_demand，数学上与原式等价。
        # G-028（2026-11-09）：配额分子改用**消费前库存快照** `NE_ec_qstock_{g}`。
        # 域内成员逐省串行消费，`NE_ec_stock_{g}` 在锚点作用域里被前位省边买边扣；
        # 若分子读实时库存，后位省的配额就会被前面吃小（杭州 2145/2149/5269：
        # 同 demand 同预算，sat 却 0.509/0.987/0.464）。下方「want>stock 夹逼」与
        # 「stock -= want」仍必须用**实时** `NE_ec_stock_{g}`——那才是真实扣减。
        f"set_variable = {{ which = NE_ec_q2 which = NE_ec_qstock_{g} }}",
        f"multiply_variable = {{ which = NE_ec_q2 value = {num(factor)} }}",
        f"if = {{ limit = {{ check_variable = {{ which = NE_ec_demand_{g} value = {num(QTY_EPS)} }} }} "
        f"divide_variable = {{ which = NE_ec_q2 which = NE_ec_demand_{g} }} }}",
        f"multiply_variable = {{ which = NE_ec_q2 which = {demand_var} }}",
        "if = { limit = { NOT = { check_variable = { which = NE_ec_q2 which = NE_ec_want } } } "
        "set_variable = { which = NE_ec_want which = NE_ec_q2 } }",
        # 库存
        f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_stock_{g} which = NE_ec_want }} }} }} "
        f"set_variable = {{ which = NE_ec_want which = NE_ec_stock_{g} }} }}",
        # 已付款的进口货不重复收钱（当年进口只入库、次年消费）
        f"set_variable = {{ which = NE_ec_paid which = NE_ec_want }}",
        f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_paid_stock_{g} which = NE_ec_want }} }} }} "
        f"set_variable = {{ which = NE_ec_paid which = NE_ec_paid_stock_{g} }} }}",
        "set_variable = { which = NE_ec_unpaid which = NE_ec_want }",
        "subtract_variable = { which = NE_ec_unpaid which = NE_ec_paid }",
        # 可负担量：预算 × SCALE ÷ (基准价 × 价格指数)，同样先乘后除
        "set_variable = { which = NE_ec_afford which = NE_ec_budget }",
        f"multiply_variable = {{ which = NE_ec_afford value = {SCALE} }}",
        f"divide_variable = {{ which = NE_ec_afford value = {price} }}",
        f"divide_variable = {{ which = NE_ec_afford which = NE_ec_price_{g} }}",
        "if = { limit = { NOT = { check_variable = { which = NE_ec_afford which = NE_ec_unpaid } } } "
        "set_variable = { which = NE_ec_unpaid which = NE_ec_afford } }",
        "set_variable = { which = NE_ec_want which = NE_ec_paid }",
        "change_variable = { which = NE_ec_want which = NE_ec_unpaid }",
        "set_variable = { which = NE_ec_charge which = NE_ec_unpaid }",
        f"multiply_variable = {{ which = NE_ec_charge value = {price} }}",
        f"multiply_variable = {{ which = NE_ec_charge which = NE_ec_price_{g} }}",
        f"divide_variable = {{ which = NE_ec_charge value = {SCALE} }}",
        # T-0129：本域该组实付（当年累计）。`NE_ec_charge` 到这里已是最终付款额（真实货币）。
        # `which = <变量名>` 读的是**当前作用域**里的同名变量，而这两条路径的当前作用域都是锚点：
        # 锚点自己走 consume_anchor 直连；成员走 consume_member 的 `PREV = { …ladder… }`，
        # 阶梯整体在锚点作用域内执行（成员只是把自己的需求/钱包塞进锚点的同名变量）。
        # 所以 gpay 天然是**域级**（含成员）而不是某省自己的——这正是 §4.2 要的。不要改成写成成员变量。
        f"change_variable = {{ which = NE_ec_gpay_{g} which = NE_ec_charge }}",
        "subtract_variable = { which = NE_ec_w which = NE_ec_charge }",
        "subtract_variable = { which = NE_ec_budget which = NE_ec_charge }",
        "if = { limit = { NOT = { check_variable = { which = NE_ec_budget value = 0 } } } set_variable = { which = NE_ec_budget value = 0 } }",
        "if = { limit = { NOT = { check_variable = { which = NE_ec_w value = 0 } } } set_variable = { which = NE_ec_w value = 0 } }",
        f"subtract_variable = {{ which = NE_ec_stock_{g} which = NE_ec_want }}",
        f"change_variable = {{ which = NE_ec_used_{g} which = NE_ec_want }}",
        f"subtract_variable = {{ which = NE_ec_paid_stock_{g} which = NE_ec_paid }}",
        f"change_variable = {{ which = NE_ec_sales_{g} which = NE_ec_charge }}",
        f"subtract_variable = {{ which = NE_ec_unmet_{g} which = NE_ec_want }}",
        f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_unmet_{g} value = 0 }} }} }} set_variable = {{ which = NE_ec_unmet_{g} value = 0 }} }}",
        "change_variable = { which = NE_ec_spent which = NE_ec_charge }",
        f"change_variable = {{ which = NE_ec_buy_{g} which = NE_ec_want }}",
    ]


def _basket_block(cls, factor_of_g):
    """把一个篮子的**总价**算进 NE_ec_basket：Σ 需求 × 系数 × 基准价 × 价格指数 ÷ SCALE。
    factor_of_g 返回该组系数（阶梯 = 顶端 × 步长增量；超额 = OVER_CAP − 顶端）。"""
    lines = ["set_variable = { which = NE_ec_basket value = 0 }"]
    for g in GROUPS:
        f = factor_of_g(g)
        if f <= 1e-12:
            continue
        lines += [
            f"set_variable = {{ which = NE_ec_inc which = NE_ec_demand_{cls}_{g} }}",
            f"multiply_variable = {{ which = NE_ec_inc value = {num(f)} }}",
            f"multiply_variable = {{ which = NE_ec_inc value = {PRICE[g]} }}",
            f"multiply_variable = {{ which = NE_ec_inc which = NE_ec_price_{g} }}",
            f"divide_variable = {{ which = NE_ec_inc value = {SCALE} }}",
            "change_variable = { which = NE_ec_basket which = NE_ec_inc }",
        ]
    return lines


# ADR-0102：消费档位目标 = TIER_TOP 派生、食列覆盖为 FOOD_TARGET（T-0157 建位的参数在此有了读者）。
# TIER_TOP 本身不动：它还供产量校准 RATE = 顶端需求 ÷ 生产者人口（ADR-0066）。
TIER_TARGET = {
    c: {t: (FOOD_TARGET[c] if t == "food" else TIER_TOP[c][t]) for t in TIER_ORDER}
    for c in POPS
}
# 「本档买满」判据（ADR-0102 实现约束 2）：定点除法会把「刚好够」算成 0.999…，
# 用 =1 会永远开不了下一档；0.999 是已裁定值，写死在生成器里（同 over 闸门的 0.85）。
SERIAL_TIER_EPS = 0.999


def ladder_consume(cls):
    """F19（ADR-0102 取代 ADR-0062）：四档**串行**——食 → 生活 → 舒适 → 奢侈，
    本档 ratio ≥ 0.999（买满）才开下一档，否则 break，后档一分钱不花。

    与旧「四步整篮」（ADR-0062）的三处结构差：
    1. 每档只算**本档成本** = Σ min(需求×档位目标, 库存) × 基准价 × 价格指数 ÷ SCALE
       （缺货的组不计入成本，不锁死整档——ADR-0102 实现约束 1；复用整篮累加器 NE_ec_basket）；
    2. 买入系数 = 档位目标 τ 本身（不再是顶端×步长增量），`_buy_block` 的钳（配额/库存/可负担）不变；
    3. 预算边买边扣：NE_ec_budget 就是 budget_left，无第二个预算变量。

    接口（T-0208 钉死）：新增唯一变量 `NE_ec_tier_reached_<cls>`（0–4，走到第几档）；
    `NE_ec_step_<cls>` 沿用旧名写**同一语义**（走满的档数）——`NE_ec_over_<cls>`（T-0118 区，禁改）
    仍按 `step = 4` + `sat_food ≥ 0.85` 开闸，F19 对 F20 零改动。"""
    lines = [f"set_variable = {{ which = NE_ec_buy_{g} value = 0 }}" for g in GROUPS]
    lines += [f"set_variable = {{ which = NE_ec_sat_{g} value = 0 }}" for g in GROUPS]
    lines += [setv(f"NE_ec_step_{cls}", 0), setv(f"NE_ec_tier_reached_{cls}", 0), setv("NE_ec_break", 0)]
    for k, t in enumerate(TIER_ORDER, start=1):
        tau = TIER_TARGET[cls][t]
        block = []
        # 本档成本：Σ min(需求×τ, 库存) × 基准价 × 价格指数 ÷ SCALE（先乘后除，坑集 A12）
        block.append("set_variable = { which = NE_ec_basket value = 0 }")
        for g in TIER_GROUPS[t]:
            if tau <= 1e-12:
                continue
            block += [
                f"set_variable = {{ which = NE_ec_inc which = NE_ec_demand_{cls}_{g} }}",
                f"multiply_variable = {{ which = NE_ec_inc value = {num(tau)} }}",
                # 缺货的组不计入本档成本：min(需求×τ, 库存)
                f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_stock_{g} which = NE_ec_inc }} }} }} "
                f"set_variable = {{ which = NE_ec_inc which = NE_ec_stock_{g} }} }}",
                f"multiply_variable = {{ which = NE_ec_inc value = {PRICE[g]} }}",
                f"multiply_variable = {{ which = NE_ec_inc which = NE_ec_price_{g} }}",
                f"divide_variable = {{ which = NE_ec_inc value = {SCALE} }}",
                "change_variable = { which = NE_ec_basket which = NE_ec_inc }",
            ]
        block += [
            "set_variable = { which = NE_ec_ratio value = 1 }",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_basket value = {num(MONEY_EPS)} }} }}",
            "\tset_variable = { which = NE_ec_ratio which = NE_ec_budget }",
            "\tdivide_variable = { which = NE_ec_ratio which = NE_ec_basket }",
            "\tif = { limit = { check_variable = { which = NE_ec_ratio value = 1 } } set_variable = { which = NE_ec_ratio value = 1 } }",
            "}"]
        for g in TIER_GROUPS[t]:
            if tau <= 1e-12:
                continue
            block += _buy_block(cls, g, tau, f"NE_ec_demand_{cls}_{g}")
        block += [
            "if = { limit = { check_variable = { which = NE_ec_ratio value = 0.999 } }",
            f"\tset_variable = {{ which = NE_ec_step_{cls} value = {k} }}",
            f"\tset_variable = {{ which = NE_ec_tier_reached_{cls} value = {k} }}",
            "}",
            "else = { set_variable = { which = NE_ec_break value = 1 } }",
        ]
        if k == 1:
            lines += block
        else:
            # 上一档没买满（break=1）就不进本档：整段闸死
            lines.append("if = { limit = { NOT = { check_variable = { which = NE_ec_break value = 0.5 } } }")
            lines += ["\t" + x for x in block]
            lines.append("}")
    # 满足率 = 累计买到量 ÷ **基础需求**（不是档位目标，否则「下层只该吃 0.9」会显示成 100%）
    for g in GROUPS:
        lines += [
            f"set_variable = {{ which = NE_ec_sat_{g} value = 0 }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_demand_{cls}_{g} value = {num(QTY_EPS)} }} }}",
            f"\tset_variable = {{ which = NE_ec_sat_{g} which = NE_ec_buy_{g} }}",
            f"\tdivide_variable = {{ which = NE_ec_sat_{g} which = NE_ec_demand_{cls}_{g} }}",
            "}",
        ]
    return lines


def over_consume(cls):
    """F20：走完四步且预算仍有剩余时，继续买同一批商品，单组满足率顶到 OVER_CAP（含粮食）。
    本阶层顶端为 0 的组不参与。用「OVER_CAP − 顶端」当篮子缺口，避免读回上一阶段的量。

    T-0118 两处修（D-09 / ADR-0063 Q11）：
      ① 入口加 `sat_food ≥ 0.85` 闸门——四档走完不等于吃饱，缺粮的年份不许买非必需品；
      ② 缺口算子里**顶端为 0 的组直接给 0**。旧写法 `max(0, OVER_CAP − 0) = 2.0` 会让
         下层拿两倍基础需求去买它本该 0 份额的珍宝/香料（「下层挨饿时买珠宝」的根因）。
    锚点与成员两条路径调的是**同一个效果**（`NE_ec_over_{cls}`），所以闸门一处覆盖两条。"""
    idx = {g: i for i, g in enumerate(GROUPS)}

    def _gap(g):
        top = TOP[cls][idx[g]]
        return 0.0 if top <= 1e-12 else max(0.0, OVER_CAP - top)

    # D-09：0.85 是已裁定的值（F20 原文），不是新参数，所以写死在生成器里。
    GATE_FOOD = 0.90 if cls == "lower" else 0.85   # ADR-0127：0.95 数学不可达，已作废
    lines = [f"if = {{ limit = {{ check_variable = {{ which = NE_ec_step_{cls} value = {len(STEP_WEIGHTS)} }} "
             f"check_variable = {{ which = NE_ec_sat_food value = {num(GATE_FOOD)} }} }}"]
    body = []
    # 超额阶段接着阶梯的已买量算：buy = sat × 基础需求（sat 由事务在这一步之前送回锚点）。
    for g in GROUPS:
        body += [
            f"set_variable = {{ which = NE_ec_buy_{g} which = NE_ec_sat_{g} }}",
            f"multiply_variable = {{ which = NE_ec_buy_{g} which = NE_ec_demand_{cls}_{g} }}",
        ]
    body += _basket_block(cls, _gap)
    body += ["set_variable = { which = NE_ec_ratio value = 1 }",
             f"if = {{ limit = {{ check_variable = {{ which = NE_ec_basket value = {num(MONEY_EPS)} }} }}",
             "\tset_variable = { which = NE_ec_ratio which = NE_ec_budget }",
             "\tdivide_variable = { which = NE_ec_ratio which = NE_ec_basket }",
             "\tif = { limit = { check_variable = { which = NE_ec_ratio value = 1 } } set_variable = { which = NE_ec_ratio value = 1 } }",
             "}"]
    for g in GROUPS:
        gap = _gap(g)
        if gap <= 1e-12:
            continue
        body += _buy_block(cls, g, gap, f"NE_ec_demand_{cls}_{g}")
    for g in GROUPS:
        body += [
            f"set_variable = {{ which = NE_ec_sat_{g} value = 0 }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_demand_{cls}_{g} value = {num(QTY_EPS)} }} }}",
            f"\tset_variable = {{ which = NE_ec_sat_{g} which = NE_ec_buy_{g} }}",
            f"\tdivide_variable = {{ which = NE_ec_sat_{g} which = NE_ec_demand_{cls}_{g} }}",
            "}",
            # G-029（2026-11-09）：超额缺口按 TOP 算（OVER_CAP − TOP），但阶梯入口阈值是
            # TIER_TARGET（下层粮食 0.90 > TOP 0.85）——阶梯已把 sat 买到 0.90 时，超额再补
            # 1.15 就得到 2.05，顶穿契约上限。在本组累加完的**下一句**夹回 OVER_CAP。
            # 只夹 sat：buy/used/库存扣减都按实际成交量记过账，回改会破坏商品与货币守恒。
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_sat_{g} value = {num(OVER_CAP)} }} }} "
            f"set_variable = {{ which = NE_ec_sat_{g} value = {num(OVER_CAP)} }} }}",
        ]
    lines += ["\t" + x for x in body]
    lines.append("}")
    return lines


def consume_anchor_body():
    """锚点自身消费：无 PREV 直连路径（E4：锚点自嵌套会让 PREV 折到国家）。"""
    body = []
    for cls in POPS:
        body += [
            f"NE_ec_prepare_consume_{cls} = yes",
            # 诊断：消费前钱包快照，与 revenue 里的 dbg_out 配对，用来核对
            # 「花费变量」和「实际扣掉的钱」是否一致——1449→1451 实测二者差 5 倍。
            f"set_variable = {{ which = NE_ec_dbg_in_{cls} which = NE_ec_w_{cls} }}",
            f"set_variable = {{ which = NE_ec_w which = NE_ec_w_{cls} }}",
            f"NE_ec_ladder_{cls} = yes",
            f"set_variable = {{ which = NE_ec_w_{cls} which = NE_ec_w }}",
            f"set_variable = {{ which = NE_ec_spent_{cls} which = NE_ec_spent }}",
        ] + [f"set_variable = {{ which = NE_ec_sat_{g}_{cls} which = NE_ec_sat_{g} }}" for g in GROUPS]
    for cls in POPS:
        body += [
            f"set_variable = {{ which = NE_ec_w which = NE_ec_w_{cls} }}",
            f"set_variable = {{ which = NE_ec_spent which = NE_ec_spent_{cls} }}",
        ] + [f"set_variable = {{ which = NE_ec_sat_{g} which = NE_ec_sat_{g}_{cls} }}" for g in GROUPS] + [
            f"NE_ec_over_{cls} = yes",
            f"set_variable = {{ which = NE_ec_w_{cls} which = NE_ec_w }}",
            f"set_variable = {{ which = NE_ec_spent_{cls} which = NE_ec_spent }}",
        ] + [f"set_variable = {{ which = NE_ec_sat_{g}_{cls} which = NE_ec_sat_{g} }}" for g in GROUPS]
    return body


def consume_member_body():
    """成员省消费：在 hf_trade_node_* 组里逐省跑，PREV = 锚点。
    两阶段不能合并——否则下层的超额会先把库存吃空，中上层连第一级都上不去。"""
    body = []
    for cls in POPS:
        body += [
            f"NE_ec_prepare_consume_{cls} = yes",
            f"set_variable = {{ which = NE_ec_dbg_in_{cls} which = NE_ec_w_{cls} }}",
            f"set_variable = {{ which = NE_ec_w which = NE_ec_w_{cls} }}",
            "PREV = {",
        ] + [f"\tset_variable = {{ which = NE_ec_demand_{cls}_{g} which = PREV }}" for g in GROUPS] + [
            "\tset_variable = { which = NE_ec_w which = PREV }",
            f"\tNE_ec_ladder_{cls} = yes",
            "\tset_variable = { which = NE_ec_o_w which = NE_ec_w }",
            "\tset_variable = { which = NE_ec_o_spent which = NE_ec_spent }",
        ] + [f"\tset_variable = {{ which = NE_ec_o_sat_{g} which = NE_ec_sat_{g} }}" for g in GROUPS] + [
            "}",
            "set_variable = { which = NE_ec_o_w which = PREV }",
            f"set_variable = {{ which = NE_ec_w_{cls} which = NE_ec_o_w }}",
            "set_variable = { which = NE_ec_o_spent which = PREV }",
            f"set_variable = {{ which = NE_ec_spent_{cls} which = NE_ec_o_spent }}",
        ] + [f"set_variable = {{ which = NE_ec_o_sat_{g} which = PREV }}" for g in GROUPS] + \
            [f"set_variable = {{ which = NE_ec_sat_{g}_{cls} which = NE_ec_o_sat_{g} }}" for g in GROUPS]
    for cls in POPS:
        body += [
            f"set_variable = {{ which = NE_ec_w which = NE_ec_w_{cls} }}",
            f"set_variable = {{ which = NE_ec_spent which = NE_ec_spent_{cls} }}",
        ] + [f"set_variable = {{ which = NE_ec_sat_{g} which = NE_ec_sat_{g}_{cls} }}" for g in GROUPS] + [
            "PREV = {",
            "\tset_variable = { which = NE_ec_w which = PREV }",
            "\tset_variable = { which = NE_ec_spent which = PREV }",
        ] + [f"\tset_variable = {{ which = NE_ec_sat_{g} which = PREV }}" for g in GROUPS] + [
            f"\tNE_ec_over_{cls} = yes",
            "\tset_variable = { which = NE_ec_o_w which = NE_ec_w }",
            "\tset_variable = { which = NE_ec_o_spent which = NE_ec_spent }",
        ] + [f"\tset_variable = {{ which = NE_ec_o_sat_{g} which = NE_ec_sat_{g} }}" for g in GROUPS] + [
            "}",
            "set_variable = { which = NE_ec_o_w which = PREV }",
            f"set_variable = {{ which = NE_ec_w_{cls} which = NE_ec_o_w }}",
            "set_variable = { which = NE_ec_o_spent which = PREV }",
            f"set_variable = {{ which = NE_ec_spent_{cls} which = NE_ec_o_spent }}",
        ] + [f"set_variable = {{ which = NE_ec_o_sat_{g} which = PREV }}" for g in GROUPS] + \
            [f"set_variable = {{ which = NE_ec_sat_{g}_{cls} which = NE_ec_o_sat_{g} }}" for g in GROUPS]
    return body


def revenue_member_body():
    """成员省收入：按产量份额先分，并把本组收入累加到锚点（ADR-0075 余数法）。"""
    body = [f"set_variable = {{ which = NE_ec_x_sales_{g} which = PREV }}" for g in GROUPS]
    body += [f"set_variable = {{ which = NE_ec_x_mout_{g} which = PREV }}" for g in GROUPS]
    body += ["NE_ec_revenue_one = yes NE_ec_total_wealth = yes"]
    body += [f"set_variable = {{ which = NE_ec_income_sum_{g} which = NE_ec_x_income_{g} }}" for g in GROUPS]
    body += ["PREV = {"]
    body += [f"\tchange_variable = {{ which = NE_ec_income_sum_{g} which = PREV }}" for g in GROUPS]
    body += ["}"]
    return body


def price_jitter(anchor_id):
    """省 ID -> 确定性 ±5% 价格抖动（0.001 步长，101 档）。

    G-010：首年八组价格全图同为 1.0、1446 年 comfort 三组仍同为 1.375（distinct=1），
    `priceGate = 买方价 >= 卖方价 + TRADE_COST` 在 196 条有向边上恒假 -> 首年零域间成交。
    开局给每个锚点一个只由省 ID 决定的偏移即可破对称；用 ×37 mod 101 打散相邻 ID
    （相邻省往往同域/同拓扑，线性映射会让它们的价差仍然为 0）。
    """
    return ((anchor_id * 37) % 101 - 50) / 1000.0


def seed_jitter(anchor_id):
    """省 ID -> 确定性 0.90..1.10 的期初库存乘子（0.01 步长，21 档）。

    G-010 实测的第二个构造原因：`INIT_STOCK_SHARE = TRADE_BUY_SHARE = 0.5`，
    首年贸易时点 stock = 0.5×topdem + 产量，买方缺口 = 0.5×topdem − stock 恒 ≤ 0，
    价格再怎么分叉也无货可买。给期初库存 ±10% 抖动，让一半域首年就有缺口、另一半有余量。
    用另一套 hash（×61 mod 21）与价格抖动去相关。
    """
    return 1.0 + ((anchor_id * 61) % 21 - 10) / 100.0


def build_core():
    out = ["# P1a four-province / two-market economy. See ADR-0040. UTF-8 no BOM.", ""]
    # G-001（R-3）：93 个锚点用**静态省块**逐省置旗。旧写法把 93 个 province_id 串进同一个 limit，
    # EU4 的 limit 是 AND ⇒ 恒假，实测 0/93。静态块由 on_startup + 年度脉冲各调一次（93 次/年），
    # 不能挂进逐省运行的 NE_ec_bootstrap（3,800 × 93 次）。旧档不走 init（v2_inited 已置），
    # 靠年度脉冲自愈；accumulate 的 dsp 门控随后补齐 init-only 名字。
    out.append(effect("NE_ec_anchor_flags",
                      [f"{a} = {{ set_province_flag = NE_ec_is_anchor }}" for a, _ in DOMAINS]))
    out.append(effect("NE_ec_init_province", [
        "if = { limit = { NOT = { has_province_flag = has_population_init } } NE_population_init = yes set_province_flag = has_population_init }",
        "set_variable = { which = NE_ec_w_lower which = pop_tax }", f"multiply_variable = {{ which = NE_ec_w_lower value = {num(INIT_WEALTH_PER_K['lower'])} }}",
        "set_variable = { which = NE_ec_w_middle which = pop_production }", f"multiply_variable = {{ which = NE_ec_w_middle value = {num(INIT_WEALTH_PER_K['middle'])} }}",
        "set_variable = { which = NE_ec_w_upper which = pop_manpower }", f"multiply_variable = {{ which = NE_ec_w_upper value = {num(INIT_WEALTH_PER_K['upper'])} }}",
        # T-114 DoD-4（纯 core 关面板）：NE_ec_inited 只给玩家省置旗——它是 NE_ec_ui.txt 全部控件
        # potential 的唯一门控旗标；AI/无主省不置 ⇒ 即使在 AI 省点开入口，面板也不渲染，
        # Unknown text property 刷屏归零。经济初始化/老档迁移仍看 NE_ec_v2_inited（二者解耦）。
        "if = { limit = { owner = { ai = no } } set_province_flag = NE_ec_inited } else = { clr_province_flag = NE_ec_inited }",
        "set_province_flag = NE_ec_v2_inited",
    ] + zeros("NE_ec_cum_out_") + zeros("NE_ec_cum_import_") + zeros("NE_ec_cum_export_") + zeros("NE_ec_cum_used_") + zeros("NE_ec_cum_seed_")
      + [setv(f"NE_ec_cum_{stem}_{cls}", 0) for stem in ("gain", "spent", "pay", "tax", "transfer") for cls in POPS]
      + [setv("NE_ec_cum_tax", 0), setv("NE_ec_cum_tariff", 0), setv("NE_ec_cum_pay_nominal", 0)]
      # ADR-0077：pay_due 是「本年已承诺、年末一次性结算」的进口应付总额（只记在锚点）；
      # pay_nominal 是本年成交的名义付款（= 应付），cum_pay_nominal 供检查器断言「实收 ≡ 应收」。
      # pay_t_{轨} 是把 pay_due 分到三轨的应付额（Σ ≡ pay_due），pay_sum_{轨} 是已摊给成员的份额。
      + [setv("NE_ec_pay_due", 0), setv("NE_ec_pay_nominal", 0)] + zeros("NE_ec_pay_sum_", POPS) + zeros("NE_ec_pay_t_", POPS)
      # ADR-0077：税回流池与净额/关税的固定量，面板与 revenue 都会读，先落 0。
      + [setv("NE_ec_refund_pool", 0), setv("NE_ec_net", 0), setv("NE_ec_fee", 0),
         # G-002：本年净税（入国库份额）。逐省、年度量，必须初始化，否则面板读空刷 Unknown text property。
         setv("NE_ec_net_tax", 0)]
      # ADR-0078：顶端需求（价格与容量的基座）。
      + [setv(f"NE_ec_topdem_{g}", 0) for g in GROUPS]
      + [setv("NE_ec_trade_pct", 0), setv("NE_ec_stock_avg", 0), setv("NE_ec_tmp2", 0)]
      # 面板会读取的变量一律在初始化时先落一个值，避免非锚点省打开面板时
      # `[This.<变量>.GetValue]` 因变量不存在而刷 `Unknown text property`（KB 铁律 §5）。
      + [setv(v, 0) for v in ("NE_ec_jobs", "NE_ec_employed", "NE_ec_employment", "NE_ec_revenue", "NE_ec_wage", "NE_ec_rent", "NE_ec_profit", "NE_ec_tax_total", "NE_ec_spent_total", "NE_ec_tax", "NE_ec_midup_out", "NE_ec_want", "NE_ec_tariff", "NE_ec_trade_cost", "NE_ec_tariff_rate", "NE_ec_ref", "NE_ec_target", "NE_ec_seed")]
      # ADR-0074：域级钱包与付款分摊。dom_w 是「域内三轨财富之和」（成员累加到锚点），
      # pay_total/part/share 是分摊用的临时量。面板读 dom_w，所以必须初始化，否则非锚点省开面板会刷 Unknown text property。
      + [setv(f"NE_ec_dom_w_{cls}", 0) for cls in POPS] + [setv("NE_ec_dom_wt", 0)]
      + zeros("NE_ec_income_sum_") + zeros("NE_ec_x_income_")
      + [setv(v, 0) for v in ("NE_ec_trade_bstock", "NE_ec_trade_bref", "NE_ec_trade_num",
                             "NE_ec_trade_den", "NE_ec_trade_target", "NE_ec_trade_floor")]
      + [setv("NE_ec_pay_total", 0), setv("NE_ec_part", 0)]
      # ADR-0097：付款零头池与「域总财富都不够」的残值；商人向下层借的量。
      + [setv("NE_ec_pay_left", 0), setv("NE_ec_pay_short", 0), setv("NE_ec_mer_borrow", 0)]
      + [setv(f"NE_ec_tax_rate_{cls}", TAX_DEFAULT[cls]) for cls in POPS]
      + [setv("NE_ec_policy", POLICY_INDEX[POLICY_DEFAULT])]
      # ADR-0089 商人池：库存与累计流水在初始化/脉冲自愈时落 0（老档靠 P4 自愈补齐）。
      + zeros("NE_ec_mer_stock_") + zeros("NE_ec_mer_buy_") + zeros("NE_ec_mer_sell_") + zeros("NE_ec_mer_rev_") + zeros("NE_ec_mer_room_") + zeros("NE_ec_mer_loss_")
      # 面板会读的商人显示副本（G4：非锚点省打开面板时不能刷 Unknown text property）。
      # T-114：dsp 创建改双谓词门控（玩家省 + 锚点省）；AI 成员省不再创建，省 ~30 万 × 省级变量。
      + dsp_gate(zeros("NE_ec_dsp_mer_stock_") + zeros("NE_ec_dsp_mer_buy_") + zeros("NE_ec_dsp_mer_sell_")
      + [setv(v, 0) for v in ("NE_ec_dsp_mer_pop", "NE_ec_dsp_mer_buy_sum", "NE_ec_dsp_mer_sell_sum",
                             "NE_ec_dsp_m_mer_cap", "NE_ec_dsp_m_mer_pay_total", "NE_ec_dsp_m_mer_rev_total",
                             "NE_ec_dsp_m_mer_profit", "NE_ec_dsp_m_mer_short",
                             "NE_ec_dsp_m_mer_borrow", "NE_ec_dsp_m_cum_mer_profit")])
      + zeros("NE_ec_cum_mer_buy_") + zeros("NE_ec_cum_mer_sell_") + zeros("NE_ec_cum_mer_loss_")
      + [setv(v, 0) for v in ("NE_ec_mer_pop", "NE_ec_mer_cap", "NE_ec_mer_cash", "NE_ec_mer_dem_sum", "NE_ec_mer_due",
                             "NE_ec_mer_pay_total", "NE_ec_mer_rev_total", "NE_ec_mer_profit",
                             "NE_ec_cum_mer_pay", "NE_ec_cum_mer_rev", "NE_ec_cum_mer_profit", "NE_ec_cum_mer_pay_nominal",
                             "NE_ec_mer_loss", "NE_ec_mer_qty", "NE_ec_mer_pay", "NE_ec_mer_qcost",
                             "NE_ec_mer_share_mid", "NE_ec_mer_short", "NE_ec_mer_used",
                             "NE_ec_mer_ratio", "NE_ec_mer_pct", "NE_ec_mer_bprice", "NE_ec_mer_bstock", "NE_ec_mer_sstock", "NE_ec_mer_stopdem",
                             "NE_ec_dbg_mer_calls", "NE_ec_dbg_mer_buys", "NE_ec_dbg_mer_bp", "NE_ec_dbg_mer_qc", "NE_ec_dbg_mer_ss", "NE_ec_dbg_mer_rm",
                             "NE_ec_mer_broom", "NE_ec_mer_bcash", "NE_ec_mer_bquote",
                             # ADR-0099：买方本地库存与「本地市场还能装多少」，买入量的第五个夹子。
                             "NE_ec_mer_bstock", "NE_ec_mer_blocal")]
      # G-027 B：按组现金钱包（八份），初始化时必须建出来——面板/老档自愈都靠这一步。
      + zeros("NE_ec_mer_cash_")
      + [setv(f"NE_ec_{stem}_{cls}", 0) for stem in ("w", "spent", "sol", "gain", "tax", "pay", "transfer") for cls in POPS]
      + [setv(f"NE_ec_cum_seed_w_{cls}", 0) for cls in POPS]
      + [setv(f"NE_ec_sat_{g}_{cls}", 0) for g in GROUPS for cls in POPS]
      + zeros("NE_ec_stock_") + zeros("NE_ec_qstock_") + zeros("NE_ec_used_") + zeros("NE_ec_import_") + zeros("NE_ec_export_")
      # T-103（2026-11-04）：商人买入也在**买方**记进口（`import` 已含商人腿），
      # `mer_import` 把商人那一份单列出来供核对；`mer_buy_from` 记最近一笔卖方省（0 = 本年没买过）。
      # 三个变量仍按「全图落 0」的老规矩初始化：面板在成员省会读 dsp 副本，缺变量会刷 Unknown text property。
      + zeros("NE_ec_mer_import_") + zeros("NE_ec_mer_buy_from_")
      + zeros("NE_ec_loss_") + zeros("NE_ec_spoil_")
      + zeros("NE_ec_cum_loss_") + zeros("NE_ec_cum_spoil_")
      + dsp_gate(zeros("NE_ec_dsp_loss_") + zeros("NE_ec_dsp_spoil_"))
      + [setv("NE_ec_stock_cap", 0)]
      + zeros("NE_ec_open_stock_") + zeros("NE_ec_last_import_") + zeros("NE_ec_last_export_")
      + zeros("NE_ec_import_source_") + zeros("NE_ec_export_dest_")
      + [setv(f"NE_ec_prev_price_{g}", 1) for g in GROUPS]
      + [setv(f"NE_ec_target_price_{g}", 1) for g in GROUPS]
      + dsp_gate(zeros("NE_ec_dsp_stock_") + zeros("NE_ec_dsp_import_") + zeros("NE_ec_dsp_export_")
      + zeros("NE_ec_dsp_open_stock_") + zeros("NE_ec_dsp_out_") + zeros("NE_ec_dsp_used_")
      + zeros("NE_ec_dsp_last_import_") + zeros("NE_ec_dsp_last_export_")
      + zeros("NE_ec_dsp_import_source_") + zeros("NE_ec_dsp_export_dest_")
      + [setv(f"NE_ec_dsp_target_price_{g}", 1) for g in GROUPS])
      # ADR-0071：自给部门已删除，sub_share / market_share / sub_pop / sub_food 不再初始化。
      + [setv(f"NE_ec_mpop_{c}", 0) for c in POPS]
      # 固定份额 70/10/20 已由要素分配取代（ADR-0051），share_* 变量退役，不再初始化。
      + [setv(f"NE_ec_price_{g}", 1) for g in GROUPS]
      + dsp_gate([setv(f"NE_ec_dsp_price_{g}", 1) for g in GROUPS])
      # 2026-11-02 面板重置：环比需要上年快照；人口/财富按轨各一份，价格沿用 NE_ec_prev_price。
      + [setv(f"NE_ec_prev_pop_{c}", 0) for c in POPS]
      + [setv(f"NE_ec_prev_w_{c}", 0) for c in POPS]
      + [setv(f"NE_ec_dpop_{c}", 0) for c in POPS]
      + [setv(f"NE_ec_dw_{c}", 0) for c in POPS]
      + dsp_gate([setv(f"NE_ec_dsp_br_{c}", 0.3) for c in POPS]
      + [setv(f"NE_ec_dsp_dr_{c}", 0.25) for c in POPS]
      + [setv(f"NE_ec_dsp_hg_{c}", 0) for c in POPS]
      + [setv(f"NE_ec_dsp_share_{c}", 0) for c in POPS])
      + [setv(f"NE_ec_dprice_{g}", 0) for g in GROUPS]
      + dsp_gate([setv(f"NE_ec_dsp_ref_{g}", 0) for g in GROUPS]
      + [setv(f"NE_ec_dsp_sratio_{g}", 0) for g in GROUPS]
      + [setv(f"NE_ec_dsp_m_{n}", 0) for n in MONEY_DSP]
      + [setv("NE_ec_dsp_prod_food", 0)]
      + [setv(f"NE_ec_dsp_m_inc_{g}", 0) for g in GROUPS]
      + [setv(f"NE_ec_dsp_avg_{g}", 0) for g in GROUPS])
      + [setv(f"NE_ec_demand_{c}_{g}", 0) for c in POPS for g in GROUPS]
      + [setv(f"NE_ec_share_adj_{c}", SHARE_ADJ_LOWER_M if c == "lower" else 1) for c in POPS]
      + [setv(f"NE_ec_v_{c}", 0) for c in POPS]
      + dsp_gate([setv(f"NE_ec_dsp_buy_{g}_{c}", 0) for c in POPS for g in GROUPS]
      + [setv(f"NE_ec_dsp_dsum_{c}", 0) for c in POPS]
      + [setv(f"NE_ec_dsp_bsum_{c}", 0) for c in POPS]
      + [setv(f"NE_ec_dsp_rsum_{c}", 0) for c in POPS])
      + [setv("NE_ec_v_total", 0), setv("NE_ec_v_lower_pre", 0), setv("NE_ec_v_cap", 0),
         setv("NE_ec_dev_snapshot", 0), setv("NE_ec_dpop_total", 0)]
      + dsp_gate([setv("NE_ec_dsp_emp", 0)])
      # ---------------- T-0129：面板货币口径的 64 个显示变量（ADR-0112） ----------------
      # 量纲：数量 1:1（面板数量 = 存档千分值）、货币 ×1000（面板货币 = 千分之一货币）。
      # 单价 `基准价 × 指数` 一个数两义：既是「货币/单位」，又是「面板货币/面板数量」，
      # 所以 `数量 × 单价 = 市值` 在面板上逐位成立（方案书 §2 F1 的恒等式）。
      # `dsp_unit_*` 默认写 PRICE[g]（指数 1.0 时的真值），**不能写 0**——
      # 写 0 会让「库存 × 单价 = 市值」在第一次 display 之前恒为 0，面板开局显示全零市值。
      + dsp_gate([setv(f"NE_ec_dsp_unit_{g}", num(PRICE[g])) for g in GROUPS]
      + zeros("NE_ec_dsp_stockval_") + zeros("NE_ec_dsp_imval_") + zeros("NE_ec_dsp_exval_") + zeros("NE_ec_dsp_gpay_")
      + [setv(f"NE_ec_dsp_cval_{g}_{cls}", 0) for g in GROUPS for cls in POPS])
      # 内部累加器：本域该组实付（真实货币）。只在锚点累加，`NE_ec_reset_market` 每年清零。
      + zeros("NE_ec_gpay_")))
    out.append(effect("NE_ec_init_market", zeros("NE_ec_stock_") + zeros("NE_ec_paid_stock_") + [setv(f"NE_ec_price_{g}", 1) for g in GROUPS] + [setv("NE_ec_trade_cost", TRADE_COST), setv("NE_ec_tariff_rate", TARIFF_RATE), setv("NE_ec_net_rate", NET_RATE)] + ["set_province_flag = NE_ec_market_inited", "set_province_flag = NE_ec_market_v2_inited"]))
    # G-010（2026-11-09）：首年价格对称破缺。
    # 1445 年八组价格全是 1.0、1446 年 comfort 三组仍是全图同一个 1.375（distinct=1），
    # 价差门在 196 条有向边上全假 -> 首年零域间成交是构造结果，不是市场真的不需要贸易。
    # 修法：开局给每个锚点一个由省 ID 决定的 ±5% 确定性抖动（$J$ 由 build 期算好，0 新变量），
    # 只写一次（NE_ec_price_seeded 旗标）；成员省不写——价格只在锚点参与定价/贸易。
    # **不是零行为**：1445 的价格初值与成交量会变，属本卡预期（卡面有改前/改后对照）。
    out.append(effect("NE_ec_seed_price", [
        "if = { limit = { NOT = { has_province_flag = NE_ec_price_seeded } }",
    ] + [
        f"\tchange_variable = {{ which = NE_ec_price_{g} value = $J$ }}"
        for g in GROUPS
    ] + [
        "\tset_province_flag = NE_ec_price_seeded",
        "}",
    ]))
    # 老存档的市场参数可能缺省（init_market 只会跑一次），每脉冲补一次默认值。
    # ADR-0074 起不再有 trade_cap——它读成 0 会让所有贸易静默停摆，正是这条补丁当初存在的理由。
    out.append(effect("NE_ec_seed_market", [
        "if = { limit = { NOT = { check_variable = { which = NE_ec_trade_cost value = 0.001 } } }",
        f"\tset_variable = {{ which = NE_ec_trade_cost value = {num(TRADE_COST)} }}",
        f"\tset_variable = {{ which = NE_ec_tariff_rate value = {num(TARIFF_RATE)} }}",
        f"\tset_variable = {{ which = NE_ec_net_rate value = {num(NET_RATE)} }}",
        "}",
    ] + [
        # 老存档补种：`dsp_sratio` 是 2026-11-03 新增的显示变量，已开过的档不会重跑 seed_vars。
        # 不补这一条，面板在下一个 1.1 之前会显示 "Unknown text property"（不是经济问题，是纯显示）。
        # 只在缺失时写一次（`-999` 不可能是合法比值），此后本块零写入。
        f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_dsp_sratio_{g} value = -999 }} }} }} "
        f"set_variable = {{ which = NE_ec_dsp_sratio_{g} value = 0 }} }}"
        for g in GROUPS
    ]))
    # 开局引导：把「初始化 + 补种 + 同步」合成一个幂等效果，供 on_startup 与年度脉冲共用。
    # 目的：面板在开局第一天就能打开（此前 inited 旗标要等第一次年度脉冲才出现，玩家开新档会看到「点了没反应」）。
    # 逐省幂等：旗标门控「只补一次」，93 域 3,800 省都走同一条路径（T-108 删掉四省时代的说法）。
    out.append(effect("NE_ec_bootstrap", [
        # ADR-0090 / 0091：人口参数由本 submod 写入，本体读这四个变量覆盖自己的兜底默认。
        # 权威值在 econ_params.py 的 [人口] 段；`NE_ec_in_dom`（信号就绪标记）不在这里写，
        # 它在 NE_ec_sol_one 里写——见那段注释的时序原因。
        # G-012：人口率按 ‰/月 存。脚本变量是 3 位定点，0.0025 会被存成 0.002，
        # 0.0027..0.0033（SoL ±10%）会被全部抹成 0.003 —— 两条反馈通道都死在精度上。
        f"set_variable = {{ which = NE_pop_birth_rate value = {num(POP_BIRTH_MONTH * POP_RATE_SCALE)} }}",
        f"set_variable = {{ which = NE_pop_death_rate value = {num(POP_DEATH_MONTH * POP_RATE_SCALE)} }}",
        f"set_variable = {{ which = NE_pop_hunger_k value = {num(POP_HUNGER_K)} }}",
        f"set_variable = {{ which = NE_pop_floor_v value = {num(POP_FLOOR)} }}",
        # G-032：出生侧 SoL 项的跨度/灵敏度。以前写死在 NE_development 的公式里（÷2、×0.10），
        # 改 econ_params 不生效；这里按参数源落变量，本体公式只读 NE_pop_span / NE_pop_sens。
        f"set_variable = {{ which = NE_pop_span value = {num(POP_SOL_SPAN)} }}",
        f"set_variable = {{ which = NE_pop_sens value = {num(POP_SOL_SENS)} }}",
        "if = { limit = { NOT = { has_province_flag = NE_ec_v2_inited } } NE_ec_init_province = yes }",
        # G-001（R-1）：display_one 的 93 个调用点带 owner 门控，丢给 AI 的省根本不会进入它的
        # else——所以清旗必须有一条覆盖全图的通道。bootstrap 每省都跑（开局 1 次 + 年度 2 次），
        # 一次 owner 判定 + 幂等清旗；旧档的残留旗也在下一次脉冲清干净。
        "if = { limit = { NOT = { owner = { ai = no } } } clr_province_flag = NE_ec_inited }",
        # G-006：dev_snapshot 改用 `export_to_variable` 读 base_*（旧写法
        # `set_variable = { which = X which = base_tax }` 的第二个 which 要的是**作用域**，
        # 传省份属性名 → 全图读回 0，ADR-0104 记的就是这个坑）。
        # export 是**覆盖**不是累加：第一项直接写 snapshot，另两项先导进 dev_tmp 再 change，
        # 写成三次 export 只剩最后一项。dev_tmp 末行归零，不把中间量留在存档里。
        # 旗名换 `_v2`：旧档已置 `NE_ec_dev_seeded`，不换名永远不会重跑（旧档 0 值挡住自愈）。
        "if = { limit = { NOT = { has_province_flag = NE_ec_dev_seeded_v2 } }",
        "\texport_to_variable = { which = NE_ec_dev_snapshot value = trigger_value:base_tax }",
        "\texport_to_variable = { which = NE_ec_dev_tmp value = trigger_value:base_production }",
        "\tchange_variable = { which = NE_ec_dev_snapshot which = NE_ec_dev_tmp }",
        "\texport_to_variable = { which = NE_ec_dev_tmp value = trigger_value:base_manpower }",
        "\tchange_variable = { which = NE_ec_dev_snapshot which = NE_ec_dev_tmp }",
        "\tset_variable = { which = NE_ec_dev_tmp value = 0 }",
        "\tset_province_flag = NE_ec_dev_seeded_v2",
        "}",
        "if = { limit = { NOT = { has_province_flag = NE_ec_market_v2_inited } } NE_ec_init_market = yes }",
        "NE_ec_seed_market = yes",
        "if = { limit = { NOT = { has_province_flag = NE_ec_policy_seeded } }",
        f"\tset_variable = {{ which = NE_ec_policy value = {POLICY_INDEX[POLICY_DEFAULT]} }}",
        "\tset_province_flag = NE_ec_policy_seeded",
        "}",
        "NE_ec_apply_policy = yes",
        "NE_ec_seed_vars = yes",
        "NE_ec_seed_wealth = yes",
    ]))

    # 关税政策：档位变量 NE_ec_policy（0 自由 / 1 均衡 / 2 保护）映射到四个贸易参数。
    # 每期重算一次即可，默认档位算出来的值必须与 TRADE_COST/TARIFF_RATE 完全一致，
    # 这样「接线但不改档」不会改变账本。
    free_cost, free_tariff = POLICIES["free"]
    protect_cost, protect_tariff = POLICIES["protect"]
    out.append(effect("NE_ec_apply_policy", [
        "if = { limit = { check_variable = { which = NE_ec_policy value = 2 } }",
        f"\tset_variable = {{ which = NE_ec_trade_cost value = {num(protect_cost)} }}",
        f"\tset_variable = {{ which = NE_ec_tariff_rate value = {num(protect_tariff)} }}",
        f"\tset_variable = {{ which = NE_ec_net_rate value = {num(1 - protect_tariff)} }}",
        "}",
        "else_if = { limit = { check_variable = { which = NE_ec_policy value = 1 } }",
        f"\tset_variable = {{ which = NE_ec_trade_cost value = {num(TRADE_COST)} }}",
        f"\tset_variable = {{ which = NE_ec_tariff_rate value = {num(TARIFF_RATE)} }}",
        f"\tset_variable = {{ which = NE_ec_net_rate value = {num(NET_RATE)} }}",
        "}",
        "else = {",
        f"\tset_variable = {{ which = NE_ec_trade_cost value = {num(free_cost)} }}",
        f"\tset_variable = {{ which = NE_ec_tariff_rate value = {num(free_tariff)} }}",
        f"\tset_variable = {{ which = NE_ec_net_rate value = {num(1 - free_tariff)} }}",
        "}",
    ]))

    # ADR-0071（2026-11-01 九轮）：自给部门整体删除——`NE_ec_calc_sub` 随之作废。
    # 全体人口接入市场，`market_share ≡ 1`；下层财富只剩 `NE_ec_w_lower` 一本账。
    # 老存档里残留的 `NE_ec_sub_*` / `NE_ec_market_share` / `NE_ec_w_subsistence` 不再读写。

    # 2026-10-31：首脉冲时人口可能尚未由主模组算好，初值会被写成 0 且 v2 迁移不允许重跑；
    # 这里每脉冲检查一次「财富仍为 0 且人口已就绪」，满足则补种，只补一次并留 NE_ec_v3_seeded 标记。
    # P4：旧存档不会重跑 init_province（NE_ec_v2_inited 已置），任何**新增**变量都会缺失，
    # 面板一开就刷 `Unknown text property`。这里给本轮新增的变量补一次默认 0，用独立旗标闸门，
    # 保证只补一次、且不碰财富/人口这类有真实值的变量。
    out.append(effect("NE_ec_seed_vars", [
        "if = { limit = { NOT = { has_province_flag = NE_ec_v5_seeded } }",
    ] + [
        "\t" + x for x in (
            zeros("NE_ec_loss_") + zeros("NE_ec_spoil_")
            + zeros("NE_ec_cum_loss_") + zeros("NE_ec_cum_spoil_")
            + dsp_gate(zeros("NE_ec_dsp_loss_") + zeros("NE_ec_dsp_spoil_"))
            + [setv("NE_ec_stock_cap", 0), setv("NE_ec_employed", 0),
               setv("NE_ec_wage", 0), setv("NE_ec_rent", 0), setv("NE_ec_profit", 0),
               setv("NE_ec_tax_total", 0), setv("NE_ec_spent_total", 0)]
            + [setv(f"NE_ec_transfer_{cls}", 0) for cls in POPS]
            + [setv(f"NE_ec_cum_transfer_{cls}", 0) for cls in POPS]
            + [setv(f"NE_ec_cum_seed_w_{cls}", 0) for cls in POPS]
        )
    ] + ["\tset_province_flag = NE_ec_v5_seeded", "}"]
      # T-103（2026-11-04）：本轮新增的商人进口变量。老档不会重跑 `init_province`
      # （`NE_ec_v2_inited` 已置），缺变量时锚点省在第一次商人买入前打开面板会刷
      # `Unknown text property`。独立旗标 v6、只补一次，不碰任何有真实值的变量。
      + ["if = { limit = { NOT = { has_province_flag = NE_ec_v6_seeded } }"]
      + ["\t" + x for x in (zeros("NE_ec_mer_import_") + zeros("NE_ec_mer_buy_from_"))]
      + ["\tset_province_flag = NE_ec_v6_seeded", "}"]
      # T-0129（2026-11-04）：面板货币口径的 64 个显示变量 + 8 个 gpay 累加器。
      # ⚠ 卡面写的是 `NE_ec_v6_seeded`，但 v6 已被 T-103 占用（见上一段），落码改用 **v7**。
      # 默认值与 `NE_ec_init_province` 同源（`dsp_unit_*` 写 PRICE[g]，不是 0），
      # 只补一次，不碰任何有真实值的变量；老档靠这一段补齐，否则面板刷 Unknown text property。
      + ["if = { limit = { NOT = { has_province_flag = NE_ec_v7_seeded } }"]
      + ["\t" + x for x in (
          dsp_gate([setv(f"NE_ec_dsp_unit_{g}", num(PRICE[g])) for g in GROUPS]
          + zeros("NE_ec_dsp_stockval_") + zeros("NE_ec_dsp_imval_") + zeros("NE_ec_dsp_exval_") + zeros("NE_ec_dsp_gpay_")
          + [setv(f"NE_ec_dsp_cval_{g}_{cls}", 0) for g in GROUPS for cls in POPS])
          + zeros("NE_ec_gpay_"))]
      + ["\tset_province_flag = NE_ec_v7_seeded", "}"]))
    out.append(effect("NE_ec_seed_wealth", [
        # 三个条件同时成立才补种：没补过、财富仍为 0、人口已就绪。
        # 「没补过」是防免费发钱：否则任何花光财富的省都会在下一脉冲被重新注资。
        "if = { limit = { NOT = { has_province_flag = NE_ec_v3_seeded } NOT = { check_variable = { which = NE_ec_w_lower value = 0.001 } } check_variable = { which = pop_tax value = 0.001 } }",
        "\tset_variable = { which = NE_ec_w_lower which = pop_tax }",
        f"\tmultiply_variable = {{ which = NE_ec_w_lower value = {num(INIT_WEALTH_PER_K['lower'])} }}",
        "\tset_variable = { which = NE_ec_w_middle which = pop_production }",
        f"\tmultiply_variable = {{ which = NE_ec_w_middle value = {num(INIT_WEALTH_PER_K['middle'])} }}",
        "\tset_variable = { which = NE_ec_w_upper which = pop_manpower }",
        f"\tmultiply_variable = {{ which = NE_ec_w_upper value = {num(INIT_WEALTH_PER_K['upper'])} }}",
        # 2026-11-02：把这次注资记成显式流水。否则「人口从 0 变成 10」的省会在四本账里
        # 表现为「钱凭空出现」——实测 8 个省每省残差恒为 0.170，正好等于注资额。
        "\tchange_variable = { which = NE_ec_cum_seed_w_lower which = NE_ec_w_lower }",
        "\tchange_variable = { which = NE_ec_cum_seed_w_middle which = NE_ec_w_middle }",
        "\tchange_variable = { which = NE_ec_cum_seed_w_upper which = NE_ec_w_upper }",
        "\tset_province_flag = NE_ec_v3_seeded",
        "}",
    ]))
    out.append(prod_reset_effect("NE_ec_prod_reset"))
    out.append(produce_food_effect("NE_ec_produce_food"))
    out.append(produce_goods_effect("NE_ec_produce_goods"))
    reset = [f"set_variable = {{ which = NE_ec_open_stock_{g} which = NE_ec_stock_{g} }}" for g in GROUPS]
    reset += zeros("NE_ec_sales_") + zeros("NE_ec_unmet_") + zeros("NE_ec_import_") + zeros("NE_ec_export_") + zeros("NE_ec_used_") + [setv("NE_ec_tariff", 0)]
    # G-007 / F18：投料年度量清零。`short_ratio` 的中性值是 1（= 不缺料），不是 0——写成 0 会让
    # 「本年无投料」被读成「全缺」；`input_used_` 是商品账的新增扣项，必须年度清零。
    reset += (zeros("NE_ec_short_need_") + zeros("NE_ec_short_got_") + zeros("NE_ec_input_used_")
              + [setv(f"NE_ec_short_ratio_{g}", 1) for g in GROUPS])
    # ADR-0074：域级钱包每期在锚点上重新累加，必须先清零，否则会年复一年叠上去。
    # 注意 zeros() 默认按 GROUPS 展开，域钱包是按阶层的——必须传 POPS，
    # 否则会生成 NE_ec_dom_w_food 这种不存在的变量，钱包年复一年叠上去（实测 4 年叠成 4 倍，付款被摊薄到 1/4）。
    reset += zeros("NE_ec_dom_w_", POPS) + [setv("NE_ec_dom_wt", 0), setv("NE_ec_pay_total", 0)]
    # ADR-0097：本年付款零头池/残值、商人向下层借的量，逐年归零。
    reset += [setv("NE_ec_pay_left", 0), setv("NE_ec_pay_short", 0), setv("NE_ec_mer_borrow", 0)]
    # ADR-0077：付款改年末一次性结平。pay_due = 本年累计应付（成交时只记这个，不碰省级财富）；
    # pay_sum_{轨} = 已摊给成员省的部分，锚点吃「pay_total − Σpay_sum」的余数。
    reset += [setv("NE_ec_pay_due", 0), setv("NE_ec_pay_nominal", 0)] + zeros("NE_ec_pay_sum_", POPS) + zeros("NE_ec_pay_t_", POPS)
    reset += zeros("NE_ec_last_import_") + zeros("NE_ec_last_export_") + zeros("NE_ec_import_source_") + zeros("NE_ec_export_dest_")
    # ADR-0089：商人本年流量清零；库存（mer_stock_*）与累计流水（cum_mer_*）跨年保留。
    # T-103：`mer_import_` 是本年量（买入量按年统计），跟 mer_buy_ 一起清零；
    # `mer_buy_from_` 是「最近一笔」，跟 import_source 一样跨年保留，不清。
    reset += zeros("NE_ec_mer_buy_") + zeros("NE_ec_mer_sell_") + zeros("NE_ec_mer_rev_") + zeros("NE_ec_mer_loss_") + zeros("NE_ec_mer_import_")
    reset += [setv(v, 0) for v in ("NE_ec_mer_due", "NE_ec_mer_pay_total", "NE_ec_mer_rev_total",
                                   "NE_ec_mer_profit", "NE_ec_mer_loss", "NE_ec_mer_short")]
    # ADR-0087：本年成交过的「最便宜进口报价」（价格指数口径，含运费）。0 = 本年没成交，不设上限。
    reset += zeros("NE_ec_min_quote_")
    reset += [setv(f"NE_ec_gain_{cls}", 0) for cls in POPS] + [setv(f"NE_ec_tax_{cls}", 0) for cls in POPS] + [setv(f"NE_ec_pay_{cls}", 0) for cls in POPS] + [setv("NE_ec_net_tax", 0)]
    # T-0129：本域该组实付是**当年累计**，必须年度清零。放这里而不是 `prod_reset`——
    # 后者逐省跑，而 gpay 只在锚点累加（成员那一路的阶梯也在锚点作用域内执行）。
    reset += zeros("NE_ec_gpay_")
    out.append(effect("NE_ec_reset_market", reset))
    # 2026-10-31：EU4 的 which = 只接受作用域 token（PREV/owner/ROOT/event_target:X），
    # 写 which = 2138 会去找一个叫「2138」的变量而恒得 0。MT 的写法是
    # 「进入成员省 → PREV = { change_* = { which = <同名变量> which = PREV } }」，此处照此重写。
    # 在锚点的 province group 子作用域内执行；PREV 应指向锚点（第一阶段 L4 专项验证）。
    collect = []
    collect += [f"set_variable = {{ which = NE_ec_market_out_{g} which = NE_ec_prod_{g} }}" for g in GROUPS]
    for cls, pop in POPS.items():
        collect += [f"set_variable = {{ which = NE_ec_mpop_{cls} which = {pop} }}"]
    # ADR-0074：域级钱包。成员先把自己的三轨财富复制到同名变量，再由锚点累加——
    # 与 market_out / mpop 完全同一套写法，PREV 指向锚点已在 S1-02 用 L3 证实。
    # ADR-0074：付款现在分摊到成员省，而 NE_ec_reset_market 只在锚点跑——成员省的 pay 必须在这里清零。
    # 不清零的话 cum_pay += pay 会把「历年累计」当年付款重复入账，财富账残差恰等于付款额（2026-11-02 实测 2.2）。
    collect += [f"set_variable = {{ which = NE_ec_pay_{cls} value = 0 }}" for cls in POPS]
    collect += [f"set_variable = {{ which = NE_ec_dom_w_{cls} which = NE_ec_w_{cls} }}" for cls in POPS]
    collect += ["PREV = {"]
    collect += [f"\tchange_variable = {{ which = NE_ec_market_out_{g} which = PREV }}" for g in GROUPS]
    collect += [f"\tchange_variable = {{ which = NE_ec_mpop_{cls} which = PREV }}" for cls in POPS]
    collect += [f"\tchange_variable = {{ which = NE_ec_dom_w_{cls} which = PREV }}" for cls in POPS]
    collect += ["}"]
    out.append(effect("NE_ec_collect_member", collect))
    # 收尾只跑一次：库存累加与需求汇总若跟着每个成员跑，会把市场产出重复计入（多成员域必坏）。
    finish = []
    for g in GROUPS:
        _gi = GROUPS.index(g)
        finish += [
            f"change_variable = {{ which = NE_ec_stock_{g} which = NE_ec_market_out_{g} }}",
            setv(f"NE_ec_demand_{g}", 0),
            # ADR-0078：顶端需求单独存一份。价格锚与库存容量都改用它派生，
            # 与「产量 = 顶端需求」（ADR-0066）同源，不再拿原始需求当尺子。
            setv(f"NE_ec_topdem_{g}", 0),
        ]
        for cls in POPS:
            finish += [
                "set_variable = { which = NE_ec_tmp which = NE_ec_mpop_" + cls + " }",
                f"multiply_variable = {{ which = NE_ec_tmp value = {num(demand_rate(cls, g))} }}",
                f"change_variable = {{ which = NE_ec_demand_{g} which = NE_ec_tmp }}",
                f"multiply_variable = {{ which = NE_ec_tmp value = {num(TOP[cls][_gi])} }}",
                f"change_variable = {{ which = NE_ec_topdem_{g} which = NE_ec_tmp }}",
            ]
        finish += [f"set_variable = {{ which = NE_ec_unmet_{g} which = NE_ec_demand_{g} }}"]
        # ADR-0089：商人库存上限 = 0.5 × 顶端需求（半年周转）。每期按新顶端需求重算「还能进多少」。
        finish += [
            f"set_variable = {{ which = NE_ec_mer_room_{g} which = NE_ec_topdem_{g} }}",
            f"multiply_variable = {{ which = NE_ec_mer_room_{g} value = {num(MER_STOCK_YEARS)} }}",
            f"subtract_variable = {{ which = NE_ec_mer_room_{g} which = NE_ec_mer_stock_{g} }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_mer_room_{g} value = 0 }} }} }} set_variable = {{ which = NE_ec_mer_room_{g} value = 0 }} }}",
        ]
    # ADR-0074：域级钱包的最后一块——锚点自己的三轨财富。成员已在 collect_member 里累加过，
    # 这一步必须放在这里（一次性），否则会跟着每个成员重复加。
    finish += [f"change_variable = {{ which = NE_ec_dom_w_{cls} which = NE_ec_w_{cls} }}" for cls in POPS]
    # 域总财富：付款分摊的分母必须是它（三阶层合计），不能是「本阶层域财富」——
    # 后者会让每个阶层都各自支付全额（Σ_p w_p/dom_w_cls = 1，三层就付了 3 倍）。
    finish += ["set_variable = { which = NE_ec_dom_wt which = NE_ec_dom_w_lower }"]
    finish += [f"change_variable = {{ which = NE_ec_dom_wt which = NE_ec_dom_w_{cls} }}" for cls in list(POPS)[1:]]
    # ADR-0089：商人人口与本金。人口 =（中层 + 上层）× 5%，本金上限 = 中上层域财富 × 30%。
    # 本金**不是新钱**：它只是「本年允许花掉多少」的额度，真正扣款在 NE_ec_mer_settle（年末）。
    finish += [
        "set_variable = { which = NE_ec_mer_pop which = NE_ec_mpop_middle }",
        "change_variable = { which = NE_ec_mer_pop which = NE_ec_mpop_upper }",
        f"multiply_variable = {{ which = NE_ec_mer_pop value = {num(MER_POP_SHARE)} }}",
        # 本金用**锚点省自己**的中上层财富，不用域合计：付款只从锚点扣，
        # 拿域合计当额度会让「额度足够、锚点付不出」（实测应付 195 / 实付 82，差额 112 是造的钱）。
        "set_variable = { which = NE_ec_mer_cap which = NE_ec_w_middle }",
        "change_variable = { which = NE_ec_mer_cap which = NE_ec_w_upper }",
        f"multiply_variable = {{ which = NE_ec_mer_cap value = {num(MER_CAPITAL_SHARE)} }}",
        "set_variable = { which = NE_ec_mer_cash which = NE_ec_mer_cap }",
    ]
    # G-027 B（2026-11-09）：现金按组配额。P2 诊断：八组共用一个 mer_cash，而买入按
    # (贸易对 × 组) 顺序跑，组序靠前的 daily/tool 先把钱花光 ⇒ 布革（clothleather）恒 0。
    # 修法：每轮买入前先给每组算一份钱包 =
    #   cash_g = mer_cash_total × topdem_g ÷ Σ八组 topdem
    # 由此 Σcash_g ≤ mer_cash_total（逐组向下截断），同一脉冲内八组都还有钱。
    # `mer_cash` 本身保留为「总额」，买入只从 cash_g 扣（见 NE_ec_transfer_one）。
    finish += [
        "set_variable = { which = NE_ec_mer_dem_sum value = 0 }",
    ] + [f"change_variable = {{ which = NE_ec_mer_dem_sum which = NE_ec_topdem_{g} }}" for g in GROUPS] + [
        f"if = {{ limit = {{ check_variable = {{ which = NE_ec_mer_dem_sum value = {num(QTY_EPS)} }} }}",
    ] + [x for g in GROUPS for x in (
        f"\tset_variable = {{ which = NE_ec_mer_cash_{g} which = NE_ec_topdem_{g} }}",
        f"\tmultiply_variable = {{ which = NE_ec_mer_cash_{g} which = NE_ec_mer_cash }}",
        f"\tdivide_variable = {{ which = NE_ec_mer_cash_{g} which = NE_ec_mer_dem_sum }}",
    )] + ["\telse = {"]
    finish += [f"\t\tset_variable = {{ which = NE_ec_mer_cash_{g} value = 0 }}" for g in GROUPS]
    finish += ["\t}", "}"]
    out.append(effect("NE_ec_collect_finish", finish))
    # ---------------- G-007 / F18：全图投料（域级库存在域内扣中间品） ----------------
    # 位置：collect_member 之后、collect_finish 之前。此刻 market_out = 全域产量、stock = 期初库存，
    # 缩产后的产量才由 collect_finish 入账；放在 collect_finish 之后会变成「先入后出」，账多一笔。
    # INPUT_RATE = 0.0（默认）⇒ need ≡ 0 ⇒ if 不命中 ⇒ 只写 short=0 / ratio=1 / used=0，不执行除法，
    # market_out / stock 一个字节不动 = 零行为。激活只改 econ_params.INPUT_RATE（0.0 → 0.15）。
    # 精度纪律（A12）：除法前判 need > QTY_EPS；ratio 夹 [0,1]；stock 扣后夹 >= 0。
    # 三条映射当前互不共享投入（daily/food/tool 各只被一个产出组吃），顺序即优先级。
    inp = []
    for g in GROUPS:
        m = GOOD2MIX.get(g)
        if not m:
            continue
        inp += [
            f"set_variable = {{ which = NE_ec_input_need_{g} which = NE_ec_market_out_{g} }}",
            f"multiply_variable = {{ which = NE_ec_input_need_{g} value = {num(INPUT_RATE)} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_input_need_{g} value = {num(QTY_EPS)} }} }}",
            # ratio = min(1, 期初库存 ÷ 需要量)
            f"\tset_variable = {{ which = NE_ec_input_ratio_{g} which = NE_ec_stock_{m} }}",
            f"\tdivide_variable = {{ which = NE_ec_input_ratio_{g} which = NE_ec_input_need_{g} }}",
            f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_input_ratio_{g} value = 1 }} }} set_variable = {{ which = NE_ec_input_ratio_{g} value = 1 }} }}",
            # got = need × ratio（先乘后除，除法只此一处且已判分母）
            f"\tset_variable = {{ which = NE_ec_input_got_{g} which = NE_ec_input_need_{g} }}",
            f"\tmultiply_variable = {{ which = NE_ec_input_got_{g} which = NE_ec_input_ratio_{g} }}",
            # 只扣域级库存（不动省变量），扣后夹 >= 0（浮点负零也算 0）
            f"\tsubtract_variable = {{ which = NE_ec_stock_{m} which = NE_ec_input_got_{g} }}",
            f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_stock_{m} value = 0 }} }} }} set_variable = {{ which = NE_ec_stock_{m} value = 0 }} }}",
            # 缩产：market_out 按 ratio 缩放，collect_finish 入库与面板 dsp_out 同源
            f"\tmultiply_variable = {{ which = NE_ec_market_out_{g} which = NE_ec_input_ratio_{g} }}",
            # 记账三件套 + 商品账「投料消耗」项
            f"\tset_variable = {{ which = NE_ec_short_need_{g} which = NE_ec_input_need_{g} }}",
            f"\tset_variable = {{ which = NE_ec_short_got_{g} which = NE_ec_input_got_{g} }}",
            f"\tset_variable = {{ which = NE_ec_short_ratio_{g} which = NE_ec_input_ratio_{g} }}",
            # 记账键位跟「被扣的那个库存」走：got 是产出组口径的量，但扣的是投入组 stock_{m}，
            # 记到 `_g` 会让同锚点投入组 −X、产出组 +X，商品账 160×2 条全红（2026-11-09 实测）。
            f"\tset_variable = {{ which = NE_ec_input_used_{m} which = NE_ec_input_got_{g} }}",
            "\telse = {",
            f"\t\tset_variable = {{ which = NE_ec_short_need_{g} value = 0 }}",
            f"\t\tset_variable = {{ which = NE_ec_short_got_{g} value = 0 }}",
            f"\t\tset_variable = {{ which = NE_ec_short_ratio_{g} value = 1 }}",
            f"\t\tset_variable = {{ which = NE_ec_input_used_{m} value = 0 }}",
            "\t}",
            "}",
        ]
    out.append(effect("NE_ec_input_all", inp))
    # ADR-0052：期末存量结算——先扣损耗，再按容量溢出。两者都必须留流水，不得静默抹除。
    # 容量由「该域该组年需求 × STOCK_CAP_YEARS」派生，换域不用改参数（此前契约写的
    # TRADE_CAP=0.25 实际是单笔贸易上限，库存根本没有容量与损耗）。
    settle = []
    for g in GROUPS:
        rate = num(LOSS_RATE_PER_YEAR[g])
        settle += [
            f"set_variable = {{ which = NE_ec_loss_{g} which = NE_ec_stock_{g} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_stock_{g} value = {num(QTY_EPS)} }} }}",
            f"\tmultiply_variable = {{ which = NE_ec_loss_{g} value = {rate} }}",
            "\telse = { set_variable = { which = NE_ec_loss_%s value = 0 } }" % g,
            "}",
            f"subtract_variable = {{ which = NE_ec_stock_{g} which = NE_ec_loss_{g} }}",
            # ADR-0078：容量按**顶端需求**派生（原来用原始需求，等于 1–3 年的产量，永远装不满）。
            f"set_variable = {{ which = NE_ec_stock_cap which = NE_ec_topdem_{g} }}",
            f"multiply_variable = {{ which = NE_ec_stock_cap value = {num(STOCK_CAP_YEARS)} }}",
            f"set_variable = {{ which = NE_ec_spoil_{g} value = 0 }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_stock_{g} which = NE_ec_stock_cap }} }}",
            f"\tset_variable = {{ which = NE_ec_spoil_{g} which = NE_ec_stock_{g} }}",
            f"\tsubtract_variable = {{ which = NE_ec_spoil_{g} which = NE_ec_stock_cap }}",
            f"\tsubtract_variable = {{ which = NE_ec_stock_{g} which = NE_ec_spoil_{g} }}",
            "}",
            f"change_variable = {{ which = NE_ec_cum_loss_{g} which = NE_ec_loss_{g} }}",
            f"change_variable = {{ which = NE_ec_cum_spoil_{g} which = NE_ec_spoil_{g} }}",
            # ADR-0089：商人库存同样按组损耗（只在商人手里，不进域库存）。
            f"set_variable = {{ which = NE_ec_mer_loss_{g} which = NE_ec_mer_stock_{g} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_mer_stock_{g} value = {num(QTY_EPS)} }} }}",
            f"\tmultiply_variable = {{ which = NE_ec_mer_loss_{g} value = {rate} }}",
            f"\telse = {{ set_variable = {{ which = NE_ec_mer_loss_{g} value = 0 }} }}",
            "}",
            f"subtract_variable = {{ which = NE_ec_mer_stock_{g} which = NE_ec_mer_loss_{g} }}",
            f"change_variable = {{ which = NE_ec_cum_mer_loss_{g} which = NE_ec_mer_loss_{g} }}",
            f"change_variable = {{ which = NE_ec_mer_loss which = NE_ec_mer_loss_{g} }}",
            f"change_variable = {{ which = NE_ec_mer_room_{g} which = NE_ec_mer_loss_{g} }}",
        ]
    out.append(effect("NE_ec_stock_settle", settle))
    # ---------------- ADR-0089 商人：本年转售 + 年末结平 ----------------
    # 会计口径（三处必须同时成立，否则「货」或「钱」会凭空出现）：
    #   货：卖出 q 从商人库存转进域库存（stock += q），于是「这 q 是商人供的」不再算本域产出的消耗；
    #   钱：卖的 q × 本地价从**销售额池**切给商人（sales_g −= rev），消费者付的钱不变；
    #   利润：rev − 进货付款（含关税）年末结平，正负都记进中上层财富。
    # 为什么从销售额池切：消费已按本地价把 used × price 记进 sales_g，
    # 商人的那批货不是本域生产者卖的，留在池里等于把钱付给没出货的人。
    # ADR-0095（体积）：93 个域跑同一段代码，收成一条效果 + 93 行调用。
    # ADR-0096（时点）：商人库存先进**本地市场**、消费者按本地价买（于是 sales_g 里有这笔钱），
    # 消费之后再把这笔钱从销售额池切给商人。旧写法把「进货」放在消费之后，
    # 消费者根本没买过商人的货，sales_g 里没有这笔钱，切账只能夹到 0——实测卖出 0.27 却收入 0。
    stock_in = []
    for g in GROUPS:
        stock_in += [
            # 进本地库存，上限是域库存容量（1.0×顶端需求）。
            f"set_variable = {{ which = NE_ec_mer_qty which = NE_ec_mer_stock_{g} }}",
            f"set_variable = {{ which = NE_ec_mer_broom which = NE_ec_topdem_{g} }}",
            f"subtract_variable = {{ which = NE_ec_mer_broom which = NE_ec_stock_{g} }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_mer_broom value = 0 }} }} }} set_variable = {{ which = NE_ec_mer_broom value = 0 }} }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_mer_broom which = NE_ec_mer_qty }} }} }} set_variable = {{ which = NE_ec_mer_qty which = NE_ec_mer_broom }} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_mer_qty value = {num(QTY_EPS)} }} }}",
            f"\tsubtract_variable = {{ which = NE_ec_mer_stock_{g} which = NE_ec_mer_qty }}",
            f"\tchange_variable = {{ which = NE_ec_stock_{g} which = NE_ec_mer_qty }}",
            f"\tset_variable = {{ which = NE_ec_mer_sell_{g} which = NE_ec_mer_qty }}",
            f"\tchange_variable = {{ which = NE_ec_cum_mer_sell_{g} which = NE_ec_mer_qty }}",
            f"\tchange_variable = {{ which = NE_ec_mer_room_{g} which = NE_ec_mer_qty }}",
            "}",
        ]
    out.append(effect("NE_ec_mer_stock_in_one", stock_in))
    stock_in_all = [f"{a} = {{ NE_ec_mer_stock_in_one = yes }}" for a, _m in DOMAINS]
    out.append(effect("NE_ec_mer_stock_in_all", stock_in_all))
    # G-028（2026-11-09）：消费前库存快照。成员阶梯在锚点作用域执行，读的本来就是锚点库存；
    # 本年商人入库之后、消费之前把八组库存各拷一份到 `NE_ec_qstock_{g}`，配额分子只读快照。
    # 快照按域锚点存（与 mer_stock_in_one/_all 同构，不做全图扫描）。
    snap_stock = [f"set_variable = {{ which = NE_ec_qstock_{g} which = NE_ec_stock_{g} }}" for g in GROUPS]
    out.append(effect("NE_ec_snap_stock", snap_stock))
    snap_stock_all = [f"{a} = {{ NE_ec_snap_stock = yes }}" for a, _m in DOMAINS]
    out.append(effect("NE_ec_snap_stock_all", snap_stock_all))
    # 消费之后：只把「真被买走」的那部分货款从销售额池切给商人。
    cut = []
    for g in GROUPS:
        cut += [
            f"set_variable = {{ which = NE_ec_mer_qty which = NE_ec_mer_sell_{g} }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_used_{g} which = NE_ec_mer_qty }} }} }} set_variable = {{ which = NE_ec_mer_qty which = NE_ec_used_{g} }} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_mer_qty value = {num(QTY_EPS)} }} }}",
            f"\tset_variable = {{ which = NE_ec_mer_rev_{g} which = NE_ec_mer_qty }}",
            f"\tmultiply_variable = {{ which = NE_ec_mer_rev_{g} value = {PRICE[g]} }}",
            f"\tmultiply_variable = {{ which = NE_ec_mer_rev_{g} which = NE_ec_price_{g} }}",
            f"\tdivide_variable = {{ which = NE_ec_mer_rev_{g} value = {SCALE} }}",
            # 夹到销售额池：定点舍入下 rev 可能比 sales 多千分之一，少切一点比切出负数安全。
            f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_sales_{g} which = NE_ec_mer_rev_{g} }} }} }} set_variable = {{ which = NE_ec_mer_rev_{g} which = NE_ec_sales_{g} }} }}",
            f"\tsubtract_variable = {{ which = NE_ec_sales_{g} which = NE_ec_mer_rev_{g} }}",
            f"\tchange_variable = {{ which = NE_ec_mer_rev_total which = NE_ec_mer_rev_{g} }}",
            "}",
        ]
    out.append(effect("NE_ec_mer_cut_one", cut))
    cut_all = [f"{a} = {{ NE_ec_mer_cut_one = yes }}" for a, _m in DOMAINS]
    out.append(effect("NE_ec_mer_cut_all", cut_all))
    # 商人结平分两段，刻意不放在同一个时点：
    #   ① NE_ec_mer_pay_all（消费之前）：进货付款从中层 + 上层财富扣。
    #      消费会把钱包花光，付款若排在消费之后就只能夹到 0——实测应付 218 / 实付 183（短 35，
    #      差额就是凭空造的钱）。排在消费前，钱包还在期初水位，本金上限（30%）一定付得出。
    #   ② NE_ec_mer_settle_all（收入之后）：卖出额按商人人口的中/上比例记 gain，利润 = 卖出 − 实付。
    # 两段都夹到 0 并记 mer_short（面板可见），不静默吞账。
    pay_one = [
            "set_variable = { which = NE_ec_mer_short value = 0 }",
            "set_variable = { which = NE_ec_mer_pay_total value = 0 }",
            "if = { limit = { check_variable = { which = NE_ec_mer_due value = 0.001 } }",
            "\tset_variable = { which = NE_ec_mer_share_mid value = 0 }",
            "\tset_variable = { which = NE_ec_mer_cash which = NE_ec_w_middle }",
            "\tchange_variable = { which = NE_ec_mer_cash which = NE_ec_w_upper }",
            "\tif = { limit = { check_variable = { which = NE_ec_mer_cash value = 0.001 } }",
            "\t\tset_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_due }",
            "\t\tmultiply_variable = { which = NE_ec_mer_share_mid which = NE_ec_w_middle }",
            "\t\tdivide_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_cash }",
            "\t}",
            "\tif = { limit = { NOT = { check_variable = { which = NE_ec_w_middle which = NE_ec_mer_share_mid } } } set_variable = { which = NE_ec_mer_share_mid which = NE_ec_w_middle } }",
            "\tsubtract_variable = { which = NE_ec_w_middle which = NE_ec_mer_share_mid }",
            "\tchange_variable = { which = NE_ec_cum_pay_middle which = NE_ec_mer_share_mid }",
            "\tchange_variable = { which = NE_ec_mer_pay_total which = NE_ec_mer_share_mid }",
            "\tset_variable = { which = NE_ec_mer_qcost which = NE_ec_mer_due }",
            "\tsubtract_variable = { which = NE_ec_mer_qcost which = NE_ec_mer_share_mid }",
            "\tif = { limit = { NOT = { check_variable = { which = NE_ec_w_upper which = NE_ec_mer_qcost } } } set_variable = { which = NE_ec_mer_qcost which = NE_ec_w_upper } }",
            "\tsubtract_variable = { which = NE_ec_w_upper which = NE_ec_mer_qcost }",
            "\tchange_variable = { which = NE_ec_cum_pay_upper which = NE_ec_mer_qcost }",
            "\tchange_variable = { which = NE_ec_mer_pay_total which = NE_ec_mer_qcost }",
            # ADR-0097：中上层不足时向下层借。本金按「采集时点」的中上层财富算，但消费者付款
            # 排在商人付款之前、已经从中上层扣过一轮，所以付款时钱包比额度薄（实测短 0.121/年）。
            # 借的量 ≤ 本金的 30%，占下层财富 <0.1%，记 NE_ec_mer_borrow 上面板。
            "\tset_variable = { which = NE_ec_part which = NE_ec_mer_due }",
            "\tsubtract_variable = { which = NE_ec_part which = NE_ec_mer_pay_total }",
            "\tif = { limit = { NOT = { check_variable = { which = NE_ec_part value = 0 } } }",
            "\t\tif = { limit = { NOT = { check_variable = { which = NE_ec_w_lower which = NE_ec_part } } } set_variable = { which = NE_ec_part which = NE_ec_w_lower } }",
            "\t\tsubtract_variable = { which = NE_ec_w_lower which = NE_ec_part }",
            "\t\tchange_variable = { which = NE_ec_cum_pay_lower which = NE_ec_part }",
            "\t\tchange_variable = { which = NE_ec_mer_pay_total which = NE_ec_part }",
            "\t\tchange_variable = { which = NE_ec_mer_borrow which = NE_ec_part }",
            "\t\tif = { limit = { NOT = { check_variable = { which = NE_ec_w_lower value = 0 } } } set_variable = { which = NE_ec_w_lower value = 0 } }",
            "\t}",
            "\tif = { limit = { NOT = { check_variable = { which = NE_ec_w_middle value = 0 } } } set_variable = { which = NE_ec_w_middle value = 0 } }",
            "\tif = { limit = { NOT = { check_variable = { which = NE_ec_w_upper value = 0 } } } set_variable = { which = NE_ec_w_upper value = 0 } }",
            "}",
            "set_variable = { which = NE_ec_mer_short which = NE_ec_mer_due }",
            "subtract_variable = { which = NE_ec_mer_short which = NE_ec_mer_pay_total }",
            "change_variable = { which = NE_ec_cum_mer_pay which = NE_ec_mer_pay_total }",
            "change_variable = { which = NE_ec_cum_mer_pay_nominal which = NE_ec_mer_due }",
    ]
    out.append(effect("NE_ec_mer_pay_one", pay_one))
    pay = [f"{a} = {{ NE_ec_mer_pay_one = yes }}" for a, _m in DOMAINS]
    out.append(effect("NE_ec_mer_pay_all", pay))
    rev_one = [
            "if = { limit = { check_variable = { which = NE_ec_mer_rev_total value = 0.001 } }",
            "\tset_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_rev_total }",
            "\tif = { limit = { check_variable = { which = NE_ec_mer_pop value = 0.001 } }",
            "\t\tset_variable = { which = NE_ec_mer_cash which = NE_ec_mpop_middle }",
            # 分母必须是「中+上人口」，不是商人人口：mer_pop 已乘过 5%，拿它当分母会把分成放大 20 倍
            # （2026-11-02 实测：中层 +161、上层 −153）。
            "\t\tdivide_variable = { which = NE_ec_mer_cash which = NE_ec_mer_pop }",
            f"\t\tmultiply_variable = {{ which = NE_ec_mer_cash value = {num(MER_POP_SHARE)} }}",
            "\t\tmultiply_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_cash }",
            "\t}",
            "\tif = { limit = { check_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_rev_total } } set_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_rev_total } }",
            "\tchange_variable = { which = NE_ec_w_middle which = NE_ec_mer_share_mid }",
            "\tchange_variable = { which = NE_ec_cum_gain_middle which = NE_ec_mer_share_mid }",
            "\tset_variable = { which = NE_ec_mer_qcost which = NE_ec_mer_rev_total }",
            "\tsubtract_variable = { which = NE_ec_mer_qcost which = NE_ec_mer_share_mid }",
            "\tchange_variable = { which = NE_ec_w_upper which = NE_ec_mer_qcost }",
            "\tchange_variable = { which = NE_ec_cum_gain_upper which = NE_ec_mer_qcost }",
            "}",
            "change_variable = { which = NE_ec_cum_mer_rev which = NE_ec_mer_rev_total }",
            "set_variable = { which = NE_ec_mer_profit which = NE_ec_mer_rev_total }",
            "subtract_variable = { which = NE_ec_mer_profit which = NE_ec_mer_pay_total }",
            "change_variable = { which = NE_ec_cum_mer_profit which = NE_ec_mer_profit }",
    ]
    out.append(effect("NE_ec_mer_rev_one", rev_one))
    rev = [f"{a} = {{ NE_ec_mer_rev_one = yes }}" for a, _m in DOMAINS]
    out.append(effect("NE_ec_mer_settle_all", rev))
    # ADR-0060：每个域开局给半仓库存（= 参考库存水位），一次性闸门。
    # 没有它：库存恒为 0 → 目标价恒为上界 → 开局八组全顶格，三域同价，贸易永远不启动。
    # 记作期初库存，不进 cum_out、不产生收入。
    # ADR-0083：基数必须是**顶端需求**（容量与参考水位的同源量）。第十三轮按原始需求算，
    # 实测原始÷顶端中位 2.92 → 种子 = 1.46 倍容量：1446 年初 489/744 格超容量、
    # 当年溢出 10% 产量、721/744 格目标价直接撞 0.25，价格全落在 0.812。
    seed = [f"if = {{ limit = {{ NOT = {{ has_province_flag = NE_ec_stock_seeded }} }}"]
    for g in GROUPS:
        seed += [
            f"\tset_variable = {{ which = NE_ec_seed which = NE_ec_topdem_{g} }}",
            f"\tmultiply_variable = {{ which = NE_ec_seed value = {num(STOCK_CAP_YEARS * INIT_STOCK_SHARE)} }}",
            # G-010：期初库存 ±10% 确定性抖动（$J$ 是 0.90..1.10 的乘子，构建期按省 ID 算好）。
            # 不加这一条，stock ≡ 0.5×topdem ≡ 买方缺口目标，首年缺口恒为 0，价格再分叉也无货可买。
            "\tmultiply_variable = { which = NE_ec_seed value = $J$ }",
            # 必须同时记进期初库存：否则商品账的「期末 = 期初 + 产量 + 进口 − …」会多出一笔无来源的货。
            f"\tchange_variable = {{ which = NE_ec_stock_{g} which = NE_ec_seed }}",
            f"\tchange_variable = {{ which = NE_ec_open_stock_{g} which = NE_ec_seed }}",
            # ADR-0060 说这批货「记作期初库存、不是产量、不进 cum_out」。但**跨存档对账**不知道这件事：
            # 拿未种子的档当基线，整笔种子会变成「凭空多出来的货」（实测 1816 粮食残差 4.19 = 半仓 4193）。
            # 单列一条流水，四本账才能跨过种子年对平。
            f"\tchange_variable = {{ which = NE_ec_cum_seed_{g} which = NE_ec_seed }}",
        ]
    seed += ["\tset_province_flag = NE_ec_stock_seeded", "}"]
    out.append(effect("NE_ec_seed_stock", seed))
    for cls in POPS:
        out.append(effect(f"NE_ec_prepare_consume_{cls}", prepare_consume(cls)))
    # ADR-0062 / ADR-0063：消费 = 两段。
    #   第一段 ladder：三轨各自走四个台阶，四档共用一个完成率；缺货只缩该组、不阻断台阶。
    #   第二段 over：走完四步且预算仍有剩余的阶层，才允许继续买（单组顶到 OVER_CAP）。
    # 预算池仍是**单一**的（2026-10-31 的教训：八组各自按「全部财富」估算可负担量，
    # 叠加后能透支到财富为负再夹回 0，差额却记进销售额——等于凭空造钱）。
    pre = ["set_variable = { which = NE_ec_budget which = NE_ec_w }", setv("NE_ec_spent", 0)]
    pre_over = ["set_variable = { which = NE_ec_budget which = NE_ec_w }"]   # 不清 spent：要接上阶梯的花费
    for cls in POPS:
        out.append(effect(f"NE_ec_ladder_{cls}", pre + ladder_consume(cls)))
    for cls in POPS:
        out.append(effect(f"NE_ec_over_{cls}", pre_over + over_consume(cls)))
    copy_sat = []
    for cls in POPS:
        copy_sat.append(effect(f"NE_ec_copy_sat_{cls}", [f"set_variable = {{ which = NE_ec_sat_{g}_{cls} which = $M$ }}" for g in GROUPS]))
    out += copy_sat
    # ADR-0051：收入不再按固定份额分配，改按要素。工资 → 市场下层就业者，地租 → 上层，
    # 利润是剩余 → 中层（可为负，负则中层财富下降，由人口反馈自然收缩）。
    revenue = [f"set_variable = {{ which = NE_ec_dbg_out_{c} which = NE_ec_w_{c} }}" for c in POPS]
    revenue += [setv("NE_ec_revenue", 0), setv("NE_ec_tax", 0), setv("NE_ec_tax_total", 0)]
    revenue += [setv(f"NE_ec_transfer_{cls}", 0) for cls in POPS]
    # ADR-0075：收入分配改「成员先分、锚点吃余数」。
    # 逐省逐组把 income 截到 0.001，591 省 × 8 组一年最多漏 2.4；再加上
    # 「有销售额但本域该组产量为 0」的组合（1449 实测 21 组、合计 3.6），钱会凭空消失。
    # 让锚点拿 `销售额 − Σ成员已分` 的差额，这两笔都会回到锚点，货币守恒才可能归零。
    def income_block(member_mode):
        lines = []
        for g in GROUPS:
            lines.append("set_variable = { which = NE_ec_income value = 0 }")
            if member_mode:
                lines += [
                    f"if = {{ limit = {{ check_variable = {{ which = NE_ec_x_mout_{g} value = {num(QTY_EPS)} }} }}",
                    f"\tset_variable = {{ which = NE_ec_income which = NE_ec_x_sales_{g} }}",
                    f"\tmultiply_variable = {{ which = NE_ec_income which = NE_ec_prod_{g} }}",
                    f"\tdivide_variable = {{ which = NE_ec_income which = NE_ec_x_mout_{g} }}",
                    "}",
                    # 记下本组收入，由调用方累加到锚点的 income_sum_g
                    f"set_variable = {{ which = NE_ec_x_income_{g} which = NE_ec_income }}",
                ]
            else:
                lines += [
                    f"if = {{ limit = {{ check_variable = {{ which = NE_ec_x_sales_{g} value = {num(QTY_EPS)} }} }}",
                    f"\tset_variable = {{ which = NE_ec_income which = NE_ec_x_sales_{g} }}",
                    f"\tsubtract_variable = {{ which = NE_ec_income which = NE_ec_income_sum_{g} }}",
                    f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_income value = 0 }} }} }} set_variable = {{ which = NE_ec_income value = 0 }} }}",
                    "}",
                ]
            # 2026-11-02（用户选 a）：锚点也要留下「本组收入」，否则面板上产值无法逐组拆开核对。
            # 放在 if 外面：销售额低于阈值时也要写成 0，否则会留上一年的残值。
            lines.append(f"set_variable = {{ which = NE_ec_x_income_{g} which = NE_ec_income }}")
            lines.append("change_variable = { which = NE_ec_revenue which = NE_ec_income }")
        return lines
    income_start = len(revenue)
    revenue += income_block(True)
    income_end = len(revenue)
    # ADR-0072：要素份额**按省派生** = pop(c) × 篮子额(c) × 调整系数 ÷ 三者合计。
    # 旧写法是全局常数 0.342 / 0.163，在人口结构偏离全国平均的省会必然失配
    # （5252 上层占 10.8%，应得 29.8% 却只拿 16.3%，年年吃本金）。
    # 精度纪律 A12：先乘后除 —— 写成「产值 × v_c ÷ v_total」，不要先算 share。
    revenue += [
        # 老档没有调整系数时惰性补 m（ADR-0127：写 1 会让 --mode load 静默退回 m=1）。
        f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_share_adj_{cls} value = 0.01 }} }} }} "
        f"set_variable = {{ which = NE_ec_share_adj_{cls} value = {num(SHARE_ADJ_LOWER_M) if cls == 'lower' else 1} }} }}"
        for cls in POPS
    ]
    for cls in POPS:
        revenue += [
            # G-025（2026-11-09）：EU4 脚本数是 3 位定点，直接写 BASKET_PER_K 会把
            # 0.015955→0.015（−6.0%）、0.033729→0.033、0.08336→0.083，份额与工资逐年偏低。
            # 先按千分位取整再 ÷1000，把有效位留在整数段。
            f"set_variable = {{ which = NE_ec_v_{cls} value = {num(BASKET_PER_K[cls] * 1000)} }}",
            f"divide_variable = {{ which = NE_ec_v_{cls} value = 1000 }}",
            f"multiply_variable = {{ which = NE_ec_v_{cls} which = NE_ec_pop_{cls} }}",
            # ADR-0127：保存乘 m 之前的原值（只在 lower 生成，否则会被 upper/middle 覆盖）。
            *([f"set_variable = {{ which = NE_ec_v_lower_pre which = NE_ec_v_lower }}"] if cls == "lower" else []),
            f"multiply_variable = {{ which = NE_ec_v_{cls} which = NE_ec_share_adj_{cls} }}",
        ]
        # ADR-0071：不再乘 market_share —— 全体人口都在市场里，下层份额直接用全量下层人口。
        # 仍然不能用 NE_ec_mpop_lower：它在锚点上已被 collect 累加成域合计（坑集 A5 同源）。
    # ADR-0127 §5.5 (C)：逐省份额天花板。m 只抬「还没到 S_MAX」的省，抬到即停；
    # 基线已超过天花板的省回退原值，不砍存量。S_MAX >= 0.999 时系数除零 ⇒ 整段不生成。
    if SHARE_ADJ_LOWER_MAX < 0.999:
        revenue += [
            "set_variable = { which = NE_ec_v_cap which = NE_ec_v_middle }",
            "change_variable = { which = NE_ec_v_cap which = NE_ec_v_upper }",
            f"multiply_variable = {{ which = NE_ec_v_cap value = {num(SHARE_ADJ_LOWER_MAX/(1-SHARE_ADJ_LOWER_MAX))} }}",
            "if = { limit = { check_variable = { which = NE_ec_v_lower which = NE_ec_v_cap } }",
            "  if = { limit = { check_variable = { which = NE_ec_v_lower_pre which = NE_ec_v_cap } }",
            "    set_variable = { which = NE_ec_v_lower which = NE_ec_v_lower_pre } }",
            "  else = { set_variable = { which = NE_ec_v_lower which = NE_ec_v_cap } } }",
        ]
    revenue += [
        "set_variable = { which = NE_ec_v_total which = NE_ec_v_lower }",
        "change_variable = { which = NE_ec_v_total which = NE_ec_v_middle }",
        "change_variable = { which = NE_ec_v_total which = NE_ec_v_upper }",
        "set_variable = { which = NE_ec_wage value = 0 }",
        "set_variable = { which = NE_ec_rent value = 0 }",
        f"if = {{ limit = {{ check_variable = {{ which = NE_ec_v_total value = {num(QTY_EPS)} }} }}",
        "set_variable = { which = NE_ec_wage which = NE_ec_revenue }",
        "multiply_variable = { which = NE_ec_wage which = NE_ec_v_lower }",
        "divide_variable = { which = NE_ec_wage which = NE_ec_v_total }",
        "set_variable = { which = NE_ec_rent which = NE_ec_revenue }",
        "multiply_variable = { which = NE_ec_rent which = NE_ec_v_upper }",
        "divide_variable = { which = NE_ec_rent which = NE_ec_v_total }",
        "}",
        "set_variable = { which = NE_ec_profit which = NE_ec_revenue }",
        "subtract_variable = { which = NE_ec_profit which = NE_ec_wage }",
        "subtract_variable = { which = NE_ec_profit which = NE_ec_rent }",
    ]
    for cls, src in (("lower", "NE_ec_wage"), ("middle", "NE_ec_profit"), ("upper", "NE_ec_rent")):
        revenue += [
            # ADR-0042：毛额入账，税作为显式财富流出再扣一次。
            f"set_variable = {{ which = NE_ec_gain_{cls} which = {src} }}",
            f"change_variable = {{ which = NE_ec_w_{cls} which = {src} }}",
            f"set_variable = {{ which = NE_ec_tax_{cls} value = 0 }}",
            # 利润为负时不征税（负税等于补贴），只让它扣财富。
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_gain_{cls} value = {num(MONEY_EPS)} }} }}",
            f"\tset_variable = {{ which = NE_ec_tax_{cls} which = NE_ec_gain_{cls} }}",
            f"\tmultiply_variable = {{ which = NE_ec_tax_{cls} which = NE_ec_tax_rate_{cls} }}",
            f"\tchange_variable = {{ which = NE_ec_tax which = NE_ec_tax_{cls} }}",
            f"\tchange_variable = {{ which = NE_ec_tax_total which = NE_ec_tax_{cls} }}",
            f"\tsubtract_variable = {{ which = NE_ec_w_{cls} which = NE_ec_tax_{cls} }}",
            "}",
        ]
    # ADR-0072（2026-11-01 第八轮）：税 100% 回流，改**按人口**返还。
    # 旧写法按「三轨当期消费占比」返还 —— 不消费的省分不到，那部分钱直接消失：
    # 1449→1451 实测税 18.743 只回流 17.198，缺口 1.545，是货币守恒 −1.716 的主因。
    refund = [
        "set_variable = { which = NE_ec_pop_total which = NE_ec_pop_lower }",
        "change_variable = { which = NE_ec_pop_total which = NE_ec_pop_middle }",
        "change_variable = { which = NE_ec_pop_total which = NE_ec_pop_upper }",
        f"if = {{ limit = {{ check_variable = {{ which = NE_ec_tax_total value = {num(MONEY_EPS)} }} }}",
        # ADR-0077：回流池先按比例算一次，再「两轨按份额、上层吃余数」分完。
        # 旧写法三轨各自 trunc(税 × 人口份额)，每省每层丢 ≤0.001 —— 591 省一年丢近 1.8，
        # 实测 1447→1448 税 39.843 只回流 38.923，缺口 0.920，全是这类截断。
        # G-002：净税分账。net = 税 × TREASURY_SHARE 写入 owner 的国库池；
        # 回流 = 税 − net（减法而非再乘一次，保证 refund + net ≡ 税，逐位相等）。
        # 无主省：has_owner 不成立 → net = 0、全额回流，税不凭空消失。
        #
        # ⚠ 作用域（契约坑集 E1；计划.md「PREV 复制的是同名变量」）：进了 `owner = { }`
        # 之后，第二个 `which` 只在**当前作用域（国）**里找变量，读不到省上的
        # `NE_ec_net_tax`（缺失按 0 读，V2），所以 pool 会恒 +0。跨一层只能靠
        # `which = PREV` 复制**同名**变量：先在省上把净税落到同名单 `NE_ec_treasury_delta`，
        # 进 owner 后同名拷回，再并入 pool。不要改回 `which = NE_ec_net_tax`。
        #
        # ⚠ 门控用 `owner = { exists = yes }`，不要用 `exists = owner` 或 `has_owner = yes`：
        # 前者是「省作用域里查国家存在」→ 恒不成立（原版整棵脚本 0 处用法）；
        # 后者在原版也不存在（只有 has_owner_culture / _religion 等派生触发）。
        # 用错的后果：每个省都被赶进 else 支，净税清零、pool 一次不写
        # （2026-11-09 跑测实测症状）。
        f"\tset_variable = {{ which = NE_ec_net_tax which = NE_ec_tax_total }}",
        f"\tmultiply_variable = {{ which = NE_ec_net_tax value = {num(TREASURY_SHARE)} }}",
        "\tif = { limit = { owner = { exists = yes } }",
        "\t\tset_variable = { which = NE_ec_refund_pool which = NE_ec_tax_total }",
        "\t\tsubtract_variable = { which = NE_ec_refund_pool which = NE_ec_net_tax }",
        # share=0 时净税恒 0：这一支不执行，国库池连写都不写（真正的零行为，不是加 0）。
        # 结算就地进行（逐省 → owner），不用 every_country：「新经济链无全图扫描」是 P0 硬不变量
        # （verify_p1a.py:88）。池是瞬态量，结算后归零，不跨年累积。
        "\t\tif = { limit = { check_variable = { which = NE_ec_net_tax value = 0.001 } }",
        "\t\t\tset_variable = { which = NE_ec_treasury_delta which = NE_ec_net_tax }",
        "\t\t\towner = {",
        # 池缺失时先建 0：check_variable 是 `>=` 且缺失按 0 读（V1），必须用正阈值 0.001，
        # 用 `value = -1` 的守卫对缺失变量恒真（0 ≥ −1）→ 永远不会初始化 → change 空操作。
        "\t\t\t\tif = { limit = { NOT = { check_variable = { which = NE_ec_treasury_pool value = 0.001 } } } set_variable = { which = NE_ec_treasury_pool value = 0 } }",
        "\t\t\t\tset_variable = { which = NE_ec_treasury_delta which = PREV }",
        "\t\t\t\tchange_variable = { which = NE_ec_treasury_pool which = NE_ec_treasury_delta }",
        "\t\t\t\tNE_ec_treasury_settle = yes",
        "\t\t\t}",
        "\t\t}",
        "\t}",
        "\telse = {",
        "\t\tset_variable = { which = NE_ec_net_tax value = 0 }",
        "\t\tset_variable = { which = NE_ec_refund_pool which = NE_ec_tax_total }",
        "\t}",
        f"\tset_variable = {{ which = NE_ec_transfer_lower value = 0 }}",
        f"\tset_variable = {{ which = NE_ec_transfer_middle value = 0 }}",
        f"\tset_variable = {{ which = NE_ec_transfer_upper value = 0 }}",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_pop_total value = {num(QTY_EPS)} }} }}",
    ]
    for cls in ("lower", "middle"):
        refund += [
            f"\t\tset_variable = {{ which = NE_ec_transfer_{cls} which = NE_ec_refund_pool }}",
            f"\t\tmultiply_variable = {{ which = NE_ec_transfer_{cls} which = NE_ec_pop_{cls} }}",
            f"\t\tdivide_variable = {{ which = NE_ec_transfer_{cls} which = NE_ec_pop_total }}",
        ]
    refund += [
        # 上层吃余数：Σ三轨 ≡ 回流池，逐位相等（与 ADR-0075 的收入余数法同构）。
        "\t\tset_variable = { which = NE_ec_transfer_upper which = NE_ec_refund_pool }",
        "\t\tsubtract_variable = { which = NE_ec_transfer_upper which = NE_ec_transfer_lower }",
        "\t\tsubtract_variable = { which = NE_ec_transfer_upper which = NE_ec_transfer_middle }",
        f"\t\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_transfer_upper value = 0 }} }} }} set_variable = {{ which = NE_ec_transfer_upper value = 0 }} }}",
        "\t}",
        # 兜底：本省三轨人口全为 0（无人省）时把全部回流给下层，税额绝不允许凭空消失。
        "\telse = {",
        "\t\tset_variable = { which = NE_ec_transfer_lower which = NE_ec_refund_pool }",
        "\t\tset_variable = { which = NE_ec_transfer_upper value = 0 }",
        "\t}",
    ]
    for cls in POPS:
        refund += [f"\tchange_variable = {{ which = NE_ec_w_{cls} which = NE_ec_transfer_{cls} }}"]
    refund += ["}"]
    # 破产夹底：利润为负或支出超支时财富不得为负，否则下一期会出现「负财富仍能消费」。
    refund += [f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} value = 0 }} }} }} set_variable = {{ which = NE_ec_w_{cls} value = 0 }} }}" for cls in POPS]
    revenue += refund
    out.append(effect("NE_ec_revenue_one", revenue))
    # 锚点版：只把「算 income」那一段换成吃余数，其余（份额、税、回流）逐字相同。
    out.append(effect("NE_ec_revenue_anchor", revenue[:income_start] + income_block(False) + revenue[income_end:]))
    sol = [
        # ADR-0090/0091：**信号就绪标记**，本体据此决定要不要把 sat_food 当饥饿信号。
        # 必须写在 SoL 之后算完的这一步，而不是 bootstrap：bootstrap 在年度脉冲最前面，
        # 那时 sat_food 还没算过（默认 0），本体会把「还没算」误判成「全面饥荒」把人杀光。
        "set_variable = { which = NE_ec_in_dom value = 1 }",
    ]
    for cls in POPS:
        sol += [
            setv(f"NE_ec_sol_{cls}", 0),
            f"set_variable = {{ which = NE_ec_tmp which = NE_ec_sat_food_{cls} }}", "multiply_variable = { which = NE_ec_tmp value = %s }" % num(SOL_GROUP_W["food"]), f"change_variable = {{ which = NE_ec_sol_{cls} which = NE_ec_tmp }}",
            f"set_variable = {{ which = NE_ec_tmp which = NE_ec_sat_daily_{cls} }}", f"change_variable = {{ which = NE_ec_tmp which = NE_ec_sat_tool_{cls} }}", "multiply_variable = { which = NE_ec_tmp value = %s }" % num(SOL_GROUP_W["life"]), f"change_variable = {{ which = NE_ec_sol_{cls} which = NE_ec_tmp }}",
            f"set_variable = {{ which = NE_ec_tmp which = NE_ec_sat_clothleather_{cls} }}", f"change_variable = {{ which = NE_ec_tmp which = NE_ec_sat_drink_{cls} }}", f"change_variable = {{ which = NE_ec_tmp which = NE_ec_sat_utensil_{cls} }}", "multiply_variable = { which = NE_ec_tmp value = %s }" % num(SOL_GROUP_W["comfort"]), f"change_variable = {{ which = NE_ec_sol_{cls} which = NE_ec_tmp }}",
            f"set_variable = {{ which = NE_ec_tmp which = NE_ec_sat_treasure_{cls} }}", f"change_variable = {{ which = NE_ec_tmp which = NE_ec_sat_spice_{cls} }}", "multiply_variable = { which = NE_ec_tmp value = %s }" % num(SOL_GROUP_W["luxury"]), f"change_variable = {{ which = NE_ec_sol_{cls} which = NE_ec_tmp }}",
        ]
    # ADR-0071：自给的满足率混合（blend）随自给部门一起删除——满足率就是买到量 ÷ 需求。
    # 面板上原来单列的「自给 X」也一并去掉。
    # G-018（2026-11-09）：面板「空腹」读的必须是**本省本年**的值。
    # `NE_development.txt` 只在「整跑月」写 NE_pop_hg_*，而 AI 国 12 个月才整跑一次 ⇒ 面板最多陈旧
    # 11 个月，AI 省更是常年 0（1445.1.1 存档：1821 sat_food_lower=0.041 而 dsp_hg_lower=0）。
    # sol_one 跑在消费之后、accumulate 之前，本年的 NE_ec_sat_food_* 刚算完，就在这里按本体同一公式
    # 复写一份：空腹 = TOP − sat_food，再夹到 ≥0。TOP 取 NE_development.txt:898/905/912 的传参
    # （0.85 / 1.00 / 1.00）——那边是人口侧的唯一真源，这里只读不改。
    # accumulate 在 sol_one 之后，会把这份新值 ×100 复制进 dsp_hg_*，面板与 tooltip 因此同年同源。
    for _cls, _stem, _top in (("lower", "tax", 0.85),
                              ("middle", "production", 1.00),
                              ("upper", "manpower", 1.00)):
        sol += [
            f"set_variable = {{ which = NE_pop_hg_{_stem} value = {num(_top)} }}",
            f"subtract_variable = {{ which = NE_pop_hg_{_stem} which = NE_ec_sat_food_{_cls} }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_pop_hg_{_stem} value = 0 }} }} }} "
            f"set_variable = {{ which = NE_pop_hg_{_stem} value = 0 }} }}",
        ]
    # G-024（2026-11-09）：9 个**逐省**显示量就地写，不再指望 accumulate 的复制。
    # 1446 实机档：2800 个成员省里 1591 个 dsp_hg_lower=0 而本地 NE_pop_hg_tax>0。根因是
    # 这三组只在 accumulate 的 disp_g 段写，而 disp_g 走 `dsp_gate`（AI 成员省不写）+ display_one
    # （只由玩家省调用）⇒ AI 省永远读不到本省值。它们本来就是本省量，没有任何理由从锚点复制。
    # 乘数口径与 disp_g（本文件 br/dr/hg 段）逐字相同：hg ×100（百分数）、br/dr ×0.1（‰/月 → %/月）。
    for _cls, _stem in (("lower", "tax"), ("middle", "production"), ("upper", "manpower")):
        sol += [
            f"set_variable = {{ which = NE_ec_dsp_hg_{_cls} which = NE_pop_hg_{_stem} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_hg_{_cls} value = 100 }}",
            f"set_variable = {{ which = NE_ec_dsp_br_{_cls} which = NE_pop_br_{_stem} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_br_{_cls} value = 0.1 }}",
            f"set_variable = {{ which = NE_ec_dsp_dr_{_cls} which = NE_pop_dr_{_stem} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_dr_{_cls} value = 0.1 }}",
        ]
    out.append(effect("NE_ec_sol_one", sol))
    price = []
    for g in GROUPS:
        price += [
            f"set_variable = {{ which = NE_ec_prev_price_{g} which = NE_ec_price_{g} }}",
            # ADR-0059：参考库存 = 0.5 × 容量，价格在此为 1.0。
            # ADR-0078（2026-11-02）：基数从「原始需求」改成「顶端需求」——产量就是按顶端需求
            # 校准的（ADR-0066），两边必须同源。旧口径下参考水位相当于 1–3 年产量，经济永远填不满，
            # 价格被长期顶在 2–3；而顶到容量的格子砸到 0.48，中间地带几乎为空（19/128）。
            # ADR-0083（2026-11-02 第十四轮）：参考量改成与「全年平均库存」同量纲——
            # 下面比较的是 open + 0.5×产量（含半个流量），参考量也必须含：
            # PRICE_REF_AVG_SHARE = 0.5（半容量）+ 0.5（半流量）= 1.0 × 顶端需求。
            # 旧口径拿纯存量的 0.5 去比含流量的 1.0，等于把「正常价」定义成空仓库：
            # 半仓 + 满产 → 目标价判成 2 倍过剩 → 撞 0.25（1446 年 721/744 格实证）。
            f"set_variable = {{ which = NE_ec_ref which = NE_ec_topdem_{g} }}",
            f"multiply_variable = {{ which = NE_ec_ref value = {num(PRICE_REF_AVG_SHARE)} }}",
            # ADR-0081（2026-11-02）：价格改用**全年平均库存**，不再用年末那一瞬的存量。
            # 年度脉冲是「生产一次囤到满 → 消费慢慢吃掉」，年末正好是全年最低点：
            # 实测 1449 年 128 个格子里 83 个库存低于半参考水位，而其中绝大多数在贸易时
            # （= 刚收完产）是够的——食品全年 Σ缺口 3,020、Σ可售 41,110，却一笔没成交，
            # 就是因为买方在贸易时刚收完产、缺口为 0。用年末存量定价＝用谷底给全年定价，必然偏高。
            # 平均库存 = 年初存量 + 半个年产量（`open_stock` 在 reset_market 里记的是产出前的存量）。
            # ADR-0087（2026-11-02）：定价的「供给」必须含**净进口**。
            # 旧口径只算 open + 0.5×本域产量，进口当年一分钱也不进公式——所以进口再多也压不住价
            # （实测囤货把进口从 10.8 拉到 33.9，自给域价格中位 0.506→0.512）。
            # 现在改成 open + 0.5×(产量 + 进口 − 出口)：进口立刻压低价格、出口立刻抬价。
            f"set_variable = {{ which = NE_ec_stock_avg which = NE_ec_open_stock_{g} }}",
            f"set_variable = {{ which = NE_ec_tmp2 which = NE_ec_market_out_{g} }}",
            f"change_variable = {{ which = NE_ec_tmp2 which = NE_ec_import_{g} }}",
            f"subtract_variable = {{ which = NE_ec_tmp2 which = NE_ec_export_{g} }}",
            f"multiply_variable = {{ which = NE_ec_tmp2 value = {num(PRICE_STOCK_AVG_HALF)} }}",
            "change_variable = { which = NE_ec_stock_avg which = NE_ec_tmp2 }",
            # 净出口为负时供给可能算成负数——先夹到 0，交给下面的「库存≈0 取上界」处理。
            "if = { limit = { NOT = { check_variable = { which = NE_ec_stock_avg value = 0 } } } set_variable = { which = NE_ec_stock_avg value = 0 } }",
            # 库存为 0 时目标价直接取上界（旧写法是「价格<0.25 置 1」，等于把短缺当成正常）。
            f"set_variable = {{ which = NE_ec_target value = {num(PRICE_HARD_MAX)} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_stock_avg value = {num(QTY_EPS)} }} }}",
            f"\tset_variable = {{ which = NE_ec_target which = NE_ec_ref }}",
            f"\tdivide_variable = {{ which = NE_ec_target which = NE_ec_stock_avg }}",
            "\tsubtract_variable = { which = NE_ec_target value = 1 }",
            f"\tmultiply_variable = {{ which = NE_ec_target value = {num(PRICE_TARGET_K)} }}",
            "\tchange_variable = { which = NE_ec_target value = 1 }",
            f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_target value = {num(PRICE_HARD_MAX)} }} }} set_variable = {{ which = NE_ec_target value = {num(PRICE_HARD_MAX)} }} }}",
            f"\telse_if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_target value = {num(PRICE_HARD_MIN)} }} }} }} set_variable = {{ which = NE_ec_target value = {num(PRICE_HARD_MIN)} }} }}",
            "}",
            # 2026-11-03（用户：tooltip 里看不到目标价是多少）：把定价的三个输入落成显示变量。
            # 旧版 dsp_ref / dsp_avg 只在 seed 里置 0、**从来没有写过**，所以面板一直显示「参考平均库存 0
            # 全年平均库存 0」——玩家无法判断价格是被库存压下去的还是被钳住的。这里补上真实值。
            # 量纲：与 topdem / stock 同为千分制原值，面板不折（ADR-0044 的 2026-11-02 裁定）。
            f"set_variable = {{ which = NE_ec_dsp_ref_{g} which = NE_ec_ref }}",
            f"set_variable = {{ which = NE_ec_dsp_avg_{g} which = NE_ec_stock_avg }}",
            f"set_variable = {{ which = NE_ec_dsp_sratio_{g} value = 0 }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_ref value = {num(QTY_EPS)} }} }} "
            f"set_variable = {{ which = NE_ec_dsp_sratio_{g} which = NE_ec_stock_avg }} "
            f"divide_variable = {{ which = NE_ec_dsp_sratio_{g} which = NE_ec_ref }} }}",
            # ADR-0087：一价定律的上半条——本地价不能高过「今年真买得到的进口报价 + 运费」。
            # 现实里没人会花 4.0 买本地货，如果 0.6 就能从隔壁进；旧口径允许 4.0 与 0.65 长期并存
            # （实测相邻域同组价差中位 0.30、p75 1.60，而运费门槛只有 0.05）。
            # 只对本年**实际成交过**的格子生效：没买到的域没有平价可依，仍按库存定价。
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_min_quote_{g} value = {num(QTY_EPS)} }} check_variable = {{ which = NE_ec_target which = NE_ec_min_quote_{g} }} }}",
            f"\tset_variable = {{ which = NE_ec_target which = NE_ec_min_quote_{g} }}",
            "}",
            f"set_variable = {{ which = NE_ec_target_price_{g} which = NE_ec_target }}",
            # 不设单期变动上限（ADR-0059 明文）：只靠 SMOOTH 提供黏性，单期最大跳变 ≈ 0.94。
            f"multiply_variable = {{ which = NE_ec_price_{g} value = {num(1 - PRICE_SMOOTH)} }}",
            f"multiply_variable = {{ which = NE_ec_target value = {num(PRICE_SMOOTH)} }}",
            f"change_variable = {{ which = NE_ec_price_{g} which = NE_ec_target }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_price_{g} value = {num(PRICE_HARD_MAX)} }} }} set_variable = {{ which = NE_ec_price_{g} value = {num(PRICE_HARD_MAX)} }} }}",
            f"else_if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_price_{g} value = {num(PRICE_HARD_MIN)} }} }} }} set_variable = {{ which = NE_ec_price_{g} value = {num(PRICE_HARD_MIN)} }} }}",
        ]
    out.append(effect("NE_ec_price_one", price))
    # ADR-0090：EC 不再写人口。原来的 `NE_ec_population_one`（年度乘子 + 10/3/1 地板）
    # 已整段删除——人口结算权归本体 `NE_dev_monthly_progress`（月度，ADR-0091）。
    # 这里保留一句注释而不是留空函数，是为了让后来 grep 到的人知道它去哪了。
    # G-008 乙′（2026-11-09）：**删掉 `$A$ = {` 外壳**。脚本效果本来就在调用方作用域执行，
    # 调用点已经在成员省；`$B$ = {` 进入极点省后，内层 `PREV` 自然指回成员省。
    # 为什么不用 `A = THIS`：EU4 的 THIS 只能作效果目标、不能作作用域入口（Wiki/Scopes），
    # 展开成 `THIS = {` 后不压栈，`PREV` 会折到锚点 → 读到 0 → **静默零迁移**，verify 也看不出来。
    # 迁移方向仍是「成员 → 极点」（人口流向 SoL 更高的一侧）；迁出量 = 迁入量，
    # 由同一个 `NE_ec_migration` 值在极点省加、回成员省减来保证。
    # ---- G-008 d：两遍聚合封顶（极点单阶层年增 ≤ MIGRATE_POLE_CAP）----
    # 为什么不能单遍夹：封顶约束的是「Σ 本域所有成员 → 同一极点」，必须见完所有成员才能定 scale。
    # 第一遍只汇总 pot（不动人口）；极点算 scale；第二遍才按同一个 scale 加/减（守恒不变）。
    out.append(effect("NE_ec_migrate_pot_one", [
        # 与 migrate_one 同一条公式，唯一差别：结果累到极点的 NE_ec_mig_pot_<POP>，不改人口。
        "set_variable = { which = NE_ec_sol_a which = $SOL$ }",
        "set_variable = { which = NE_ec_mig_pop which = $POP$ }",
        "$B$ = {",
        "\tset_variable = { which = NE_ec_sol_b which = $SOL$ }",
        "\tset_variable = { which = NE_ec_sol_a which = PREV }",
        "\tset_variable = { which = NE_ec_mig_pop which = PREV }",
        "\tset_variable = { which = NE_ec_migration value = 0 }",
        "\tset_variable = { which = NE_ec_migrate_rate which = NE_ec_sol_b }",
        "\tsubtract_variable = { which = NE_ec_migrate_rate which = NE_ec_sol_a }",
        "\tif = { limit = { check_variable = { which = NE_ec_migrate_rate value = %s } }" % num(MIGRATE_MIN_SOL_DELTA),
        "\t\tmultiply_variable = { which = NE_ec_migrate_rate value = %s }" % num(MIGRATE_RATE),
        "\t\tif = { limit = { check_variable = { which = NE_ec_migrate_rate value = %s } } set_variable = { which = NE_ec_migrate_rate value = %s } }" % (num(MIGRATE_CAP), num(MIGRATE_CAP)),
        "\t\tset_variable = { which = NE_ec_migration which = NE_ec_mig_pop }",
        "\t\tmultiply_variable = { which = NE_ec_migration which = NE_ec_migrate_rate }",
        # pot 是极点省变量：同一域只有一个极点，且每域每年先清零，不跨域/跨年。
        "\t\tchange_variable = { which = NE_ec_mig_pot_$POP$ which = NE_ec_migration }",
        "\t}",
        "}",
    ]))
    out.append(effect("NE_ec_mig_scale_one", [
        # 极点作用域。先判下限：极点总 pop（三轨相加）< MIGRATE_POLE_FLOOR 时整域停迁。
        # 用运行期 pop，不用 registry——registry 对新世界 4 个极点记 0（见上方注释）。
        "set_variable = { which = NE_ec_mig_floor which = pop_tax }",
        "change_variable = { which = NE_ec_mig_floor which = pop_production }",
        "change_variable = { which = NE_ec_mig_floor which = pop_manpower }",
        "if = { limit = { NOT = { check_variable = { which = NE_ec_mig_floor value = %s } } } "
        "set_variable = { which = NE_ec_mig_scale_$POP$ value = 0 } }" % num(MIGRATE_POLE_FLOOR),
        "else_if = { limit = { check_variable = { which = NE_ec_mig_pot_$POP$ value = %s } }" % num(QTY_EPS),
        # pot < QTY_EPS ⇒ 本来就不迁，scale 保持初值 1（不写 0，0 会让第二遍全灭）。
        "\tset_variable = { which = NE_ec_mig_lim_$POP$ which = $POP$ }",
        "\tmultiply_variable = { which = NE_ec_mig_lim_$POP$ value = %s }" % num(MIGRATE_POLE_CAP),
        # pot ≥ lim 才咬合；极点该阶层 pop=0 ⇒ lim=0 ⇒ scale=0 ⇒ 本年不迁（防除零：pot 已 >QTY_EPS）。
        "\tif = { limit = { check_variable = { which = NE_ec_mig_pot_$POP$ which = NE_ec_mig_lim_$POP$ } }",
        "\t\tset_variable = { which = NE_ec_mig_scale_$POP$ which = NE_ec_mig_lim_$POP$ }",
        "\t\tdivide_variable = { which = NE_ec_mig_scale_$POP$ which = NE_ec_mig_pot_$POP$ }",
        "\t}",
        "}",
    ]))
    out.append(effect("NE_ec_migrate_one", [
        # 成员省：把本阶层的 SoL 与人口存到同名桶，下一步在极点省用 `which = PREV` 复制过去。
        "set_variable = { which = NE_ec_sol_a which = $SOL$ }",
        "set_variable = { which = NE_ec_mig_pop which = $POP$ }",
        "$B$ = {",
        "\tset_variable = { which = NE_ec_sol_b which = $SOL$ }",
        "\tset_variable = { which = NE_ec_sol_a which = PREV }",
        "\tset_variable = { which = NE_ec_mig_pop which = PREV }",
        # 先归零：rate 不足阈值时不能让极点省沿用上一次调用/上一年留下的迁移量。
        "\tset_variable = { which = NE_ec_migration value = 0 }",
        # 迁移方向修正（2026-10-31）：人口应流向 SoL 更高的一侧，故取 B − A。
        "\tset_variable = { which = NE_ec_migrate_rate which = NE_ec_sol_b }",
        "\tsubtract_variable = { which = NE_ec_migrate_rate which = NE_ec_sol_a }",
        "\tif = { limit = { check_variable = { which = NE_ec_migrate_rate value = %s } }" % num(MIGRATE_MIN_SOL_DELTA),
        "\t\tmultiply_variable = { which = NE_ec_migrate_rate value = %s }" % num(MIGRATE_RATE),
        "\t\tif = { limit = { check_variable = { which = NE_ec_migrate_rate value = %s } } set_variable = { which = NE_ec_migrate_rate value = %s } }" % (num(MIGRATE_CAP), num(MIGRATE_CAP)),
        "\t\tset_variable = { which = NE_ec_migration which = NE_ec_mig_pop }",
        "\t\tmultiply_variable = { which = NE_ec_migration which = NE_ec_migrate_rate }",
        # G-008 d：按极点算好的域级 scale 等比缩（scale 见 NE_ec_mig_scale_one；1 = 未咬合）。
        "\t\tmultiply_variable = { which = NE_ec_migration which = NE_ec_mig_scale_$POP$ }",
        "\t\tchange_variable = { which = $POP$ which = NE_ec_migration }",
        "\t}",
        # 回到成员省：取回同一个迁移量并扣除（迁出总量 = 迁入总量）。
        "\tPREV = {",
        "\t\tset_variable = { which = NE_ec_migration which = PREV }",
        "\t\tsubtract_variable = { which = $POP$ which = NE_ec_migration }",
        "\t}",
        "}",
    ]))
    out.append(effect("NE_ec_unrest_one", [
        "remove_province_modifier = NE_pgn_sol_1", "remove_province_modifier = NE_pgn_sol_2", "remove_province_modifier = NE_pgn_sol_3", "remove_province_modifier = NE_pgn_sol_4", "remove_province_modifier = NE_pgn_sol_5",
        "if = { limit = { check_variable = { which = NE_ec_sol_lower value = 8 } } add_province_modifier = { name = NE_pgn_sol_5 duration = -1 } }",
        "else_if = { limit = { check_variable = { which = NE_ec_sol_lower value = 6 } } add_province_modifier = { name = NE_pgn_sol_4 duration = -1 } }",
        "else_if = { limit = { check_variable = { which = NE_ec_sol_lower value = 4 } } add_province_modifier = { name = NE_pgn_sol_3 duration = -1 } }",
        "else_if = { limit = { check_variable = { which = NE_ec_sol_lower value = 2 } } add_province_modifier = { name = NE_pgn_sol_2 duration = -1 } }",
        "else = { add_province_modifier = { name = NE_pgn_sol_1 duration = -1 } }",
    ]))
    # 同上：显示副本改为在锚点作用域内进入成员省，用 PREV 读取锚点值
    # ADR-0044：内部数量是千分单位，面板必须看旧单位，所以另存一份 dsp_* 显示副本。
    # 锚点自己算，成员省从锚点复制；账本永远读 NE_ec_stock_* 等内部变量，不读 dsp_*。
    # T-114 DoD-4（V1 退回整改）：面板 potential 只认开局置的 NE_ec_inited，玩家后来吞并的省没有旗
    # ⇒「数据有、面板不开」。旗跟着 display 链走：谁拿到 display 数据、谁就该能开面板。
    # display_own 的调用点不门控（AI 锚点的数据要给玩家成员省 PREV 复制），所以这里必须自带 owner 条件，
    # 否则会把 AI 锚点重新置旗、Unknown text property 刷屏复发。
    own = ["if = { limit = { owner = { ai = no } } set_province_flag = NE_ec_inited } else = { clr_province_flag = NE_ec_inited }"]
    for g in GROUPS:
        for stem, source in (
            ("stock", "stock"), ("open_stock", "open_stock"), ("out", "market_out"),
            ("used", "used"), ("import", "import"), ("export", "export"),
            ("last_import", "last_import"), ("last_export", "last_export"),
            ("loss", "loss"), ("spoil", "spoil"),
        ):
            own += [
                f"set_variable = {{ which = NE_ec_dsp_{stem}_{g} which = NE_ec_{source}_{g} }}",
                # 2026-11-02 用户裁定：**不再 ÷1000**。人口本来就以 k 为单位（已除过一次 1000），
                # 商品再折一次会让「产量 0.897 / 人口 163k」这种比例没法用手算。
                # 现在面板数量 = 存档数量（千分制原值），货币同步 ×1000（见下面的 dsp_m_*），
                # 于是「数量 × 基准价 × 价格指数 = 金额」在面板上逐位成立。
            ]
        own += [
            f"set_variable = {{ which = NE_ec_dsp_price_{g} which = NE_ec_price_{g} }}",
            f"set_variable = {{ which = NE_ec_dsp_target_price_{g} which = NE_ec_target_price_{g} }}",
            f"set_variable = {{ which = NE_ec_dsp_import_source_{g} which = NE_ec_import_source_{g} }}",
            f"set_variable = {{ which = NE_ec_dsp_export_dest_{g} which = NE_ec_export_dest_{g} }}",
        ]
    # ADR-0089 商人页：库存与买卖是商品量（不折），金额与本金是货币（×1000，与其它货币同标度）。
    for g in GROUPS:
        own += [f"set_variable = {{ which = NE_ec_dsp_mer_stock_{g} which = NE_ec_mer_stock_{g} }}",
                f"set_variable = {{ which = NE_ec_dsp_mer_buy_{g} which = NE_ec_mer_buy_{g} }}",
                f"set_variable = {{ which = NE_ec_dsp_mer_sell_{g} which = NE_ec_mer_sell_{g} }}"]
    own += [f"set_variable = {{ which = NE_ec_dsp_m_{n} which = NE_ec_{n} }}" for n in ("mer_cap", "mer_pay_total", "mer_rev_total", "mer_profit", "cum_mer_profit", "mer_short", "mer_borrow")]
    own += [f"multiply_variable = {{ which = NE_ec_dsp_m_{n} value = {SCALE} }}" for n in ("mer_cap", "mer_pay_total", "mer_rev_total", "mer_profit", "cum_mer_profit", "mer_short", "mer_borrow")]
    own += ["set_variable = { which = NE_ec_dsp_mer_pop which = NE_ec_mer_pop }"]
    # ADR-0074：面板的「域钱包」显示锚点算出的域合计，成员省由 display_one 复制同一份，
    # 否则成员省会把「自己的财富」当成域钱包，与「它是域级量」的语义冲突。
    # 2026-11-02 用户裁定：货币同步 ×1000，与「数量不再 ÷1000」配对，
    # 这样面板上「数量 × 基准价 × 价格指数 = 金额」逐位成立，玩家能手算核对。
    for _n in MONEY_DSP:
        own += [f"set_variable = {{ which = NE_ec_dsp_m_{_n} which = NE_ec_{_n} }}",
                f"multiply_variable = {{ which = NE_ec_dsp_m_{_n} value = {SCALE} }}"]
    # ---------------- T-0129：市场页三组金额 + 本域分组实付（面板货币） ----------------
    # 顺序不能倒：`unit` 必须先于 `stockval / imval / exval`，后三者都要乘它。
    # 单价 = 基准价 × 指数，一个数两义——既是「货币/单位」，又是「面板货币/面板数量」，
    # 所以「数量(面板) × 单价 = 市值(面板货币)」逐位成立（ADR-0112 / 方案书 §2 F1）。
    for _g in GROUPS:
        own += [
            setv(f"NE_ec_dsp_unit_{_g}", num(PRICE[_g])),
            f"multiply_variable = {{ which = NE_ec_dsp_unit_{_g} which = NE_ec_price_{_g} }}",
            f"set_variable = {{ which = NE_ec_dsp_stockval_{_g} which = NE_ec_dsp_stock_{_g} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_stockval_{_g} which = NE_ec_dsp_unit_{_g} }}",
            f"set_variable = {{ which = NE_ec_dsp_imval_{_g} which = NE_ec_dsp_import_{_g} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_imval_{_g} which = NE_ec_dsp_unit_{_g} }}",
            f"set_variable = {{ which = NE_ec_dsp_exval_{_g} which = NE_ec_dsp_export_{_g} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_exval_{_g} which = NE_ec_dsp_unit_{_g} }}",
            # 实付内部量是**真实货币**，面板货币要 ×SCALE（ADR-0112：货币 ×1000）。
            # 方案书 §4.2 字面写「dsp_gpay = gpay」，但同文 §4.6/§5 的实付数（684 下层 1,392）
            # 与探针 `:152` 的 `paid = spent × SCALE  # 实付是真实货币，×1000 对齐面板` 都是面板口径。
            # 按量纲铁律取 ×SCALE；否则面板上「消费额 2,225.6 vs 实付 1.392」会差 1000 倍。
            f"set_variable = {{ which = NE_ec_dsp_gpay_{_g} which = NE_ec_gpay_{_g} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_gpay_{_g} value = {SCALE} }}",
        ]
    # G-013：面板另有 92 个 dsp 只由 accumulate 的 disp_g / 商人合计 / 分配量段写过，而那段被
    # dsp_gate 门控（AI 成员省不写）⇒ 在 AI 省点「计算」后面板整片 Unknown text property。
    # 统一在 display_own / display_one 末尾调 NE_ec_dsp_panel 补齐（定义由 build_core 末尾前置到文件头）。
    own += ["NE_ec_dsp_panel = yes"]
    out.append(effect("NE_ec_display_own", own))
    # 生产页的粮产出也是商品数量，同样要折回旧单位再给面板看（ADR-0067：加工槽已删除）。
    # T-0129：`unit / stockval / imval / exval / gpay` 是**市场状态量**（域级），成员省从锚点复制，
    # 与 stock / import / export 同一套语义（术语「市场状态量 / 分配量」）。`cval` 不在这里——
    # 它是分配量，逐省自算，见 NE_ec_accumulate（ADR-0101）。
    # T-114 DoD-4：同 display_own。93 个调用点已按 owner = { ai = no } 门控，这里再判一次是防线——
    # 将来若有人从非玩家上下文调它，也不会把 AI 省的旗置回去。
    display = ["if = { limit = { owner = { ai = no } } set_province_flag = NE_ec_inited } else = { clr_province_flag = NE_ec_inited }"]
    display += [f"set_variable = {{ which = NE_ec_dsp_{stem}_{g} which = PREV }}" for stem in ("stock", "open_stock", "out", "used", "price", "target_price", "import", "export", "last_import", "last_export", "import_source", "export_dest", "loss", "spoil", "ref", "avg", "sratio", "unit", "stockval", "imval", "exval", "gpay") for g in GROUPS]
    display += [f"set_variable = {{ which = NE_ec_dsp_m_{n} which = PREV }}" for n in MONEY_DSP if n not in ALLOC_DSP]
    display += [f"set_variable = {{ which = NE_ec_dsp_mer_{stem}_{g} which = PREV }}" for stem in ("stock", "buy", "sell") for g in GROUPS]
    display += [f"set_variable = {{ which = NE_ec_dsp_m_{n} which = PREV }}" for n in ("mer_cap", "mer_pay_total", "mer_rev_total", "mer_profit", "cum_mer_profit", "mer_short", "mer_borrow")]
    display += ["set_variable = { which = NE_ec_dsp_mer_pop which = PREV }"]
    display += ["NE_ec_dsp_panel = yes"]  # G-013：同 display_own，补齐 disp_g 那 92 个 dsp
    out.append(effect("NE_ec_display_one", display))
    # G-021（2026-11-09）：锚点的需求变量被成员省覆盖后不还原。
    # `NE_ec_consume_member` 把成员需求写进锚点的 NE_ec_demand_{cls}_{g} 跑完梯子就不还了
    # （core:600 的 `PREV = { set_variable = { which = NE_ec_demand_… which = PREV } … }`），
    # 于是锚点常驻「最后一个成员省的需求」：1445.1.1 存档 1821 pop_lower=270.216 却
    # demand_lower_food=585.468（同域成员 684 才是 1215.972 那一档）。面板上
    # 「购买量 = 满足率 × 需求」「需求合计」逐格对不上就是这么来的。
    # 这里用**本省**人口重算 24 个需求变量；乘数与 NE_ec_prepare_consume_{lower,middle,upper}
    # 逐字相同（NEEDS 表 ADR-0068）。改 NEEDS 时这里必须同步——静态校验不比对这组数。
    # 调用点在 finish_all：必须在 price_one / display_own 之前，因为 display_own 末尾的
    # NE_ec_dsp_panel 会就地把 dsp_buy = sat × demand、dsp_dsum = Σdemand 算出来，晚了还是错的。
    _RESTORE_RATE = {
        "lower": (4.5, 1.2, 0.8, 0.8, 0.50, 0.6, 0.20, 0.06),
        "middle": (5.5, 1.8, 1.2, 1.4, 1.00, 1.2, 0.60, 0.16),
        "upper": (6.5, 2.4, 1.6, 2.4, 2.00, 2.0, 1.60, 0.40),
    }
    restore = []
    for cls in POPS:
        for g, rate in zip(GROUPS, _RESTORE_RATE[cls]):
            restore += [
                f"set_variable = {{ which = NE_ec_demand_{cls}_{g} which = {POPS[cls]} }}",
                f"multiply_variable = {{ which = NE_ec_demand_{cls}_{g} value = {num(rate)} }}",
            ]
    out.append(effect("NE_ec_restore_demand", restore))
    # 2026-10-31：把每期流量累加进 cum_*，使两份存档之差可单独对平三本账
    # （每期变量在 reset_market 里清零，cum_* 只在初始化时为零）。
    acc = []
    for g in GROUPS:
        acc += [
            f"change_variable = {{ which = NE_ec_cum_out_{g} which = NE_ec_market_out_{g} }}",
            f"change_variable = {{ which = NE_ec_cum_import_{g} which = NE_ec_import_{g} }}",
            f"change_variable = {{ which = NE_ec_cum_export_{g} which = NE_ec_export_{g} }}",
            f"change_variable = {{ which = NE_ec_cum_used_{g} which = NE_ec_used_{g} }}",
            # G-007 / F18：投料消耗进累计账，检查器商品账恒等式新增 −Δcum_input_used 一项。
            f"change_variable = {{ which = NE_ec_cum_input_used_{g} which = NE_ec_input_used_{g} }}",
        ]
    for cls in POPS:
        acc += [
            f"change_variable = {{ which = NE_ec_cum_gain_{cls} which = NE_ec_gain_{cls} }}",
            f"change_variable = {{ which = NE_ec_cum_spent_{cls} which = NE_ec_spent_{cls} }}",
            f"change_variable = {{ which = NE_ec_cum_pay_{cls} which = NE_ec_pay_{cls} }}",
            f"change_variable = {{ which = NE_ec_cum_tax_{cls} which = NE_ec_tax_{cls} }}",
            f"change_variable = {{ which = NE_ec_cum_transfer_{cls} which = NE_ec_transfer_{cls} }}",
        ]
    acc += ["change_variable = { which = NE_ec_cum_tariff which = NE_ec_tariff }",
            # ADR-0077：本年名义进口付款。检查器断言 ΣΔcum_pay_{三轨} ≡ Δcum_pay_nominal，
            # 这条一旦成立，「卖方入账 = 买方实付」就由构造保证，不再靠残差去猜。
            "change_variable = { which = NE_ec_cum_pay_nominal which = NE_ec_pay_nominal }"]
    # ---------------- 面板显示层（2026-11-02：不隐藏任何中间数据）----------------
    # 面板每个数字都要能回答三件事：叫什么、现在多少、怎么算出来的。
    # GUI 只能显示变量、不能算，所以这里把需要换算的中间量预先算成变量。
    _rate_pref = {"lower": "tax", "middle": "production", "upper": "manpower"}
    disp = []
    # T-114：accumulate 的 dsp_* 写入拆到 disp_g，统一走双谓词门控（AI 成员省不写 dsp）；
    # dpop / dprice 等内部量不受门控，照旧逐省跑。
    # G-031（2026-11-09，P7 §2–§3）：删除 dw_*/prev_w_*/prev_pop_* 共 15 条死写——
    # 全库唯一引用就是写入点本身（loc/gui/其它 effect/verify 皆无读者），G-016 起 dpop 由月度
    # 人口回路累加，年度脉冲只保留清零。初始化仍在 NE_ec_init_province 里置 0（老档兼容）。
    disp_g = []
    for cls in POPS:
        disp += [
            # G-016：本年变化改由人口月度回路累加（NE_development 的整跑/便宜两条路都累），
            # 年度脉冲只负责「清零 + 记快照」。旧写法 dpop = pop − prev 只在年度脉冲算一次，
            # 且算完立刻 prev ← pop，于是第二年之前永远是 0（用户 1445.6 实测「年变化全 0」）。
            f"set_variable = {{ which = NE_ec_dpop_{cls} value = 0 }}",
        ]
        # 出生率 / 死亡率 / 空腹：出生/死亡按 ‰/月 存（G-012），面板按「%/月」显示要 ×0.1；
        # 空腹是无量纲 0..1，仍 ×100 显示成百分数。
        for stem, src in (("br", f"NE_pop_br_{_rate_pref[cls]}"),
                          ("dr", f"NE_pop_dr_{_rate_pref[cls]}"),
                          ("hg", f"NE_pop_hg_{_rate_pref[cls]}")):
            _to_pct = 0.1 if stem in ("br", "dr") else 100
            disp_g += [
                f"set_variable = {{ which = NE_ec_dsp_{stem}_{cls} which = {src} }}",
                f"multiply_variable = {{ which = NE_ec_dsp_{stem}_{cls} value = {_to_pct} }}",
            ]
        # 要素份额（%）= v_cls ÷ v_total × 100（A12 精度纪律：先乘后除，这里先除再乘可接受，量级小）
        disp_g += [
            f"set_variable = {{ which = NE_ec_dsp_share_{cls} which = NE_ec_v_{cls} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_v_total value = {num(QTY_EPS)} }} }} "
            f"divide_variable = {{ which = NE_ec_dsp_share_{cls} which = NE_ec_v_total }} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_share_{cls} value = 100 }}",
        ]
    # 2026-11-02（用户选 a）：产值逐组拆解。x_income_g 是「本省在该组拿到的收入」，
    # 面板要能手算 Σ八组 = 产值，所以先乘 1000 存一份显示副本。
    for g in GROUPS:
        disp_g += [f"set_variable = {{ which = NE_ec_dsp_m_inc_{g} which = NE_ec_x_income_{g} }}",
                   f"multiply_variable = {{ which = NE_ec_dsp_m_inc_{g} value = {SCALE} }}"]
    # 总人口环比 = 三轨环比之和（loc 里做不了加法，必须预先算成一个变量）
    disp += [
        "set_variable = { which = NE_ec_dpop_total which = NE_ec_dpop_lower }",
        "change_variable = { which = NE_ec_dpop_total which = NE_ec_dpop_middle }",
        "change_variable = { which = NE_ec_dpop_total which = NE_ec_dpop_upper }",
    ]
    # 2026-11-02（用户 Q2 全量代入）：每阶层每组「买到多少」与三档合计。
    # 买到量本来是 sat × 原始需求，loc 里不能乘，必须先算成变量，玩家才能在 tooltip 里逐项核对。
    for cls in POPS:
        disp_g += [f"set_variable = {{ which = NE_ec_dsp_dsum_{cls} value = 0 }}",
                   f"set_variable = {{ which = NE_ec_dsp_bsum_{cls} value = 0 }}"]
        for g in GROUPS:
            disp_g += [
                f"set_variable = {{ which = NE_ec_dsp_buy_{g}_{cls} which = NE_ec_sat_{g}_{cls} }}",
                f"multiply_variable = {{ which = NE_ec_dsp_buy_{g}_{cls} which = NE_ec_demand_{cls}_{g} }}",
                # T-0129：阶层消费额 = 买到量(面板数量) × 单价 = 面板货币。
                # 放在这里（accumulate 逐省跑）而不是 display_own：`dsp_buy` 是本省分配量，
                # 锚点那份是「域内某个成员留下的残值」，复制会重演 A10（ADR-0101）。
                f"set_variable = {{ which = NE_ec_dsp_cval_{g}_{cls} which = NE_ec_dsp_buy_{g}_{cls} }}",
                f"multiply_variable = {{ which = NE_ec_dsp_cval_{g}_{cls} which = NE_ec_dsp_unit_{g} }}",
                f"change_variable = {{ which = NE_ec_dsp_dsum_{cls} which = NE_ec_demand_{cls}_{g} }}",
                f"change_variable = {{ which = NE_ec_dsp_bsum_{cls} which = NE_ec_dsp_buy_{g}_{cls} }}",
            ]
        disp_g += [
            f"set_variable = {{ which = NE_ec_dsp_rsum_{cls} which = NE_ec_dsp_bsum_{cls} }}",
            f"if = {{ limit = {{ check_variable = {{ which = NE_ec_dsp_dsum_{cls} value = {num(QTY_EPS)} }} }} "
            f"divide_variable = {{ which = NE_ec_dsp_rsum_{cls} which = NE_ec_dsp_dsum_{cls} }} }}",
            f"multiply_variable = {{ which = NE_ec_dsp_rsum_{cls} value = 100 }}",
        ]
    # 就业率（%）
    disp_g += [
        "set_variable = { which = NE_ec_dsp_emp which = NE_ec_employment }",
        "multiply_variable = { which = NE_ec_dsp_emp value = 100 }",
    ]
    # 价格环比（相对上一年；NE_ec_prev_price 由 NE_ec_price_one 在更新前写入）
    for g in GROUPS:
        disp += [
            f"set_variable = {{ which = NE_ec_dprice_{g} which = NE_ec_price_{g} }}",
            f"subtract_variable = {{ which = NE_ec_dprice_{g} which = NE_ec_prev_price_{g} }}",
        ]
    acc += disp
    # G-013：这份清单原来只喂给 accumulate（门控后逐省跑），AI 省永远拿不到 ⇒ 面板 Unknown 刷屏。
    # 现在同一份清单抽成 NE_ec_dsp_panel，accumulate 门控跑一份，display_own / display_one 各补一份。
    panel = list(disp_g)
    # ADR-0089 商人页：八组合计（买入量 / 卖出量），面板一行显示总量、逐组在库存行里。
    panel += ["set_variable = { which = NE_ec_dsp_mer_buy_sum value = 0 }",
              "set_variable = { which = NE_ec_dsp_mer_sell_sum value = 0 }"]
    panel += [x for g in GROUPS for x in (
        f"change_variable = {{ which = NE_ec_dsp_mer_buy_sum which = NE_ec_dsp_mer_buy_{g} }}",
        f"change_variable = {{ which = NE_ec_dsp_mer_sell_sum which = NE_ec_dsp_mer_sell_{g} }}")]
    # ADR-0101（T-101）：11 项分配量按**本省**变量落 ×SCALE，不再从锚点复制（见 ALLOC_DSP 上的注释）。
    # accumulate 是逐省跑的，且在 display_own / display_one 之后执行，所以成员省的最终值由这里决定。
    # 顺带把「本省粮食产量」也落一份：面板原来只有一个 dsp_out_food（域总量），
    # 却配着「产量 = 系数 × 就业 ×(1+空闲比例)」的 tooltip——公式算的是本省，数字显示的是域，对不上。
    panel += ["set_variable = { which = NE_ec_dsp_prod_food which = NE_ec_prod_food }"]
    panel += [x for n in ALLOC_DSP for x in (
        f"set_variable = {{ which = NE_ec_dsp_m_{n} which = NE_ec_{n} }}",
        f"multiply_variable = {{ which = NE_ec_dsp_m_{n} value = {SCALE} }}")]
    acc += dsp_gate(panel)
    out.append(effect("NE_ec_accumulate", acc))
    total = ["set_variable = { which = NE_ec_total_w which = NE_ec_w_lower }", "change_variable = { which = NE_ec_total_w which = NE_ec_w_middle }", "change_variable = { which = NE_ec_total_w which = NE_ec_w_upper }", "set_variable = { which = NE_ec_market_wealth which = NE_ec_total_w }"]
    out.append(effect("NE_ec_total_wealth", total))
    # ADR-0074：旧的 NE_ec_pay_import_one（只从锚点一个省的三轨扣款）已删除。
    # ADR-0077：付款改为「年末一次性结平」，见下方 NE_ec_pay_settle_all / NE_ec_pay_member / NE_ec_pay_anchor。
    # 注意 NE_ec_net_rate 现在只剩展示意义（= 1 − 关税率）：净额是减法算的（付款 − 关税），
    # 不再乘它。留着是因为政策档要显示，别拿它回去当算式。
    # S1-02：组内 PREV 探针。只在第一次脉冲跑，结果留在各省变量里，由 probe_report.py 汇总。
    out.append(effect("NE_ec_probe_anchor", [
        f"set_variable = {{ which = NE_ec_probe_src value = {PROBE_ANCHOR} }}",
        "set_variable = { which = NE_ec_probe_writes value = 0 }",
        "set_province_flag = NE_ec_probe_done",
    ]))
    # 不设 if 闸门：probe 的价值就在「无干扰地测 PREV」，任何条件包裹都可能改变作用域链。
    # 每年重测一次，锚点侧每年把计数清零，因此存档里 writes 应恰等于该域成员数。
    out.append(effect("NE_ec_probe_member", [
        f"set_variable = {{ which = NE_ec_probe_src value = {PROBE_MEMBER} }}",
        "set_variable = { which = NE_ec_probe_read which = PREV }",
        "PREV = { change_variable = { which = NE_ec_probe_writes value = 1 } }",
        "set_province_flag = NE_ec_probe_done",
    ]))
    # ---- ADR-0093（体积）：把「按域复制 93 份的搬运样板」收成一条效果 ----
    # 2026-11-02 实测：consume_all 37,762 行里九成是「临时变量←阶层财富 → 调 ladder → 搬回去」，
    # 同一段代码按域复制了 93 份；revenue_all 6,235 行同理。EU4 的效果调用**不改变作用域**，
    # 所以这段可以收成三个效果：锚点直连版、成员组作用域版、成员收入版。
    # 逐条语义不变（同一批 set_variable，同一顺序），只是从「生成 93 份」变成「定义一次」。
    out.append(effect("NE_ec_consume_anchor", consume_anchor_body()))
    out.append(effect("NE_ec_consume_member", consume_member_body()))
    out.append(effect("NE_ec_revenue_member", revenue_member_body()))
    # G-013：NE_ec_dsp_panel 前置到文件头（定义先于调用，避免前向引用）。
    return "\n".join(out[:2] + [effect("NE_ec_dsp_panel", panel)] + out[2:])


def build_transactions():
    out = ["# Explicit two-scope transactions. No trade-node or owned-province scans.", ""]
    consume = []
    for a, _members in DOMAINS:
        # ADR-0093：锚点与成员的两段样板已收进 NE_ec_consume_anchor / _member（core）。
        # 顺序不变：锚点先消费（它自己那一份），随后组内成员逐省消费。
        if GROUP_SCOPE:
            if _members:
                consume += [f"{a} = {{",
                            "\tNE_ec_consume_anchor = yes",
                            f"\t{domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True).strip()} NE_ec_consume_member = yes }}",
                            "}"]
            else:
                consume += [f"{a} = {{ NE_ec_consume_anchor = yes }}"]
        else:
            consume += [f"{a} = {{"] + [f"\t{x}" for x in consume_anchor_body()] + ["}"]
            for p in _members:
                consume += [f"{a} = {{", f"\t{p} = {{"] + [f"\t{x}" for x in consume_member_body()] + ["\t}", "}"]
    out.append(effect("NE_ec_consume_all", consume))
    revenue = []
    for a, _members in DOMAINS:
        # ① 锚点先备好本期输入（成员要经 PREV 读），并把余数累加器清零。
        revenue += [f"{a} = {{"]
        revenue += [f"\tset_variable = {{ which = NE_ec_x_sales_{g} which = NE_ec_sales_{g} }}" for g in GROUPS]
        revenue += [f"\tset_variable = {{ which = NE_ec_x_mout_{g} which = NE_ec_market_out_{g} }}" for g in GROUPS]
        # G-009：market_out 已被 `input_all` 按 ratio 缩过（短缺域缩产），但 `prod` 没缩。
        # 收入份额 = sales × prod ÷ 分母；分母若用缩过的 market_out，短缺域份额和 = 1/ratio
        # （实测 1041 1.345×、2526 1.300×，Σ 0.415 货币/年 = 货币账残差）。分母必须除回未缩的域总产量。
        # 只在 0 < ratio < 1 时除：ratio 缺失/为 0（无投料、旧档、首年 seed 边界）= 不除；ratio=1 = 恒等。
        for g in GROUPS:
            revenue += [
                f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_input_ratio_{g} value = {num(QTY_EPS)} }} "
                f"NOT = {{ check_variable = {{ which = NE_ec_input_ratio_{g} value = 1 }} }} }}",
                f"\t\tdivide_variable = {{ which = NE_ec_x_mout_{g} which = NE_ec_input_ratio_{g} }}",
                "\t}",
            ]
        revenue += [f"\tset_variable = {{ which = NE_ec_income_sum_{g} value = 0 }}" for g in GROUPS]
        revenue += ["}"]
        # ② 成员先按产量份额分配，并把每组收入累加到锚点（ADR-0075：锚点要吃余数）
        if GROUP_SCOPE:
            if _members:
                revenue += [f"{a} = {{",
                            f"\t{domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True).strip()} NE_ec_revenue_member = yes }}",
                            "}"]
        else:
            for p in _members:
                revenue += [f"{a} = {{", f"\t{p} = {{"] + [f"\t{x}" for x in revenue_member_body()] + ["\t}", "}"]
        # ③ 锚点最后分配：拿「销售额 − Σ成员收入」的差额
        revenue += [f"{a} = {{ NE_ec_revenue_anchor = yes NE_ec_total_wealth = yes }}"]
    out.append(effect("NE_ec_revenue_all", revenue))
    # G-002：净税结算（country effect）。变量 → 国库，按 100 / 1 / 0.01 三档，
    # 与 vanilla `transfer_treasury`（common/scripted_effects/00_scripted_effects.txt:1953）同构。
    # `add_treasury` 只吃字面量，所以必须把变量折算成固定步长逐档减。
    # 先夹上限 10,000/国/年：坏档把 pool 写成天文数字时 while 会卡死游戏；被夹量记入 clip_cum。
    # `NE_ec_treasury_settled` 是入账累计器（国家变量、只增不清、跨年累计）：每笔 `add_treasury`
    # 之前按**同一字面量**累加一次，顺序固定（先 change 再 add）。它只回答「实际进了多少」，
    # 不受其它财政进出影响——DoD-2 用它替代「国库增量」，后者被年赤字 540× 淹没、结构上不可测。
    out.append(effect("NE_ec_treasury_settle", [
        "if = { limit = { check_variable = { which = NE_ec_treasury_pool value = 10000 } }",
        "\tset_variable = { which = NE_ec_treasury_clipped which = NE_ec_treasury_pool }",
        "\tsubtract_variable = { which = NE_ec_treasury_clipped value = 10000 }",
        "\tchange_variable = { which = NE_ec_treasury_clip_cum which = NE_ec_treasury_clipped }",
        "\tset_variable = { which = NE_ec_treasury_pool value = 10000 }",
        "}",
        "while = { limit = { check_variable = { which = NE_ec_treasury_pool value = 100 } }",
        "\tsubtract_variable = { which = NE_ec_treasury_pool value = 100 }",
        "\tchange_variable = { which = NE_ec_treasury_settled value = 100 }",
        "\tadd_treasury = 100",
        "}",
        "while = { limit = { check_variable = { which = NE_ec_treasury_pool value = 1 } }",
        "\tsubtract_variable = { which = NE_ec_treasury_pool value = 1 }",
        "\tchange_variable = { which = NE_ec_treasury_settled value = 1 }",
        "\tadd_treasury = 1",
        "}",
        "while = { limit = { check_variable = { which = NE_ec_treasury_pool value = 0.01 } }",
        "\tsubtract_variable = { which = NE_ec_treasury_pool value = 0.01 }",
        "\tchange_variable = { which = NE_ec_treasury_settled value = 0.01 }",
        "\tadd_treasury = 0.01",
        "}",
        # 不把池强制归零：0.01 档结束后残差 <0.01，留到下一次结算继续（强制归零 = 每省每级
        # 丢 <0.01，262 省一年可丢 0.78，超出 DoD「≤0.01/国/年」容差）。残留上限 0.01 由 while 保证。
    ]))
    # ADR-0074（2026-11-02）：贸易改为「库存水位驱动 + 消费之前执行」。
    # 调用约定：在**买方锚点**作用域执行，PREV = 卖方锚点；跨作用域只用 PREV + 同名变量
    # （「进入目标作用域再读」的同一套写法，PREV 指向已在 S1-02 由 L3 证实）。
    # 三条约束：卖方余量（库存 − 参考库存）、买方缺口（参考库存 − 库存）、可用现金（域级钱包）。
    # 参考库存 = TRADE_REF_SHARE × 顶端需求（纯存量、时点量）。ADR-0083 之后它与定价用的
    # 「参考平均库存」（含半个流量，1.0×顶端需求）是两个量：稳态下指向同一个物理水位（半仓），
    # 但瞬时口径不同，所以「价差 > 运费」不再与水位差自动等价，成交仍由价差判断把关。
    ref_coef = num(TRADE_REF_SHARE)
    # ADR-0086：买方缺口的目标水位是**容量**（囤到满仓），不是卖方的半年地板。
    # 旧口径买卖共用一个 0.5，缺货域一年只能补到半仓、当年吃光，可售 742.7 却只成交 14.4。
    buy_coef = num(TRADE_BUY_SHARE)
    offer_const = num(TRADE_OFFER_MIN - TRADE_OFFER_FLOOR * TRADE_OFFER_SLOPE)
    transfer = [
        # ① 卖方余量（ADR-0079，取代 ADR-0076 的「减保留水位」）。
        #    旧口径「库存 − 保留量×参考」在保留量 1.0 时等于「不到参考水位就不卖」；
        #    参考水位又是按原始需求派的（相当于 1–3 年产量），于是 69/128 个格子永远不卖，
        #    全网同时罢工，价差长期 2.1–2.6（运费才 0.05）。
        #    新口径照 MT：卖掉库存的一个比例，比例随「库存 ÷ 参考」上升，
        #    低于 0.25×参考 一律不卖（我们的库存是口粮，不能像 MT 那样无条件卖一半）。
        "set_variable = { which = NE_ec_trade_ref which = NE_ec_topdem_$G$ }",
        f"\tmultiply_variable = {{ which = NE_ec_trade_ref value = {ref_coef} }}",
        # 买方库存与参考库存（由买方块经 PREV 预填）
        "\tset_variable = { which = NE_ec_trade_bstock which = PREV }",
        "\tset_variable = { which = NE_ec_trade_bref which = PREV }",
        # 买方缺口 = max(0, 参考 − 库存)
        "\tset_variable = { which = NE_ec_trade_gap which = NE_ec_trade_bref }",
        "\tsubtract_variable = { which = NE_ec_trade_gap which = NE_ec_trade_bstock }",
        f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_trade_gap value = 0 }} }} }} set_variable = {{ which = NE_ec_trade_gap value = 0 }} }}",
        # 卖方余量 = 库存 × 比例（ADR-0079）。比例 = 0.386 + 0.257 × (库存÷参考)，钳在 0.45–0.90；
        # 库存低于 0.25×参考 一律不卖。参考销量分母为 0 时也不卖（防除零把比例顶到上限）。
        "\tset_variable = { which = NE_ec_trade_ratio value = 0 }",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_trade_ref value = {num(QTY_EPS)} }} }}",
        "\t\tset_variable = { which = NE_ec_trade_ratio which = NE_ec_stock_$G$ }",
        "\t\tdivide_variable = { which = NE_ec_trade_ratio which = NE_ec_trade_ref }",
        "\t}",
        "\tset_variable = { which = NE_ec_trade_amount value = 0 }",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_trade_ratio value = {num(TRADE_OFFER_FLOOR)} }} }}",
        "\t\tset_variable = { which = NE_ec_trade_pct which = NE_ec_trade_ratio }",
        f"\t\tmultiply_variable = {{ which = NE_ec_trade_pct value = {num(TRADE_OFFER_SLOPE)} }}",
        f"\t\tchange_variable = {{ which = NE_ec_trade_pct value = {offer_const} }}",
        f"\t\tif = {{ limit = {{ check_variable = {{ which = NE_ec_trade_pct value = {num(TRADE_OFFER_MAX)} }} }} set_variable = {{ which = NE_ec_trade_pct value = {num(TRADE_OFFER_MAX)} }} }}",
        "\t\tset_variable = { which = NE_ec_trade_amount which = NE_ec_stock_$G$ }",
        "\t\tmultiply_variable = { which = NE_ec_trade_amount which = NE_ec_trade_pct }",
        "\t}",
        # ② 夹到买方缺口
        "\tif = { limit = { NOT = { check_variable = { which = NE_ec_trade_gap which = NE_ec_trade_amount } } } set_variable = { which = NE_ec_trade_amount which = NE_ec_trade_gap } }",
        # ③ 付款（数量千分单位 × 基准价 × 价格指数 ÷ 1000，ADR-0044）与现金夹逼。
        #    ADR-0074：现金读域级钱包（域内全部成员省三轨之和），不再只看锚点一个省。
        #    旧口径「需求按全域汇总、付款只算锚点」是分子分母不同族（坑集 A10 同款）。
        # ADR-0087：运费从「门槛」改成**真成本**——付款按「卖方价 + 运费」计，运费随货款付给卖方域。
        # 旧口径 TRADE_COST 只用在成交条件里，付款按卖方价算，等于运输免费，一价定律没有带宽。
        "\tset_variable = { which = NE_ec_trade_freight which = NE_ec_price_$G$ }",
        "\tchange_variable = { which = NE_ec_trade_freight which = NE_ec_trade_cost }",
        # ADR-0118 距离运费：买方预填的 extra（每跳费率 × (hops−1)）经同名 PREV 读加进来。
        # 贸易对 hops 由构建期拓扑逐对决定；当前全 1 跳 → extra 恒 0（零行为，见 ADR-0118）。
        "\tset_variable = { which = NE_ec_freight_extra which = PREV }",
        "\tchange_variable = { which = NE_ec_trade_freight which = NE_ec_freight_extra }",
        "\tset_variable = { which = NE_ec_trade_payment which = NE_ec_trade_amount }",
        "\tmultiply_variable = { which = NE_ec_trade_payment value = $P$ }",
        "\tmultiply_variable = { which = NE_ec_trade_payment which = NE_ec_trade_freight }",
        f"\tdivide_variable = {{ which = NE_ec_trade_payment value = {SCALE} }}",
        "\tset_variable = { which = NE_ec_trade_cash which = PREV }",
        # 付不起就按现金缩量，付款 = 现金，账实一致（2026-10-31 修过一次写反的条件，别改回去）。
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_trade_payment which = NE_ec_trade_cash }} check_variable = {{ which = NE_ec_trade_payment value = {num(MONEY_EPS)} }} }}",
        "\t\tmultiply_variable = { which = NE_ec_trade_amount which = NE_ec_trade_cash }",
        "\t\tdivide_variable = { which = NE_ec_trade_amount which = NE_ec_trade_payment }",
        "\t\tset_variable = { which = NE_ec_trade_payment which = NE_ec_trade_cash }",
        "\t}",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_trade_amount value = {num(QTY_EPS)} }} }}",
        "\t\tsubtract_variable = { which = NE_ec_stock_$G$ which = NE_ec_trade_amount }",
        "\t\tchange_variable = { which = NE_ec_export_$G$ which = NE_ec_trade_amount }",
        "\t\tset_variable = { which = NE_ec_export_dest_$G$ value = $D$ }",
        "\t\tset_variable = { which = NE_ec_last_export_$G$ which = NE_ec_trade_amount }",
        # ADR-0077：先算关税，再把净额写成「付款 − 关税」，而不是「付款 × 0.95」。
        # 写成乘法时 trunc(0.95P) + trunc(0.05P) ≤ P，每笔都少一分，几百笔就够把守恒顶出容差；
        # 写成减法后「净额 + 关税 ≡ 付款」逐位成立，贸易这条线对残差的贡献恒为 0。
        "\t\tset_variable = { which = NE_ec_fee which = NE_ec_trade_payment }",
        "\t\tmultiply_variable = { which = NE_ec_fee which = NE_ec_tariff_rate }",
        "\t\tset_variable = { which = NE_ec_net which = NE_ec_trade_payment }",
        "\t\tsubtract_variable = { which = NE_ec_net which = NE_ec_fee }",
        "\t\tchange_variable = { which = NE_ec_sales_$G$ which = NE_ec_net }",
        "\t\tPREV = {",
        "\t\t\tset_variable = { which = NE_ec_trade_amount which = PREV }",
        "\t\t\tset_variable = { which = NE_ec_trade_payment which = PREV }",
        "\t\t\tchange_variable = { which = NE_ec_stock_$G$ which = NE_ec_trade_amount }",
        "\t\t\tchange_variable = { which = NE_ec_paid_stock_$G$ which = NE_ec_trade_amount }",
        "\t\t\tchange_variable = { which = NE_ec_import_$G$ which = NE_ec_trade_amount }",
        "\t\t\tset_variable = { which = NE_ec_import_source_$G$ value = $S$ }",
        "\t\t\tset_variable = { which = NE_ec_last_import_$G$ which = NE_ec_trade_amount }",
        # ADR-0074：这里不再扣 unmet。贸易前移到消费之前后，进口货会在随后的消费里被真正买走，
        # 扣减由消费自己做；在这里再扣一次就是重复（旧位置在消费之后，扣它是为了收尾）。
        "\t\t\tset_variable = { which = NE_ec_payment which = NE_ec_trade_payment }",
        # 关税直接取卖方算好的那份，不再在买方重算一次（重算就会和 net 各自截断、对不上）。
        "\t\t\tset_variable = { which = NE_ec_fee which = PREV }",
        "\t\t\tchange_variable = { which = NE_ec_tariff which = NE_ec_fee }",
        "\t\t}",
        "\t}",
        # ---- ADR-0089 商人腿：与消费者共用同一个有序对，价差门槛更严（+MER_MARGIN）----
        # 放在 transfer_one 里而不是独立效果：这里已是「卖方作用域、PREV = 买方」，只嵌一层 PREV；
        # 独立效果要再套一层作用域，两次实测都失败（PREV 折到国家，商人库存与付款全丢）。
        "set_variable = { which = NE_ec_mer_bprice which = PREV }",
        "set_variable = { which = NE_ec_mer_broom which = PREV }",
        "set_variable = { which = NE_ec_mer_bcash which = PREV }",
        "set_variable = { which = NE_ec_mer_btopdem which = PREV }",
        "set_variable = { which = NE_ec_mer_bstock which = PREV }",
        "change_variable = { which = NE_ec_dbg_mer_calls value = 1 }",
        "set_variable = { which = NE_ec_mer_qcost which = NE_ec_price_$G$ }",
        # 商人报价 = 卖方价 + 运费 + 毛利。运费必须进成本：付款按报价算，卖方拿到的是含运费的钱。
        f"change_variable = {{ which = NE_ec_mer_qcost value = {num(TRADE_COST + MER_MARGIN)} }}",
        # ADR-0118 距离运费：多出的跳数运费与消费者腿同源（本效果卖方段的 NE_ec_freight_extra，
        # 已在消费者段经 PREV 从买方读入）。当前全 1 跳 → 恒 0。
        "change_variable = { which = NE_ec_mer_qcost which = NE_ec_freight_extra }",
        "set_variable = { which = NE_ec_mer_qty value = 0 }",
        f"if = {{ limit = {{ check_variable = {{ which = NE_ec_mer_bprice which = NE_ec_mer_qcost }} check_variable = {{ which = NE_ec_mer_broom value = {num(QTY_EPS)} }} check_variable = {{ which = NE_ec_mer_bcash value = {num(MONEY_EPS)} }} }}",
        "\tset_variable = { which = NE_ec_mer_ratio value = 0 }",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_topdem_$G$ value = {num(QTY_EPS)} }} }}",
        "\t\tset_variable = { which = NE_ec_mer_ratio which = NE_ec_stock_$G$ }",
        "\t\tdivide_variable = { which = NE_ec_mer_ratio which = NE_ec_topdem_$G$ }",
        f"\t\tdivide_variable = {{ which = NE_ec_mer_ratio value = {num(TRADE_REF_SHARE)} }}",
        "\t}",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_mer_ratio value = {num(TRADE_OFFER_FLOOR)} }} }}",
        "\t\tset_variable = { which = NE_ec_mer_pct which = NE_ec_mer_ratio }",
        f"\t\tmultiply_variable = {{ which = NE_ec_mer_pct value = {num(TRADE_OFFER_SLOPE)} }}",
        f"\t\tchange_variable = {{ which = NE_ec_mer_pct value = {offer_const} }}",
        f"\t\tif = {{ limit = {{ check_variable = {{ which = NE_ec_mer_pct value = {num(TRADE_OFFER_MAX)} }} }} set_variable = {{ which = NE_ec_mer_pct value = {num(TRADE_OFFER_MAX)} }} }}",
        "\t\tset_variable = { which = NE_ec_mer_qty which = NE_ec_stock_$G$ }",
        "\t\tmultiply_variable = { which = NE_ec_mer_qty which = NE_ec_mer_pct }",
        "\t}",
        "\tif = { limit = { NOT = { check_variable = { which = NE_ec_mer_broom which = NE_ec_mer_qty } } } set_variable = { which = NE_ec_mer_qty which = NE_ec_mer_broom } }",
        # 最多买到本域一年的顶端需求：库存余量（0.5×顶端需求）是仓储上限，不是「能卖掉多少」。
        # 不夹这一刀，商人会囤到卖不完，转售收入覆盖不了进货（实测 1447：付 218 / 卖 136）。
        "\tif = { limit = { NOT = { check_variable = { which = NE_ec_mer_btopdem which = NE_ec_mer_qty } } } set_variable = { which = NE_ec_mer_qty which = NE_ec_mer_btopdem } }",
        # ADR-0099：还要夹「本地市场装得下多少」。容量 = 该组顶端需求 × MER_LOCAL_CAP_YEARS，
        # 减去本地已有库存就是能再塞进去的量。不夹这一刀，买回来的货进不了市场（转售那一步
        # `q = min(商人库存, 容量 − 域库存)` 直接夹到 0），只能躺在商人仓库里烂掉：
        # 实测十年档 1455 粮食买 20.7 / 卖 0 / 烂 7.4，八组合计卖买比 76%，累计亏 −101。
        # G-027 A（2026-11-09）：容量由 STOCK_CAP_YEARS(1.0) 改为 MER_LOCAL_CAP_YEARS(2.0)。
        # P2：旧值下粮食容量恰等于贸易前库存（1.5×topdem > 1.0×topdem），第④夹 196/196 对恒 0。
        # 消费者腿的 `NE_ec_stock_cap` 不动——它没有这一刀。
        "\tset_variable = { which = NE_ec_mer_blocal which = NE_ec_mer_btopdem }",
        f"\tmultiply_variable = {{ which = NE_ec_mer_blocal value = {num(MER_LOCAL_CAP_YEARS)} }}",
        "\tsubtract_variable = { which = NE_ec_mer_blocal which = NE_ec_mer_bstock }",
        f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_mer_blocal value = 0 }} }} }} set_variable = {{ which = NE_ec_mer_blocal value = 0 }} }}",
        "\tif = { limit = { NOT = { check_variable = { which = NE_ec_mer_blocal which = NE_ec_mer_qty } } } set_variable = { which = NE_ec_mer_qty which = NE_ec_mer_blocal } }",
        "\tset_variable = { which = NE_ec_mer_pay which = NE_ec_mer_qty }",
        "\tmultiply_variable = { which = NE_ec_mer_pay value = $P$ }",
        "\tmultiply_variable = { which = NE_ec_mer_pay which = NE_ec_mer_qcost }",
        f"\tdivide_variable = {{ which = NE_ec_mer_pay value = {SCALE} }}",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_mer_pay which = NE_ec_mer_bcash }} check_variable = {{ which = NE_ec_mer_pay value = {num(MONEY_EPS)} }} }}",
        "\t\tmultiply_variable = { which = NE_ec_mer_qty which = NE_ec_mer_bcash }",
        "\t\tdivide_variable = { which = NE_ec_mer_qty which = NE_ec_mer_pay }",
        "\t\tset_variable = { which = NE_ec_mer_pay which = NE_ec_mer_bcash }",
        "\t}",
        f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_mer_qty value = {num(QTY_EPS)} }} }}",
        "\t\tchange_variable = { which = NE_ec_dbg_mer_buys value = 1 }",
        "\t\tsubtract_variable = { which = NE_ec_stock_$G$ which = NE_ec_mer_qty }",
        "\t\tchange_variable = { which = NE_ec_export_$G$ which = NE_ec_mer_qty }",
        "\t\tset_variable = { which = NE_ec_export_dest_$G$ value = $D$ }",
        "\t\tset_variable = { which = NE_ec_last_export_$G$ which = NE_ec_mer_qty }",
        "\t\tset_variable = { which = NE_ec_fee which = NE_ec_mer_pay }",
        "\t\tmultiply_variable = { which = NE_ec_fee which = NE_ec_tariff_rate }",
        "\t\tset_variable = { which = NE_ec_net which = NE_ec_mer_pay }",
        "\t\tsubtract_variable = { which = NE_ec_net which = NE_ec_fee }",
        "\t\tchange_variable = { which = NE_ec_sales_$G$ which = NE_ec_net }",
        "\t\tPREV = {",
        "\t\t\tset_variable = { which = NE_ec_mer_qty which = PREV }",
        "\t\t\tset_variable = { which = NE_ec_mer_pay which = PREV }",
        "\t\t\tset_variable = { which = NE_ec_fee which = PREV }",
        "\t\t\tchange_variable = { which = NE_ec_mer_stock_$G$ which = NE_ec_mer_qty }",
        "\t\t\tchange_variable = { which = NE_ec_mer_buy_$G$ which = NE_ec_mer_qty }",
        "\t\t\tchange_variable = { which = NE_ec_cum_mer_buy_$G$ which = NE_ec_mer_qty }",
        # T-103（2026-11-04）：商人买入也是**进口**——卖方记 export，买方以前什么都不记，
        # 于是市场页「进口」只有消费者补库，同一批货在两张账上各说各话（定稿 §3.5-1）。
        # 记在买方作用域（此处 PREV 已切回买方），量与 export 逐位相等，贸易账才能 Σimport ≡ Σexport。
        # ⚠ **只记 `import`，不要在这里碰 `cum_import`**：`NE_ec_accumulate` 每期把
        # `import` 整体累加进 `cum_import`（含这一笔），这里再加一次就是双算——
        # 2026-11-04 首跑实测：贸易账 7/8 组红、商品账 101 项负残差，差额恰等于商人买入量。
        "\t\t\tchange_variable = { which = NE_ec_import_$G$ which = NE_ec_mer_qty }",
        "\t\t\tchange_variable = { which = NE_ec_mer_import_$G$ which = NE_ec_mer_qty }",
        # 「最近一笔对手方」：$S$ 是卖方省 ID（调用点传入），与消费者的 import_source 同一套写法。
        # 商人的**卖出**对手方恒为本域消费者，没有信息量，按 D-60 裁定不记 mer_sell_to。
        "\t\t\tset_variable = { which = NE_ec_mer_buy_from_$G$ value = $S$ }",
        "\t\t\tsubtract_variable = { which = NE_ec_mer_room_$G$ which = NE_ec_mer_qty }",
        # G-027 B：只扣本组钱包（cash_g），不再扣共用总额——否则组序靠前的组又把钱吃光。
        "\t\t\tsubtract_variable = { which = NE_ec_mer_cash_$G$ which = NE_ec_mer_pay }",
        "\t\t\tchange_variable = { which = NE_ec_mer_due which = NE_ec_mer_pay }",
        "\t\t\tchange_variable = { which = NE_ec_tariff which = NE_ec_fee }",
        "\t\t}",
        "\t}",
        "}",
    ]
    # ADR-0089：商人买入（第二层转售）。在**卖方**作用域执行，PREV = 买方；
    # 买方的五个量（本地价 / 商人库存 / 库存余量 / 可用本金 / 卖方报价）由调用点预填。
    # 与消费者贸易的三点不同：① 不看买方缺口——商人囤货是为了转售；
    # ② 付款走「中上层本金」（mer_cash），不走域钱包；③ 利润 = 本地价 −（卖方价 + 运费 + 关税）。
    out.append(effect("NE_ec_transfer_one", transfer))
    # ADR-0077（第十一轮）：进口付款改「年末一次性结平 + 锚点吃余数」。
    # 旧写法（ADR-0074）逐笔摊派：每成交一笔，就按 w_cls ÷ dom_wt 把这一笔摊给全域每个省，
    # 于是 591 省 × 每年几百笔 = 几十万次除法、几十万次截断，且 dom_wt 是期初快照不随付款递减。
    # 实测（_test_ea_fix, 1447→1448）：关税是按 27.560 的成交额记的，Σcum_pay 只收到 24.370，
    # 少收的 3.190 正是货币守恒 +2.610 的来源——卖方按「名义付款 × 0.95」入账，买方却没掏那么多。
    # 新写法把两件事分开：
    #   ① 成交时只累加域级应付 NE_ec_pay_due（不碰任何省的财富），现金夹逼改读「期初域钱包 − 已承诺」，
    #      所以每一笔都不会超卖，也不会出现「付不起还成交」；
    #   ② 全部成交结束后，按「当年总应付 × 本省该轨财富 ÷ 域总财富」摊一次，锚点吃
    #      「总额 − Σ成员」的余数——与 ADR-0075 收入分配的余数法同构，于是 Σpay ≡ 应付总额 由构造保证。
    def _pay_body(cls):
        return [
            "set_variable = { which = NE_ec_part value = 0 }",
            "if = { limit = { check_variable = { which = NE_ec_dom_wt value = 0.001 } }",
            f"\tset_variable = {{ which = NE_ec_part which = NE_ec_w_{cls} }}",
            # 精度纪律 A12：先乘后除。
            "\tmultiply_variable = { which = NE_ec_part which = NE_ec_pay_total }",
            "\tdivide_variable = { which = NE_ec_part which = NE_ec_dom_wt }",
            f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }} }} }} set_variable = {{ which = NE_ec_part which = NE_ec_w_{cls} }} }}",
            "}",
            f"change_variable = {{ which = NE_ec_pay_{cls} which = NE_ec_part }}",
            f"subtract_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} value = 0 }} }} }} set_variable = {{ which = NE_ec_w_{cls} value = 0 }} }}",
            f"set_variable = {{ which = NE_ec_pay_sum_{cls} which = NE_ec_part }}",
        ]
    # 成员省：按份额摊，摊完把份额累加到锚点（PREV 的指向与 revenue_all 同一套已验证写法）。
    _member_lines = ["set_variable = { which = NE_ec_pay_total which = PREV }",
                     "set_variable = { which = NE_ec_dom_wt which = PREV }"]
    for cls in POPS:
        _member_lines += _pay_body(cls)
    _member_lines += ["PREV = {"] + [f"\tchange_variable = {{ which = NE_ec_pay_sum_{cls} which = PREV }}" for cls in POPS] + ["}"]
    out.append(effect("NE_ec_pay_member", _member_lines))
    # 锚点：吃「该轨应付 − Σ该轨成员」，逐轨夹到自身财富。
    # 2026-11-02 修正：余数必须按**轨**算，不能拿三轨合计的 pay_total 去减单轨的 pay_sum——
    # 那样每一轨都把「别的阶层付的那部分」再付一遍，实测实收变成应收的 1.96 倍。
    _anchor_lines = [
        # ADR-0097：余数先合并，再跨轨吸收。
        # 旧写法逐轨「pay_t_cls − pay_sum_cls」并夹到该轨自身财富：三轨拆分的定点零头全压给上层，
        # 锚点的上层可能只剩 0.2，吃不下就消失（实测 1447→1448 差 −0.796）。
        # 但域的总财富是应付的 3.5 倍——钱不是没有，是在别的轨里。所以先合成一个零头池再按轨扣。
        "set_variable = { which = NE_ec_pay_left value = 0 }",
    ]
    for cls in POPS:
        _anchor_lines += [
            f"set_variable = {{ which = NE_ec_part which = NE_ec_pay_t_{cls} }}",
            f"subtract_variable = {{ which = NE_ec_part which = NE_ec_pay_sum_{cls} }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_part value = 0 }} }} }} set_variable = {{ which = NE_ec_part value = 0 }} }}",
            "change_variable = { which = NE_ec_pay_left which = NE_ec_part }",
        ]
    for cls in POPS:
        _anchor_lines += [
            "set_variable = { which = NE_ec_part which = NE_ec_pay_left }",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }} }} }} set_variable = {{ which = NE_ec_part which = NE_ec_w_{cls} }} }}",
            f"change_variable = {{ which = NE_ec_pay_{cls} which = NE_ec_part }}",
            f"subtract_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} value = 0 }} }} }} set_variable = {{ which = NE_ec_w_{cls} value = 0 }} }}",
            "subtract_variable = { which = NE_ec_pay_left which = NE_ec_part }",
        ]
    _anchor_lines += [
        # 锚点吃不下的部分**留在 NE_ec_pay_left 里**，交给第二轮「成员补摊」，不在这里记账。
        # 实测这 5 个域的锚点省本身只有 0.037 财富、域总财富 58.6——零头不是域里没钱，是锚点穷。
    ]
    out.append(effect("NE_ec_pay_anchor", _anchor_lines))
    # ---- ADR-0097 第二轮：成员补摊 ----
    # 第一轮每个成员按 w ÷ dom_wt 分摊后**向下取整**，几十个省累起来有 0.02~0.04 的零头；
    # 旧写法把它塞给锚点，而锚点可能正好是全域最穷的省（0.037），吃不下就变成「卖方按名义入账、
    # 买方没付」的造钱口。零头本来就是各成员取整丢掉的，按同一比例再摊一次就回去了。
    _spill_lines = ["set_variable = { which = NE_ec_pay_total which = PREV }",
                    "set_variable = { which = NE_ec_dom_wt which = PREV }"]
    for cls in POPS:
        _spill_lines += [
            "set_variable = { which = NE_ec_part value = 0 }",
            "if = { limit = { check_variable = { which = NE_ec_dom_wt value = 0.001 } }",
            f"\tset_variable = {{ which = NE_ec_part which = NE_ec_w_{cls} }}",
            # 精度纪律 A12：先乘后除。
            "\tmultiply_variable = { which = NE_ec_part which = NE_ec_pay_total }",
            "\tdivide_variable = { which = NE_ec_part which = NE_ec_dom_wt }",
            f"\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }} }} }} set_variable = {{ which = NE_ec_part which = NE_ec_w_{cls} }} }}",
            "}",
            f"change_variable = {{ which = NE_ec_pay_{cls} which = NE_ec_part }}",
            f"subtract_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }}",
            f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_w_{cls} value = 0 }} }} }} set_variable = {{ which = NE_ec_w_{cls} value = 0 }} }}",
            "PREV = { subtract_variable = { which = NE_ec_pay_left which = PREV } }",
        ]
    out.append(effect("NE_ec_pay_spill", _spill_lines))
    # 两轮都摊完还剩的，才是「域总财富真不够」：记账并上面板，不允许静默消失。
    out.append(effect("NE_ec_pay_spill_anchor", [
        "if = { limit = { check_variable = { which = NE_ec_pay_left value = 0.001 } } "
        "change_variable = { which = NE_ec_pay_short which = NE_ec_pay_left } }",
    ]))
    settle = []
    for _a, _m in DOMAINS:
        settle += [f"{_a} = {{",
                   "\tset_variable = { which = NE_ec_pay_total which = NE_ec_pay_due }",
                   # 分到三轨：下层/中层按「该轨域财富 ÷ 域总财富」，上层吃跨轨余数，
                   # 于是 Σ三轨应付 ≡ pay_total 逐位相等（与 ADR-0075 的收入余数法同构）。
                   "\tset_variable = { which = NE_ec_pay_t_lower value = 0 }",
                   "\tset_variable = { which = NE_ec_pay_t_middle value = 0 }",
                   "\tset_variable = { which = NE_ec_pay_t_upper which = NE_ec_pay_total }",
                   "\tif = { limit = { check_variable = { which = NE_ec_dom_wt value = 0.001 } }",
                   "\t\tset_variable = { which = NE_ec_pay_t_lower which = NE_ec_pay_total }",
                   "\t\tmultiply_variable = { which = NE_ec_pay_t_lower which = NE_ec_dom_w_lower }",
                   "\t\tdivide_variable = { which = NE_ec_pay_t_lower which = NE_ec_dom_wt }",
                   "\t\tset_variable = { which = NE_ec_pay_t_middle which = NE_ec_pay_total }",
                   "\t\tmultiply_variable = { which = NE_ec_pay_t_middle which = NE_ec_dom_w_middle }",
                   "\t\tdivide_variable = { which = NE_ec_pay_t_middle which = NE_ec_dom_wt }",
                   "\t\tset_variable = { which = NE_ec_pay_t_upper which = NE_ec_pay_total }",
                   "\t\tsubtract_variable = { which = NE_ec_pay_t_upper which = NE_ec_pay_t_lower }",
                   "\t\tsubtract_variable = { which = NE_ec_pay_t_upper which = NE_ec_pay_t_middle }",
                   "\t}",
                   ] + [f"\tset_variable = {{ which = NE_ec_pay_sum_{cls} value = 0 }}" for cls in POPS] + ["}"]
        if _m:
            settle += [f"{_a} = {{ {domain_group(_a)} = {{ {domain_limit(_a, exclude_anchor=True)}NE_ec_pay_member = yes }} }}"]
        settle += [f"{_a} = {{ NE_ec_pay_anchor = yes }}"]
        if _m:
            # ADR-0097 第二轮：锚点吃剩的零头退回成员省补摊（锚点可能正是全域最穷的省）。
            # `pay_total` 必须显式写成 0 或残值：留着上一轮的「全额应付」会让补摊把整个域再收一遍。
            settle += [f"{_a} = {{",
                       "\tset_variable = { which = NE_ec_pay_total value = 0 }",
                       "\tif = { limit = { check_variable = { which = NE_ec_pay_left value = 0.001 } }",
                       "\t\tset_variable = { which = NE_ec_pay_total which = NE_ec_pay_left }",
                       "\t}",
                       "}",
                       f"{_a} = {{ {domain_group(_a)} = {{ {domain_limit(_a, exclude_anchor=True)}NE_ec_pay_spill = yes }} }}",
                       f"{_a} = {{ NE_ec_pay_spill_anchor = yes }}"]
        else:
            settle += [f"{_a} = {{ NE_ec_pay_spill_anchor = yes }}"]
    out.append(effect("NE_ec_pay_settle_all", settle))
    trade = []
    for a, b in TRADE_PAIRS:
        # ADR-0118：本对跳数（拓扑代理距离）。当前稀疏拓扑全 1 跳。
        hops = TRADE_PAIR_HOPS.get((a, b), 1)
        for g in GROUPS:
            trade += [
                f"{b} = {{",  # 买方作用域
                "\tset_variable = { which = NE_ec_payment value = 0 }",
                # ADR-0089：商人腿在 NE_ec_transfer_one 里跑（卖方作用域、PREV = 买方），
                # 买方这三个量必须先预填；效果里用 `which = PREV` 读回同名变量。
                f"\tset_variable = {{ which = NE_ec_mer_bprice which = NE_ec_price_{g} }}",
                f"\tset_variable = {{ which = NE_ec_mer_broom which = NE_ec_mer_room_{g} }}",
                f"\tset_variable = {{ which = NE_ec_mer_btopdem which = NE_ec_topdem_{g} }}",
                # ADR-0099：买入还要夹「本地市场的剩余容量」，否则会买回一堆本地装不下的货。
                f"\tset_variable = {{ which = NE_ec_mer_bstock which = NE_ec_stock_{g} }}",
                # G-027 B：读本组钱包（不是共用总额）。八组各有一份，组序不再决定谁能买到。
                f"\tset_variable = {{ which = NE_ec_mer_bcash which = NE_ec_mer_cash_{g} }}",
                f"\t{a} = {{",  # 进入卖方；PREV = 买方
                f"\t\tset_variable = {{ which = NE_ec_quote which = NE_ec_price_{g} }} change_variable = {{ which = NE_ec_quote which = NE_ec_trade_cost }}",
                # 显式回买方省，而不是 `PREV = {}`：相对作用域嵌两层后 PREV 会折到国家（E4），
                # 2026-11-02 实测：商人读到的卖方库存恒 0、买方更新全丢。显式 `b = {}` 时 PREV 就是卖方。
                f"\t\t{b} = {{",  # 回到买方；PREV = 卖方
                "\t\t\tset_variable = { which = NE_ec_quote which = PREV }",
                # ADR-0118 距离运费：extra = 每跳费率 × (hops−1)，报价补上第 2..hops 跳。
                # 政策三档只改每跳费率（NE_ec_trade_cost），extra 跟着走；全 1 跳 → 恒 0。
                "\t\t\tset_variable = { which = NE_ec_freight_extra which = NE_ec_trade_cost }",
                f"\t\t\tmultiply_variable = {{ which = NE_ec_freight_extra value = {hops - 1} }}",
                "\t\t\tchange_variable = { which = NE_ec_quote which = NE_ec_freight_extra }",
                # 买方库存与参考库存：缺口与「等比例目标」都在 NE_ec_transfer_one 里算（ADR-0076）
                f"\t\t\tset_variable = {{ which = NE_ec_trade_bstock which = NE_ec_stock_{g} }}",
                # ADR-0086：买方缺口按**容量**算（允许囤货），卖方地板仍按 TRADE_REF_SHARE。
                f"\t\t\tset_variable = {{ which = NE_ec_trade_bref which = NE_ec_topdem_{g} }}",
                f"\t\t\tmultiply_variable = {{ which = NE_ec_trade_bref value = {buy_coef} }}",
                # ADR-0077：买方可用现金 = 期初域钱包 − 本年已承诺的付款。
                # 旧写法每笔都读整份 dom_wt，等于让同一个域把钱包重复花 N 次；
                # 递减之后每笔都只花「还没花掉的那部分」，付不起就当场缩量（不产生欠款）。
                "\t\t\tset_variable = { which = NE_ec_trade_cash which = NE_ec_dom_wt }",
                "\t\t\tsubtract_variable = { which = NE_ec_trade_cash which = NE_ec_pay_due }",
                f"\t\t\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_trade_cash value = 0 }} }} }} set_variable = {{ which = NE_ec_trade_cash value = 0 }} }}",
                f"\t\t\tif = {{ limit = {{ check_variable = {{ which = NE_ec_price_{g} which = NE_ec_quote }} }} PREV = {{ NE_ec_transfer_one = {{ G = {g} P = {PRICE[g]} S = {a} D = {b} }} }} }}",
                "\t\t}",   # 关闭显式买方块
                "\t}",     # 关闭卖方块
                # ADR-0077：成交只累加域级应付，扣款统一在 NE_ec_pay_settle_all 里做一次。
                f"\tif = {{ limit = {{ check_variable = {{ which = NE_ec_payment value = {num(MONEY_EPS)} }} }}",
                "\t\tchange_variable = { which = NE_ec_pay_due which = NE_ec_payment }",
                "\t\tchange_variable = { which = NE_ec_pay_nominal which = NE_ec_payment }",
                # ADR-0087：记下本年**成交过的**最低进口报价（含运费），供定价做平价上限。
                f"\t\tif = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_min_quote_{g} value = {num(QTY_EPS)} }} }} }} set_variable = {{ which = NE_ec_min_quote_{g} which = NE_ec_quote }} }}",
                f"\t\telse_if = {{ limit = {{ check_variable = {{ which = NE_ec_min_quote_{g} which = NE_ec_quote }} }} set_variable = {{ which = NE_ec_min_quote_{g} which = NE_ec_quote }} }}",
                "\t}",
                "}",
            ]
    out.append(effect("NE_ec_trade_all", trade))
    finish = []
    for a, _members in DOMAINS:
        # G-021：锚点需求先还原成本省的，再定价/复制——display_own 的 dsp_panel 会就地算
        # dsp_buy / dsp_dsum，晚一步就会把上一个成员省的需求带进面板。
        finish += [f"{a} = {{ NE_ec_restore_demand = yes }}"]
        finish += [f"{a} = {{ NE_ec_price_one = yes NE_ec_display_own = yes }}"]
        # T-114：display_one 只对玩家成员省跑（锚点已由 exclude_anchor 排除、走 display_own）。
        finish += [f"{a} = {{ {domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True, extra='owner = { ai = no } ')}NE_ec_display_one = yes }} }}"]
        # G-015（用户实测「非锚点省市场/商人全 0」）：T-114 的 dsp 门控只给「玩家省 + 锚点省」，
        # 观察者局与 AI 省整页为空。这里对**全部城市成员省**再跑一次 display_one——域级量在
        # 锚点 display_own 之后复制，逐位相同；代价是城市省各多 ~305 个 dsp_* 变量。
        # 取舍依据：用户第一诉求是「面板能看到真数」，T-114 的存档瘦身让位于正确性（可再优化）。
        finish += [f"{a} = {{ {domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True, extra='is_city = yes ')}NE_ec_display_one = yes }} }}"]
    out.append(effect("NE_ec_finish_all", finish))
    return "\n".join(out)


def migrate_lines(enable=None):
    """G-008 / F16：域内极点迁移调用段（O(n)，单向「成员 → 极点」+ 两遍聚合封顶）。

    `enable` 缺省取 `MIGRATE_ENABLE`；verify 用 `enable=True` 生成一次来数调用行，
    不必把开关翻成 True 再改回来。
    False → 空列表（零行为：pulse 生成物只剩删除，tx 等 5 产物逐字节不变）；
    True  → 每域 9 行：
      2 行极点 prep（pot 清零 / scale 置 1，防跨年残留）
      3 行第一遍（NE_ec_migrate_pot_one，只累 pot 不动人口）
      1 行极点 scale（NE_ec_mig_scale_one × 3 阶层）
      3 行第二遍（NE_ec_migrate_one，按 scale 等比应用）
    92 域 × 9 ≈ 828 行；运行时 SoL 比较 2 × 11,400 = 22,800 次/年。

    作用域：调用点已在成员省（组内当前省），效果**不套 `$A$ = {}`**，直接在成员省执行；
    `$B$ = <Pole>` 进极点省，内层 `PREV` 指回成员省。`PREV` 在成员省指锚点这条在本段不用
    （pot 累在极点省自己身上，所以两遍都不需要跨到锚点）。
    `is_city = yes` 滤掉未殖民/荒地；`domain_limit` 排除已归属他域的省（同省只结算一次）。
    """
    on = MIGRATE_ENABLE if enable is None else enable
    if not on:
        return []
    out = []
    _pops = list(POPS.values())
    for a, _members in DOMAINS:
        pole = POLE.get(a)
        if pole is None:
            out.append(f"\t\t# {domain_group(a)} 无合格极点（goods=unknown），跳过迁移")
            continue
        # 极点下限在运行期判（NE_ec_mig_scale_one），生成期不跳域——registry 人口对这 4 个
        # 新世界极点是 0，生成期一刀会错杀 amazonas/mississippi/rio_grande/chesapeake_bay。
        # prep：pot 必须每年从 0 起（否则上一年的名义量会滚进今年 scale）；
        # scale 先置 1，pot < QTY_EPS 时 scale 保持 1 而不是 0。
        out.append(f"\t\t{pole} = {{ " + " ".join(
            f"set_variable = {{ which = NE_ec_mig_pot_{p} value = 0 }}" for p in _pops) + " }")
        out.append(f"\t\t{pole} = {{ " + " ".join(
            f"set_variable = {{ which = NE_ec_mig_scale_{p} value = 1 }}" for p in _pops) + " }")
        lim = domain_limit(a, extra=f"is_city = yes NOT = {{ province_id = {pole} }}")
        for cls, pop in POPS.items():
            out.append(f"\t\t{domain_group(a)} = {{ {lim}NE_ec_migrate_pot_one = {{ B = {pole} POP = {pop} SOL = NE_ec_sol_{cls} }} }}")
        out.append(f"\t\t{pole} = {{ " + " ".join(
            f"NE_ec_mig_scale_one = {{ POP = {p} }}" for p in _pops) + " }")
        for cls, pop in POPS.items():
            out.append(f"\t\t{domain_group(a)} = {{ {lim}NE_ec_migrate_one = {{ B = {pole} POP = {pop} SOL = NE_ec_sol_{cls} }} }}")
    return out


def build_pulse():
    lines = [
        "# P0 kept: explicit trade-domain groups, never a whole-map scan. Scope: " + SCOPE,
        "on_startup = {",
        # 国家哨兵必须早于探针写入，否则「PREV 折到国家」会读成 0，与「没读到」无法区分。
        f"\tset_variable = {{ which = NE_ec_probe_src value = {PROBE_COUNTRY} }}",
        # G-001（R-3）：锚点旗必须在任何 bootstrap/init 之前置好，否则 init 的 dsp 门控第二支不成立。
        "\tNE_ec_anchor_flags = yes",
    ]
    for a, _members in DOMAINS:
        lines.append(f"\t{domain_group(a)} = {{ {domain_limit(a)}NE_ec_bootstrap = yes }}")
        # S1-02 探针：开局就写一次，玩家进图即可读，不必等跨年。
        lines.append(f"\t{a} = {{ NE_ec_probe_anchor = yes }}")
        # G-010：开局就把价格抖动落到锚点，1445 年第一次贸易就能看到价差。
        # 旗标闸门保证只写一次；成员省不写（价格只在锚点使用）。
        lines.append(f"\t{a} = {{ NE_ec_seed_price = {{ J = {num(price_jitter(a))} }} }}")
        lines.append(f"\t{domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True)}NE_ec_probe_member = yes }}")
    # G-014（2026-11-09）：旧门控 `tag = MNG` 把整条脉冲绑在大明身上——大明被灭或
    # 无明剧本（1821、自定义）时永不命中，全图经济静默永停且无报错。现改为：
    #   ① 有玩家：玩家国家每年跑一次（单机唯一 ai = no；玩家玩大明时仍是 MNG 的
    #      错峰日，与旧写法逐位一致）；
    #   ② 无玩家（观察者）：年度 token 补位，本年第一个被脉冲到的 AI 国家执行。
    #      token 每年 6 月清一次（0 基 5；同 proximity 的 NE_lc_tick_taken 做法）。
    # 脉冲体仍只生成一份，两条路径共用同一个 if。
    lines += ["}", "",
              "on_monthly_pulse = {",
              "\t# G-014：年度 token 每年清一次；6 月远离年度脉冲的主体分布。",
              "\tif = {",
              "\t\tlimit = { is_month = 5 NOT = { is_month = 6 } }",
              "\t\tclr_global_flag = NE_ec_pulse_taken",
              "\t}",
              "}", "",
              "on_yearly_pulse_4 = {", "\tif = {", "\t\tlimit = {",
              "\t\t\tOR = {",
              "\t\t\t\tai = no",
              "\t\t\t\tAND = {",
              "\t\t\t\t\tai = yes",
              "\t\t\t\t\tNOT = { any_country = { ai = no } }",
              "\t\t\t\t\tNOT = { has_global_flag = NE_ec_pulse_taken }",
              "\t\t\t\t}",
              "\t\t\t}",
              "\t\t}",
              "\t\tset_global_flag = NE_ec_pulse_taken",
              "\t\tchange_variable = { which = NE_ec_pulse_count value = 1 }",
              # 国家作用域的哨兵：若成员读到 3，说明 PREV 折到了国家（与 E4 同源的坑）。
              f"\t\tset_variable = {{ which = NE_ec_probe_src value = {PROBE_COUNTRY} }}"]
    # G-001（R-3）：旧档不走 init（v2_inited 已置），锚点旗靠年度脉冲自愈；必须排在 bootstrap 之前。
    lines.append("\t\tNE_ec_anchor_flags = yes")
    # 第一阶段：初始化、生产、采集与显示均按贸易域组执行；不再逐省生成。
    for a, _members in DOMAINS:
        lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a)}NE_ec_bootstrap = yes }}")
        # 老档不会重跑 on_startup（P4）：年度脉冲里再补一次，未打标记的省才执行。
        lines.append(f"\t\t{a} = {{ NE_ec_probe_anchor = yes }}")
        lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True)}NE_ec_probe_member = yes }}")
        # ADR-0064 两层生产：先统一清产量与就业，再「全组产粮」＋「按物产产本地产物」。
        lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a)}NE_ec_prod_reset = yes }}")
        food_producers = [p for p in PROVINCES if GOOD[p] == "food"]
        if food_producers:
            # 粮不带物产过滤：**每个省的下层都产粮**；粮省中上层那一份在效果内部判物产。
            r_food = num(RATE_CAL.get("food", RATE_BY_GROUP["food"]) * SCALE)
            lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a)}NE_ec_produce_food = {{ G = food R = {r_food} }} }}")
        for g in GROUPS:
            if g == "food":
                continue
            producers = [p for p in PROVINCES if GOOD[p] == g]
            if not producers:
                continue
            goods_filter = "OR = { " + " ".join(f"trade_goods = {token}" for token in GOOD_TOKENS[g]) + " }"
            rate = num(RATE_CAL.get(g, RATE_BY_GROUP[g]) * SCALE)
            lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a)}limit = {{ {goods_filter} }} "
                         f"NE_ec_produce_goods = {{ G = {g} R = {rate} }} }}")
    for a, _members in DOMAINS:
        lines += [
            f"\t\t{a} = {{",
            "\t\t\tNE_ec_bootstrap = yes",
            # G-010：老档不重跑 on_startup（P4），年度脉冲补一次；旗标保证只写一次。
            f"\t\t\tNE_ec_seed_price = {{ J = {num(price_jitter(a))} }}",
            "\t\t\tNE_ec_reset_market = yes",
            f"\t\t\t{domain_group(a)} = {{ {domain_limit(a, exclude_anchor=True)}NE_ec_collect_member = yes }}",
            # G-007 / F18：必须在 collect_member 之后（market_out 已是全域产量）、collect_finish 之前
            # （stock 还是期初库存）。全图 93 域每条都调用，没有试点门。
            # G-022 降载①：INPUT_RATE=0 时效果本体零行为（need≡0），调用本身只是白跑 68 行/省/年，
            # 故整条不发、只留注释；效果定义仍保留在 core，激活（改 0.15）后自动恢复调用。
            *(["\t\t\tNE_ec_input_all = yes"] if INPUT_RATE > 0 else
              ["\t\t\t# G-022：INPUT_RATE=0，F18 调用未生成"]),
            "\t\t\tNE_ec_collect_finish = yes",
            # G-010：期初库存 ±10% 抖动，$J$ 是 0.90..1.10 的乘子（构建期按省 ID 算好）。
            f"\t\t\tNE_ec_seed_stock = {{ J = {num(seed_jitter(a))} }}",
            "\t\t}",
        ]
    # 第二阶段前的兼容边界：消费与收入仍保留已验证的显式作用域，待组内 PREV 实测后迁移。
    # ADR-0074：贸易必须在消费之前。放在消费之后，本年消费已把三轨钱包花光，
    # 现金夹逼会把成交量压到 0.05 量级（实测 trade_cash 0.000–0.003，而年末财富 1.9–6.0）。
    # ADR-0077：付款结算必须夹在「贸易」与「消费」之间——贸易只记应付，消费要用扣完进口的钱包。
    # ADR-0085（2026-11-02 第十四轮）：贸易段跑**两遍**，让货能在同一年走完第二跳。
    # 十年实测：93 域已是 1 个连通分量、分量内可售 214 vs 缺口 34，但单遍 1 跳下产出的 27.7% 溢出烂掉。
    # 第二遍读的是第一遍成交后的库存（进口即时入库），中间商因此能把第一跳买的货卖给更贵的下游。
    # 不新增任何贸易对，行数不变；方向由价格单调保证，不会来回倒货。耗时约 ×2 贸易段。
    lines += ["\t\tNE_ec_trade_all = yes", "\t\tNE_ec_trade_all = yes",
              "\t\tNE_ec_pay_settle_all = yes",
              # ADR-0089：商人进货付款也必须在消费之前——消费会把钱包花光，排在后面只能夹到 0。
              "\t\tNE_ec_mer_pay_all = yes",
              # ADR-0089/0096：商人库存先进入本地市场（消费者按本地价买，sales 里才有这笔钱），
              # 消费之后再从销售额池切给商人；切账必须在存量结算之前。
              # G-028：商人入库之后、消费之前拍消费前库存快照（q2 配额分子只读它）。
              "\t\tNE_ec_mer_stock_in_all = yes", "\t\tNE_ec_snap_stock_all = yes", "\t\tNE_ec_consume_all = yes",
              "\t\tNE_ec_mer_cut_all = yes"]
    # ADR-0052：期末存量结算必须在贸易之后、显示复制之前，否则面板看到的是未扣损耗的库存。
    for a, _members in DOMAINS:
        lines.append(f"\t\t{a} = {{ NE_ec_stock_settle = yes }}")
    lines += ["\t\tNE_ec_revenue_all = yes",
              # ADR-0089：商人年末结平——进货付款从中上层财富扣、利润记回中上层。
              # 放在 revenue 之后：收入分配先按要素分完，商人的盈亏是独立一层，不参与要素份额。
              "\t\tNE_ec_mer_settle_all = yes",
              "\t\tNE_ec_finish_all = yes"]
    for a, _members in DOMAINS:
        lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a)}NE_ec_sol_one = yes }}")
    lines += migrate_lines()
    for a, _members in DOMAINS:
        lines.append(f"\t\t{domain_group(a)} = {{ {domain_limit(a)}NE_ec_unrest_one = yes NE_ec_total_wealth = yes NE_ec_accumulate = yes }}")
    lines += ["\t}", "}", ""]
    return chr(10).join(lines)


# Display currency snapshots use the settlement's existing scale and scope.
MONEY_DSP = ("revenue", "wage", "rent", "profit", "tax_total",
             "spent_lower", "spent_middle", "spent_upper",
             "transfer_lower", "transfer_middle", "transfer_upper",
             "tariff", "cum_tariff", "trade_cost", "dom_w", "pay_short")
ALLOC_DSP = ("revenue", "wage", "rent", "profit", "tax_total",
             "spent_lower", "spent_middle", "spent_upper",
             "transfer_lower", "transfer_middle", "transfer_upper")


def make_ledger():
    from build_economy_ui import author
    return author([(anchor, domain_group(anchor)) for anchor, _ in DOMAINS])


def build_gui():
    return make_ledger().gui()


def build_custom_gui():
    return "\n\n".join(make_ledger().custom) + "\n"


def build_loc():
    return make_ledger().localisation()


if __name__ == "__main__":
    from build_economy_ui import sync_entry, write_ui
    (ROOT / "common/scripted_effects/NE_ec_core.txt").write_text(build_core(), encoding="utf-8", newline="\n")
    (ROOT / "common/scripted_effects/NE_ec_transactions.txt").write_text(build_transactions(), encoding="utf-8", newline="\n")
    (ROOT / "common/on_actions/NE_pg_on_actions.txt").write_text(build_pulse(), encoding="utf-8", newline="\n")
    write_ui(make_ledger())
    sync_entry([(anchor, domain_group(anchor)) for anchor, _ in DOMAINS])
    print("Generated economy core, transactions, pulse and five-page ledger")
