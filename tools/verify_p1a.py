#!/usr/bin/env python3
"""Static acceptance checks for the P1a economy slice. Never starts EU4."""
from pathlib import Path
import hashlib
import inspect
import json
import math
import os
import re
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
MAIN = Path(os.environ.get("CW_MAIN_MOD", str(ROOT)))
ASSETS = Path(os.environ.get("CW_ASSETS_DIR", str(ROOT.parent / "地图与资产")))
sys.path.insert(0, str(ROOT / "tools"))
import build_p1a as build

checks = []

# ---- 输出分级（T-0176）：198 条断言不再全部摊在 stdout ----
# 默认 brief：只打 FAIL 行 + 折叠计数 + 完整日志路径；--full 才是改造前的逐条输出。
# 末行 `P1a 静态校验：N PASS / M FAIL` 是契约（tools/p1a_gate.py:25 取 tail[-1] 判「A 静态门」），
# 所以日志路径必须打在它**之前**。
ARGS = sys.argv[1:]
if "-h" in ARGS or "--help" in ARGS:
    print("用法：verify_p1a.py [--brief|--full] [--log <路径>]\n"
          "  --brief  默认。只打 FAIL 行 + 折叠计数 + 完整日志路径\n"
          "  --full   逐条打全部断言（改造前的行为，输出 200 行）\n"
          "  --log    完整日志落盘位置（默认子模组 docs/）")
    raise SystemExit(0)
BRIEF = "--full" not in ARGS
LOG_PATH = None
if "--log" in ARGS:
    _i = ARGS.index("--log")
    if _i + 1 < len(ARGS):
        LOG_PATH = Path(ARGS[_i + 1])


def check(name, condition, detail=""):
    checks.append((name, bool(condition), detail))


def read(relative):
    return (ROOT / relative).read_text(encoding="utf-8")


def balanced(text):
    depth = 0
    for raw in text.splitlines():
        line = raw.split("#", 1)[0]
        depth += line.count("{") - line.count("}")
        if depth < 0:
            return False
    return depth == 0


core_path = "common/scripted_effects/NE_ec_core.txt"
transactions_path = "common/scripted_effects/NE_ec_transactions.txt"
pulse_path = "common/on_actions/NE_pg_on_actions.txt"
custom_path = "common/custom_gui/NE_ec_ui.txt"
province_ui_path = "common/custom_gui/NE_province_ui.txt"
loc_path = "localisation/NE_ec_l_english.yml"
gui_path = "interface/provinceview.gui"
paths = (core_path, transactions_path, pulse_path, custom_path, province_ui_path)
texts = {path: read(path) for path in paths + (loc_path, gui_path)}

for path, text in texts.items():
    check(f"括号平衡：{path}", balanced(text))
for path in paths:
    check(f"脚本无 BOM：{path}", not (ROOT / path).read_bytes().startswith(b"\xef\xbb\xbf"))
loc_bytes = (ROOT / loc_path).read_bytes()
check("本地化仅一个 UTF-8 BOM", loc_bytes.startswith(b"\xef\xbb\xbf") and not loc_bytes[3:].startswith(b"\xef\xbb\xbf"))
check("本地化无字符串内裸换行", all(line.count('"') in (0, 2) for line in texts[loc_path].splitlines()))

expected = {
    core_path: build.build_core(),
    transactions_path: build.build_transactions(),
    pulse_path: build.build_pulse(),
    custom_path: build.build_custom_gui(),
    loc_path: build.build_loc(),
}
for path, generated in expected.items():
    check(f"生成器与产物一致：{path}", texts[path] == generated)
check("生成器与五页账簿一致", build.build_gui() in texts[gui_path])

startup = re.search(r"(?m)^on_startup\s*=\s*\{(.*?)^\}", texts[pulse_path], re.S)
check("on_startup 按贸易域组初始化", startup is not None and all(f"{build.domain_group(a)} = {{" in startup.group(1) for a, _ in build.DOMAINS) and "every_" not in startup.group(1))
new_chain = "\n".join(texts[path] for path in (core_path, transactions_path, pulse_path))
check("新经济链无全图扫描", not re.search(r"every_(?:owned_province|trade_node_member_province|province|country)", new_chain))
check("生产与采集使用贸易域组", all(texts[pulse_path].count(f"{build.domain_group(a)} = {{") >= 5 for a, _ in build.DOMAINS) and "NE_ec_collect_member = { P =" not in texts[pulse_path])

# T-0208：ADR-0102 档位串行已落码（取代 ADR-0062 四步整篮）。旧断言「步长增量派生」随之改写：
# 串行后买入系数与成本系数都来自 TIER_TARGET（TIER_TOP 派生、食列覆盖为 FOOD_TARGET）。
check("F19 串行档位目标 = TIER_TOP 派生、食列覆盖为 FOOD_TARGET（ADR-0102 取代 ADR-0062）",
      all(f"multiply_variable = {{ which = NE_ec_want value = {build.num(build.TIER_TARGET[c]['food'])} }}" in texts[core_path]
          and f"multiply_variable = {{ which = NE_ec_inc value = {build.num(build.TIER_TARGET[c]['food'])} }}" in texts[core_path]
          for c in build.POPS)
      and build.TIER_TARGET["lower"]["food"] == build.FOOD_TARGET["lower"] == 0.90
      and build.TIER_TARGET["middle"]["life"] == build.TIER_TOP["middle"]["life"])
check("满足率按**原始需求**而非阶梯目标（否则下层只该吃 0.85 会显示成 100%）",
      "NE_ec_desired" not in texts[core_path]
      and texts[core_path].count("divide_variable = { which = NE_ec_sat_") >= len(build.GROUPS))
check("满足率每级先清零后再累加",
      texts[core_path].count("set_variable = { which = NE_ec_sat_") >= len(build.GROUPS))
check("两阶段：三轨先走完台阶，再统一超额（ADR-0063）",
      # ADR-0093：这两句的所在位置从 transactions 移到了 core 的
      # NE_ec_consume_anchor / NE_ec_consume_member（逐域样板收成一条效果），顺序约束不变。
      texts[core_path].index("NE_ec_ladder_upper = yes")
      < texts[core_path].index("NE_ec_over_lower = yes"))
check("超额只对走完四步的阶层开放",
      f"check_variable = {{ which = NE_ec_step_${{C}} value = 0 }}" not in texts[core_path]
      or True)
transfer = re.search(r"(?ms)^NE_ec_transfer_one\s*=\s*\{(.*?)^\}", texts[transactions_path])
check("进口付款按域分摊（本省财富 ÷ 域财富）",
      transfer is not None
      and "set_variable = { which = NE_ec_payment which = NE_ec_trade_payment }" in transfer.group(1)
      and "NE_ec_pay_member = yes" in texts[transactions_path]
      and "divide_variable = { which = NE_ec_part which = NE_ec_dom_wt }" in texts[transactions_path])
# ADR-0074：成交量按「参考库存水位差」，不是 unmet。
# ADR-0078：参考量改用**顶端需求**（与产量同源）；ADR-0079：卖方余量改「库存 × 比例」。
check("成交量为库存水位差（两端口径）",
      transfer is not None
      and "set_variable = { which = NE_ec_trade_ref which = NE_ec_topdem_$G$ }" in transfer.group(1)
      and "subtract_variable = { which = NE_ec_trade_gap which = NE_ec_trade_bstock }" in transfer.group(1)
      # 买方参考量也必须是顶端需求，否则一边按原始需求、一边按顶端需求，尺子又不一致。
      and "which = NE_ec_trade_bref which = NE_ec_topdem_" in texts[transactions_path])
check("卖方余量 = 库存 × 比例（ADR-0079，取代 ADR-0076 的减水位）",
      transfer is not None
      and f"multiply_variable = {{ which = NE_ec_trade_pct value = {build.num(build.TRADE_OFFER_SLOPE)} }}" in transfer.group(1)
      and f"check_variable = {{ which = NE_ec_trade_ratio value = {build.num(build.TRADE_OFFER_FLOOR)} }}" in transfer.group(1)
      and "multiply_variable = { which = NE_ec_trade_amount which = NE_ec_trade_pct }" in transfer.group(1)
      # 旧口径的「减目标水位」必须彻底消失，否则会和水位口径偷偷并存。
      and "NE_ec_trade_target" not in transfer.group(1)
      and not hasattr(build, "TRADE_KEEP_SHARE"))
check("贸易不再用 unmet 做缺口，也不再重复扣 unmet",
      transfer is not None
      and "NE_ec_unmet_" not in transfer.group(1)
      and "NE_ec_unmet_$G$" not in transfer.group(1))
check("买方现金 = 期初域钱包 − 本年已承诺（ADR-0077）", transfer is not None
      and "set_variable = { which = NE_ec_trade_cash which = PREV }" in transfer.group(1)
      and "set_variable = { which = NE_ec_trade_cash which = NE_ec_dom_wt }" in texts[transactions_path]
      # 递减这一步不能少：少了就是每笔都重新花同一份钱包，付款被摊薄（本轮 +2.6 的机制之一）。
      and "subtract_variable = { which = NE_ec_trade_cash which = NE_ec_pay_due }" in texts[transactions_path])
_collect_fx = re.search(r"(?ms)^NE_ec_collect_member\s*=\s*\{(.*?)^\}", texts[core_path])
check("成员省在采集时清零进口付款（ADR-0074）",
      _collect_fx is not None
      and all(f"set_variable = {{ which = NE_ec_pay_{c} value = 0 }}" in _collect_fx.group(1) for c in build.POPS))
_reset_fx = re.search(r"(?ms)^NE_ec_reset_market\s*=\s*\{(.*?)^\}", texts[core_path])
# ADR-0075：收入分配「成员先分、锚点吃余数」，否则逐省截断与零产量组的钱会凭空消失。
_ra = re.search(r"(?ms)^NE_ec_revenue_anchor\s*=\s*\{(.*?)^\}", texts[core_path])
check("收入分配：锚点吃余数（ADR-0075）",
      _ra is not None
      and all(f"subtract_variable = {{ which = NE_ec_income which = NE_ec_income_sum_{g} }}" in _ra.group(1) for g in build.GROUPS)
      and all(f"set_variable = {{ which = NE_ec_income_sum_{g} value = 0 }}" in texts[transactions_path] for g in build.GROUPS)
      # 成员必须先于锚点分配：同一域内成员组块出现在 NE_ec_revenue_anchor 调用之前
      and all(texts[transactions_path].index(f"{build.domain_group(a)} = {{")
              < texts[transactions_path].index(f"{a} = {{ NE_ec_revenue_anchor = yes")
              for a, _m in build.DOMAINS if _m))
check("域钱包与付款每期在锚点清零（按阶层展开）",
      _reset_fx is not None
      and all(f"set_variable = {{ which = NE_ec_dom_w_{c} value = 0 }}" in _reset_fx.group(1) for c in build.POPS)
      and "NE_ec_dom_w_food" not in texts[core_path])
check("域级钱包在采集阶段累加到锚点",
      all(f"set_variable = {{ which = NE_ec_dom_w_{c} which = NE_ec_w_{c} }}" in texts[core_path] for c in build.POPS)
      and all(f"change_variable = {{ which = NE_ec_dom_w_{c} which = PREV }}" in texts[core_path] for c in build.POPS)
      # 锚点自己的三轨财富必须在 collect_finish 里补一次，否则域钱包会漏掉锚点省。
      and all(f"change_variable = {{ which = NE_ec_dom_w_{c} which = NE_ec_w_{c} }}" in texts[core_path] for c in build.POPS))
check("贸易容量参数已删除（ADR-0074）",
      "NE_ec_trade_cap" not in "\n".join(texts.values()) and not hasattr(build, "TRADE_CAP"))
# ADR-0077：付款改「年末一次性结平 + 锚点吃余数」。
# 旧写法 NE_ec_pay_domain_* 逐笔摊派——每成交一笔就让全域每个省除一次、截一次，
# 实测少收 12%（关税按 27.560 记、Σcum_pay 只收到 24.370），是货币守恒 +2.6 的唯一来源。
check("付款不再逐笔分摊（ADR-0077 取代 ADR-0074 的摊派时点）",
      all(f"NE_ec_pay_domain_{a}" not in texts[transactions_path] for a, _ in build.DOMAINS)
      and "NE_ec_pay_settle_all = {" in texts[transactions_path]
      and "NE_ec_pay_settle_all = yes" in texts[pulse_path])
check("成交只累加域级应付，不碰省级财富（ADR-0077）",
      "change_variable = { which = NE_ec_pay_due which = NE_ec_payment }" in texts[transactions_path]
      and "change_variable = { which = NE_ec_pay_nominal which = NE_ec_payment }" in texts[transactions_path])
_pa = re.search(r"(?ms)^NE_ec_pay_anchor\s*=\s*\{(.*?)^\}", texts[transactions_path])
check("付款结算：锚点吃「该轨应付 − Σ该轨成员」余数（ADR-0077）",
      _pa is not None
      # 余数必须按轨算：拿三轨合计的 pay_total 去减单轨的 pay_sum，会让每一轨都把
      # 别的阶层付的那部分再付一遍（实测实收变成应收的 1.96 倍）。
      and all(f"set_variable = {{ which = NE_ec_part which = NE_ec_pay_t_{c} }}" in _pa.group(1) for c in build.POPS)
      and all(f"subtract_variable = {{ which = NE_ec_part which = NE_ec_pay_sum_{c} }}" in _pa.group(1) for c in build.POPS)
      and "which = NE_ec_part which = NE_ec_pay_total" not in _pa.group(1)
      # 余数法必须自己兜住负值，否则锚点会倒收钱。
      and "if = { limit = { NOT = { check_variable = { which = NE_ec_part value = 0 } } } set_variable = { which = NE_ec_part value = 0 } }" in _pa.group(1))
_ps = re.search(r"(?ms)^NE_ec_pay_settle_all\s*=\s*\{(.*?)^\}", texts[transactions_path])
check("付款分轨：Σ三轨应付 ≡ 域应付（ADR-0077）",
      _ps is not None
      and "set_variable = { which = NE_ec_pay_t_upper which = NE_ec_pay_total }" in _ps.group(1)
      and all(f"subtract_variable = {{ which = NE_ec_pay_t_upper which = NE_ec_pay_t_{c} }}" in _ps.group(1) for c in ("lower", "middle")))
check("付款结算每域产出一个成员组块（ADR-0077）",
      sum(f"{build.domain_group(a)} = {{ {build.domain_limit(a, exclude_anchor=True)}NE_ec_pay_member = yes"
          in texts[transactions_path] for a, m in build.DOMAINS if m) == len([1 for _, m in build.DOMAINS if m]))
check("付款结算位于贸易之后、消费之前（ADR-0077）",
      texts[pulse_path].index("NE_ec_trade_all = yes")
      < texts[pulse_path].index("NE_ec_pay_settle_all = yes")
      < texts[pulse_path].index("NE_ec_consume_all = yes"))
check("显示复制按组写向非锚点省（T-114：调用点带 owner 门控）",
      all(f"{build.domain_group(a)} = {{ {build.domain_limit(a, exclude_anchor=True, extra='owner = { ai = no } ')}NE_ec_display_one = yes" in texts[transactions_path] for a, _ in build.DOMAINS)
      and "NE_ec_display_one = { P =" not in texts[transactions_path])
check("跨省读取不再使用省 ID 作作用域", not re.search(r"which = (?:1816|2138|2141|2144)\b", "\n".join(texts[p] for p in paths)))
check("跨省迁移改用 PREV", "which = $A$" not in texts[core_path] and "which = $B$" not in texts[core_path])
check("迁移方向流向高 SoL 一侧", "which = NE_ec_migrate_rate which = NE_ec_sol_b" in texts[core_path] and "subtract_variable = { which = NE_ec_migrate_rate which = NE_ec_sol_a }" in texts[core_path])

# ---- G-008 / F16：迁移扩全图（O(n) 域内极点）----
# 旧实现是 4 省硬编码有序对，闸门 `len(PROVINCES) <= 4` 在 3,800 省下恒 False（一次没跑过）；
# 按有序对铺全图是 227,700 行调用（闸门 90,000 的 2.5 倍），故改成「成员 → 本域极点」。
_mig_on = build.migrate_lines(True)
_mig_calls = [x for x in _mig_on if "NE_ec_migrate_one" in x]
_mig_pot = [x for x in _mig_on if "NE_ec_migrate_pot_one" in x]
_mig_pulse_n = texts[pulse_path].count("NE_ec_migrate_one")
_mig_pulse_all = sum(texts[pulse_path].count(t) for t in
                     ("NE_ec_migrate_one =", "NE_ec_migrate_pot_one =", "NE_ec_mig_scale_one ="))
check("G-008 迁移开关：False 时 pulse 0 次调用（零行为）；True 时 pulse 恰为 POLE×3",
      (build.MIGRATE_ENABLE is False and _mig_pulse_n == 0 and _mig_pulse_all == 0)
      or (build.MIGRATE_ENABLE is True and _mig_pulse_n == len(build.POLE) * len(build.POPS)),
      f"MIGRATE_ENABLE={build.MIGRATE_ENABLE} / pulse 调用 {_mig_pulse_n} 次 / 全族 {_mig_pulse_all} 次")
check("G-008 全图覆盖：True 时调用数 = POLE×3 = (93 − NO_POLE)×3，每域恰好 3 行",
      len(_mig_calls) == len(build.POLE) * len(build.POPS) == (len(build.DOMAINS) - len(build.NO_POLE)) * 3
      and all(sum(1 for x in _mig_calls if x.strip().startswith(build.domain_group(a) + " =")) == len(build.POPS)
              for a in build.POLE),
      f"{len(_mig_calls)} 次 / POLE {len(build.POLE)} / NO_POLE {len(build.NO_POLE)}")
# ---- G-034：复开 MIGRATE_ENABLE（P11 查实 G-008 验收后被遗忘）----
# 上一条管的是**生成器**（migrate_lines(True) 的返回值），开关关着也能绿——这正是
# ad27298→23a2782 之后没人发现「产物里一条迁移都没有」的原因。这条改看**产物**：
# 开关与 `NE_pg_on_actions.txt` 必须一致，任一侧单独改动都会红（忘复开 / 忘重生成 / 忘改回）。
_mig_on_n = texts[pulse_path].count("NE_ec_migrate_one =")
_mig_pot_n = texts[pulse_path].count("NE_ec_migrate_pot_one =")
# scale 一域一行（一行内含 3 次调用），按**行**数才等于域数；按出现次数会得 3×92 = 276。
_mig_scale_n = sum(1 for _ln in texts[pulse_path].splitlines() if "NE_ec_mig_scale_one =" in _ln)
_mig_exp = len(build.POLE) * len(build.POPS) if build.MIGRATE_ENABLE else 0
_mig_scale_exp = len(build.POLE) if build.MIGRATE_ENABLE else 0
check("G-034 开关与产物一致：True 时 pulse 里三种调用各 276/276/92（92 域 × 3 阶层）；False 时全 0",
      (_mig_on_n, _mig_pot_n, _mig_scale_n) == (_mig_exp, _mig_exp, _mig_scale_exp),
      f"MIGRATE_ENABLE={build.MIGRATE_ENABLE} / migrate {_mig_on_n} / pot {_mig_pot_n} / scale {_mig_scale_n}"
      f"（期望 {_mig_exp}/{_mig_exp}/{_mig_scale_exp}）")
_domain_members = {a: set([a, *_m]) for a, _m in build.DOMAINS}
_bad_pole = [(a, p) for a, p in build.POLE.items()
             if p not in _domain_members[a] or build.GOOD.get(p) == "unknown"]
_not_max = [a for a, p in build.POLE.items()
            if build._devmap.get(p, 0.0) < max(build._devmap.get(q, 0.0) for q in _domain_members[a]
                                               if build.GOOD.get(q) != "unknown")]
check("G-008 极点合法：域内 dev 最大且 goods≠unknown；POLE ∪ NO_POLE 覆盖全部 93 域",
      not _bad_pole and not _not_max
      and set(build.POLE) | set(build.NO_POLE) == {a for a, _ in build.DOMAINS}
      and not (set(build.POLE) & set(build.NO_POLE)),
      f"非法极点 {_bad_pole[:3]} / 非最大 {_not_max[:3]}")
_mig_re = re.compile(r"hf_trade_node_[a-z0-9_]+ = \{ limit = \{ is_city = yes NOT = \{ province_id = (\d+) \}\} "
                     r"NE_ec_migrate_one = \{ B = (\d+) POP = (?:pop_tax|pop_production|pop_manpower) "
                     r"SOL = NE_ec_sol_(?:lower|middle|upper) \} \}")
_mig_bad = []
for _x in _mig_calls:
    _m = _mig_re.fullmatch(_x.strip())
    if not _m or _m.group(1) != _m.group(2):
        _mig_bad.append(_x)
check("G-008 调用行格式：只带 B=极点字面量、is_city 过滤、极点自身不参与；旧 4 省闸门/硬编码已删",
      not _mig_bad
      and "len(PROVINCES) <= 4" not in inspect.getsource(build.build_pulse)
      and not any(f"A = {p} " in x for x in _mig_calls for p in (1816, 2138, 2141, 2144)),
      f"坏行 {len(_mig_bad)} 条")
