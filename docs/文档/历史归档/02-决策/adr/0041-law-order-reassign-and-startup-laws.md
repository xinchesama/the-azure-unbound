# 律令层序按历史重要性重排、原版改革重分配、开局按文化预设

2026-10-31 用户拍板（承 ADR-0040 及其修订 1/2/3）。本轮只定结构与流程，尚未改生成器。

## 决定

1. **层序按历史重要性重排，共 21 层**（1 政体 + 20 律令）。顺序依据 `_reports/2026-10-30-制度重要性排序.md`
   的四梯队（广度 / 不可逆性 / 证据强度）：税收 → 土地 → 选官 → 官僚规模 → 地方治理 → 中央权力 →
   征兵 → 军制 → 法律体系 → 继承 → 地方精英 → 商人地位 → 议事机构 → 统治正当性 →
   宗教政策 → 教权祭祀 → 货币市场 → 人口统计 → 对外贸易 → 属国体制。
2. **新增「法律体系」层**（第 10 层，自建 6 条：部族习惯法 / 宗教法 / 革命法典 / 判例法 /
   律令法典 / 成文法典）。原版可并入的只有 `fiqh_laws_reform` 与 `justicia_de_aragon_reform`；
   另按 Q3=B 挖入 `table_of_ranks_reform`（官阶表，现归统治正当性），`bergordnung_reforms_reform`
   留在货币与市场。
3. **`law_admin_origin` 层名「权力来源」改为「选官方式」**，5 条条目与效果不动。
4. **原版 248 条重分配方法 = C（规则自动 + 人工复核少数）**：以原版所属层为先验，
   只把「与原映射不同且置信度低」的约 40 条交人工判。纯关键词规则已实测不可用
   （143 条改判中大半为误伤）。
5. **6 条「概念在律令里无对应」的 REPLACE 改判并入**：`free_trade_reform`、
   `mercantilistic_approach_reform`、`war_economy_reform`、`new_world_exploitation_reform`、
   `thalassocracy_reform`、`merchant_representation_reform`。理由：判 REPLACE 的前提是
   「概念已被律令覆盖」，这 6 条不满足；且它们自带门控，并入不会污染通用选项。
6. **开局法律按文化组（40 套）**，不按单个文化（477），也不做「文化组 + 少数文化单列」。
7. **20 层全部预设初始法律**（用户口径：全都预设）。
8. **实现载体 = `common/on_actions` 的 `on_startup` 集中判断**，不逐国写 `history/countries`
   （主 mod 已覆盖 318 个文件，逐国写会冲突）。
9. **不再计算 `YEARLY_BASE_PROGRESS`**：层与条目全部定稿后统一调一次，此前不动 defines。

## Consequences

- `reform_levels` 顺序变化会让旧存档已选改革错位；开发期可接受，正式版需 `on_startup` 迁移或开新档。
- 20 层全预设后，`government_reform_progress` 不再用于「解锁层」，只剩「换法律」用途。
  这是机制后果，需在下一轮确认接受。
- `add_government_reform` 可多次调用已实测：原版最多 7 条（FRA）、万方最多 9 条（CC1）。
  但 20 条连写的引擎行为**未实测**。
- 每层条数：法律体系 8→9 条，其余不变；自建合计 94 → 100（+6 法律体系）→ 101（+官阶表并入属原版并入，不计自建）。
- `MAX_GOVERNMENT_REFORMS_PER_TIER = 16` 与原版第 1 层 118 项仍矛盾，未实测。

**Status**: accepted（结构已定；兜底形态、20 层预设的机制后果待下一轮确认）

## 修订 1（2026-10-31 00:25，生成器改完 --dry 通过后）

**Q3=B 的一条落不了地**：`table_of_ranks` 在原版里不是改革条目，而是政府能力
（`table_of_ranks_mechanic`，挂在某个改革的 `government_abilities` 里，
见 `06_government_reforms_common.txt:1552`）。所以「把官阶表挖进法律体系层」做不到——
它是 mechanic，不是 reform，移不进 `reform_levels`。

结论：**法律体系层的原版并入只有 2 条**（`fiqh_laws_reform`、`justicia_de_aragon_reform`），
其余全靠自建 6 条，该层共 8 条。

同轮已完成并验证：

- 生成器加 `LAYER_ORDER`（20 层显式顺序），与 `DATA` 物理顺序解耦；
  `ordered_data()` 会警告未列入的层。
- `law_admin_origin` 层名改「选官方式」。
- 新增 10 条（牧场共有 / 畜牧贡赋 / 全民皆兵 / 部族共有地 / 公社份地 /
  教会自治 / 乌莱玛体制 / 种姓祭司 / 封闭自守 / 无成文地制）+ 16 条 DESC。
- 映射表 9 条改判：`fiqh`、`justicia` → 法律体系；6 条 REPLACE → 并入。
- `--check` 结果：**20 层 / 110 条自建；原版并入 191、替换 54、留第 1 层 3**；
  层序实测 1 税收 13 / 2 土地 10 / 3 选官 15 / … / 20 属国 6，合计 301。
- 产物「过期」3 项属预期（改了数据表未 apply），**尚未 `--apply`**。

## 修订 2（2026-10-31 00:35，Q1=C 的人工复核完成）

按「原版所属层 vs 现映射层语义距离」筛出 69 条疑点，逐条判过：
**改 10 条、维持 59 条**（清单见 `_reports/2026-10-31-原版改革复核清单.md`）。

改判的 10 条：

| id | 原 → 新 |
|---|---|
| `laesio_enormis_reform` | law_legitimacy → law_legal_system |
| `lockean_proviso_reform` | law_legitimacy → law_legal_system |
| `english_conciliarism_reform` | law_assembly → law_religion_clergy |
| `legacy_of_the_steppes_reform` | law_military_structure → law_estate_gentry |
| `vodka_of_the_crown_reform` | law_admin_center → law_estate_merchant |
| `sakdina_system_reform` | law_econ_tax → law_admin_local |
| `deccani_society_reform` | law_admin_local → law_estate_gentry |
| `enforce_trader_privileges_reform` | law_econ_currency → law_estate_merchant |
| `diwan_al_khass_reform` | law_econ_tax → law_admin_size |
| `embrace_the_economic_theory_reform` | REPLACE → law_econ_tax |

改后实测：**20 层 / 110 条自建；原版并入 192、替换 53、留第 1 层 3；层合计 302**
（比修订 1 的 301 多 1，因为 `embrace_the_economic_theory` 从替换改为并入）。

层内分布：税收 12 / 土地 10 / 选官 15 / 官僚 8 / 地方 28 / 中央 12 / 征兵 11 / 军制 55 /
法律 10 / 继承 10 / 精英 7 / 商人 12 / 议事 20 / 正当 14 / 宗教政策 15 / 教权 31 /
货币 8 / 人口 6 / 外贸 12 / 属国 6。
