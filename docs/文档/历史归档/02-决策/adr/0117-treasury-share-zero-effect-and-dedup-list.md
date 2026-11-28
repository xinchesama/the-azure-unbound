# A4 财政国家预置：净税参数 `TREASURY_SHARE` 零效果建位 + 三流去重清单

2026-11-08 用户指令拍板（本轮 B2 施工，依据 P8《R1-A4-财政国家-施工单》U-A4-1/U-A4-2 两单元，
T-0203〔params〕/ T-0204〔tool〕）。**状态：已实现（零行为变化）**。
本 ADR 只做两件事：给未来的国库接入**预置旋钮**、把「哪笔钱进国库」的**去重归属**钉死。
不改变任何现有行为：`TREASURY_SHARE` 默认 **0.0** 且**当前无读者**，重建 5 生成物逐字节不变。

## 背景

F14 现状（契约 §2.8 / ADR-0053）：税从省财富扣出后 `回流 = 税 × TAX_REFUND_RATE(=1.0)` 全额按人口返还，
净税为 0，国库字段不存在。关税（ADR-0077）是从私人账本**真实消失**的钱（守恒式 `ΣΔ财富 + Δ关税 = 0`），
目前无处可去——它是现成的「净税前身」。S7-04（A4 财政国家）要接国库时，真正的工程难点是**去重**：
原版本体仍在给国库发省份收入，苍龙影子账本的钱若再入一次国库就是双算。

## 决定 1：三流去重清单（替换 / 抵消 / 保留）

| # | 资金流 | 归属 | 依据 |
|---|---|---|---|
| 1 | **原版省份收入**（`base_tax` / `base_production` / `base_manpower` → 本体月收入与国库） | **保留** —— 本体既有通道原样不动，国库收入继续由它供 | 本体机制非本 submod 管辖；关掉它（替换）是独立拍板项，不在 A4 最小单元内 |
| 2 | **苍龙 F14 人口税**（省层影子税，`NE_ec_tax_total`） | **抵消（不入国库）** —— 维持 `TAX_REFUND_RATE = 1.0` 全额回流；未来接国库的份额由 `TREASURY_SHARE` 控制，默认 0.0 即不入 | ADR-0053「初版全额回流，国库接入推迟到 S7-04」；契约 §2.8「避免与省份收入双算」；施工单 §d 风险：人口税任何净流出都会压需求、恶化本就没达标的 AC3a/c |
| 3 | **苍龙关税**（`NE_ec_tariff` / `NE_ec_cum_tariff`） | **替换（作为第一笔真净税入国库）** —— 它本来就是从私人账本消失的钱，本体无对应收入，无双算；结转施工归 U-A4-3（core 区，被 T-114 阻塞，本 ADR 不落码） | ADR-0077 减法口径保证 Σ(净额+关税)≡付款；施工单 §a.1「第一笔净税走它最顺」：需求侧零增量 |

三条流各有唯一归属，与契约 F14、ADR-0053 / ADR-0077 不矛盾。

## 决定 2：`TREASURY_SHARE` 零效果建位

- `econ_params.py` [税] 组新增 **`TREASURY_SHARE = 0.0`**，语义：**入国库份额**；
  回流 = 税 × (1 − `TREASURY_SHARE`)。它与 `TAX_REFUND_RATE` 是**同一旋钮的两面**
  （`TREASURY_SHARE = 1 − TAX_REFUND_RATE`），为避免两个旋钮打架，注释合并口径：
  **未来以 `TREASURY_SHARE` 为唯一净税旋钮**，`TAX_REFUND_RATE` 保留现值 1.0 作回流侧行星。
- **当前无读者**：`build_p1a.py` 不接线（生成段属 core 区，被 T-114 占、同区必须串行）。
  建位仿 T-0157 的 `TIER_ORDER` / `FOOD_TARGET` 先例：把设计意图钉进参数源，防第三份口径散落。
- 顺序按项目口径执行：**本 ADR → 改 `econ_params.py` → 回改契约**（F14 状态列 + §2.8 去重清单小节）。

## 不做什么

- 不改任何数值：`TAX_DEFAULT` / `TAX_RANGE` / `TAX_REFUND_RATE` / `TARIFF_RATE` 一个不动。
- 不动 `build_p1a.py`（core 区在办卡 T-114 的地盘）；不重建行为：`TREASURY_SHARE` 无读者，重建产物逐字节不变。
- 不新增 `verify_p1a.py` 断言（PASS 增量 0 = 新增判据数 0）。
- 不跑测、不启动游戏（无 game 锁需求；AC3 复评归 U-A4-3 之后）。

## 影响面

| 面 | 影响 |
|---|---|
| 生成物 ×5 | **零变化**（重建后 `git status` 只出现 `tools/econ_params.py`；LAND_SHA 仍 `ab83eb26cc61898d`） |
| `verify_p1a.py` | **199 PASS / 0 FAIL** 不变 |
| 契约 | F14 状态列补「旋钮已建位」；§2.8 末补去重清单小节（ADR-0117） |
| 存档 / 面板 | 无 |

## 回退

- 参数：`econ_params.py` 删 `TREASURY_SHARE` 一行即回（单文件单常量，或生产库文件级回滚 `tools/econ_params.py`）。
- 文档：本 ADR 与契约两处为纯文档，删除即回退。
- 生成物：无改动，无需回退。

## 验收

| 项 | 命令 | 期望 |
|---|---|---|
| 参数已建位 | `grep -n "TREASURY_SHARE" tools/econ_params.py` | 1 处定义（+注释） |
| 无读者证实 | `grep -c "TREASURY_SHARE" tools/build_p1a.py` | **0** |
| 生成物零漂移 | 重建后 `git status --short` | 只有 `tools/econ_params.py` |
| LAND_SHA | `sha256sum common/scripted_effects/NE_development.txt` | `ab83eb26cc61898d…` 前缀不变 |
| 静态校验 | `python tools/verify_p1a.py --brief` | **199 PASS / 0 FAIL** |
| 契约已改 | `grep -n "ADR-0117" 01-知识/契约.md` | 命中 §2.8 与 F14 行 |