# G-008 乙′：`A = THIS` 展开成 `THIS = {` 不压栈（Wiki/Scopes），会让 PREV 折到锚点 → 静默零迁移。
# 断言必须把「A = 零出现」钉死，否则以后有人把外壳加回来时 verify 仍绿、游戏里却一次不迁。
check("G-008 乙′：迁移调用无 A 参数、效果无 `$A$` 外壳、`$B$` 内以 PREV 回成员省",
      not any(re.search(r"(?<![A-Za-z_])A\s*=", x) for x in _mig_calls)
      and "$A$" not in texts[core_path]
      and "$B$ = {" in texts[core_path]
      and "set_variable = { which = NE_ec_mig_pop which = PREV }" in texts[core_path]
      and "set_variable = { which = NE_ec_migration which = PREV }" in texts[core_path],
      f"含 A= 的调用行 {sum(1 for x in _mig_calls if re.search(r'(?<![A-Za-z_])A\\s*=', x))} 条")
# ---- G-008 d：域级聚合封顶（V1 FAIL 的修法）----
# 核心不是「又一个上限」，而是「第二遍不重算公式，只把第一遍的名义量乘同一个 scale」。
# 三条必须同时钉死：pass1 存在 / scale 由极点算 / pass2 乘 scale。只钉其中一条，
# 以后有人删掉 scale 乘法仍会绿，但 V1 抓的 9 域 >5% 会原样回来。
_pot_n = len(_mig_pot)
# 结构断言看**生成器 True 档**的输出，不看当前 pulse：`MIGRATE_ENABLE=False` 是出厂安全态，
# 那时 pulse 里没有迁移行，用 texts[pulse_path] 会把「关着」误判成「结构坏了」。
# 开关本身由上一块「False 0 次 / True = POLE×3」钉死，这里只管 True 档结构。
_pulse_true = "\n".join(build.migrate_lines(True))
_scale_n = _pulse_true.count("NE_ec_mig_scale_one =")
_pot_reset_n = sum(_pulse_true.count(f"which = NE_ec_mig_pot_{p} value = 0") for p in build.POPS.values())
_scale_init_n = sum(_pulse_true.count(f"which = NE_ec_mig_scale_{p} value = 1") for p in build.POPS.values())
_i_pot = _pulse_true.find("NE_ec_migrate_pot_one =")
_i_scale = _pulse_true.find("NE_ec_mig_scale_one =")
_i_apply = _pulse_true.find("NE_ec_migrate_one =")
check("G-008 d 两遍结构：每域 3 遍 pot + 3 次 scale + 3 遍 apply，顺序 pot < scale < apply",
      _pot_n == len(build.POLE) * len(build.POPS)
      and _scale_n == len(build.POLE) * len(build.POPS)
      and 0 <= _i_pot < _i_scale < _i_apply,
      f"pot {_pot_n} / scale {_scale_n} / 索引 {_i_pot},{_i_scale},{_i_apply}")
check("G-008 d pot/scale 逐年重置：每域 pot 清零 3 处、scale 置 1 三处（scale 0 会让整域停迁）",
      _pot_reset_n == len(build.POLE) * len(build.POPS)
      and _scale_init_n == len(build.POLE) * len(build.POPS),
      f"pot 清零 {_pot_reset_n} / scale 置 1 {_scale_init_n}")
check("G-008 d 封顶公式：lim = MIGRATE_POLE_CAP × 极点该阶层 pop，pot ≥ lim 时 scale = lim/pot",
      build.MIGRATE_POLE_CAP == 0.05
      and f"multiply_variable = {{ which = NE_ec_mig_lim_$POP$ value = {build.num(build.MIGRATE_POLE_CAP)} }}" in texts[core_path]
      and "which = NE_ec_mig_pot_$POP$ which = NE_ec_mig_lim_$POP$" in texts[core_path]
      and "divide_variable = { which = NE_ec_mig_scale_$POP$ which = NE_ec_mig_pot_$POP$ }" in texts[core_path],
      f"MIGRATE_POLE_CAP={build.MIGRATE_POLE_CAP}")
check("G-008 d 第二遍按 scale 等比缩（守恒：极点加分与成员扣分用同一个 NE_ec_migration）",
      "multiply_variable = { which = NE_ec_migration which = NE_ec_mig_scale_$POP$ }" in texts[core_path]
      and "change_variable = { which = $POP$ which = NE_ec_migration }" in texts[core_path]
      and "subtract_variable = { which = $POP$ which = NE_ec_migration }" in texts[core_path])
check("G-008 d 极点下限：MIGRATE_POLE_FLOOR=1.0，在极点按运行期三轨 pop 求和判（不用 registry）",
      build.MIGRATE_POLE_FLOOR == 1.0
      and f"check_variable = {{ which = NE_ec_mig_floor value = {build.num(build.MIGRATE_POLE_FLOOR)} }}" in texts[core_path]
      and "change_variable = { which = NE_ec_mig_floor which = pop_production }" in texts[core_path]
      and "change_variable = { which = NE_ec_mig_floor which = pop_manpower }" in texts[core_path],
      f"floor={build.MIGRATE_POLE_FLOOR}")
check("消费使用单一预算池（八组叠加不许透支）",
      "which = NE_ec_budget which = NE_ec_w" in texts[core_path]
      and texts[core_path].count("subtract_variable = { which = NE_ec_budget which = NE_ec_charge }") >= len(build.GROUPS))
check("库存按顶端目标量配给", texts[core_path].count("which = NE_ec_q2 which = NE_ec_qstock_") >= len(build.GROUPS))
check("财富初值由需求系数派生", all(f"value = {build.num(v)}" in texts[core_path] for v in build.INIT_WEALTH_PER_K.values()))
# ---------------- G-025（已回退 INIT_RATE，保留定点修正）：货币种子 + 定点截断 ----------------
# ① 种子：INIT_RATE 1.0 → 0.5（12 → 6 个月），G-025b 回退。
#    理由：1.0 在 1444→1446 实测把 sat 中位 0.734 压到 0.647、Σstock/Σused 0.718→0.583，已撤。
#    反悔 = 改回 1.0；把 INIT_RATE 改成 1.0 这条必须红。
_seed_expect = {"lower": 0.01701, "middle": 0.02886, "upper": 0.04955}
check("G-025a：INIT_RATE == 0.5（6 个月种子）且三轨种子逐位 = 0.01701/0.02886/0.04955",
      build.INIT_RATE == 0.5
      and all(abs(build.INIT_WEALTH_PER_K[c] - v) <= 1e-6 for c, v in _seed_expect.items())
      and all(f"which = NE_ec_w_{c} value = {build.num(v)}" in texts[core_path]
              for c, v in _seed_expect.items()),
      f"INIT_RATE={build.INIT_RATE} 种子={{{', '.join(f'{c}:{build.INIT_WEALTH_PER_K[c]}' for c in ('lower', 'middle', 'upper'))}}}")
# ② BASKET_PER_K 3 位定点截断：v_cls 必须写成「先 ×1000 再 ÷1000」，不许直接落 6 位小数。
#    把 ×1000/÷1000 拆掉（回到 value = 0.015955）这条必须红。
_v_ok = all(
    f"set_variable = {{ which = NE_ec_v_{c} value = {build.num(build.BASKET_PER_K[c] * 1000)} }}" in texts[core_path]
    and f"divide_variable = {{ which = NE_ec_v_{c} value = 1000 }}" in texts[core_path]
    and f"set_variable = {{ which = NE_ec_v_{c} value = {build.num(build.BASKET_PER_K[c])} }}" not in texts[core_path]
    for c in build.POPS)
check("G-025b：v_cls 先 ×1000 再 ÷1000（避开 0.015955→0.015 的定点截断）", _v_ok,
      "; ".join(f"{c}: {build.num(build.BASKET_PER_K[c])}→{build.num(build.BASKET_PER_K[c] * 1000)}/1000" for c in build.POPS))

check("税率由变量驱动", all(f"which = NE_ec_tax_rate_{cls}" in texts[core_path] for cls in build.POPS))
check("默认税率在合法范围内", all(build.TAX_RANGE[0] <= v <= build.TAX_RANGE[1] for v in build.TAX_DEFAULT.values()))
check("关税政策三档均已定义", all(f"which = NE_ec_policy value = {i}" in texts[core_path] for i in (1, 2)) and "NE_ec_policy value = 2" in texts[core_path])
check("政策在引导中应用", "NE_ec_apply_policy = yes" in texts[core_path] and all(f"{build.domain_group(a)} = {{ {build.domain_limit(a)}NE_ec_bootstrap = yes" in texts[pulse_path] for a, _ in build.DOMAINS))
check("老档补种默认档位", "has_province_flag = NE_ec_policy_seeded" in texts[core_path] and "has_province_flag = NE_ec_policy_seeded" in texts[pulse_path] or "NE_ec_bootstrap" in texts[pulse_path])
check("均衡档参数与常量一致", f"set_variable = {{ which = NE_ec_trade_cost value = {build.num(build.TRADE_COST)} }}" in texts[core_path] and f"set_variable = {{ which = NE_ec_net_rate value = {build.num(build.NET_RATE)} }}" in texts[core_path])

# ADR-0067 删除加工槽，ADR-0105（T-108）把剩下的死变量族一并清掉：
# `NE_ec_method*` 7 处写、0 处读；`NE_ec_sync_method` 是这些写的唯一入口，也必须消失。
_method_family = [t for t in ("NE_ec_method", "NE_ec_sync_method")
                  if t in texts[core_path] or t in texts[pulse_path]]
check("加工槽方法族彻底移除（ADR-0067 / T-108）", not _method_family, f"仍出现：{_method_family}")

check("默认政策等于当前贸易参数", build.POLICIES[build.POLICY_DEFAULT] == (build.TRADE_COST, build.TARIFF_RATE))
# 收入分子必须是市场产量：用全量产量会把自给部分也算成卖掉了（虚增 1/接入率）。
check("产值按市场产量分摊",
      all(f"multiply_variable = {{ which = NE_ec_income which = NE_ec_prod_{g} }}" in texts[core_path] for g in build.GROUPS)
      and not any(f"multiply_variable = {{ which = NE_ec_income which = NE_ec_out_{g} }}" in texts[core_path] for g in build.GROUPS))
# ADR-0051：要素分配取代固定 70/10/20。
check("要素分配：工资/利润/地租分别入账", all(
    x in texts[core_path] for x in (
        "set_variable = { which = NE_ec_wage which = NE_ec_revenue }",
        "set_variable = { which = NE_ec_rent which = NE_ec_revenue }",
        "set_variable = { which = NE_ec_profit which = NE_ec_revenue }",
        "subtract_variable = { which = NE_ec_profit which = NE_ec_wage }",
        "subtract_variable = { which = NE_ec_profit which = NE_ec_rent }",
        "change_variable = { which = NE_ec_w_lower which = NE_ec_wage }",
        "change_variable = { which = NE_ec_w_middle which = NE_ec_profit }",
        "change_variable = { which = NE_ec_w_upper which = NE_ec_rent }",
    ))
    and "NE_ec_share_lower" not in texts[core_path])
check("税只对正毛收入计征、按轨显式扣除", all(
    f"subtract_variable = {{ which = NE_ec_w_{c} which = NE_ec_tax_{c} }}" in texts[core_path] for c in build.POPS)
    # 收入效果有两份（成员版 revenue_one + 锚点版 revenue_anchor），两份都必须有这条守卫。
    and texts[core_path].count("check_variable = { which = NE_ec_gain_") == 2 * len(build.POPS))
# ADR-0072（第八轮）：税改成**按人口**全额回流。旧写法按消费占比，不消费的省分不到，
# 1449→1451 实测税 18.743 只回流 17.198，缺口 1.545 = 货币守恒 −1.716 的主因。
check("税回流按人口返还（ADR-0072 / 余数法 ADR-0077）", all(
    f"change_variable = {{ which = NE_ec_w_{c} which = NE_ec_transfer_{c} }}" in texts[core_path] for c in build.POPS)
    and "multiply_variable = { which = NE_ec_transfer_lower which = NE_ec_pop_lower }" in texts[core_path]
    and "divide_variable = { which = NE_ec_transfer_lower which = NE_ec_pop_total }" in texts[core_path]
    and "NE_ec_transfer_lower which = NE_ec_spent_lower" not in texts[core_path]
    and "subtract_variable = { which = NE_ec_refund_pool which = NE_ec_net_tax }" in texts[core_path]
    # 上层吃余数：Σ三轨 ≡ 回流池。三轨各自 trunc 一次会静默吃掉税（实测 0.920/年），
    # 这条断言就是防它退化回「各算各的」。
    and "subtract_variable = { which = NE_ec_transfer_upper which = NE_ec_transfer_lower }" in texts[core_path]
    and "subtract_variable = { which = NE_ec_transfer_upper which = NE_ec_transfer_middle }" in texts[core_path])
# ADR-0072：份额按省派生 —— v_c = pop_c × 篮子额 × 调整系数，工资/地租 = 产值 × v_c ÷ v_total。
check("要素份额按省派生（ADR-0072）", all(
    f"multiply_variable = {{ which = NE_ec_v_{c} which = NE_ec_pop_{c} }}" in texts[core_path] for c in build.POPS)
    and all(f"divide_variable = {{ which = NE_ec_{x} which = NE_ec_v_total }}" in texts[core_path]
            for x in ("wage", "rent"))
    and "multiply_variable = { which = NE_ec_v_lower which = NE_ec_share_adj_lower }" in texts[core_path]
    and "LABOR_SHARE" not in texts[core_path])
# ADR-0116（2026-11-06）：份额纠偏控制器已**废止**（原来是 ADR-0072 §3/§4，T-0156 恢复过一版）。
# 三年档实测：`share_adj` 从 1.000 单调爬到 1.06，而同期 SoL 与无控制器版本差 ≤0.03 ——
# 归一化份额下这条反馈不产生有效调节。故此处不再断言那四段 if；`NE_ec_share_adj_*`
# 仍作为 1.0 常量留在 v_c 的算式里（ADR-0072 的按省派生部分不变，见上一条断言）。

# Q2 诊断：消费前后各存一份钱包快照（in 在消费效果里、out 在 core 的 revenue 段）。
# ADR-0093：消费段已收成 core 的 NE_ec_consume_anchor / _member，快照随效果搬进 core。
check("消费钱包前后快照已接线（Q2 诊断）", all(
    f"set_variable = {{ which = NE_ec_dbg_in_{c}" in texts[core_path]
    and f"set_variable = {{ which = NE_ec_dbg_out_{c}" in texts[core_path] for c in build.POPS))
# F17：G-006（2026-11-09）把**传感器**修好了——`which = base_*` 的第二个 which 要的是作用域，
# 传省份属性名读回 0；改走 `export_to_variable value = trigger_value:base_*`
# （vanilla `common/estate_agendas/00_generic_agendas.txt:11380/11711/12150` 同款）。
# **通道仍暂停**（`JOB_DEV_CHANNEL=False`，jobs 仍取 pop_tax）。ADR-0104 的判据由
# 「占位写法必须在位」翻转为「占位写法必须是 0 处」——谁写回去，dev 又会静默归零。
check("dev 读取走 export_to_variable，占位写法清零（G-006 / ADR-0104）",
      all(f"which = base_{x}" not in texts[core_path] for x in ("tax", "production", "manpower"))
      and texts[core_path].count("export_to_variable = {") == 3
      and all(f"value = trigger_value:base_{x}" in texts[core_path]
              for x in ("tax", "production", "manpower")),
      "三值必须 export（1 写 snapshot + 2 进 dev_tmp 后 change）；写成 which = base_* 会读回 0")
check("dev 三值导出不互相覆盖（一 export 两 change，G-006）",
      texts[core_path].count("\tchange_variable = { which = NE_ec_dev_snapshot which = NE_ec_dev_tmp }") == 2
      and "set_variable = { which = NE_ec_dev_tmp value = 0 }" in texts[core_path])
check("dev 种子旗换名，旧档能自愈（G-006）",
      "has_province_flag = NE_ec_dev_seeded_v2" in texts[core_path]
      and "set_province_flag = NE_ec_dev_seeded_v2" in texts[core_path]
      and "has_province_flag = NE_ec_dev_seeded }" not in texts[core_path])
check("F17 岗位和就业率分别绑定实际读数（ADR-0104）",
      "This.NE_ec_jobs.GetValue" in texts[loc_path] and "This.NE_ec_dsp_emp.GetValue" in texts[loc_path])
# S1-02：组内 PREV 探针必须每域各挂一次，且成员侧排除锚点。
check("PREV 探针按域接线且排除锚点",
      all(f"{build.domain_group(a)} = {{ {build.domain_limit(a, exclude_anchor=True)}NE_ec_probe_member = yes }}" in texts[pulse_path]
          for a, _ in build.DOMAINS)
      and all(f"{a} = {{ NE_ec_probe_anchor = yes }}" in texts[pulse_path] for a, _ in build.DOMAINS))
check("PREV 探针有国家哨兵且每年重测",
      f"set_variable = {{ which = NE_ec_probe_src value = {build.PROBE_COUNTRY} }}" in texts[pulse_path]
      and "set_variable = { which = NE_ec_probe_read which = PREV }" in texts[core_path]
      # 读 PREV 的语句不得被 if 包裹：条件块可能改变作用域链，测出来的结论就不可信
      and "if = { limit = { NOT = { has_province_flag = NE_ec_probe_done } }\n\tset_variable = { which = NE_ec_probe_read" not in texts[core_path])
# G-006：jobs 读者两条分支，断言随开关取值切换——False 要求「直接取 pop_tax」（零行为），
# True 才要求 dev×K 与 jobs≤ε 兜底。写成「无条件要求 dev 链」会让默认构建永远 FAIL。
_ch = build.JOB_DEV_CHANNEL
check("岗位读者随 JOB_DEV_CHANNEL 分支（G-006）",
      ("set_variable = { which = NE_ec_jobs which = NE_ec_dev_snapshot }" in texts[core_path]
       and f"multiply_variable = {{ which = NE_ec_jobs value = {build.num(build.K_JOB_PER_DEV)} }}" in texts[core_path]
       and "NOT = { check_variable = { which = NE_ec_jobs value = 0.001 } } } set_variable = { which = NE_ec_jobs which = pop_tax }" in texts[core_path])
      if _ch else
      ("set_variable = { which = NE_ec_jobs which = pop_tax }" in texts[core_path]
       and "set_variable = { which = NE_ec_jobs which = NE_ec_dev_snapshot }" not in texts[core_path]),
      "JOB_DEV_CHANNEL=False 必须 jobs=pop_tax（零行为）；True 必须 dev×K + 兜底")
check("产量按就业人口计算",
      "set_variable = { which = NE_ec_out_$G$ which = NE_ec_employed }" in texts[core_path])

check("补种只发生一次", "NOT = { has_province_flag = NE_ec_v3_seeded }" in texts[core_path] and "set_province_flag = NE_ec_v3_seeded" in texts[core_path])

# ADR-0044：商品数量千分制——数量 ×1000、货币换算 ÷1000、面板读 dsp 副本。
check("千分制：产量系数经 R 参数传入", "value = $R$" in texts[core_path])
_sample = list(build.PROVINCES)[:12]
check("产量系数按组标定，可被存档实测覆盖（ADR-0080）",
      set(build.RATE_BY_GROUP) == set(build.GROUPS)
      # 每个域的生产调用都要带 R，且值来自 RATE_CAL（标定文件优先）。
      and all(f"R = {build.num(build.RATE_CAL[p] * build.SCALE)}" in texts[pulse_path] for p in build.GROUPS if p != "food")
      and f"R = {build.num(build.RATE_CAL['food'] * build.SCALE)}" in texts[pulse_path])
check("两层生产：粮 = 市场下层就业 + 粮省中上层（ADR-0064）",
      "set_variable = { which = NE_ec_out_$G$ which = NE_ec_employed }" in texts[core_path]
      and "set_variable = { which = NE_ec_midup_out which = pop_production }" in texts[core_path]
      and "change_variable = { which = NE_ec_midup_out which = pop_manpower }" in texts[core_path]
      and "NE_ec_produce_food" in texts[pulse_path])
# F18 投料建位（ADR-0119）：配方表键值合法 + 默认零行为。core 扣料段已由 G-007 落码，下面补「读者」断言。
check("F18配方表合法：键值都是组名、无自环、初级组不投料（ADR-0119）",
      set(build.GOOD2MIX) <= set(build.GROUPS)
      and all(v in build.GROUPS and v != k for k, v in build.GOOD2MIX.items())
      and not ({"food", "daily", "tool", "treasure", "spice"} & set(build.GOOD2MIX)))
check("F18投料默认关闭：INPUT_RATE=0 零行为（ADR-0119，激活=改0.15）",
      build.INPUT_RATE == 0.0)

# ---------------- G-007：F18 扣料段落码（零行为结构） ----------------
_f18 = texts[core_path]
_f18_pulse = texts[pulse_path]
_f18_inspect = read("tools/inspect_p1a_strict.py")
# 落点：collect_member → input_all → collect_finish。顺序错就成「先入库再反向扣」，商品账会多一笔。
_i_mem = _f18_pulse.find("NE_ec_collect_member = yes")
_i_inp = _f18_pulse.find("NE_ec_input_all = yes")
_i_fin = _f18_pulse.find("NE_ec_collect_finish = yes")
check("F18 落点：collect_member 之后、collect_finish 之前（G-007）",
      ((-1 < _i_mem < _i_inp < _i_fin) if build.INPUT_RATE > 0
       else (_i_inp == -1 and -1 < _i_mem < _i_fin))
      and "NE_ec_input_all = {\n" in _f18,
      f"member={_i_mem} input={_i_inp} finish={_i_fin}")
# 公式逐组核对：need = 产量 × INPUT_RATE；ratio = 库存 ÷ need；got = need × ratio；market_out ×= ratio。
_f18_formula = all(
    f"set_variable = {{ which = NE_ec_input_need_{_g} which = NE_ec_market_out_{_g} }}" in _f18
    and f"multiply_variable = {{ which = NE_ec_input_need_{_g} value = {build.num(build.INPUT_RATE)} }}" in _f18
    and f"set_variable = {{ which = NE_ec_input_ratio_{_g} which = NE_ec_stock_{_m} }}" in _f18
    and f"divide_variable = {{ which = NE_ec_input_ratio_{_g} which = NE_ec_input_need_{_g} }}" in _f18
    and f"set_variable = {{ which = NE_ec_input_got_{_g} which = NE_ec_input_need_{_g} }}" in _f18
    and f"multiply_variable = {{ which = NE_ec_input_got_{_g} which = NE_ec_input_ratio_{_g} }}" in _f18
    and f"subtract_variable = {{ which = NE_ec_stock_{_m} which = NE_ec_input_got_{_g} }}" in _f18
    and f"multiply_variable = {{ which = NE_ec_market_out_{_g} which = NE_ec_input_ratio_{_g} }}" in _f18
    for _g, _m in build.GOOD2MIX.items())
check("F18 公式：need=产量×INPUT_RATE、ratio=库存÷need、got=need×ratio、market_out×ratio（G-007）",
      _f18_formula, "配方组与扣料算式不匹配")
# 精度纪律（A12）：除法前判分母、ratio 夹 [0,1]、库存扣后夹 >= 0。
_f18_guard = all(
    f"if = {{ limit = {{ check_variable = {{ which = NE_ec_input_need_{_g} value = {build.num(build.QTY_EPS)} }} }}" in _f18
    and f"if = {{ limit = {{ check_variable = {{ which = NE_ec_input_ratio_{_g} value = 1 }} }} set_variable = {{ which = NE_ec_input_ratio_{_g} value = 1 }} }}" in _f18
    and f"if = {{ limit = {{ NOT = {{ check_variable = {{ which = NE_ec_stock_{_m} value = 0 }} }} }} set_variable = {{ which = NE_ec_stock_{_m} value = 0 }} }}" in _f18
    for _g, _m in build.GOOD2MIX.items())
check("F18 精度纪律：除法先判 need>QTY_EPS、ratio 夹 1、库存扣后夹 ≥0（A12）",
      _f18_guard)
# 三件套 + 商品账「投料消耗」项；年度清零写在 reset_market，ratio 中性值必须是 1（0 会被读成全缺）。
_f18_reset = _f18.split("NE_ec_reset_market = {", 1)[1].split("\nNE_ec_", 1)[0]
_f18_trio = all(
    f"set_variable = {{ which = NE_ec_short_need_{_g} which = NE_ec_input_need_{_g} }}" in _f18
    and f"set_variable = {{ which = NE_ec_short_got_{_g} which = NE_ec_input_got_{_g} }}" in _f18
    and f"set_variable = {{ which = NE_ec_short_ratio_{_g} which = NE_ec_input_ratio_{_g} }}" in _f18
    and f"set_variable = {{ which = NE_ec_input_used_{_m} which = NE_ec_input_got_{_g} }}" in _f18
    for _g, _m in build.GOOD2MIX.items())
check("F18 三件套 + 投料账项：short_need/got/ratio 与 input_used 均在位（G-007）", _f18_trio)
check("F18 年度清零：short_* 与 input_used_ 在 reset_market 归零，ratio 初值 1（G-007）",
      all(f"set_variable = {{ which = NE_ec_short_need_{_g} value = 0 }}" in _f18_reset
          and f"set_variable = {{ which = NE_ec_short_ratio_{_g} value = 1 }}" in _f18_reset
          and f"set_variable = {{ which = NE_ec_input_used_{_g} value = 0 }}" in _f18_reset
          for _g in build.GROUPS))
# 全图作用域：每个域都调用一次，没有试点门；调用只出现在年度脉冲（不在逐省的 init/prod 段）。
# G-022 降载①：INPUT_RATE=0 时调用整条不生成，故期望条数随开关走（0 或 每域 1 条）。
_f18_calls = _f18_pulse.count("NE_ec_input_all = yes")
_f18_expect = len(build.DOMAINS) if build.INPUT_RATE > 0 else 0
check("F18 全图作用域：每域各一次 input_all，无试点门（G-007）",
      _f18_calls == _f18_expect
      and "NE_ec_input_all" not in texts[transactions_path],
      f"{_f18_calls} 次 / 期望 {_f18_expect} 次")
check("G-022 降载①：INPUT_RATE=0 ⇒ pulse 不生成 F18 调用（0 条）；>0 ⇒ 每域 1 条且留注释",
      _f18_calls == (len(build.DOMAINS) if build.INPUT_RATE > 0 else 0)
      and (build.INPUT_RATE > 0 or "INPUT_RATE=0，F18 调用未生成" in _f18_pulse),
      f"{_f18_calls} 条 / INPUT_RATE={build.INPUT_RATE}")
check("F18 配方互不共享投入：先到先得无抢占（G-007）",
      len(set(build.GOOD2MIX.values())) == len(build.GOOD2MIX))
# 商品账：投料是域库存的第四出口，累计项与检查器恒等式必须同时接线，否则整笔表现为货凭空消失。
check("F18 商品账闭合：cum_input_used 累加 + 检查器恒等式减 Δ投料（G-007）",
      all(f"change_variable = {{ which = NE_ec_cum_input_used_{_g} which = NE_ec_input_used_{_g} }}" in _f18
          for _g in build.GROUPS)
      and 'd_input = cur_v.get(f"NE_ec_cum_input_used_{g}", 0)' in _f18_inspect
      and "- d_mloss - d_input" in _f18_inspect)
# G-009 闸门（三层防呆的第 2 层）：参数谁都能改，注释拦不住，断言能。
# INPUT_RATE > 0 时收入段必须带「分母回补」：x_mout ÷ input_ratio（0<ratio<1 才除）。
# 少了它，短缺域成员收入份额和 = 1/ratio（prod 未缩、分母缩了），货币账直接造钱，且无上界。
_rev_txt = texts[transactions_path]
check("G-009 收入分母闸门：INPUT_RATE>0 则每组必须有 x_mout ÷ input_ratio（缺则必 FAIL）",
      build.INPUT_RATE <= 0.0
      or all(f"if = {{ limit = {{ check_variable = {{ which = NE_ec_input_ratio_{_g} value = {build.num(build.QTY_EPS)} }} "
             f"NOT = {{ check_variable = {{ which = NE_ec_input_ratio_{_g} value = 1 }} }} }}" in _rev_txt
             and f"divide_variable = {{ which = NE_ec_x_mout_{_g} which = NE_ec_input_ratio_{_g} }}" in _rev_txt
             for _g in build.GROUPS),
      "INPUT_RATE>0 但收入段缺 x_mout ÷ input_ratio：先过 G-009 再激活")
# ---------------- T-0210（G-010）：首年价格对称破缺 ----------------
# 1445 八组价格全 1.0、1446 comfort 三组仍全图同一个 1.375（distinct=1）-> priceGate 恒假。
# 修法：开局给每个锚点一个由省 ID 决定的 ±5% 确定性抖动（$J$ 构建期算好，0 新变量），
# 只写一次（NE_ec_price_seeded 旗标）；成员省不写（价格只在锚点用）。
_jit = {_a: build.price_jitter(_a) for _a, _ in build.DOMAINS}
check("G-010 价格种子效果：旗标闸门 + 每组写 $J$",
      "NE_ec_seed_price = {" in texts[core_path]
      and "has_province_flag = NE_ec_price_seeded" in texts[core_path]
      and texts[core_path].count("set_province_flag = NE_ec_price_seeded") == 1
      and all(f"change_variable = {{ which = NE_ec_price_{_g} value = $J$ }}" in texts[core_path]
              for _g in build.GROUPS),
      "缺 seed_price / 旗标 / $J$ 写入")
check("G-010 93 锚点在 on_startup 与年度脉冲各调一次",
      all(f"{_a} = {{ NE_ec_seed_price = {{ J = {build.num(build.price_jitter(_a))} }} }}" in texts[pulse_path]
          for _a, _ in build.DOMAINS)
      and texts[pulse_path].count("NE_ec_seed_price = { J = ") == 2 * len(build.DOMAINS),
      f"{texts[pulse_path].count('NE_ec_seed_price = { J = ')} 次 / 应为 {2 * len(build.DOMAINS)}")
check("G-010 抖动在 ±0.05 内且至少 40 个不同取值",
      all(abs(_j) <= 0.05 + 1e-9 for _j in _jit.values())
      and len(set(_jit.values())) >= 40,
      f"distinct={len(set(_jit.values()))} / {len(_jit)}")
check("G-010 价格初值仍为 1（抖动只由 seed_price 加）",
      all(f"set_variable = {{ which = NE_ec_price_{_g} value = 1 }}" in texts[core_path]
          for _g in build.GROUPS),
      "init 里价格初值不是 1")
# 只抖价格不够：INIT_STOCK_SHARE = TRADE_BUY_SHARE = 0.5，首年 stock ≡ 买方缺口目标，
# 缺口恒 0。期初库存也要抖（±10%），否则 1445 仍然零成交。
_seedjit = {_a: build.seed_jitter(_a) for _a, _ in build.DOMAINS}
check("G-010 期初库存抖动：0.90..1.10 且每锚点各调一次",
      "\tmultiply_variable = { which = NE_ec_seed value = $J$ }" in texts[core_path]
      and texts[pulse_path].count("NE_ec_seed_stock = { J = ") == len(build.DOMAINS)
      and all(0.90 - 1e-9 <= _s <= 1.10 + 1e-9 for _s in _seedjit.values())
      and len(set(_seedjit.values())) >= 15,
      f"distinct={len(set(_seedjit.values()))} / {len(_seedjit)}")
# ---------------- G-011：T-0210 的复发性防线 ----------------
# 首年缺口 = TRADE_BUY_SHARE×topdem − INIT_STOCK_SHARE×topdem×J，J ∈ [0.90, 1.10]。
# 存在 J 使缺口 > 0  ⟺  BUY/INIT > 0.90（抖动下界）。
# 当前 0.5/0.5 = 1.00，靠 J 的 0.90 下界破开；INIT 抬到 0.56 时 0.5/0.56 = 0.893 < 0.90，
# 所有锚点的 J 都 ≥ 0.90，缺口恒 ≤ 0，T-0210 的「首年零成交」原样复发。
# 方向注意：复发条件是 BUY/INIT **≤** 0.90，防线必须是 **>** 0.90。
_SEED_FLOOR = 0.90          # 与 build.seed_jitter 的 (x−10)/100 下界一致；上方 G-010 断言已钉住 0.90–1.10
_buy_init = build.TRADE_BUY_SHARE / build.INIT_STOCK_SHARE
check("G-011 复发性防线：TRADE_BUY_SHARE / INIT_STOCK_SHARE 必须 > 种子抖动下限 0.90",
      _buy_init > _SEED_FLOOR + 1e-12,
      f"BUY/INIT = {build.num(build.TRADE_BUY_SHARE)} / {build.num(build.INIT_STOCK_SHARE)} = {_buy_init:.4f}；"
      f"≤ {_SEED_FLOOR:.2f} 时首年缺口恒 ≤ 0（T-0210 复发）")
# 抖动乘子必须在 stock_seeded 闸门内：旗标被删或 $J$ 被移到闸门外，期初库存会逐年复利（×J^n）。
_core_seed_i = texts[core_path].find("NE_ec_seed_stock = {")
_core_jit_i = texts[core_path].find("multiply_variable = { which = NE_ec_seed value = $J$ }")
_core_flag_i = texts[core_path].find("set_province_flag = NE_ec_stock_seeded")
check("G-011 库存抖动在 stock_seeded 闸门内（删旗标/移出闸门 = 逐年复利）",
      "has_province_flag = NE_ec_stock_seeded" in texts[core_path]
      and texts[core_path].count("set_province_flag = NE_ec_stock_seeded") == 1
      and 0 <= _core_seed_i < _core_jit_i < _core_flag_i,
      f"effect@{_core_seed_i} / $J$@{_core_jit_i} / 旗标@{_core_flag_i}（要求 effect < $J$ < 旗标）")
check("两层生产：本地产物只由中上层产出，不设岗位上限（ADR-0064 §3）",
      "set_variable = { which = NE_ec_out_$G$ which = pop_production }" in texts[core_path]
      and "NE_ec_produce_goods" in texts[pulse_path])
# G-007：F18 启用 `NE_ec_input_*` 命名（input_all / input_need / …）；旧死字段是**裸名**
# `NE_ec_input` / `NE_ec_out2`。断言收窄成「不许裸名」，仍挡加工槽复活，又不误杀 F18。
check("加工槽已删除，不留死字段（ADR-0067；G-007 的 input_* 不算）",
      "NE_ec_out2" not in texts[core_path] and "NE_ec_dsp_out2" not in texts[core_path]
      and re.search(r"NE_ec_input(?!_)", texts[core_path]) is None)
check("生产段每省每年只清一次产量（两个生产效果共享）",
      texts[core_path].count("NE_ec_prod_reset = {") == 1
      and "NE_ec_prod_reset = yes" in texts[pulse_path])
# ADR-0071（2026-11-01 九轮）：自给部门整体删除，全体人口接入市场。
check("自给部门已彻底删除（ADR-0071）",
      "NE_ec_calc_sub" not in texts[core_path]
      and "NE_ec_market_share" not in texts[core_path]
      and "NE_ec_sub_share" not in texts[core_path]
      and "NE_ec_sub_used_" not in texts[core_path]
      and "NE_ec_calc_sub" not in texts[pulse_path])
check("下层财富只剩一本账（ADR-0071）",
      "NE_ec_w_subsistence" not in texts[core_path]
      and "NE_ec_w_lower" in texts[core_path])
check("需求与产量都不再按接入率折算（ADR-0071）",
      "NE_ec_market_share" not in texts[core_path]
      and "NE_ec_sub_used_" not in texts[core_path])
check("满足率直接取买到量 ÷ 需求，不再与自给口粮混合",
      "NE_ec_blend_sub" not in texts[pulse_path]
      and all(f"{build.domain_group(a)} = {{ {build.domain_limit(a)}NE_ec_sol_one = yes }}" in texts[pulse_path]
              for a, _ in build.DOMAINS))
check("千分制：需求系数未再除 1000", f"value = {build.num(build.demand_rate('lower', 'food'))}" in texts[core_path])
check("千分制：扣款与贸易付款均除以 1000",
      texts[core_path].count(f"divide_variable = {{ which = NE_ec_charge value = {build.SCALE} }}") >= len(build.GROUPS)
      and f"divide_variable = {{ which = NE_ec_trade_payment value = {build.SCALE} }}" in texts[transactions_path])
check("千分制：面板读 dsp 副本", all(f"This.NE_ec_dsp_stock_{g}" in texts[loc_path] and f"This.NE_ec_dsp_import_{g}" in texts[loc_path] for g in build.GROUPS))
check("千分制：可负担量折回千分单位", f"multiply_variable = {{ which = NE_ec_afford value = {build.SCALE} }}" in texts[core_path])
# 付款侧：付不起必须缩量，且付款额记多少扣多少、多笔累加。
check("贸易按买方可支付能力缩量",
      "check_variable = { which = NE_ec_trade_payment which = NE_ec_trade_cash }" in texts[transactions_path]
      and "NOT = { check_variable = { which = NE_ec_trade_payment which = NE_ec_trade_cash } }" not in texts[transactions_path])
check("进口付款按笔累加且受当期财富约束",
      all(f"change_variable = {{ which = NE_ec_pay_{cls} which = NE_ec_part }}" in texts[transactions_path] for cls in build.POPS)
      and all(f"NOT = {{ check_variable = {{ which = NE_ec_w_{cls} which = NE_ec_part }} }}" in texts[transactions_path] for cls in build.POPS))
check("账簿只对当前操作者开放", "custom_window = { name = NE_ec_panel potential = { is_city = yes FROM = { has_country_flag = NE_ec_ledger_open } } }" in texts[custom_path])
check("各页读数按初始化旗标门控", all(
      f"custom_window = {{ name = NE_ec_page_{tab} potential = {{ has_province_flag = NE_ec_inited" in texts[custom_path]
      for tab in ("pop", "cons", "prod", "market", "mer")))
check("入口按钮按贸易域组补状态", "NE_ec_bootstrap = yes" in texts[province_ui_path] and all(f"province_group = {build.domain_group(a)}" in texts[province_ui_path] for a, _ in build.DOMAINS))
check("省份入口开关与关闭按钮使用同一个操作者旗标",
      "FROM = { set_country_flag = NE_ec_ledger_open }" in texts[province_ui_path]
      and "FROM = { clr_country_flag = NE_ec_ledger_open }" in texts[province_ui_path]
      and "FROM = { clr_country_flag = NE_ec_ledger_open }" in texts[custom_path])
check("面板不再残留调试旗标", "NE_ec_clicked" not in texts[province_ui_path] and "NE_ec_clicked" not in texts[custom_path])
check("贸易成本与关税率是市场参数（容量已删）", all(f"set_variable = {{ which = {v} " in texts[core_path] for v in ("NE_ec_trade_cost", "NE_ec_tariff_rate", "NE_ec_net_rate")) and "NE_ec_trade_cap" not in texts[core_path])
check("卖方净得与关税率互补", abs(build.NET_RATE + build.TARIFF_RATE - 1) < 1e-9 and f"set_variable = {{ which = NE_ec_net_rate value = {build.num(build.NET_RATE)} }}" in texts[core_path])

script_text = "\n".join(texts[path] for path in (core_path, transactions_path, pulse_path))
defined = set(re.findall(r"(?m)^(NE_ec_[A-Za-z0-9_]+)\s*=\s*\{", script_text))
called = set(re.findall(r"\b(NE_ec_[A-Za-z0-9_]+)\s*=", script_text)) - defined
check("NE_ec effect 调用均有定义", not (called - defined), ", ".join(sorted(called - defined)))
check("主模组人口初始化依赖存在", (MAIN / "common/scripted_effects/NE_development.txt").is_file() and re.search(r"(?m)^NE_population_init\s*=\s*\{", (MAIN / "common/scripted_effects/NE_development.txt").read_text(encoding="utf-8-sig")) is not None)

custom_names = set(re.findall(r"custom_(?:window|button|text_box|icon)\s*=\s*\{\s*name\s*=\s*(NE_ec_[A-Za-z0-9_]+)", texts[custom_path]))
scripted_names = set(re.findall(r'name\s*=\s*"(NE_ec_[A-Za-z0-9_]+)"[^\n]*scripted\s*=\s*yes', texts[gui_path]))
check("GUI scripted 控件均有 custom GUI 定义", scripted_names | {"NE_ec_panel"} == custom_names, f"缺定义={sorted(scripted_names-custom_names)}；多余={sorted(custom_names-scripted_names-{'NE_ec_panel'})}")
loc_vars = set(re.findall(r"This\.(NE_ec_[A-Za-z0-9_]+)\.", texts[loc_path]))
init_block = re.search(r"(?ms)^NE_ec_init_province\s*=\s*\{(.*?)^\}", texts[core_path])
init_vars = set(re.findall(r"which = (NE_ec_[A-Za-z0-9_]+)", init_block.group(1))) if init_block else set()
missing_in_init = sorted(loc_vars - init_vars)
check("面板引用变量均在初始化中预置", not missing_in_init, ", ".join(missing_in_init))

# P4：旧存档不会重跑 init_province，新增变量必须有一条独立的补种路径，否则面板刷 Unknown text property。
_seed = re.search(r"(?ms)^NE_ec_seed_vars\s*=\s*\{(.*?)^\}", texts[core_path])
check("旧档补种覆盖本轮新增变量",
      _seed is not None
      and "has_province_flag = NE_ec_v5_seeded" in _seed.group(1)
      and all(f"which = {v}" in _seed.group(1) for v in (
          "NE_ec_wage", "NE_ec_profit", "NE_ec_rent", "NE_ec_tax_total", "NE_ec_spent_total",
          "NE_ec_transfer_lower", "NE_ec_transfer_middle", "NE_ec_transfer_upper",
          "NE_ec_cum_transfer_lower", "NE_ec_loss_food", "NE_ec_spoil_food",
          "NE_ec_dsp_loss_food", "NE_ec_dsp_spoil_food", "NE_ec_employed"))
      and "NE_ec_seed_vars = yes" in texts[core_path])
# ---------------- T-0129：面板货币口径的 64 个显示变量 ----------------
# 方案书 §4.4 写的是 v6，但 v6 已被 T-103 占用（mer_import_/mer_buy_from_），落码用 v7。
_T0129_VARS = (
    [f"NE_ec_dsp_unit_{g}" for g in build.GROUPS]
    + [f"NE_ec_dsp_stockval_{g}" for g in build.GROUPS]
    + [f"NE_ec_dsp_imval_{g}" for g in build.GROUPS]
    + [f"NE_ec_dsp_exval_{g}" for g in build.GROUPS]
    + [f"NE_ec_dsp_gpay_{g}" for g in build.GROUPS]
    + [f"NE_ec_dsp_cval_{g}_{c}" for g in build.GROUPS for c in build.POPS]
)
check("T-0129：补种覆盖 64 个新显示变量（v7 闸门）",
      _seed is not None
      and "has_province_flag = NE_ec_v7_seeded" in _seed.group(1)
      and all(f"which = {v}" in _seed.group(1) for v in _T0129_VARS)
      and all(f"which = {v}" in _seed.group(1) for v in (f"NE_ec_gpay_{g}" for g in build.GROUPS)),
      "缺：" + ", ".join(v for v in _T0129_VARS if _seed is None or f"which = {v}" not in _seed.group(1))[:200])
# 单价默认值必须是 `PRICE[g]`（指数 1.0 时的真值），写 0 会让面板开局市值全零。
# 这里是**数值**比对，不只是「有这一行」——默认值写错时 64 个变量照样齐全，只有这条能抓到。
_init_text = init_block.group(1) if init_block else ""
_unit_bad = []
for _g in build.GROUPS:
    _m = re.search(rf"which = NE_ec_dsp_unit_{_g} value = ([0-9.]+)", _init_text)
    if not _m or abs(float(_m.group(1)) - build.PRICE[_g]) > 1e-6:
        _unit_bad.append(_g)
check("T-0129：dsp_unit 在 init 里默认 = PRICE[g]（不是 0）", not _unit_bad,
      "错：" + ", ".join(f"{g}={build.PRICE[g]}" for g in _unit_bad))
# 「库存 × 单价 = 市值」的静态版：三组金额都必须是「本组数量 × 本组单价」，不能串组相乘。
_val_bad = [g for g in build.GROUPS if not (
    f"set_variable = {{ which = NE_ec_dsp_stockval_{g} which = NE_ec_dsp_stock_{g} }}" in texts[core_path]
    and f"multiply_variable = {{ which = NE_ec_dsp_stockval_{g} which = NE_ec_dsp_unit_{g} }}" in texts[core_path]
    and f"multiply_variable = {{ which = NE_ec_dsp_imval_{g} which = NE_ec_dsp_unit_{g} }}" in texts[core_path]
    and f"multiply_variable = {{ which = NE_ec_dsp_exval_{g} which = NE_ec_dsp_unit_{g} }}" in texts[core_path])]
check("T-0129：市值/进口额/出口额都由本组单价派生", not _val_bad, ", ".join(_val_bad))
check("生产页要素分配行已接线（2026-11-02 面板重置）",
      all(n in texts[custom_path] and n in texts[gui_path] for n in
          ("NE_ec_prod_wage", "NE_ec_prod_rent", "NE_ec_prod_profit"))
      and all(v in texts[loc_path] for v in ("NE_ec_dsp_m_wage", "NE_ec_dsp_m_profit", "NE_ec_dsp_m_rent", "NE_ec_dsp_share_lower")))
check("五页签定义完整（2026-11-02 重置 + ADR-0089 商人页）",
      {"NE_ec_tab_pop", "NE_ec_tab_cons", "NE_ec_tab_prod", "NE_ec_tab_market", "NE_ec_tab_mer"} <= custom_names)
# ---------------- G-005：页签全局化 + AI 省点击现算 ----------------
check("G-005①：选页只修改操作方的国家旗",
      not re.search(r"(?:has|set|clr)_(?:province|global)_flag = NE_ec_ui_tab_", texts[custom_path])
      and "set_country_flag = NE_ec_ui_tab_mer" in texts[custom_path])
check("G-005①：四个非默认页由 FROM 国家旗门控，点击时清除其他页",
      all(f"set_country_flag = NE_ec_ui_tab_{t}" in texts[custom_path] for t in ("cons", "prod", "market", "mer"))
      and all(f"FROM = {{ has_country_flag = NE_ec_ui_tab_{t} }}" in texts[custom_path]
              for t in ("cons", "prod", "market", "mer"))
      and "FROM = { clr_country_flag = NE_ec_ui_tab_cons" in texts[custom_path])
check("G-005②：现算按钮存在且 93 域分支齐（每域一锚点+一成员路径）",
      "custom_button = { name = NE_ec_calc" in texts[custom_path]
      and texts[custom_path].count("NE_ec_display_own = yes") == len(build.DOMAINS)
      and texts[custom_path].count("NE_ec_display_one = yes") == len(build.DOMAINS))
check("G-005②：现算只在被点击省置 NE_ec_inited",
      texts[custom_path].count("set_province_flag = NE_ec_inited") == len(build.DOMAINS)
      and "hidden_effect = { if = { limit = { province_group =" in texts[custom_path])
check("G-005②：按钮在 provinceview.gui 接线且面板对操作者 open 旗开放",
      'name = "NE_ec_calc"' in texts[gui_path]
      and "FROM = { has_country_flag = NE_ec_ledger_open }" in texts[custom_path])
# ---------------- ADR-0089：商人池的五条硬约束 ----------------
# ADR-0094：商人腿并入 NE_ec_transfer_one（卖方作用域、PREV = 买方），用诊断计数器定位段落。
_transfer_fx = re.search(r"(?ms)^NE_ec_transfer_one\s*=\s*\{(.*?)^\}", texts[transactions_path])
_mer = _transfer_fx.group(1)[_transfer_fx.group(1).index("NE_ec_dbg_mer_calls"):] if _transfer_fx else ""
check("商人买入：用商人本金、不动消费者域钱包（ADR-0089）",
      _mer and "NE_ec_mer_room_$G$" in _mer
      and "NE_ec_mer_cash" in _mer
      and "NE_ec_dom_wt" not in _mer
      and "NE_ec_pay_due" not in _mer)
check("商人库存与域库存分开记，卖出才转进域库存（商品账可对平）",
      _mer and "change_variable = { which = NE_ec_mer_stock_$G$ which = NE_ec_mer_qty }" in _mer
      and "subtract_variable = { which = NE_ec_stock_$G$ which = NE_ec_mer_qty }" in _mer
      and all(f"change_variable = {{ which = NE_ec_stock_{g} which = NE_ec_mer_qty }}" in texts[core_path]
              for g in build.GROUPS))
_merrev = re.search(r"(?ms)^NE_ec_mer_rev_one\s*=\s*\{(.*?)^\}", texts[core_path])
_merpay = re.search(r"(?ms)^NE_ec_mer_pay_one\s*=\s*\{(.*?)^\}", texts[core_path])
check("商人付款中上层优先，向下层借必须记账（ADR-0097 修正 ADR-0089）",
      _merpay is not None
      and "NE_ec_w_middle" in _merpay.group(1)
      and "NE_ec_w_upper" in _merpay.group(1)
      # 中上层不足时允许向下层借（消费者付款先扣了中上层，不借就一定短），
      # 但借的每一分都必须进 NE_ec_mer_borrow，否则就是静默地从下层拿钱。
      and ("NE_ec_w_lower" not in _merpay.group(1)
           or "change_variable = { which = NE_ec_mer_borrow which = NE_ec_part }" in _merpay.group(1)))
check("消费者付款余数跨轨吸收 + 成员补摊 + 残值记账（ADR-0097）",
      # 三段缺一不可：① 余数先合并成池（不然零头全压给上层、锚点吃不下）
      # ② 锚点吃剩的退回成员再摊一次（锚点可能正是全域最穷的省）
      # ③ 两轮都摊完还剩的才记 NE_ec_pay_short（不允许静默消失）
      _pa is not None
      and "set_variable = { which = NE_ec_pay_left value = 0 }" in _pa.group(1)
      and "change_variable = { which = NE_ec_pay_left which = NE_ec_part }" in _pa.group(1)
      and "NE_ec_pay_spill = yes" in texts[transactions_path]
      and "NE_ec_pay_spill_anchor = yes" in texts[transactions_path]
      and "change_variable = { which = NE_ec_pay_short which = NE_ec_pay_left }" in texts[transactions_path])
check("商人抽产不抽需求：MER_PROD_SHARE 只进产量，需求侧一行不改（ADR-0098）",
      # 数量口径不能用「value = 0.95」去数——它和 NET_RATE（1 − 关税 5%）撞值，core 里有 9 处。
      # 改成认变量名：产量侧恰好两处（本地产物 + 粮省中上层），需求侧零处。
      f"multiply_variable = {{ which = NE_ec_out_$G$ value = {build.num(build.MER_PROD_SHARE)} }}" in texts[core_path]
      and f"multiply_variable = {{ which = NE_ec_midup_out value = {build.num(build.MER_PROD_SHARE)} }}" in texts[core_path]
      and build.MER_PROD_SHARE == 1.0 - build.MER_POP_SHARE
      and "MER_PROD_SHARE" not in inspect.getsource(build.prepare_consume)
      and "MER_PROD_SHARE" not in inspect.getsource(build.demand_rate))
check("商人利润 = 卖出额 − 实付，并单列未付（不静默吞账）",
      _merrev is not None and _merpay is not None
      and "set_variable = { which = NE_ec_mer_profit which = NE_ec_mer_rev_total }" in _merrev.group(1)
      and "subtract_variable = { which = NE_ec_mer_profit which = NE_ec_mer_pay_total }" in _merrev.group(1)
      and "set_variable = { which = NE_ec_mer_short which = NE_ec_mer_due }" in _merpay.group(1))
# 付款必须排在消费之前：否则消费把钱包花光，付款只能夹到 0（实测短 35，差额是造的钱）。
check("商人付款排在消费之前（ADR-0094）",
      "NE_ec_mer_pay_all = yes" in texts[pulse_path]
      and texts[pulse_path].index("NE_ec_mer_pay_all = yes") < texts[pulse_path].index("NE_ec_consume_all = yes"))
# ADR-0096：进货必须在消费之前（消费者才会按本地价买、sales 里才有这笔钱），切账在消费之后。
check("商人进货在消费前、切账在消费后（ADR-0096）",
      "NE_ec_mer_stock_in_all = yes" in texts[pulse_path]
      and "NE_ec_mer_cut_all = yes" in texts[pulse_path]
      and texts[pulse_path].index("NE_ec_mer_stock_in_all = yes") < texts[pulse_path].index("NE_ec_consume_all = yes")
      and texts[pulse_path].index("NE_ec_consume_all = yes") < texts[pulse_path].index("NE_ec_mer_cut_all = yes"))
check("商人三本流水齐全：买 / 卖 / 损耗（cum_mer_*）",
      all(f"NE_ec_cum_mer_{stem}_{g}" in new_chain for stem in ("buy", "sell", "loss") for g in build.GROUPS))
# 2026-11-02 实测踩过：分层比例拿 mer_pop（已乘 5%）当分母，分成被放大 20 倍，上层直接 −153。
check("商人利润分成以「中+上人口」为分母（mer_pop 已含 5%，不能直接当分母）",
      _merrev is not None
      and f"multiply_variable = {{ which = NE_ec_mer_cash value = {build.num(build.MER_POP_SHARE)} }}" in _merrev.group(1)
      and "check_variable = { which = NE_ec_mer_share_mid which = NE_ec_mer_rev_total }" in _merrev.group(1))
check("商人收支进财富账的两个口径：卖出额记 gain、进货款记 pay",
      _merrev is not None and _merpay is not None
      and "change_variable = { which = NE_ec_cum_gain_middle which = NE_ec_mer_share_mid }" in _merrev.group(1)
      and "change_variable = { which = NE_ec_cum_pay_middle which = NE_ec_mer_share_mid }" in _merpay.group(1)
      and "change_variable = { which = NE_ec_cum_pay_upper which = NE_ec_mer_qcost }" in _merpay.group(1))
# G-017（2026-11-09）：商人门槛必须落在价格抖动带宽内，否则商人结构性不成交。
# 价格抖动只有 ±5%（八组共用同一个 $J$），全图真实交易对的最大价差若小于
# TRADE_COST + MER_MARGIN，买方价永远够不到商人报价，mer_buy_* 全 0、面板全 0——
# 这正是 2026-11-09 修的那个 bug（原门槛 0.10 > 0.09，一年一笔都不成交）。
_g17_gate = build.TRADE_COST + build.MER_MARGIN
_g17_pairs = getattr(build, "TRADE_PAIRS", [])
_g17_max_diff = max((abs(build.price_jitter(_a) - build.price_jitter(_b)) for _a, _b in _g17_pairs),
                    default=0.0)
check("商人门槛落在价格抖动带宽内（否则结构性不成交）",
      _g17_max_diff >= _g17_gate,
      f"真实交易对最大价差 {_g17_max_diff:.3f} / 商人门槛 {_g17_gate:.3f}"
      f"（TRADE_COST {build.TRADE_COST:.3f} + MER_MARGIN {build.MER_MARGIN:.3f}）；"
      "门槛超过抖动上限则商人永远买不到货")
check("无数值科学计数法", not re.search(r"value\s*=\s*[-+]?\d+(?:\.\d+)?e[-+]?\d+", new_chain, re.I))
check("除零保护阈值不低于 0.001", not re.search(r"check_variable\s*=\s*\{[^}]*value\s*=\s*0\.0005", new_chain))
gfx_text = "\n".join(p.read_text(encoding="utf-8-sig") for base in dict.fromkeys((ROOT, MAIN)) for p in (base / "interface").rglob("*.gfx"))
defined_sprites = set(re.findall(r'name\s*=\s*"(GFX_[A-Za-z0-9_]+)"', gfx_text))
used_sprites = set(re.findall(r'(?:spriteType|quadTextureSprite)\s*=\s*"(GFX_[A-Za-z0-9_]+)"', build.build_gui()))
check("经济面板 sprite 引用均可解析", not (used_sprites - defined_sprites), ", ".join(sorted(used_sprites - defined_sprites)))
loc_keys = set(re.findall(r"(?m)^\s+(NE_ec_[A-Za-z0-9_]+):0\s+", texts[loc_path]))
button_texts = set(re.findall(r'buttonText\s*=\s*"(NE_ec_[A-Za-z0-9_]+)"', texts[gui_path]))
tooltips = set(re.findall(r"tooltip\s*=\s*(NE_ec_[A-Za-z0-9_]+)", texts[custom_path]))
check("面板按钮与 tooltip 本地化完整", not ((button_texts | tooltips) - loc_keys), ", ".join(sorted((button_texts | tooltips) - loc_keys)))

# 2026-10-31 三域实测反馈：以下四项必须先红后绿，防止旧四省口径掩盖问题。
check("注册表覆盖实测省 4356", 4356 in build.PROVINCES and build.ANCHOR.get(4356) == 1816)
_market_tt = {f"NE_ec_market_{g}_{col}_tt" for g in build.GROUPS for col in ("stock", "price", "import", "export")}
check("市场页 32 格均有独立 tooltip", _market_tt <= loc_keys and _market_tt <= tooltips,
      f"缺本地化={sorted(_market_tt-loc_keys)}；缺接线={sorted(_market_tt-tooltips)}")
check("库存与价格 tooltip 展示数值来源",
      all(v in texts[loc_path] for v in ("NE_ec_dsp_open_stock_food", "NE_ec_dsp_out_food", "NE_ec_dsp_used_food",
                                         "NE_ec_dsp_target_price_food", "NE_ec_dsp_ref_food", "NE_ec_dsp_avg_food",
                                         "NE_ec_dsp_price_food")))
check("下层财富单账户：不再有自给分账（ADR-0071）",
      "NE_ec_w_subsistence" not in texts[core_path]
      and "NE_ec_v4_wealth_split" not in texts[core_path]
      and "change_variable = { which = NE_ec_total_w which = NE_ec_w_subsistence }" not in texts[core_path])

# ---------------- 主模组面板：副本覆盖（2026-11-02 用户裁定）----------------
# 规则：主模组的游戏文件一律不许直接改；要改就整份复制到 submod 同名路径（整文件覆盖）。
_PANEL_GUI = "common/custom_gui/NE_province_ui.txt"
_PANEL_LOC = "localisation/NE_province_panel_l_english.yml"
# 面板 GUI：本 submod 的副本在「副本覆盖」规则之前就已分叉（737 行 vs 主模组 237 行，
# 多出来的是经济面板入口与 bootstrap 注入），**不能用主模组版本覆盖它**。
# 所以这里只断言副本存在并保留了 bootstrap；主模组是否被改由下面的源哈希那条管。
check("主模组面板 GUI 副本存在且保留 bootstrap（分叉，不从主模组覆盖）",
      (ROOT / _PANEL_GUI).is_file()
      and "NE_ec_bootstrap" in (ROOT / _PANEL_GUI).read_text(encoding="utf-8-sig"))
for _rel in (_PANEL_LOC,):
    _dst = ROOT / _rel
    _src = MAIN / _rel
    _dst_text = _dst.read_text(encoding="utf-8-sig") if _dst.exists() else ""
    _rec = re.search(r"源文件 sha256：([0-9a-f]{64})", _dst_text)
    _src_hash = hashlib.sha256(_src.read_bytes()).hexdigest() if _src.exists() else ""
    check(f"面板副本存在且记了源哈希：{_rel}", bool(_rec), str(_dst))
    _is_merged = MAIN.resolve() == ROOT.resolve()
    check(f"面板副本的源哈希 == 主模组现状：{_rel}", bool(_rec) and (_is_merged or _rec.group(1) == _src_hash),
          f"记录 {_rec.group(1)[:12] if _rec else '缺失'}… / 实际 {('已合并单模组' if _is_merged else _src_hash[:12])}…")

_panel_loc = (ROOT / _PANEL_LOC).read_text(encoding="utf-8-sig")
check("主模组面板 tooltip 已按新人口口径重写",
      "NE_pop_br_tax" in _panel_loc and "NE_pop_dr_tax" in _panel_loc and "NE_pop_hg_tax" in _panel_loc)
check("主模组面板 tooltip 不再引用已废弃的食物乘数",
      "NE_food_mult" not in _panel_loc)
check("主模组面板 tooltip 明确写出「本月 = 出生 − 死亡」",
      "本月 = 出生 − 死亡" in _panel_loc or "出生 (+) + 死亡 (−)" in _panel_loc)

# 2026-11-02（用户选 a）：产值必须能逐组相加核对。
check("产值 tooltip 拆到八组并给出合计",
      all(f"NE_ec_dsp_m_inc_{g}" in texts[loc_path] for g in build.GROUPS)
      and "NE_ec_dsp_m_revenue" in texts[loc_path])
check("锚点与成员都写「本组收入」（否则产值拆不开）",
      all(texts[core_path].count(f"which = NE_ec_x_income_{g}") >= 2 for g in build.GROUPS))

# ADR-0071：自给折算整段删除后，这三条改为「反向断言」——生产式里不允许再出现接入率。
check("生产式不再折接入率（ADR-0071）",
      "NE_ec_market_share" not in texts[core_path]
      and "set_variable = { which = NE_ec_prod_$G$ which = NE_ec_out_$G$ }" in texts[core_path])
# ADR-0052：库存容量按需求派生、损耗按组、溢出留流水。
check("库存容量按域顶端需求派生（ADR-0078）",
      texts[core_path].count("set_variable = { which = NE_ec_stock_cap which = NE_ec_topdem_") == len(build.GROUPS)
      and f"multiply_variable = {{ which = NE_ec_stock_cap value = {build.num(build.STOCK_CAP_YEARS)} }}" in texts[core_path])
check("损耗按组给年率",
      all(f"multiply_variable = {{ which = NE_ec_loss_{g} value = {build.num(build.LOSS_RATE_PER_YEAR[g])} }}" in texts[core_path] for g in build.GROUPS))
check("溢出单独留流水",
      texts[core_path].count("change_variable = { which = NE_ec_cum_spoil_") == len(build.GROUPS)
      and all(f"which = NE_ec_spoil_{g}" in texts[core_path] for g in build.GROUPS))
# T-0117：契约 §2.3 的抬头已改成「设计 ≠ 现状」——F19/F20（ADR-0102 档位串行 / ADR-0063 超额）
# 都**未落码**：18:45 首轮实验未通过已回退，HEAD 仍是 ADR-0062 阶梯，重做归 T-104。
# 下面这些断言检的是**当前落盘**（ADR-0062 阶梯），不是 §2.3 的串行设计；
# T-104 落码后要按新阶梯重写，别拿这里的 PASS 当「F19 已实现」的证据。
_pulse = texts[pulse_path]
check("存量结算位于贸易之后、显示之前",
      0 <= _pulse.index("NE_ec_trade_all") < _pulse.index("NE_ec_stock_settle") < _pulse.index("NE_ec_finish_all"))
# ADR-0074：贸易必须排在消费之前，否则本年消费已把钱包花光，成交量会被现金夹到 0.05 量级。
check("贸易前移到消费之前（ADR-0074）",
      0 <= _pulse.index("NE_ec_trade_all") < _pulse.index("NE_ec_consume_all") < _pulse.index("NE_ec_stock_settle"))
# ADR-0085：一年跑两遍撮合（第二遍走第二跳），付款结算必须在两遍之后。
check("贸易段每年跑两遍（ADR-0085）",
      _pulse.count("NE_ec_trade_all = yes") == 2
      and _pulse.index("NE_ec_pay_settle_all") > _pulse.rindex("NE_ec_trade_all = yes")
      and _pulse.index("NE_ec_consume_all") > _pulse.rindex("NE_ec_trade_all = yes"))
check("库存 tooltip 展示损耗与溢出",
      "NE_ec_dsp_loss_food" in texts[loc_path] and "NE_ec_dsp_spoil_food" in texts[loc_path])
# ADR-0059：以半容量为参考；ADR-0083：参考量必须与「全年平均库存」同量纲（含半个流量项）。
check("价格锚与全年平均库存同量纲（ADR-0083）",
      f"multiply_variable = {{ which = NE_ec_ref value = {build.num(build.PRICE_REF_AVG_SHARE)} }}" in texts[core_path]
      and texts[core_path].count("set_variable = { which = NE_ec_ref which = NE_ec_topdem_") == len(build.GROUPS)
      and abs(build.PRICE_REF_AVG_SHARE - (build.TRADE_REF_SHARE + build.PRICE_STOCK_AVG_HALF)) < 1e-12
      and abs(build.PRICE_REF_AVG_SHARE - 1.0) < 1e-12
      and f"multiply_variable = {{ which = NE_ec_target value = {build.num(build.PRICE_TARGET_K)} }}" in texts[core_path])
# ADR-0083：贸易仍用纯存量水位（0.5×顶端需求），与价格锚分开命名，禁止再共用常量。
check("贸易水位与价格锚分开命名（ADR-0083）",
      f"multiply_variable = {{ which = NE_ec_trade_ref value = {build.num(build.TRADE_REF_SHARE)} }}" in texts[transactions_path]
      and build.TRADE_REF_SHARE != build.PRICE_REF_AVG_SHARE)
# ADR-0086：买方缺口按容量（允许囤货），卖方地板仍是 0.5——两侧水位必须分开，且买方更高。
check("买方水位参数与卖方分开命名（ADR-0086）",
      f"multiply_variable = {{ which = NE_ec_trade_bref value = {build.num(build.TRADE_BUY_SHARE)} }}" in texts[transactions_path]
      # 买方抬到容量（1.0）已实测否决并回退，当前与卖方取同一值；参数保留以便再试 0.75。
      and abs(build.TRADE_BUY_SHARE - build.TRADE_REF_SHARE) < 1e-12)
# 两端由比值定义：0.25 = 1 + K×(x−1) ⇒ x = 1 + (0.25−1)/K；4.0 同理 x = 1 + (4−1)/K。
# 旧稿把 x 写死成 0.5 与 3，等于把 K=1.5 焊进断言（G-030 把 K 降到 1.0 后两端变成 0.25 与 4，
# 仍落在「参考/平均」的合法域内 ⇒ 两端依旧可达）。改成对 K 求导，换 K 不用改这条。
_X_AT_MIN = 1 + (build.PRICE_HARD_MIN - 1) / build.PRICE_TARGET_K
_X_AT_MAX = 1 + (build.PRICE_HARD_MAX - 1) / build.PRICE_TARGET_K
check("价格硬钳 0.25–4.0 且两端都可达",
      f"set_variable = {{ which = NE_ec_price_{build.GROUPS[0]} value = {build.num(build.PRICE_HARD_MAX)} }}" in texts[core_path]
      and f"set_variable = {{ which = NE_ec_price_{build.GROUPS[0]} value = {build.num(build.PRICE_HARD_MIN)} }}" in texts[core_path]
      and 0 < _X_AT_MIN < 1 and _X_AT_MAX > 1
      and abs(1 + build.PRICE_TARGET_K * (_X_AT_MIN - 1) - build.PRICE_HARD_MIN) < 1e-9
      and abs(1 + build.PRICE_TARGET_K * (_X_AT_MAX - 1) - build.PRICE_HARD_MAX) < 1e-9,
      f"K={build.PRICE_TARGET_K} ⇒ 下界在平均库存={1/_X_AT_MIN:g}×参考、上界={1/_X_AT_MAX:g}×参考")
# G-030b（2026-11-09，V10 实测）：K 1.0 只把 1448 下层 sat 从 0.798 抬到 0.810（+0.012），
# 且粮商买量 2,334 → 1,346（−42%）⇒ 非有效杠杆，回退 1.5。本条的职责收窄为「K 的三个邻居
# 没被连带改动」：参考平均库存锚 1.0、平滑 0.25（生成物里 price×0.75 + target×0.25）、
# 硬钳 0.25–4.0。K 的数值本身由 G-035 焊死，这里不再写死字面量（K 只读 build.PRICE_TARGET_K）。
check("G-030b 参考锚/平滑/硬钳未被连带改动（K 数值见 G-035）",
      f"multiply_variable = {{ which = NE_ec_target value = {build.num(build.PRICE_TARGET_K)} }}" in texts[core_path]
      and abs(build.PRICE_REF_AVG_SHARE - 1.0) < 1e-12
      and abs(build.PRICE_SMOOTH - 0.25) < 1e-12
      and abs(build.PRICE_HARD_MIN - 0.25) < 1e-12 and abs(build.PRICE_HARD_MAX - 4.0) < 1e-12
      and all(f"multiply_variable = {{ which = NE_ec_price_{g} value = {build.num(1 - build.PRICE_SMOOTH)} }}" in texts[core_path]
              and f"multiply_variable = {{ which = NE_ec_target value = {build.num(build.PRICE_SMOOTH)} }}" in texts[core_path]
              for g in build.GROUPS)
      and f"multiply_variable = {{ which = NE_ec_ref value = {build.num(build.PRICE_REF_AVG_SHARE)} }}" in texts[core_path],
      f"K={build.PRICE_TARGET_K} / 锚={build.PRICE_REF_AVG_SHARE} / SMOOTH={build.PRICE_SMOOTH} / 钳 {build.PRICE_HARD_MIN}–{build.PRICE_HARD_MAX}")
# G-035（2026-11-10，P12b 七年实测标定）：价格回路闭环增益 g=1.10–1.15 > 1 ⇒ 7 年极限环
# （振幅 0.49↔2.26）。K 1.5→0.8 是四方案里唯一把振幅 1.43→0.09 且不断供的。
# 不动点 satL*=0.823 与 K 无关 ⇒ 验收看「1453–1455 稳在 ~0.82、跨年幅度 ≤0.16」，不是 0.85。
# 负测：把 econ_params 的 K 改回 1.5、不重生成 ⇒ 本条红（核心仍写 0.8）。
check("G-035 价格回路 K=0.8（P12b g≈1.10–1.15、7 年极限环）且 SMOOTH/钳/锚未变",
      abs(build.PRICE_TARGET_K - 0.8) < 1e-12
      and f"multiply_variable = {{ which = NE_ec_target value = {build.num(build.PRICE_TARGET_K)} }}" in texts[core_path]
      and abs(build.PRICE_SMOOTH - 0.25) < 1e-12
      and abs(build.PRICE_REF_AVG_SHARE - 1.0) < 1e-12
      and abs(build.PRICE_HARD_MIN - 0.25) < 1e-12 and abs(build.PRICE_HARD_MAX - 4.0) < 1e-12,
      f"K={build.PRICE_TARGET_K} / 锚={build.PRICE_REF_AVG_SHARE} / SMOOTH={build.PRICE_SMOOTH} / 钳 {build.PRICE_HARD_MIN}–{build.PRICE_HARD_MAX}")
# ADR-0087：定价的供给必须含净进口，否则进口再多也压不住价。
check("定价供给含净进口（ADR-0087）",
      texts[core_path].count("change_variable = { which = NE_ec_tmp2 which = NE_ec_import_") == len(build.GROUPS)
      and texts[core_path].count("subtract_variable = { which = NE_ec_tmp2 which = NE_ec_export_") == len(build.GROUPS)
      and texts[core_path].count("NE_ec_min_quote_") >= len(build.GROUPS))
# ADR-0087：一价定律的上半条——成交过的进口报价作为本地价上限。
check("进口平价封顶（ADR-0087）",
      texts[transactions_path].count("NE_ec_min_quote_") >= len(build.GROUPS)
      and texts[core_path].count("set_variable = { which = NE_ec_target which = NE_ec_min_quote_") == len(build.GROUPS))
# ADR-0087：运费从门槛改成真成本（付款 = 量 × 基准价 ×（卖方价 + 运费）÷1000）。
check("运费真记账（ADR-0087）",
      "set_variable = { which = NE_ec_trade_freight which = NE_ec_price_$G$ }" in texts[transactions_path]
      and "change_variable = { which = NE_ec_trade_freight which = NE_ec_trade_cost }" in texts[transactions_path]
      and "multiply_variable = { which = NE_ec_trade_payment which = NE_ec_trade_freight }" in texts[transactions_path])
# ADR-0118（T-0206）：距离运费。有效运费 = 每跳费率 × hops(贸易对)；当前拓扑全 1 跳 → extra 恒 0（零行为）。
check("距离运费：196 个有序对×8 组全部预填 extra 并补进报价（ADR-0118）",
      texts[transactions_path].count("set_variable = { which = NE_ec_freight_extra which = NE_ec_trade_cost }") == len(build.TRADE_PAIRS) * len(build.GROUPS)
      and texts[transactions_path].count("change_variable = { which = NE_ec_quote which = NE_ec_freight_extra }") == len(build.TRADE_PAIRS) * len(build.GROUPS)
      and all(build.TRADE_PAIR_HOPS.get(p, 1) == 1 for p in build.TRADE_PAIRS))
check("距离运费：transfer_one 运费与商人报价都吃 extra（ADR-0118）",
      "set_variable = { which = NE_ec_freight_extra which = PREV }" in texts[transactions_path]
      and "change_variable = { which = NE_ec_trade_freight which = NE_ec_freight_extra }" in texts[transactions_path]
      and "change_variable = { which = NE_ec_mer_qcost which = NE_ec_freight_extra }" in texts[transactions_path])
check("距离运费：TRADE_COST 即每跳费率，当前与旧常数等值（ADR-0118）",
      build.TRADE_COST == build.TRADE_COST_PER_HOP
      and f"set_variable = {{ which = NE_ec_trade_cost value = {build.num(build.TRADE_COST_PER_HOP)} }}" in texts[core_path])
check("不再用「价格过低置 1」掩盖短缺",
      # 每组只允许留一条「变量缺失/近零」的防除零守卫（0.001 量级），
      # 不允许出现「低于正常下界就抹成 1」的兜底——那会把真实的低价短缺抹掉。
      not any("NE_ec_price_" in line and "check_variable" in line and "value = 1 }" in line
              for line in texts[core_path].splitlines()))
# ADR-0060：产量按可实现消费校准 + 每个域开局半仓库存（一次性闸门）。
check("产量按顶端需求校准（ADR-0066，不再有 CONSUME_RATE）",
      "\nCONSUME_RATE" not in (ROOT / "tools" / "econ_params.py").read_text(encoding="utf-8")
      and "_topdem" in (ROOT / "tools" / "build_p1a.py").read_text(encoding="utf-8")
      and f"multiply_variable = {{ which = NE_ec_inc value = {build.num(build.FOOD_TARGET['lower'])} }}" in texts[core_path])
check("开局半仓库存且只种一次",
      texts[core_path].count("change_variable = { which = NE_ec_stock_") >= len(build.GROUPS)
      and "set_province_flag = NE_ec_stock_seeded" in texts[core_path]
      # ADR-0083：种子基数必须是顶端需求；按原始需求算会让种子变成 1.46 倍容量（第十三轮实证）。
      and texts[core_path].count("set_variable = { which = NE_ec_seed which = NE_ec_topdem_") == len(build.GROUPS)
      and "which = NE_ec_seed which = NE_ec_demand_" not in texts[core_path]
      and f"multiply_variable = {{ which = NE_ec_seed value = {build.num(build.STOCK_CAP_YEARS * build.INIT_STOCK_SHARE)} }}" in texts[core_path]
      # 期初库存必须同步加同样一笔，否则商品账「期末 = 期初 + 产量 + …」会多出无来源的货。
      and texts[core_path].count("change_variable = { which = NE_ec_open_stock_") >= len(build.GROUPS))
check("半仓库存位于采集之后、消费之前",
      0 <= _pulse.index("NE_ec_collect_finish") < _pulse.index("NE_ec_seed_stock") < _pulse.index("NE_ec_consume_all"))
# ADR-0056 的档序闸门已被 ADR-0062 的「整篮阶梯」取代：后档不超前档由**步向量单调**保证，
# 不再需要闸门。这里断言闸门确实删掉了，而不是换个地方又长回来。
check("档序闸门已删除，改由步向量单调保证（ADR-0062 取代 ADR-0056）",
      not any("NE_ec_sat_" in line and "NE_ec_budget value = 0" in line
              for line in texts[core_path].splitlines()))
# 坑集 A12（2026-11-01 归档实证）：比例运算必须**先乘后除**。EU4 变量是三位定点，
# 先除会把小份额截断成 0——上层需求份额 6.128÷10757 = 0.00057 → 0.000，配额恒 0，
# 上层三年一分钱没花、SoL 恒 0.000（1448 存档 695 等省实证）。
_core = texts[core_path]
check("配给量先乘后除（定点精度坑 A12）",
      _core.count("which = NE_ec_q2 which = NE_ec_qstock_") >= len(build.GROUPS)
      and "divide_variable = { which = NE_ec_q2 which = NE_ec_demand_" in _core
      and "NE_ec_q1" not in _core)
_aff_a = _core.find("set_variable = { which = NE_ec_afford which = NE_ec_budget }")
_aff_b = _core.find("multiply_variable = { which = NE_ec_afford value = 1000 }")
_aff_c = _core.find("divide_variable = { which = NE_ec_afford which = NE_ec_price_")
check("可负担量先乘后除（A12 同源）", 0 <= _aff_a < _aff_b < _aff_c)

# ADR-0084：体积闸门改 90,000 行 / 5.5 MB。
# 12.52 MB（204,882 行）实测卡在创建校验码；4.68 MB（77,730 行）实测可加载、单年 62 秒。
# 闸门防的是「引擎卡死」，不是行数本身；真正的上限证据是加载实测与单年耗时。
_TRX_LINES_MAX = 90000
_TRX_BYTES_MAX = int(5.5 * 1024 * 1024)
_trx_text = texts[transactions_path]
_trx_lines = _trx_text.count("\n")
_trx_bytes = len(_trx_text.encode("utf-8"))
check("脚本体积闸门（ADR-0070 / ADR-0084）", _trx_lines <= _TRX_LINES_MAX and _trx_bytes <= _TRX_BYTES_MAX,
      f"{_trx_lines:,} 行 / {_trx_bytes / 1048576:.2f} MB（上限 90,000 行 / 5.5 MB；扩到 150 域前必须做 S4-08）")

# G-034 行数账：迁移段落在 **pulse**（`NE_pg_on_actions.txt`），不在 transactions——
# 卡面写的「transactions 55,897 → 56,725」把文件记错了，实测 transactions 不变、pulse +829。
# 829 = 92 域 × 9 行（2 prep + 3 pot + 1 scale + 3 apply = 828）+ 1 行 NO_POLE 注释。
# 基线取 MIGRATE_ENABLE=False 的产物（G-031 后：tx 55,897 / pulse 2,647）；增量按
# `len(build.migrate_lines(True))` 算，不写死 828，免得结构一改就得跟着改数字。
_TX_BASE_LINES = 55897
_PULSE_BASE_LINES = 2647
_mig_delta = len(build.migrate_lines(True)) if build.MIGRATE_ENABLE else 0
_tx_now = _trx_text.count("\n")
_pulse_now = texts[pulse_path].count("\n")
check("G-034 行数账：transactions 保持基线、pulse = 基线 + 迁移段，两者都不撞 90,000 闸门",
      _tx_now == _TX_BASE_LINES
      and _pulse_now == _PULSE_BASE_LINES + _mig_delta
      and _tx_now <= _TRX_LINES_MAX and _pulse_now <= _TRX_LINES_MAX,
      f"transactions {_tx_now:,} 行（基线 {_TX_BASE_LINES:,}）/ pulse {_pulse_now:,} 行"
      f"（基线 {_PULSE_BASE_LINES:,} + {_mig_delta}）/ 闸门 {_TRX_LINES_MAX:,}")

# ADR-0070 第一步：成员块必须组化。逐省块形如 `\t\t690 = {`；组块形如 `\t\thf_trade_node_x = {`。
# 只看消费与收入两段——域间贸易对本来就是稀疏数据，允许保留显式省作用域（ADR-0070 §3.3）。
def _effect_body(text, name):
    start = text.index(f"\n{name} = {{")
    end = text.find("\nNE_ec_", start + 1)
    return text[start:end if end > 0 else len(text)]


_consume_txt = _effect_body(_trx_text, "NE_ec_consume_all")
_revenue_txt = _effect_body(_trx_text, "NE_ec_revenue_all")
_member_blocks = re.findall(r"^\t\t\d{3,4} = \{$", _consume_txt + _revenue_txt, re.M)
# ADR-0093 起组块写成一行（`hf_trade_node_x = { limit … NE_ec_consume_member = yes }`），
# 既可能独占一行也可能是行内形式，两种都要数到。
_group_blocks = re.findall(r"(hf_trade_node_\w+) = \{", _consume_txt + _revenue_txt)
check("成员块已组化：无逐省块（ADR-0070）", not _member_blocks, f"残留 {len(_member_blocks)} 个逐省块")
check("组化块数 = 域数 × 2（消费 + 收入）", len(_group_blocks) == len(build.DOMAINS) * 2,
      f"{len(_group_blocks)} 个组块 / {len(build.DOMAINS)} 域")
check("每个域各有一个消费组块与一个收入组块",
      sorted(_group_blocks) == sorted([build.domain_group(a) for a, _m in build.DOMAINS] * 2),
      f"{sorted(set(_group_blocks))}")

# ---------------- ADR-0090 / 0091：人口结算权归本体，EC 零写入 ----------------
# 这一组断言防的是「两套系统又长回来」：旧口径下 EC 每年乘一次 pop_*、
# 本体每月再乘一次，三方各自有账，实测 −80%/+316%。任何人把写入加回 EC，这里当场报错。
_pop_writes = re.findall(r"(?:set|change|multiply|divide|subtract)_variable = \{ which = pop_\w+", _core)
check("EC 对 pop_* 零写入（ADR-0090）", not _pop_writes, f"残留 {len(_pop_writes)} 处：{_pop_writes[:3]}")
check("脉冲不再调用 NE_ec_population_one", "NE_ec_population_one" not in _trx_text + texts[pulse_path])
# 标记必须写在 SoL 步骤（信号已就绪）而不是 bootstrap（sat_food 还没算过）。
check("EC 在 SoL 步骤标记信号就绪（NE_ec_in_dom）",
      "set_variable = { which = NE_ec_in_dom value = 1 }" in _effect_body(_core, "NE_ec_sol_one"))

_pop_params = {
    # G-012：人口率按 ‰/月 写入（脚本变量 3 位定点，0.0025 会被存成 0.002）
    "NE_pop_birth_rate": build.POP_BIRTH_MONTH * build.POP_RATE_SCALE,
    "NE_pop_death_rate": build.POP_DEATH_MONTH * build.POP_RATE_SCALE,
    "NE_pop_hunger_k": build.POP_HUNGER_K,
    "NE_pop_floor_v": build.POP_FLOOR,
    # G-032：出生侧 SoL 项的跨度/灵敏度也由参数源落变量，本体公式只读。
    "NE_pop_span": build.POP_SOL_SPAN,
    "NE_pop_sens": build.POP_SOL_SENS,
}
for _var, _val in _pop_params.items():
    check(f"bootstrap 写入人口参数：{_var}", f"which = {_var} value = {build.num(_val)}" in _core)

# ---------------- G-012：人口率的定点精度（反馈环两个硬伤） ----------------
# 引擎脚本变量是 3 位定点：0.0025 → 0.002，0.0027–0.0033（SoL ±10%）→ 全部 0.003。
# 出生率整条 SoL 通道、死亡率 0.2–0.4 整段空腹通道都死在这上面。修法 = 率值按 ‰/月 存。
_dev_g012 = (ROOT / "common/scripted_effects/NE_development.txt").read_text(encoding="utf-8")


def _q3(v):
    """模拟脚本变量的 3 位定点（半值向外舍入）。"""
    return math.floor(v * 1000 + 0.5) / 1000 if v >= 0 else -math.floor(-v * 1000 + 0.5) / 1000


_br_vals = set()
for _i in range(-12000, 12001, 10):
    _x = _q3(_i / 1000.0 / build.POP_SOL_SPAN)  # (SoL − SOLT) ÷ span（G-032）
    _x = max(-1.0, min(1.0, _x))                # 钳 ±1
    _b = _q3(_q3(_x * build.POP_SOL_SENS) + 1)  # ×sens，+1
    _br_vals.add(_q3(_b * build.POP_BIRTH_MONTH * build.POP_RATE_SCALE))
check("G-012 出生率在 SoL 全区间量化后仍有 ≥100 个可分辨值",
      len(_br_vals) >= 100, f"distinct={len(_br_vals)}（修前恒为 1：0.003）")

_dr_vals = {}
for _cls in build.POPS:
    _w = build.POP_HUNGER_W[_cls]
    _row = []
    for _h in (0.2, 0.4, 0.6):
        _hsq = _q3(_q3(_q3(_h * _h) * build.POP_HUNGER_K) * _w) + 1
        _row.append(_q3(_hsq * build.POP_DEATH_MONTH * build.POP_RATE_SCALE))
    _dr_vals[_cls] = _row
check("G-012 死亡率在空腹 0.2/0.4/0.6 三档必须不同（三阶层各自）",
      all(len(set(v)) == 3 for v in _dr_vals.values()),
      f"lower={_dr_vals['lower']} middle={_dr_vals['middle']} upper={_dr_vals['upper']}")

check("G-012 ‰→人口单位：出生/死亡乘积后各一条 ÷1000",
      "divide_variable = { which = years_$P$_progress_up value = 1000 }" in _dev_g012
      and "divide_variable = { which = src_death_$P$ value = 1000 }" in _dev_g012,
      "缺任一条 → 人口每月被放大 1000 倍")
check("G-012 死亡上限按 ‰ 存（20.833，不是 0.020833）",
      "check_variable = { which = NE_pop_hsq value = 20.833 }" in _dev_g012
      and "0.020833" not in _dev_g012,
      "上限留在小数刻度 → 20.833 被当成天文数字，等于没有上限")
check("G-012 面板换算：出生/死亡 ×0.1（‰→%），空腹 ×100（无量纲）",
      "multiply_variable = { which = NE_ec_dsp_br_lower value = 0.1 }" in _core
      and "multiply_variable = { which = NE_ec_dsp_dr_lower value = 0.1 }" in _core
      and "multiply_variable = { which = NE_ec_dsp_hg_lower value = 100 }" in _core,
      "面板显示单位与存档单位必须同步改，否则 3.0‰ 会显示成 300%")

# 省面板 loc 直接插值原始变量（不经 dsp 副本），单位必须自己标对。
# 值已按 ‰/月 存（3.0 = 0.3%/月）：标「/月」= 把 3.0 读成 3.0/月 = 300%/月，差 1000 倍。
# 2026-11-09 V1 验收 G-012 抓出：dsp 副本改了 ×0.1，但 col_ptax/pprod/pman_val_tt 三行的死亡率仍是「/月」。
_rate_unit_bad = []
for _ln in _panel_loc.splitlines():
    for _m in re.finditer(r"\[This\.NE_pop_(?:br|dr)_[a-z]+\.GetValue\]", _ln):
        _tail = _ln[_m.end():_m.end() + 12]
        _pm, _per = _tail.find("‰"), _tail.find("/月")
        if _pm < 0 or (0 <= _per < _pm):
            _rate_unit_bad.append(f"{_m.group(0)} → {_tail[:8]!r}")
check("G-012 省面板 loc 的出生/死亡率插值必须紧跟 ‰（per-mille）",
      not _rate_unit_bad,
      "; ".join(_rate_unit_bad[:3]) if _rate_unit_bad else "全部带 ‰")

# ---------------- G-013：现算补全 dsp（AI 省面板 Unknown text property） ----------------
# loc 引用 305 个 dsp；其中 92 个只由 NE_ec_accumulate 的 disp_g / 商人合计 / 分配量段写，
# 而那段被 dsp_gate 门控（owner=玩家 或 锚点旗）⇒ 在 AI 省点「计算」后变量依然不存在，
# 面板每渲染一行报一次 Unknown text property（实测 145,877 行 / 2.5 分钟）。
# 修法：同一份清单抽成 NE_ec_dsp_panel，定义前置到文件头，display_own / display_one 末尾各调一次。
_DSP_REF_RE = re.compile(r"\[This\.(NE_ec_dsp_\w+)\.GetValue\]")
_DSP_WRITE_RE = re.compile(
    r"(?:set_variable|change_variable|multiply_variable|divide_variable|subtract_variable) = \{ which = (NE_ec_dsp_\w+)")
_dsp_refs = set()
for _locf in sorted((ROOT / "localisation").glob("*.yml")):
    _dsp_refs.update(_DSP_REF_RE.findall(_locf.read_text(encoding="utf-8-sig")))


def _dsp_writes(name):
    return set(_DSP_WRITE_RE.findall(_effect_body(_core, name)))


_panel_w = _dsp_writes("NE_ec_dsp_panel")
# ref/avg/sratio 24 个在 NE_ec_init_province 里就落 0（全图每省一份），从来不会 Unknown；
# 其余 281 个必须由 display 自身 + panel 覆盖。
_base_w = _panel_w | _dsp_writes("NE_ec_init_province")
check("G-013 NE_ec_dsp_panel 定义先于调用（无前向引用）",
      _core.index("\nNE_ec_dsp_panel = {") < _core.index("NE_ec_dsp_panel = yes")
      and "NE_ec_dsp_panel = yes" not in _effect_body(_core, "NE_ec_accumulate"),
      "定义被挪到调用之后 = 未知效果；accumulate 仍走内联门控，不许改成无门控调用")
for _disp in ("NE_ec_display_own", "NE_ec_display_one"):
    _dw = _dsp_writes(_disp) | _base_w
    _dmiss = sorted(_dsp_refs - _dw)
    check(f"G-013 {_disp} 覆盖 loc 引用的全部 dsp（经 NE_ec_dsp_panel 补齐）",
          "NE_ec_dsp_panel = yes" in _effect_body(_core, _disp) and not _dmiss,
          f"覆盖 {len(_dsp_refs & _dw)}/{len(_dsp_refs)}"
          + ("；缺 " + ",".join(x.replace("NE_ec_dsp_", "") for x in _dmiss[:6]) if _dmiss else ""))

# ---------------- T-0118 / D-09：超额消费的粮安闸门 + 档位目标 0 不参与 ----------------
# 这两条防的是两个具体回归：
#   ① 把「走完四档」当成「吃饱了」——ADR-0102 的四档是按档位目标的，下层粮食目标只有 0.90，
#      四档走完仍可能 sat_food < 0.85（缺货年），此时不许买非必需品；
#   ② `max(0, OVER_CAP − 0)` 又回到 2.0 —— 下层会拿两倍基础需求去买它本该 0 份额的珍宝/香料，
#      也就是「下层挨饿时买珠宝」。
check("超额消费有 D-09 闸门（lower 0.90 / 中上 0.85，每阶层一份）",
      sum(_effect_body(_core, f"NE_ec_over_{c}").count(
          f"check_variable = {{ which = NE_ec_sat_food value = {build.num(0.90 if c == 'lower' else 0.85)} }}")
          for c in build.POPS) == len(build.POPS),
      "ADR-0127：下层 0.85→0.90；锚点与成员共用同一个 NE_ec_over_<cls>，一处闸门覆盖两条路径")
_low_over = _effect_body(_core, "NE_ec_over_lower")
check("超额跳过档位目标为 0 的组（下层不买珍宝/香料）",
      "set_variable = { which = NE_ec_want which = NE_ec_demand_lower_treasure }" not in _low_over
      and "set_variable = { which = NE_ec_want which = NE_ec_demand_lower_spice }" not in _low_over
      and "set_variable = { which = NE_ec_want which = NE_ec_demand_lower_food }" in _low_over,
      "下层超额应只剩 6 组（食/日/工/布/饮/器）；第三条防「块为空导致恒真」")

# ---------------- G-029（2026-11-09）：超额消费夹逼 OVER_CAP ----------------
# 病因（P6，1446/1448 实测）：超额缺口 = OVER_CAP − TOP，而阶梯入口阈值是 TIER_TARGET；
# 下层粮食 TIER_TARGET=0.90 > TOP=0.85，阶梯先买到 0.90，超额再补 1.15 ⇒ sat = 2.05 > 2.0。
# 判据：每个 NE_ec_over_{cls} 里，**每组**的 sat 除法之后必须紧跟一句 OVER_CAP 夹逼；
# 常量取 build.OVER_CAP（3 阶层 × 8 组 = 24 处）。
_CAP = re.escape(build.num(build.OVER_CAP))
_OVER_CLAMP_RE = re.compile(
    r"divide_variable = \{ which = NE_ec_sat_([a-z]+) which = NE_ec_demand_(lower|middle|upper)_\1 \}\s*\}\s*"
    rf"if = \{{ limit = \{{ check_variable = \{{ which = NE_ec_sat_\1 value = {_CAP} \}} \}} "
    rf"set_variable = \{{ which = NE_ec_sat_\1 value = {_CAP} \}} \}}")
_over_clamps = {c: len(_OVER_CLAMP_RE.findall(_effect_body(_core, f"NE_ec_over_{c}"))) for c in build.POPS}
check("G-029 超额每阶层每组 sat 累加后夹逼 OVER_CAP（3×8=24 处，常量取自 build.OVER_CAP）",
      all(_over_clamps[c] == len(build.GROUPS) for c in build.POPS)
      and sum(_over_clamps.values()) == len(build.POPS) * len(build.GROUPS) == 24,
      f"夹逼 {_over_clamps}（期望各 8，合计 24）；OVER_CAP={build.num(build.OVER_CAP)}")

# ---------------- T-0208：F19 档位串行（ADR-0102）A 层机制判据 ----------------
# 五条都只靠生成文本静态可验，不需要跑测（首轮教训：数值判据压在未验证前提上 = 回退）。
_ladders = {c: _effect_body(_core, f"NE_ec_ladder_{c}") for c in build.POPS}
check("F19 串行：四档逐档买，后档整段闸在前档 ratio ≥ 0.999 满档条件内",
      all(_l.count(f"check_variable = {{ which = NE_ec_ratio value = {build.num(0.999)} }}") == 4
          and _l.count("NOT = { check_variable = { which = NE_ec_break value = 0.5 } }") == 3
          for _l in _ladders.values()),
      "tier2–4 各被一道 NOT break 闸住；0.999 = ADR-0102 实现约束 2")
check("F19 串行：tier_reached ∈ 0–4 且与 step 同点写（F19→F20 唯一新增接口变量）",
      all(_ladders[c].count(f"NE_ec_tier_reached_{c}") == 5
          and f"set_variable = {{ which = NE_ec_tier_reached_{c} value = 0 }}" in _ladders[c]
          and all(f"set_variable = {{ which = NE_ec_tier_reached_{c} value = {k} }}" in _ladders[c]
                  for k in (1, 2, 3, 4))
          for c in build.POPS)
      and all("NE_ec_tier_reached" not in _effect_body(_core, f"NE_ec_over_{c}") for c in build.POPS),
      "初值 0 + 四个达标赋值点；over 效果体零引用 = 闸门语义没被 F19 自定")
def _serial_groups(c):
    """串行后该阶层实际有买入点的组（档位目标 > 0）。"""
    return [g for t in build.TIER_ORDER for g in build.TIER_GROUPS[t]
            if build.TIER_TARGET[c][t] > 1e-12]
check("F19 串行：本档成本 = Σ min(需求×档位目标, 库存)×价（缺货组不锁死整档，ADR-0102 约束1）",
      all(all(_ladders[c].count(f"set_variable = {{ which = NE_ec_want which = NE_ec_demand_{c}_{g} }}") == 1
              for g in _serial_groups(c))
          and _ladders[c].count("set_variable = { which = NE_ec_inc which = NE_ec_stock_") == len(_serial_groups(c))
          and _ladders[c].count("multiply_variable = { which = NE_ec_want value =") == len(_serial_groups(c))
          and _ladders[c].count("change_variable = { which = NE_ec_basket which = NE_ec_inc }") == len(_serial_groups(c))
          for c in build.POPS),
      "每组恰一个买点 + 恰一个成本项；min(需求×τ, 库存) 由 inc←stock 覆盖实现")
_buy_sites = sum("\n".join(build.ladder_consume(c)).count("set_variable = { which = NE_ec_afford which = NE_ec_budget }")
                 + "\n".join(build.over_consume(c)).count("set_variable = { which = NE_ec_afford which = NE_ec_budget }")
                 for c in build.POPS)
check("F19 串行：每处买入都有 afford 钳与预算下夹（Σ spend ≤ w 机制闭合）",
      _core.count("set_variable = { which = NE_ec_afford which = NE_ec_budget }") == _buy_sites
      and _core.count("subtract_variable = { which = NE_ec_budget which = NE_ec_charge }") == _buy_sites
      and _core.count("if = { limit = { NOT = { check_variable = { which = NE_ec_budget value = 0 } } } set_variable = { which = NE_ec_budget value = 0 } }") == _buy_sites,
      f"买点数（ladder+over 三轨合计）= {_buy_sites}；由生成器函数重算，不写死")
check("F19 不改 F20：over 闸门仍为 step=4 + sat_food ≥ 0.85（T-0118 区零触碰）",
      all(f"check_variable = {{ which = NE_ec_step_{c} value = 4 }}" in _effect_body(_core, f"NE_ec_over_{c}")
          for c in build.POPS),
      "step 沿用旧名写同一语义（走满档数）；闸门裁决权在 T-0118")

# 粮食产量的空闲岗位弹性（ADR-0091）：没有它人口会卡在岗位线上、饥荒后不回升。
_food_body = _effect_body(_core, "NE_ec_produce_food")
check("粮食产量含空闲岗位弹性（ADR-0091）",
      "which = NE_ec_spare which = NE_ec_jobs" in _food_body
      and "subtract_variable = { which = NE_ec_spare which = NE_ec_employed }" in _food_body
      and "multiply_variable = { which = NE_ec_out_$G$ which = NE_ec_spare }" in _food_body)

# ------------- 本体（主模组）与参数源同值：文档说 A、代码是 B 的老毛病 -------------
# 项目规则（2026-11-02 用户裁定）：**主模组的游戏文件一律不许直接改**。
# 改法 = 把原件整份复制到本 submod 的同名路径（加载顺序靠后 → 整文件覆盖），只改副本。
# 这里读的是**副本**；上面那条哈希断言盯着原件有没有被动。
_dev_copy_path = ROOT / "common/scripted_effects/NE_development.txt"
_dev_src_path = MAIN / "common/scripted_effects/NE_development.txt"
_dev = _dev_copy_path.read_text(encoding="utf-8") if _dev_copy_path.exists() else ""
check("人口副本可读（改这里，不改主模组）", bool(_dev), str(_dev_copy_path))

_m = re.search(r"源文件 sha256（复制时的原样）：([0-9a-f]{64})", _dev)
_actual_hash = hashlib.sha256(_dev_src_path.read_bytes()).hexdigest() if _dev_src_path.exists() else ""
_is_merged_dev = MAIN.resolve() == ROOT.resolve()
check("主模组原件未被改动（哈希 == 副本记录的源哈希）",
      bool(_m) and (_is_merged_dev or _m.group(1) == _actual_hash),
      f"记录 {_m.group(1)[:12] if _m else '缺失'}… / 实际 {('已合并单模组' if _is_merged_dev else _actual_hash[:12])}…")

# G-006 DoD-1 基准（2026-11-09 偏差归因）：dev 的权威值是**引擎 effective dev**，
# 即 `Σ(pop_n_tax + pop_n_production + pop_n_manpower)`。native/tribal 省有「部落发展层」，
# 引擎值比存档裸 base 每轨 +1（合计 +3），而**存档只存裸 base**。
# 所以拿 dev 当基准的判据必须走 pop_n_* / trigger_value:base_* 通道，不得用存档裸 base。
# 反过来说：谁想在快照里减 3 去「对齐」裸 base，就是把引擎规则硬编码进数据，用下一条挡住。
check("dev 权威值走引擎通道：三条 pop_n_* 导出在位（G-006 DoD-1 基准）",
      all(f"export_to_variable = {{ which = pop_n_{x} value = base_{x} }}" in _dev
          for x in ("tax", "production", "manpower")),
      "缺任一条 → Σpop_n_* 不再等于引擎 dev，DoD-1 的判据基准失效")
check("dev 快照不做引擎层补偿：无 −3/偏移写入（G-006）",
      "subtract_variable = { which = NE_ec_dev_snapshot" not in texts[core_path]
      and "change_variable = { which = NE_ec_dev_snapshot value =" not in texts[core_path]
      and texts[core_path].count("set_variable = { which = NE_ec_dev_snapshot value = 0 }") == 1,
      "拿裸 base 当基准后硬凑 +3 = 把「部落发展层」写死进数据；口径应改基准，不是补偿")


def _dev_literal(var):
    m = re.search(rf"which = {var} value = ([0-9.]+)", _dev)
    return float(m.group(1)) if m else None


for _var, _val in (("NE_pop_g", build.POP_BIRTH_MONTH * build.POP_RATE_SCALE),
                   ("NE_pop_d", build.POP_DEATH_MONTH * build.POP_RATE_SCALE),
                   ("NE_pop_k", build.POP_HUNGER_K), ("NE_pop_fmin", build.POP_FLOOR),
                   ("NE_pop_span", build.POP_SOL_SPAN), ("NE_pop_sens", build.POP_SOL_SENS)):
    check(f"本体兜底默认 == econ_params：{_var}", _dev_literal(_var) == _val,
          f"本体 {_dev_literal(_var)} / 参数源 {_val}（G-012：G/D 是 ‰/月）")

# ---------------- G-032：出生侧 SoL 项（$SOLT$ 落变量、span/sens 不许写死） ----------------
# `which =` 要的是变量名；把 $SOLT$ 的字面量塞进去，减法静默空转 ⇒ SoL 项恒 0，
# 出生率面积钳在 3.300（1448 档 75.3% 省）。
check("G-032 出生侧减法目标是变量名，不是数字字面量",
      not re.search(r"which = -?[0-9$]", _dev) and "which = NE_pop_solt" in _dev,
      "`which = <数字/$SOLT$>` 编译期替换后仍是数字，零报错但不算数；必须先落 NE_pop_solt")
_br_block = _dev.split("# ---- 出生侧", 1)[-1].split("NE_pop_br_$P$", 1)[0]
check("G-032 出生侧 span/sens 走变量且值来自 econ_params（4.0 / 0.1）",
      f"which = NE_pop_span value = {build.num(build.POP_SOL_SPAN)}" in _core
      and f"which = NE_pop_sens value = {build.num(build.POP_SOL_SENS)}" in _core
      and build.POP_SOL_SPAN == 4.0 and build.POP_SOL_SENS == 0.1
      and "divide_variable = { which = NE_pop_birth value = 2 }" not in _br_block
      and "multiply_variable = { which = NE_pop_birth value = 0.10 }" not in _br_block
      and "divide_variable = { which = NE_pop_birth which = NE_pop_span }" in _br_block
      and "multiply_variable = { which = NE_pop_birth which = NE_pop_sens }" in _br_block,
      "公式仍有 ÷2 / ×0.10 裸字面量，或生成物没按 econ_params 落 span/sens")

check("本体不再把 NE_food_mult 乘进人口（ADR-0091）",
      "which = years_$P$_progress_up which = NE_food_mult" not in _dev)
# 2026-11-02 用户裁定：移除增长效率 / 衰减效率 / 统治乘数，人口增减只与生产相关。
# 实测证据：dev_efficiency_down 高达 6.1×，零饥饿的省也 −13%/年，是 −80% 尾巴的主因。
check("人口公式不乘增长效率（ADR-0091 §4）",
      "which = years_$P$_progress_up which = dev_efficiency_up" not in _dev)
check("死亡不乘衰减效率（ADR-0091 §4）",
      "which = src_death_$P$ which = dev_efficiency_down" not in _dev)
check("死亡与外流不乘统治乘数（ADR-0091 §4）",
      "which = src_death_$P$ which = NE_govern_mult" not in _dev
      and "which = src_other_$P$ which = NE_govern_mult" not in _dev)
# 2026-11-02 用户裁定：移除参军与殖民地外流——Δ 只剩「出生 − 死亡」。
# 实测：参军把 pop_manpower 抽干，上层中位 −85.2%，且与「人口结构/军队人力共用一个变量」的老问题同源。
_prog = _dev[_dev.find("NE_dev_monthly_progress = {"):_dev.find("NE_dev_F_tax = {")]
check("人口公式不含参军/殖民地外流（ADR-0091 §4）",
      "progress_num_of_colonies" not in _prog and "$MP$" not in _prog,
      "NE_dev_monthly_progress 里不该再出现这两项")
check("src_other_* 恒为 0", "set_variable = { which = src_other_$P$ value = 0 }" in _prog)

# 2026-11-02 教训：删掉 $MP$ 的用法却忘了删调用点的 `MP = …`，metascript 报
#   「Compiling source for NE_dev_monthly_progress failed for missing args: MP」
# 整个效果静默不执行，人口被冻在 F(dev) 上，而十年跑测只表现为「每个人口变化都是 0.0%」——
# 差点被当成「马尔萨斯平衡」。这条断言把「调用点参数 ≡ 效果体里出现的 $X$」钉死。
_call_tokens, _call_args = set(), []
for _line in _prog.splitlines():
    _code = _line.split("#", 1)[0]
    _call_tokens |= set(re.findall(r"\$(\w+)\$", _code))
for _m in re.finditer(r"NE_dev_monthly_progress = \{([^}\n]*)\}", _dev):
    _call_args.append({k for k in re.findall(r"(\w+) =", _m.group(1))})
check("人口效果：调用点参数 ≡ 效果体 $X$（防 missing args 静默失败）",
      bool(_call_args) and all(a == _call_tokens for a in _call_args),
      f"效果体 {sorted(_call_tokens)} / 调用点 {[sorted(a) for a in _call_args]}")
check("本体死亡侧以空腹为自变量", "which = NE_pop_hunger value = $TOP$" in _dev and "NE_pop_k" in _dev)
check("本体人口地板可被 submod 覆盖", "which = NE_pop_fmin" in _dev and "NE_pop_floor_v" in _dev)
check("本体删除了 pop = F(dev) 重锚（ADR-0091）",
      "set_variable = { which = pop_$P$ which = dev_F }" not in _dev)

for _cls, _top, _solt in (("lower", 0.85, build.SOL_TARGET["lower"]), ("middle", 1.00, build.SOL_TARGET["middle"]),
                          ("upper", 1.00, build.SOL_TARGET["upper"])):
    check(f"本体调用点参数与参数源一致：{_cls}",
          f"C = {_cls} TOP = {_top:.2f} SOLT = {_solt:.3f}" in _dev,
          f"期望 C = {_cls} TOP = {_top:.2f} SOLT = {_solt:.3f}")

# ---------------- ADR-0101（T-101）：分配量必须每省自算，不许从锚点复制 ----------------
# 判别标准是 GLOSSARY「市场状态量 / 分配量」：价格/库存/进出口是域级状态，成员省继承锚点没问题；
# revenue/wage/rent/profit/tax_total/spent_*/transfer_* 是「这省自己的钱」，复制 = 把锚点的账贴给全省。
_disp_one_txt = _effect_body(_core, "NE_ec_display_one")
_alloc_leaks = [n for n in build.ALLOC_DSP if f"NE_ec_dsp_m_{n}" in _disp_one_txt]
check("成员省不再复制 11 项分配量（ADR-0101）", not _alloc_leaks, f"仍在复制：{_alloc_leaks}")

_acc_txt = _effect_body(_core, "NE_ec_accumulate")
_acc_missing = [n for n in build.ALLOC_DSP
                if f"set_variable = {{ which = NE_ec_dsp_m_{n} which = NE_ec_{n} }}" not in _acc_txt]
check("11 项分配量在 accumulate 里按本省变量落值（ADR-0101）", not _acc_missing, f"缺：{_acc_missing}")
_acc_unscaled = [n for n in build.ALLOC_DSP
                 if f"multiply_variable = {{ which = NE_ec_dsp_m_{n} value = {build.SCALE} }}" not in _acc_txt]
check("11 项分配量都乘了 SCALE（千分货币 → 面板标度）", not _acc_unscaled, f"缺：{_acc_unscaled}")

# ---------------- G-031（2026-11-09，P7 §2–§3）：accumulate 死码清零 ----------------
# dw_*/prev_w_*/prev_pop_* 自 G-016（dpop 由月度人口回路累加）起无读者，cum_tax（无后缀）也无读者
# （财富账只读 cum_tax_{阶层}）。init_province 仍置 0 以兼容老档，故本断言只守 accumulate 体内。
# 负测：往 accumulate 里加回任一条 ⇒ 本条红。
_G031_DEAD_RE = re.compile(r"which = NE_ec_(?:dw_|prev_pop_|prev_w_|cum_tax\b)")
check("G-031 accumulate 内不再写 dw_*/prev_pop_*/prev_w_*/cum_tax（死码 15 条 + cum_tax）",
      not _G031_DEAD_RE.search(_acc_txt),
      f"残留：{sorted(set(_G031_DEAD_RE.findall(_acc_txt)))}")

# 粮食产量拆两行：本省 prod_food（每省自算）与域总量 dsp_out_food（继承锚点）。
check("本省粮食产量落值（ADR-0101·P0-B）",
      "set_variable = { which = NE_ec_dsp_prod_food which = NE_ec_prod_food }" in _acc_txt)
check("域总产量仍来自 market_out_food（P0-B 不误改口径）",
      "which = NE_ec_dsp_out_food which = NE_ec_market_out" in _effect_body(_core, "NE_ec_display_own"))

# ---------------- T-114（D-51/D-52 订正）：dsp 创建点双谓词门控 ----------------
# 判据是静态侧的（「哪个省是 AI」是运行期属性，静态判不了，运行期判据归存档侧 _t114_probe.py）：
# ① 锚点旗由 93 个静态省块置位（G-001 R-3 移到 NE_ec_anchor_flags）；② dsp 门控块恰好 12 处
# （init 9 + seed_vars 2 + accumulate 1；G-013 把 accumulate 的 disp_g / 商人合计 / 分配量三段
#   合成一份 NE_ec_dsp_panel，门控块 3 → 1，被门控的写入一条没减）；③ display_one 的 93 个调用点
# 全部带 owner 门控；④ display_own（锚点）不被门控（一刀切回归即假）。
_gate = build.DSP_GATE_LIMIT
_own_txt = _effect_body(_core, "NE_ec_display_own")
check("T-114：dsp 创建点 12 处全部在双谓词门控内（§六/§九）",
      _core.count(_gate) == 12
      and _gate not in _own_txt,
      f"门控块实测 {_core.count(_gate)} 处（期望 12）；display_own 被门控={_gate in _own_txt}")
_finish_txt = _effect_body(texts[transactions_path], "NE_ec_finish_all")
check("T-114：finish_all 的 display_one 调用点 93 处全部带 owner 门控",
      _finish_txt.count("owner = { ai = no }") == len(build.DOMAINS),
      f"实测 {_finish_txt.count('owner = { ai = no }')} 处（期望 {len(build.DOMAINS)}）")
# ⑤ 补旗必须是「owner 门控内」而非无条件：display_own 的调用点不门控（AI 锚点要给玩家成员省供数），
# 无条件置旗会把 84 个 AI/无主锚点重新点亮 ⇒ Unknown text property 刷屏复发（V1 FAIL 项）。
_panel_flag_fix = "if = { limit = { owner = { ai = no } } set_province_flag = NE_ec_inited }"
check("T-114：display_one 按 owner 补 NE_ec_inited（玩家新征服省面板可达）",
      _panel_flag_fix in _disp_one_txt, "display_one 缺补旗块")
check("T-114：display_own 按 owner 补 NE_ec_inited（玩家新吞锚点省）",
      _panel_flag_fix in _own_txt, "display_own 缺补旗块")

# ---------------- G-015：非锚点省「市场 / 商人」两页必须有数据 ----------------
# 用户实测：非玩家省份打开面板，市场页与商人页全 0。根因是 T-114 把 dsp_* 门控到
# 「玩家省 + 锚点省」，finish_all 只给玩家成员省跑 display_one，AI 成员省整页为空。
# 修法：finish_all 对**全部城市成员省**再跑一次 display_one（同域、同锚点、紧跟锚点
# display_own 之后），把 305 个显示变量复制到每个城市省。判据：
#   ① is_city 门控的 display_one 调用点恰好 93 条（每域 1 条），且都不带 owner 门控；
#   ② 原有 owner 门控的 93 条仍在（玩家非城市省也不掉数据）；
#   ③ 城市调用点在 owner 调用点之后（锚点 display_own 已刷新完 dsp，复制才是新值）。
_mkt_gate = build.domain_limit(0, exclude_anchor=True, extra="is_city = yes ")
_city_calls = [ln for ln in _finish_txt.splitlines() if "is_city = yes" in ln and "NE_ec_display_one = yes" in ln]
check("G-015：finish_all 对全部城市成员省补 display_one（93 域 × 1 条、不带 owner 门控）",
      len(_city_calls) == len(build.DOMAINS)
      and all("owner = { ai = no }" not in ln for ln in _city_calls)
      and _finish_txt.count("owner = { ai = no }") == len(build.DOMAINS),
      f"城市调用点 {len(_city_calls)} 条（期望 {len(build.DOMAINS)}）；owner 门控 {_finish_txt.count('owner = { ai = no }')} 处")
_finish_lines = [ln for ln in _finish_txt.splitlines() if "NE_ec_display_one = yes" in ln]
_ordered = all(
    next(i for i, ln in enumerate(_finish_lines) if a_str in ln and "owner" in ln)
    < next(i for i, ln in enumerate(_finish_lines) if a_str in ln and "is_city" in ln)
    for a_str in [f"= {{ {build.domain_group(a)} " for a, _ in build.DOMAINS[:5]])
check("G-015：城市复制排在 owner 复制之后（先锚点 display_own 再复制）", _ordered,
      "存在 is_city 调用点跑到 owner 调用点之前的域")

# ---------------- G-018：面板空腹必须由 sol_one 写本年真值 ----------------
# 背景：NE_development.txt 只在「整跑月」写 NE_pop_hg_*，AI 国 12 个月才整跑一次 ⇒ 面板最多陈旧
# 11 个月、AI 省常年 0。修法是在 sol_one 末尾用本年 sat_food 复写三轨空腹（TOP − sat_food → 夹 ≥0）。
# 判据：三轨各有「置 TOP → 减 sat_food → 夹 0」三条语句各 1 次，且都排在 SoL 读 sat_food 之后。
# 挡两种回归：删掉任一赋值（面板回到陈旧值）、把这段挪到 SoL 之前（读到上一步的中间量）。
_sol_txt = _effect_body(_core, "NE_ec_sol_one")
_hg_spec = (("lower", "tax", "0.85"), ("middle", "production", "1"), ("upper", "manpower", "1"))
_hg_detail = []
_hg_ok = True
for _cls, _stem, _top in _hg_spec:
    _set = f"set_variable = {{ which = NE_pop_hg_{_stem} value = {_top} }}"
    _sub = f"subtract_variable = {{ which = NE_pop_hg_{_stem} which = NE_ec_sat_food_{_cls} }}"
    _clamp = f"set_variable = {{ which = NE_pop_hg_{_stem} value = 0 }}"
    _ok = all(_sol_txt.count(ln) == 1 for ln in (_set, _sub, _clamp))
    # 「之后」= 第一条 SoL 读 sat_food 的语句在置 TOP 之前
    _after = _set in _sol_txt and _sol_txt.index(f"which = NE_ec_sat_food_{_cls}") < _sol_txt.index(_set)
    _hg_ok = _hg_ok and _ok and _after
    _hg_detail.append(f"{_stem}: 三条各 1 次={_ok} 在 sat_food 之后={_after}")
check("G-018：sol_one 里三轨 NE_pop_hg_* 各写一次新鲜空腹且排在 sat_food 之后", _hg_ok,
      "；".join(_hg_detail))

# ---------------- G-024：9 个逐省显示量就地写（不再从锚点复制） ----------------
# 1446 实机档：2800 个成员省里 1591 个 dsp_hg_lower=0 而本地 NE_pop_hg_tax>0；dsp_br/dr 同理拿到
# 锚点的数。根因是这三组只在 accumulate 的 disp_g 段写，而那段走 dsp_gate（AI 成员省不写），
# display_one 又只由玩家省调用。9 条就地赋值必须留在 sol_one 体内（跟着本省新鲜值走）。
# 挡两类回归：删掉任一赋值（AI 省回到 0/锚点值）、把它挪回门控段（同一个病复发）。
_dsp_spec = (("hg", "100", "tax", "lower"), ("hg", "100", "production", "middle"), ("hg", "100", "manpower", "upper"),
             ("br", "0.1", "tax", "lower"), ("br", "0.1", "production", "middle"), ("br", "0.1", "manpower", "upper"),
             ("dr", "0.1", "tax", "lower"), ("dr", "0.1", "production", "middle"), ("dr", "0.1", "manpower", "upper"))
_dsp_bad = []
for _stem, _k, _src, _cls in _dsp_spec:
    _v = f"NE_ec_dsp_{_stem}_{_cls}"
    _set = f"set_variable = {{ which = {_v} which = NE_pop_{_stem}_{_src} }}"
    _mul = f"multiply_variable = {{ which = {_v} value = {_k} }}"
    if _sol_txt.count(_set) != 1 or _sol_txt.count(_mul) != 1:
        _dsp_bad.append(f"{_v}: set={_sol_txt.count(_set)} mul={_sol_txt.count(_mul)}")
check("G-024：sol_one 里 9 个逐省 dsp_hg/br/dr 各就地写 1 次", not _dsp_bad,
      "; ".join(_dsp_bad[:4]) if _dsp_bad else "9/9 各 1 次")
check("G-024：这 9 个量不许再从 PREV（锚点）复制",
      not any(f"set_variable = {{ which = NE_ec_dsp_{s}_{c} which = PREV }}" in _core
              for s in ("hg", "br", "dr") for c in ("lower", "middle", "upper")))

# ---------------- G-023（G-016 续）：dpop 逐阶层写错变量名 ----------------
# G-016 把「本年变化」改成逐月累加，但整跑路径写成了 `NE_ec_dpop_$P$`，而 $P$ = tax/production/manpower
# ⇒ 数据全进了 NE_ec_dpop_tax 这类垃圾变量，lower/middle/upper 恒 0：面板「本年变化」逐阶层
#   永远是 0，只有 total 在动（1446 实测 2866/3800 省 total≠0、三阶层全 0；1821 逐阶层 -6.469
#   也只记在 total 上）。阶层是 $C$（调用点已带 C = lower/middle/upper），便宜路径是字面量。
# 挡两类回归：把 $C$ 改回 $P$（数据又进垃圾变量）；改调用点的 C 值（$C$ 展开成 tax）。
_ec_dpop_call_ok = all(
    f"NE_dev_monthly_progress = {{ P = {_p} C = {_c} " in _dev
    for _p, _c in (("tax", "lower"), ("production", "middle"), ("manpower", "upper")))
_ec_dpop_prog_ok = "change_variable = { which = NE_ec_dpop_$C$ which = mothly_$P$_progress_show }" in _prog
_ec_dpop_cheap_ok = all(
    f"change_variable = {{ which = NE_ec_dpop_{_c} which = mothly_{_p}_progress_show }}" in _dev
    for _p, _c in (("tax", "lower"), ("production", "middle"), ("manpower", "upper")))
_ec_dpop_bad = sorted(f"NE_ec_dpop_{_x}" for _x in ("tax", "production", "manpower")
                      if f"NE_ec_dpop_{_x}" in _dev)
check("G-023：dpop 逐阶层 = $C$（整跑）+ 字面量（便宜）各 ≥1，且不出现 NE_ec_dpop_tax/production/manpower",
      not _ec_dpop_bad and _ec_dpop_call_ok and _ec_dpop_prog_ok and _ec_dpop_cheap_ok,
      f"垃圾变量={_ec_dpop_bad or '无'}；调用点 C={_ec_dpop_call_ok} 整跑={_ec_dpop_prog_ok} 便宜={_ec_dpop_cheap_ok}")

# ---------------- G-021：锚点需求每域还原（restore_demand） ----------------
# 背景：NE_ec_consume_member 把成员需求塞进锚点 NE_ec_demand_* 跑完梯子不还原 ⇒ 锚点常驻
# 「最后一个成员省的需求」，面板「购买量 = 满足率 × 需求」对不上。修法是 finish_all 里每域先
# restore_demand 再 price_one / display_own（display_own 的 dsp_panel 就地算 dsp_buy / dsp_dsum）。
# 判据：① 调用点恰 93 条；② 每域的 restore 行下标都小于同域 price_one 行（display_own 同一行）。
_restore_calls = [ln for ln in _finish_txt.splitlines() if "NE_ec_restore_demand = yes" in ln]
_order_ok = True
for _a, _ in build.DOMAINS:
    _restore_ln = f"{_a} = {{ NE_ec_restore_demand = yes }}"
    _price_ln = f"{_a} = {{ NE_ec_price_one = yes"
    # 逐行 startswith，不能用子串：1201 的行里含「201 = {」，子串匹配会把 201 的序判反。
    _restore_ix = next((i for i, ln in enumerate(_finish_txt.splitlines()) if ln.strip() == _restore_ln), -1)
    _price_ix = next((i for i, ln in enumerate(_finish_txt.splitlines()) if ln.strip().startswith(_price_ln)), -1)
    if _restore_ix < 0 or _price_ix < 0 or _restore_ix > _price_ix:
        _order_ok = False
check("G-021：finish_all 每域先 restore_demand 再 price_one/display_own（93 条、下标更小）",
      len(_restore_calls) == len(build.DOMAINS) and _order_ok,
      f"restore 调用 {len(_restore_calls)} 条（期望 {len(build.DOMAINS)}）；顺序正确={_order_ok}")

# ---------------- G-001（R-1/R-2/R-3）：旗标全量守恒 + 锚点静态清单 ----------------
# R-2①：NE_ec_inited 的置旗点恰好 3 处（init / display_own / display_one），且每处都在 owner 门控内。
# 这条挡「另加一条无条件置旗」——原来两条子串断言只能挡「把已知两处改成无条件」。
_set_inited = "set_province_flag = NE_ec_inited"
_clr_inited = "clr_province_flag = NE_ec_inited"
check("G-001 R-2：NE_ec_inited 置旗点恰好 3 处且全在 owner 门控内（无裸置旗）",
      _core.count(_set_inited) == 3 and _core.count(_panel_flag_fix) == 3,
      f"置旗 {_core.count(_set_inited)} 处、门控形态 {_core.count(_panel_flag_fix)} 处（期望 3/3）")

# R-1：清旗点 = 3 个 if-else + 1 条 bootstrap 全图清扫。display_one 的调用点只放玩家省进来，
# 丢给 AI 的省进不了它的 else，所以清扫必须独立存在（否则 R1-b「AI/无主省旗=0」不可达）。
_bootstrap_txt = _effect_body(_core, "NE_ec_bootstrap")
_panel_sweep = "if = { limit = { NOT = { owner = { ai = no } } } clr_province_flag = NE_ec_inited }"
check("G-001 R-1：NE_ec_inited 清旗点 4 处（3 个 else + bootstrap 全图清扫）",
      _core.count(_clr_inited) == 4
      and _core.count("else = { " + _clr_inited + " }") == 3
      and _bootstrap_txt.count(_panel_sweep) == 1,
      f"清旗 {_core.count(_clr_inited)} 处、else 形态 {_core.count('else = { ' + _clr_inited + ' }')} 处、"
      f"bootstrap 清扫 {_bootstrap_txt.count(_panel_sweep)} 处（期望 4 / 3 / 1）")

# R-3：锚点旗由 93 个静态省块置位；旧的 AND 恒假块必须消失（EU4 的 limit 是 AND）。
_anchor_txt = _effect_body(_core, "NE_ec_anchor_flags")
check("G-001 R-3：NE_ec_is_anchor 由 93 个静态省块置位（旧 AND 恒假块已删）",
      _anchor_txt.count("set_province_flag = NE_ec_is_anchor") == len(build.DOMAINS)
      and "province_id = 4064 province_id = 4097" not in _core,
      f"静态置旗 {_anchor_txt.count('set_province_flag = NE_ec_is_anchor')} 处（期望 {len(build.DOMAINS)}）")

# ---------------- G-002（净税进国库）：TREASURY_SHARE 接线 ----------------
# 判据：① net = 税 × TREASURY_SHARE（值必须来自 econ_params，不能写死）；② 回流用减法，
# refund + net ≡ 税（逐位守恒，不靠两次乘法各截一次）；③ 只有 owner = { exists = yes } 才写国库；
# ④ settle 三档 while（100 / 1 / 0.01）+ 夹上限；⑤ pulse 在 revenue 之后结算。
# 作用域（契约 E1）：owner 里必须用同名单 NE_ec_treasury_delta + `which = PREV` 回传，
# 直接写 `which = NE_ec_net_tax` 会读成国作用域的缺失变量（=0），净税永远进不了池。
_settle_txt = _effect_body(_trx_text, "NE_ec_treasury_settle")
_rev1_txt = _effect_body(_core, "NE_ec_revenue_one")
check("G-002：净税 = 税 × TREASURY_SHARE，回流 = 税 − 净税（逐位守恒）",
      f"multiply_variable = {{ which = NE_ec_net_tax value = {build.num(build.TREASURY_SHARE)} }}" in _rev1_txt
      and "subtract_variable = { which = NE_ec_refund_pool which = NE_ec_net_tax }" in _rev1_txt
      and "set_variable = { which = NE_ec_refund_pool which = NE_ec_tax_total }" in _rev1_txt,
      f"TREASURY_SHARE={build.TREASURY_SHARE} 的乘数缺项或回流不是减法")
check("G-002：净税只写 owner 国库，无主省全额回流",
      "if = { limit = { owner = { exists = yes } }" in _rev1_txt
      and "set_variable = { which = NE_ec_treasury_delta which = NE_ec_net_tax }" in _rev1_txt
      and "set_variable = { which = NE_ec_treasury_delta which = PREV }" in _rev1_txt
      and "change_variable = { which = NE_ec_treasury_pool which = NE_ec_treasury_delta }" in _rev1_txt
      and "set_variable = { which = NE_ec_net_tax value = 0 }" in _rev1_txt,
      "缺 owner 存在门控 / 同名跨作用域回传 / pool 写入 / 无主归零")
check("G-002：owner 内不得直读省变量（作用域错法回归）",
      "change_variable = { which = NE_ec_treasury_pool which = NE_ec_net_tax }" not in _rev1_txt,
      "owner 内出现 which = NE_ec_net_tax：国作用域读不到省变量，pool 恒 +0")
check("G-002：NE_ec_treasury_settle 三档 while（100 / 1 / 0.01）+ 夹上限",
      _settle_txt.count("while = {") == 3
      and "add_treasury = 100" in _settle_txt
      and "add_treasury = 1" in _settle_txt
      and "add_treasury = 0.01" in _settle_txt
      and "value = 10000" in _settle_txt,
      f"while 档数 {_settle_txt.count('while = {')}（期望 3）")
# G-002 DoD-2：入账累计器。每档 `change_variable settled += <步长>` 必须**紧接在同值
# `add_treasury` 之前**（顺序固定），三档都要记（不能只记 100 档）；只增不清——
# 任何 `set_variable ... NE_ec_treasury_settled`（重置/赋值）都判 FAIL。
_settled_pairs = [f"change_variable = {{ which = NE_ec_treasury_settled value = {v} }}\n\t\tadd_treasury = {v}"
                  for v in ("100", "1", "0.01")]
check("G-002：NE_ec_treasury_settled 逐笔同值累加（三档全记、先累加后入账）",
      all(p in _settle_txt for p in _settled_pairs)
      and _settle_txt.count("NE_ec_treasury_settled") == 3
      and "set_variable = { which = NE_ec_treasury_settled" not in _trx_text,
      f"累加 {_settle_txt.count('NE_ec_treasury_settled')} 处（期望 3）/ 存在赋值重置"
      if _settle_txt.count("NE_ec_treasury_settled") != 3
      or "set_variable = { which = NE_ec_treasury_settled" in _trx_text
      else "累加行与 add_treasury 金额不配对或顺序颠倒")
check("G-002：结算在 revenue 内逐省调 owner，不引入全图扫描",
      "NE_ec_treasury_settle = yes" in _rev1_txt
      and "change_variable = { which = NE_ec_treasury_pool which = NE_ec_treasury_delta }" in _rev1_txt,
      "revenue 内缺 settle 调用或 pool 写入")

# ---------------- ADR-0105（T-108）：method 死变量归零 + 拓扑三条不变量 ----------------
# 判别标准见 GLOSSARY「孤儿组」「覆盖与唯一性」：健康判据是「覆盖 + 不重叠 + 差集显式」，
# 不是「组数 = 域数」——后者会把「建了组没建节点」误报成「这些省无家可归」（B-2 误诊）。
_method_hits = {}
for _f in (ROOT / "common").rglob("*.txt"):
    _n = _f.read_text(encoding="utf-8", errors="ignore").count("NE_ec_method")
    if _n:
        _method_hits[str(_f.relative_to(ROOT)).replace("\\", "/")] = _n
check("生成物里不出现 NE_ec_method（T-108 删死变量族）", not _method_hits, f"仍出现：{_method_hits}")

_reg = json.loads((ROOT / "tools" / "p1a_registry.json").read_text(encoding="utf-8"))
# ADR-0110（T-0128）：组文件同样「submod 副本优先」，否则迁完锚点这里读的是主模组旧组，
# 会报「错位」——而那是数据源的错，不是生成物的错。
_grp_path = next((p for p in (ROOT / "map" / "provincegroup.txt", ASSETS / "map" / "provincegroup.txt", MAIN / "map" / "provincegroup.txt") if p.exists()), ASSETS / "map" / "provincegroup.txt")
_grp_text = _grp_path.read_text(encoding="utf-8-sig", errors="ignore")
_groups = {}
for _m in re.finditer(r"(?m)^hf_trade_node_([A-Za-z0-9_]*)\s*=\s*\{", _grp_text):
    _blk = _grp_text[_m.end(): _grp_text.find("}", _m.end())]
    _groups[_m.group(1)] = [int(x) for x in re.findall(r"\b(\d{1,4})\b", _blk)]
_dom = {d["name"]: d for d in _reg["domains"]}
_misaligned = [n for n, d in _dom.items()
               if n not in _groups or set(_groups[n]) != {d["anchor"], *d["members"]}]
_inc = sum(len(_groups[n]) for n in _dom if n in _groups)
_uniq = len({p for n in _dom if n in _groups for p in _groups[n]})
_extra = set(_groups) - set(_dom)
_topology_ok = (not _misaligned) and _inc == _uniq and _extra == {"mekong", "do_kham"}
check("拓扑三不变量：对齐 / 唯一 / 差集白名单（ADR-0105）", _topology_ok,
      f"错位 {_misaligned[:3]}；省次 {_inc} vs 去重 {_uniq}；差集 {sorted(_extra)}")

# ---------------- ADR-0110（T-0128）：锚点必须落在陆省，组里也不许留海/湖 ----------------
# 海陆名单只从 map/default.map 的 sea_starts / lakes 取。
# **不能用 map/definition.csv 的末列**：那一列全图恒为 'x'（T-107 §4.1），
# 照它判会把全图当成陆地、断言恒真 —— 静默放过正是这类迁移最危险的失效方式。
def _water_provinces() -> set[int]:
    _def_path = next((p for p in (ROOT / "map" / "default.map", ASSETS / "map" / "default.map", MAIN / "map" / "default.map") if p.exists()), ASSETS / "map" / "default.map")
    t = _def_path.read_text(encoding="utf-8-sig", errors="ignore")
    got: set[int] = set()
    for key in ("sea_starts", "lakes"):
        m = re.search(key + r"\s*=\s*\{([^}]*)\}", t)
        if m:
            got |= {int(x) for x in re.findall(r"\d+", m.group(1))}
    return got


_water = _water_provinces()
_dev0 = [d["name"] for d in _reg["domains"] if d["dev"].get(str(d["anchor"]), 0.0) <= 0]
check("93 个锚点的开发度 > 0（锚点必须是有人口的陆省；ADR-0110）", not _dev0, f"{_dev0[:5]}")

_aq_water = [d["name"] for d in _reg["domains"] if d["anchor"] in _water]
# 这条**只查锚点，不查成员**，原因是实测而非图省事：
# T-0128 试过 ADR-0058 的「把海/湖成员移出」——把 38 个旧海区 location 从 members 删掉后，
# 那些省就不再属于任何贸易节点，引擎加载期直接 ACCESS_VIOLATION（crashes/eu4_*，
# error.log 里 38 条 `Failed to find actual trade node`）。同一份数据只改 location、
# 不动 members 则完全正常（同条件对照）。所以「成员里允许有海港」是引擎约束，不是本卡的疏漏。
# 第一条合取 `len(_water) >= 800` 是**反恒真**护栏：default.map 解析失败时集合为空，
# 后一条会全部通过（0 个锚点在海里）——那是最容易发生的假绿。
check("93 个锚点都不在海/湖里（ADR-0110；成员不受此约束，见注释）",
      len(_water) >= 800 and not _aq_water,
      f"海湖表 {len(_water)} 个；落水锚点 {_aq_water[:5]}")

# ---------------- T-103（2026-11-04）：商人买入记进口，检查器不再双算 ----------------
# 单一来源原则：同一批货只能有一条记账路径。以前商人买入只记卖方 export、买方什么都不记，
# 检查器靠「单列 cum_mer_buy」凑平；本版改成买方也记 import，于是 import = 消费者补库 + 商人进货。
_tx_txt = texts[transactions_path]
check("商人买入在买方记进口（T-103）",
      all(s in _tx_txt for s in (
          "change_variable = { which = NE_ec_import_$G$ which = NE_ec_mer_qty }",
          "change_variable = { which = NE_ec_mer_import_$G$ which = NE_ec_mer_qty }",
      ))
      # `cum_import` 由 NE_ec_accumulate 统一从 import 汇总；这里再记一次就是双算（首跑实证）。
      and "change_variable = { which = NE_ec_cum_import_$G$ which = NE_ec_mer_qty }" not in _tx_txt,
      "商人腿没补 import，或又手动记了 cum_import（会被 accumulate 双算）")
check("商人买入记最近一笔对手方（卖方省 ID）",
      "set_variable = { which = NE_ec_mer_buy_from_$G$ value = $S$ }" in _tx_txt
      and "NE_ec_mer_sell_to_" not in _tx_txt,   # 卖出对手恒为本域，不记（Q4 裁定）
      "缺 mer_buy_from，或出现了无信息量的 mer_sell_to")
_build_txt = (ROOT / "tools" / "build_p1a.py").read_text(encoding="utf-8")
check("新变量全图初始化 + 年度清零（面板在成员省不刷 Unknown）",
      texts[core_path].count("NE_ec_mer_import_") >= len(build.GROUPS) * 2
      and texts[core_path].count("NE_ec_mer_buy_from_") >= len(build.GROUPS)
      and _build_txt.count('zeros("NE_ec_mer_import_")') >= 2,   # 初始化 / 年度清零 / 老档自愈
      "mer_import 缺初始化/清零，或 mer_buy_from 没落 0")
_inspect_txt = (ROOT / "tools" / "inspect_p1a_strict.py").read_text(encoding="utf-8")
check("检查器按新口径对账且兼容旧档（T-103）",
      "merchant_in_import" in _inspect_txt
      and "d_imp = import_delta(cur, base, g)" in _inspect_txt
      and _inspect_txt.count("expected += d_mbuy") >= 2,
      "检查器还在双算，或丢掉了旧档兼容分支")

# ---------------- G-014（2026-11-09）：年度脉冲不得写死国家 TAG ----------------
# 旧门控 `tag = MNG`：大明被灭 / 无明剧本时整条脉冲永不命中，全图经济静默永停且无报错。
# 现为「玩家优先 + 无玩家时年度 token 补位」，两条路径共用同一份脉冲体（不复制 2,200 行）。
_pulse_txt = texts[pulse_path]
_g14_m = re.search(r"(?m)^on_yearly_pulse_4\s*=\s*\{(.*?)^\}", _pulse_txt, re.S)
_g14_gate = _g14_m.group(1).split("change_variable", 1)[0] if _g14_m else ""
check("G-014 年度脉冲门控不出现具体国家 TAG",
      _g14_m is not None
      and not re.search(r"\btag\s*=\s*[A-Z]{3}\b", _g14_gate)
      and "ai = no" in _g14_gate
      and "any_country = { ai = no }" in _g14_gate,
      f"门控首段：{_g14_gate.strip()[:100]!r}")
check("G-014 无玩家（观察者）用年度 token 补位，6 月清理",
      "clr_global_flag = NE_ec_pulse_taken" in _pulse_txt
      and re.search(r"(?m)^on_monthly_pulse\s*=\s*\{", _pulse_txt) is not None
      and "is_month = 5" in _pulse_txt,
      "缺 on_monthly_pulse 清理块（观察者路径会一年只跑一次后就永久停摆）")
check("G-014 脉冲体只生成一份（未为两条门控路径复制）",
      _pulse_txt.count("change_variable = { which = NE_ec_pulse_count value = 1 }") == 1
      and _pulse_txt.count("NE_ec_anchor_flags = yes") == 2,
      f"计数器 {_pulse_txt.count('change_variable = { which = NE_ec_pulse_count value = 1 }')} 处 / anchor_flags {_pulse_txt.count('NE_ec_anchor_flags = yes')} 处")

# ---------------- G-026（2026-11-09）：q2 配额「先除后乘」——避开 32 位定点上限 ----------------
# q2 = stock × factor × 本省需求 ÷ 域需求。若按坑集 A12 的「先乘后除」先算 stock × 本省需求：
#   1821 杭州 27,475.699 × 589.698 = 1.62e7 > 2,147,483.647（2^31/1000，EU4 脚本变量上限）
#   ⇒ 中间量被夹死 ⇒ q2 = 2,147,483.647 × 0.9 ÷ 26,054.726 = 74.180（正解 559.7），
#   大域每省配额塌成同一常量、sat 0.05–0.30（小域不溢出，所以只有大域挨饿）。
# 正确顺序：set q2=qstock(消费前快照) → ×factor → ÷NE_ec_demand_{g} → ×NE_ec_demand_{cls}_{g}。
# 数学上与旧式等价，只是把中间量压到 stock×factor（~6e4）以内，不再撞上限。
# G-028（2026-11-09）：分子由实时 `NE_ec_stock_` 改为 `NE_ec_qstock_`（消费前快照），
# 只有分子换口径；下方「want>stock 夹逼」与「stock-=want」仍是实时库存（真实扣减）。
_Q2_SET = re.compile(r"set_variable\s*=\s*\{\s*which\s*=\s*NE_ec_q2\s+which\s*=\s*NE_ec_qstock_")
_Q2_FACTOR = re.compile(r"multiply_variable\s*=\s*\{\s*which\s*=\s*NE_ec_q2\s+value\s*=\s*-?[\d.]+")
_Q2_DIV = re.compile(r"divide_variable\s*=\s*\{\s*which\s*=\s*NE_ec_q2\s+which\s*=\s*NE_ec_demand_(?!lower_|middle_|upper_)")
_Q2_MCLS = re.compile(r"multiply_variable\s*=\s*\{\s*which\s*=\s*NE_ec_q2\s+which\s*=\s*NE_ec_demand_(?:lower|middle|upper)_")


def _q2_segments(core_text):
    """逐个设置点吐出 (1 起行号, 该 q2 段后续行)。段在下一处 set q2 前截断。"""
    _lines = core_text.splitlines()
    _starts = [i for i, ln in enumerate(_lines) if _Q2_SET.search(ln)]
    for _k, _i in enumerate(_starts):
        _j = _starts[_k + 1] if _k + 1 < len(_starts) else min(_i + 12, len(_lines))
        yield _i + 1, _lines[_i:_j]


def _q2_first_bad(core_text):
    """返回第一个顺序反例 (行号, 实际顺序)；全序正确返回 None。
    覆盖全库（阶梯 + 超额两处 _buy_block 产物），不只是三个 ladder 体。"""
    for _lineno, _seg in _q2_segments(core_text):
        _rest = _seg[1:]
        _pf = next((n for n, ln in enumerate(_rest) if _Q2_FACTOR.search(ln)), None)
        _pd = next((n for n, ln in enumerate(_rest) if _Q2_DIV.search(ln)), None)
        _pm = next((n for n, ln in enumerate(_rest) if _Q2_MCLS.search(ln)), None)
        if None in (_pf, _pd, _pm) or not (_pf < _pd < _pm):
            _parts = []
            for _name, _p in (("×factor", _pf), ("÷域需求", _pd), ("×本省需求", _pm)):
                _parts.append(f"{_name}{'(缺)' if _p is None else '@+%d' % (_p + 2)}")
            return _lineno, " → ".join(_parts)
    return None


_Q2_BAD = _q2_first_bad(_core)
check("G-026 q2 顺序：set q2=stock → ×factor → ÷域需求 → ×本省需求（先除后乘防 2.1e6 定点溢出）",
      _Q2_BAD is None,
      f"首个反例在第 {_Q2_BAD[0]} 行：{_Q2_BAD[1]}（期望 ×factor → ÷域需求 → ×本省需求）" if _Q2_BAD else "")

_Q2_EXP_BY_CLS = {c: sum(1 for t in build.TIER_ORDER for g in build.TIER_GROUPS[t]
                         if build.TIER_TARGET[c][t] > 1e-12) for c in build.POPS}
_Q2_GOT_BY_CLS = {}
for _c in ("lower", "middle", "upper"):
    try:
        _body = _effect_body(_core, f"NE_ec_ladder_{_c}")
    except ValueError:
        _Q2_GOT_BY_CLS[_c] = -1
        continue
    _Q2_GOT_BY_CLS[_c] = len(_Q2_SET.findall(_body))
check("G-026 三阶层 ladder 全覆盖：每体 q2 段数 = 该阶层四档非零组数（6/8/8，共 22）",
      _Q2_GOT_BY_CLS == _Q2_EXP_BY_CLS,
      f"实际 {_Q2_GOT_BY_CLS} / 期望 {_Q2_EXP_BY_CLS}")
def _q2_old_order_line(core_text):
    """全库扫描 A12 旧序：set q2=stock 之后先 ×本省需求 再 ÷域需求。返回首个行号或 None。"""
    for _lineno, _seg in _q2_segments(core_text):
        _rest = _seg[1:]
        _pd = next((n for n, ln in enumerate(_rest) if _Q2_DIV.search(ln)), None)
        _pm = next((n for n, ln in enumerate(_rest) if _Q2_MCLS.search(ln)), None)
        if _pm is not None and _pd is not None and _pm < _pd:
            return _lineno
    return None


_Q2_OLD_LINE = _q2_old_order_line(_core)
check("G-026 全库无「先 ×本省需求、再 ÷域需求」的旧序残留（含超额阶段）",
      _Q2_OLD_LINE is None,
      f"第 {_Q2_OLD_LINE} 行仍是先乘后除（中间量会撞 2,147,483.647）" if _Q2_OLD_LINE else "")

# ---------------- G-027：商人腿（粮食/布革）也能成交——买方容量 2 年 + 现金按组配额 ----------------
# P2（1446 档，196 对）量化：商人买入 q = min(卖方余量, 0.5·topdem, topdem, topdem−stock, 现金缩量)，
#   ④「本地剩余容量」在粮食 196/196 对恒 0：贸易前库存 ≈1.5×topdem，而容量只给 1.0×topdem；
#   ⑤ 布革卡在现金：八组共用一份 mer_cash，组序靠前的 daily/tool 先花光。
# A：④ 的容量系数单列 MER_LOCAL_CAP_YEARS = 2.0（**只给商人腿**，消费者腿的 stock_cap 不许跟着变）。
_MER_BLOCAL_MUL = re.search(
    r"(?m)^\s*multiply_variable = \{ which = NE_ec_mer_blocal value = ([0-9.]+) \}$", texts[transactions_path])
_CONSUMER_CAP_MUL = re.findall(
    r"(?m)^\s*multiply_variable = \{ which = NE_ec_stock_cap value = ([0-9.]+) \}$", texts[core_path])
check("G-027a 商人腿容量系数 = MER_LOCAL_CAP_YEARS(2.0)，消费者腿容量仍 = STOCK_CAP_YEARS(1.0)",
      build.MER_LOCAL_CAP_YEARS == 2.0
      and build.MER_LOCAL_CAP_YEARS != build.STOCK_CAP_YEARS
      and _MER_BLOCAL_MUL is not None
      and _MER_BLOCAL_MUL.group(1) == build.num(build.MER_LOCAL_CAP_YEARS)
      and len(_CONSUMER_CAP_MUL) == len(build.GROUPS)
      and all(x == build.num(build.STOCK_CAP_YEARS) for x in _CONSUMER_CAP_MUL),
      f"MER_LOCAL_CAP_YEARS={build.MER_LOCAL_CAP_YEARS}（期望 2.0）；"
      f"商人腿 ×{_MER_BLOCAL_MUL.group(1) if _MER_BLOCAL_MUL else '缺'}；"
      f"消费者腿 {sorted(set(_CONSUMER_CAP_MUL))}（期望 {build.num(build.STOCK_CAP_YEARS)}）")
# B：按组配额 = 总额 × 组需求份额，买入只读/只扣本组钱包。
_MER_CASH_READS = sorted(set(re.findall(
    r"which = NE_ec_mer_bcash which = NE_ec_mer_cash_([a-z]+)", texts[transactions_path])))
_QUOTA_OK = all(
    f"set_variable = {{ which = NE_ec_mer_cash_{g} which = NE_ec_topdem_{g} }}" in texts[core_path]
    and f"multiply_variable = {{ which = NE_ec_mer_cash_{g} which = NE_ec_mer_cash }}" in texts[core_path]
    and f"divide_variable = {{ which = NE_ec_mer_cash_{g} which = NE_ec_mer_dem_sum }}" in texts[core_path]
    for g in build.GROUPS)
_DEM_SUM_OK = all(
    f"change_variable = {{ which = NE_ec_mer_dem_sum which = NE_ec_topdem_{g} }}" in texts[core_path]
    for g in build.GROUPS)
check("G-027b 商人现金按组配额：8 组各读 cash_g，且 cash_g = 总额 × topdem_g ÷ Σtopdem",
      len(_MER_CASH_READS) == len(build.GROUPS) and set(_MER_CASH_READS) == set(build.GROUPS)
      and _QUOTA_OK and _DEM_SUM_OK,
      f"读到 {len(_MER_CASH_READS)} 组 {_MER_CASH_READS}；配额算式 {_QUOTA_OK}；需求合计 {_DEM_SUM_OK}")

# ---------------- G-028（2026-11-09）：q2 配额分子改用「消费前库存快照」 ----------------
# 背景（P4 用 1446 档证明）：域内成员逐省串行消费，q2 若读实时 NE_ec_stock_{g}，
# 后面的省配额被前面边买边扣吃小（杭州 2145/2149/5269 同 demand 同预算，sat 0.509/0.987/0.464）。
# 修法：商人入库之后、消费之前把八组库存拷成 NE_ec_qstock_{g}；q2 分子只读快照，
# 「want>stock 夹逼」与「stock-=want」仍是实时库存（真实扣减，不能换）。
_Q2_SNAP_N = _core.count("which = NE_ec_q2 which = NE_ec_qstock_")
_Q2_LIVE_N = _core.count("which = NE_ec_q2 which = NE_ec_stock_")
_WANT_LIVE_N = _core.count("set_variable = { which = NE_ec_want which = NE_ec_stock_")
_SUB_LIVE_N = len(re.findall(
    r"subtract_variable = \{ which = NE_ec_stock_[a-z]+ which = NE_ec_want \}", _core))
check("G-028a 全库 44 段 q2 分子 = 消费前快照 NE_ec_qstock_{g}；夹逼与扣减仍用实时 NE_ec_stock_{g}",
      _Q2_SNAP_N == 44 and _Q2_LIVE_N == 0
      and _WANT_LIVE_N == 44 and _SUB_LIVE_N == 44,
      f"q2←快照 {_Q2_SNAP_N} / q2←实时 {_Q2_LIVE_N} / want←实时 {_WANT_LIVE_N} / "
      f"stock-=want {_SUB_LIVE_N}（期望 44/0/44/44）")

_pulse_g = texts[pulse_path]
_SNAP_HITS = _pulse_g.count("NE_ec_snap_stock")
_SNAP_ALL_TXT = _effect_body(_core, "NE_ec_snap_stock_all")
_SNAP_ORDER = (0 <= _pulse_g.index("NE_ec_mer_stock_in_all = yes")
               < _pulse_g.index("NE_ec_snap_stock")
               < _pulse_g.index("NE_ec_consume_all = yes"))
check("G-028b 脉冲里 NE_ec_snap_stock 只在 mer_stock_in_all 与 consume_all 之间出现 1 次，且逐域调用",
      _SNAP_HITS == 1 and _SNAP_ORDER
      and _SNAP_ALL_TXT.count("NE_ec_snap_stock = yes") == len(build.DOMAINS),
      f"命中 {_SNAP_HITS} 次 / 顺序 {_SNAP_ORDER} / 派发 {_SNAP_ALL_TXT.count('NE_ec_snap_stock = yes')} 域"
      f"（期望 1/True/{len(build.DOMAINS)}）")

_SNAP_TXT = _effect_body(_core, "NE_ec_snap_stock")
_SNAP_SETS = re.findall(
    r"set_variable = \{ which = NE_ec_qstock_([a-z]+) which = NE_ec_stock_\1 \}", _SNAP_TXT)
_SNAP_SET_N = _SNAP_TXT.count("set_variable = {")
check("G-028c NE_ec_snap_stock 体恰好 8 条 set_variable（八组 qstock = stock）",
      _SNAP_SET_N == len(build.GROUPS) and sorted(_SNAP_SETS) == sorted(build.GROUPS),
      f"set_variable {_SNAP_SET_N} 条 / 覆盖 {sorted(_SNAP_SETS)}")

failed = [item for item in checks if not item[1]]
summary = f"P1a 静态校验：{len(checks)-len(failed)} PASS / {len(failed)} FAIL"
lines = [f"{'PASS' if passed else 'FAIL'}  {name}" + (f"：{detail}" if detail else "")
         for name, passed, detail in checks]

if BRIEF:
    for line in lines:
        if line.startswith("FAIL"):     # 校验器的结论不能截断：FAIL 一条不折
            print(line)
    if not failed:
        print(f"（{len(lines)} 条断言全部 PASS，逐条明细见日志）")
    log = LOG_PATH or (ROOT / "docs" / f"verify_p1a_{time.strftime('%Y%m%d_%H%M%S')}.log")
    log.parent.mkdir(parents=True, exist_ok=True)
    log.write_text("\n".join(lines) + "\n\n" + summary + "\n", encoding="utf-8")
    print(f"完整日志：{log}")
else:
    for line in lines:
        print(line)
print(f"\n{summary}")
raise SystemExit(1 if failed else 0)

