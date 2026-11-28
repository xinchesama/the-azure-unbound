# 子代理工作总结（09）：Milestone 9 — Lane 1 Rust 原生引擎工程师

## 1. 基本信息与角色定位

- **所属阶段**：Milestone 9（Tier-2 MT 历史真实机制闭环 + 国家自动基建投资器 + `TAUS v5` 持久化）
- **子代理角色**：Lane 1 — Rust 原生引擎工程师（Rust Native Engine Engineer）
- **子代理会话 ID**：`1dd933d6654f86b631d8598c5bd5fb08`
- **工作仓库**：`C:\Users\阚浩伟\Documents\ChatGPT\知识库构建\projects\the_azure_unbound\native_engine`
- **落地 Commit**：`198ed41dadbe5a415fde80cfbc306d8cd9075e25`（`feat(m9): tier-2 MT battle casualties, famine/epidemic waves, estate stance & state auto-investor`，2026-11-20 21:37:17 +0800）
- **改动规模**：8 个 Rust 源文件，`+1235 / -107` 行

### 1.1 泳道边界与任务目标

- **严格泳道边界**：仅修改 `native_engine\` 目录下的 Rust 代码，严禁触碰 `..\wt_native_bridge\` 任何 EU4 脚本、修正、UI 或本地化文件；仅通过 `.\scripts\build_release.ps1` 构建暂存版 `dist\winmm.dll`，不执行 `install_native.ps1`。
- **四大核心工程目标**：
  1. **战场伤亡与月度占领人口损耗**：接入 `TAU:CMD:BATTLE:0/1/2` 实时 RPC 及敌占区月度损耗，累计年度战损 `pop_war_ytd` 并上报国家字段 `ne_ec_c_war_loss`。
  2. **饥荒、疫病波状传播与官方赈灾闭环**：在 `topology.rs` 建立 O(1) CSR 邻省邻接表，在 `world.rs` 实现确定性饥荒累积、疫病触发、邻省波状传播、120 个月免疫冷却、医馆/水利抑制、产出/商贸折损、可见 `TAU_crisis_mask` 掩码与 `TAU:CMD:RELIEF` 官方赈灾减半机制。
  3. **阶层集权态势（`est_stance`）**：基于贵族与教士权势占比、政治满意度与激进派占比，输出 `-2 / -1 / 0 / +1` 四档集权态势并实时驱动 EU4 国家修正与阶层矩阵面板。
  4. **国家自动基建投资器（State Auto-Investor）与 `TAUS v5` 持久化**：支持 `TAU:CMD:AUTOINV:0/1/2`，每年 1 月按性价比排序挑省下发 `TAU_state_build_cmd`；升级 `TAUS` 侧车快照至 v5 且保持对 v1..=v4 100% 向前兼容。

---

## 2. 逐文件改动清单与详细实现说明

| # | 文件路径（`native_engine/` 下） | 变更行数 | 核心职责 |
|---|---|---:|---|
| 1 | `crates/tau_bridge_api/src/lib.rs` | `+91 / -2` | 新增 3 类 RPC 命令解析、`ProvinceFeedback` / `CountryFeedback` M9 扩展字段与单测 |
| 2 | `crates/tau_core/src/topology.rs` | `+54 / -0` | 构建确定性无向 CSR 省际邻接表（`neighbor_offsets` / `neighbors_flat` / `neighbors()`） |
| 3 | `crates/tau_core/src/world.rs` | `+708 / -64` | 实现四大二阶历史机制、`det_rand01` 哈希 PRNG、`mt_signature` 扩展与 3 项核心单测 |
| 4 | `crates/tau_core/src/ui_project.rs` | `+21 / -5` | 同步 `pop_rates` 面板死亡率投影与 `world.rs` 赈灾/疫病公式完全一致 |
| 5 | `crates/tau_core/src/persist.rs` | `+106 / -11` | 升级 `TAUS` 二进制快照至 v5（支持 v1..=v4 向前兼容），更新往返与前缀兼容单测 |
| 6 | `crates/tau_core/src/lib.rs` | `+61 / -0` | 暴露 `ShadowEngine::{apply_battle, set_auto_invest, set_famine_relief, country_feedback_for}` 与 `handle_command` 分发 |
| 7 | `crates/tau_core/tests/engine_tests.rs` | `+102 / -0` | 新增 M9 端到端集成测试 `tier2_battle_casualties_occupation_drain_auto_invest_and_relief_rpc` |
| 8 | `crates/tau_winmm/src/bridge.rs` | `+92 / -25` | 接入 3 条 M9 RPC 桥接分发、扩展 `mt_writes` 与 `COUNTRY_VAR_COUNT`（55 → 60）及单测 |

### 2.1 桥接协议扩展（`crates/tau_bridge_api/src/lib.rs`）

1. **新增 3 种 `RpcCommand` 变体及语法**：
   - `RpcCommand::Battle { kind: u8, province_id: u16 }`：解析 `TAU:CMD:BATTLE:<0|1|2>[:<pid>]`（`kind > 2` 或非法参数返回 `None`）。
   - `RpcCommand::SetAutoInvest { country_tag: u64, level: u8 }`：解析 `TAU:CMD:AUTOINV:[<tag>:]<0|1|2>`（无 `<tag>` 时 `country_tag = 0`，由桥接层按作用域省份归属解析）。
   - `RpcCommand::SetFamineRelief { country_tag: u64, enabled: bool }`：解析 `TAU:CMD:RELIEF:[<tag>:]<0|1>`。
2. **`ProvinceFeedback` 新增字段**：
   - `crisis_mask: u8`（bit 0 = 重度饥荒 `famine_months >= 3`，bit 1 = 疫病流行 `epidemic >= 0.20`，取值 `0..=3`）。
   - `state_build_cmd: u8`（`0 = 无`，`1 = 道路`，`2 = 水利`，`3 = 沿海港坞`）。
3. **`CountryFeedback` 新增字段**：
   - `est_stance: i8`（`-2 / -1 / 0 / +1`）。
   - `war_loss_fp: i32`（当年战损与敌占损耗人口合计，单位千人 × 1000 定点数）。
   - `crisis_provs_fp: i32`（全国 `crisis_mask != 0` 省份数 × 1000 定点数）。
   - `relief_cost_fp: i32`（全国当月官方赈灾开支 × 1000 定点数）。

### 2.2 O(1) 省际邻接图（`crates/tau_core/src/topology.rs`）

为支撑疫病波状传播且保证零堆分配与确定性顺序，在 `Topology::load` 阶段预构建压缩稀疏行（CSR）无向邻接表：
- **边源**：
  - 同贸易域成员环连接：每个域成员列表 `m`（长度 $n \ge 2$）连结 `m[k] <-> m[(k+1)%n]`；若 $n \ge 4$，额外连结次近邻 `m[k] <-> m[(k+2)%n]`。
  - 跨贸易域锚点边：所有 `trade_edges` 两端域的 `anchor` 省份互联。
- **CSR 布局与查询**：每省邻接表去重并 `sort_unstable()` 排序后扁平化至 `neighbors_flat: Vec<u16>` + `neighbor_offsets: Vec<u32>`，提供 `#[inline] pub fn neighbors(&self, pid: usize) -> &[u16]` 实现 O(1) 切片读取。

### 2.3 四大二阶历史机制实现（`crates/tau_core/src/world.rs`）

#### (1) 战场伤亡与占领人口损耗（`apply_battle` & `population_feedback`）

| 触发类型 | 作用范围 | 人口损耗公式（仅作用于底层 `pop[0]` 与中层 `pop[1]`） | 库存与反馈处理 |
|---|---|---|---|
| `kind = 0`（战地省波及） | 单个战场省 `pid` | `pop[0..2] *= (1 - 0.008)`（-0.8%） | 本省 `local_stock *= 0.85`；按本省占域人口比 `share` 扣除域库存与货款 `loss_fraction = 0.15 * share`；立即返回 `immediate_feedback(pid)` |
| `kind = 1`（全国战败） | 该国全部活跃省 | 按 `rate = 0.0035` 计算全国中底层战损，单次硬上限 **`cap_k = 6.0k`**；实际折算率 `eff_rate = (total_lm * 0.0035).min(6.0) / total_lm` 均摊至各省 | 逐省累计 `pop_war_ytd[i]` 并刷新 `mt_signature` 与 `ProvinceFeedback` |
| `kind = 2`（全国战胜） | 该国全部活跃省 | 按 `rate = 0.0015` 计算全国中底层战损，单次硬上限 **`cap_k = 2.5k`**；折算率 `eff_rate = (total_lm * 0.0015).min(2.5) / total_lm` | 同上，并在桥接层即时回推 `CountryFeedback` |
| 月度敌占损耗（Vic3 模式） | `self.occupied(i)` 为真的省 | 每月在 `population_feedback` 中执行 `pop[0..2] *= (1 - 0.0005)`（-0.05%/月，下限 `POP_FLOOR.min(prev)`） | 同步计入 `pop_war_ytd[i]` |

- **年度归零**：每年 1 月（`date.month == 1`）随 `pop_year_start` / `pop_mig_ytd` / `pop_nat_ytd` 一并清零 `self.pop_war_ytd[i] = 0.0`。

#### (2) 饥荒、疫病波状传播与官方赈灾（`update_crises` / `population_feedback` / `mt_outputs`）

- **确定性 SplitMix64 哈希 PRNG（`det_rand01`）**：
  - 种子混合：`((year as u64) << 24) ^ (u64::from(month) << 16) ^ u64::from(pid) ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15)`，经标准 SplitMix64 三轮混淆（`0xBF58_476D_1CE4_E5B9` / `0x94D0_49BB_1331_11EB`）取高 24 位归一化到 `[0, 1)`，确保跨平台与存档读档完全可复现。
- **饥荒累积**：在 `settle_stock` 后、`population_feedback` 前执行 `update_crises`（仅 Vic3 模式）。底层粮食满足度 `self.sat[i][0][0] < 0.55` 时 `famine_months[i] = (famine_months[i] + 1).min(24)`，否则逐月 `-1`（`saturating_sub(1)`）。
- **疫病爆发**：当 `epidemic_cooldown[i] == 0 && epidemic[i] == 0.0` 且满足 `famine_months[i] >= 4 || devastation[i] > 0.45`：
  - 医疗修正 `health_mul`：`tier 0 -> 1.0`、`tier 1 (NE_clinic) -> 0.55`、`tier >= 2 (NE_hospital) -> 0.20`。
  - 水利修正 `water_mul = (1.0 - 0.12 * water_tier).max(0.50)`。
  - 爆发概率：`prob = 0.035 * health_mul * water_mul`（盐值 `0xE1D3_0001`）；触发后 `epidemic[i] = 0.85`。
- **邻省波状传播与免疫冷却**：
  - 已爆发省遍历 `topology.neighbors(i)`，对活跃且 `epidemic == 0 && epidemic_cooldown == 0` 的邻省，按 `spread_prob = 0.010 * (1.0 - 0.35 * n_health).max(0.10)`（盐值 `((pid << 16) | npid) ^ 0x59AD_0002`）收集至复用缓冲 `scratch.epidemic_spread`，本轮末尾统一置 `0.85`（避免同月链式多跳）。
  - 衰减：`decay = 0.09 + 0.04 * health_tier`；若 `epidemic[i] - decay <= 0.05`，则疫病平息置 `0.0` 并赋予 `epidemic_cooldown[i] = 120`（10 年群体免疫期）。
- **经济与人口冲击**：
  - 生产与商贸折损：`epi_damp = 1.0 - 0.16 * epidemic[i]`，同时乘入建筑产出倍率（`produce` 中 `mul *= epi_damp`）与 `mt_outputs` 贸易价值计算。
  - 疫病超额死亡率：`epi_mortality = 0.0030 * epidemic[i] * (1.0 - 0.30 * health_tier).max(0.10)`，叠加至最终月死亡率。
  - 官方赈灾：当国家开启 `country_relief` 且本省 `famine_months[i] >= 2` 时，饥荒超额死亡率 `hunger_excess` **减半（× 0.5）**，并在国家汇总阶段计入月度赈灾费用 `c.relief_cost += 0.08 * pop_raw / 100.0`，同时从国家面板净国库 `net_treasury_fp` 扣除（`real_tax + tariff - subsidy - admin - relief_cost`）。
- **危机掩码打包入 `mt_signature`**：
  - `crisis_mask(i) = (famine_months >= 3 ? 1 : 0) | ((epidemic >= 0.20 ? 1 : 0) << 1)`。
  - 将 `(crisis_mask & 3) << 36` 编入 `mt_signature` 与 `decode_mt`，一旦危机状态变化即自动触发 `mt_dirty = true`，无需额外轮询标记。

#### (3) 阶层集权态势（`build_country_feedback`）

- 政治满意度 `satisfaction = (50.0 + 0.5 * (loyalists - radicals)).clamp(0.0, 100.0)`，激进派占比 `radicals = c.radical / denom * 100.0`。
- 寡头（贵族+教士）权势占比：`oligarch_clout = (c.clout[0] + c.clout[1]) / clout_sum`（其中 `clout[0]` 为贵族 `w[2] * 0.6`，`clout[1]` 为教士 `literacy * pop * 0.1`）。
- 四档阈值判定：
  - **`-2`（强藩抗命）**：`oligarch_clout > 0.62 && satisfaction < 45.0`
  - **`-1`（豪强掣肘）**：`oligarch_clout > 0.52 && satisfaction < 55.0`
  - **`+1`（政通人和）**：`satisfaction >= 65.0 && radicals < 12.0`
  - **`0`（势均力敌）**：其余情况

#### (4) 国家自动基建投资器（`state_auto_invest`）

- **执行时机**：每年 1 月（`date.month == 1`）在 `private_investment(date.year)` 之后运行，跳过 `pending_build_cmd[i] != 0` 的省份以避免与私人阶层投资撞车。
- **配额与选省算法**：`level = 1`（保守）取 Top-1、`level = 2`（积极）取 Top-3；使用栈上固定数组 `[(f64, u16, u8); 3]` 零堆分配维护最高分，评分公式：
  $$\text{score}_i = (\text{pop}_{0,i} + \text{pop}_{1,i} + \text{pop}_{2,i}) \times \max(1.0 - \text{autonomy}_i,\; 0.10)$$
  同分按 `pid` 升序打破平局。
- **建筑优先级**：
  1. 道路（`cmd = 1`）：`road_tier < road_cap`（`year >= 1650` 时 `road_cap = 3`，否则 `2`）
  2. 水利（`cmd = 2`）：`water_tier < 3`
  3. 沿海港坞（`cmd = 3`）：`topology.coastal[i] && dock_tier < 2`
- **一次性下发**：在 `emit_feedback` 中通过 `std::mem::take(&mut self.pending_state_build_cmd[i])` 消费，只要 `state_cmd != 0` 即强制 `mt_dirty = true` 并下发后自动清零，防止次月重复扣国库。

### 2.4 面板投影一致性与 `TAUS v5` 持久化（`ui_project.rs` / `persist.rs`）

- **`ui_project.rs`**：同步更新 `pop_rates` 函数，引入与 `world.rs::population_feedback` 完全一致的 `relief_active`（饥荒超额死亡率 × 0.5）与 `epi_mortality`（`0.0030 * epidemic * (1 - 0.30 * health_tier).max(0.10)`），确保省份人口页展示的出生/死亡率与底层月算零偏差。
- **`persist.rs`（`TAUS` v5 字节布局）**：
  - 魔数仍为 `b"TAUS"`，`VERSION` 由 `4` 升级为 `5`，小端定宽无外部依赖。
  - 在 v4 末尾追加：
    1. `pop_war_ytd: [f64; MAX_PROVINCE_ID]`
    2. `famine_months: [u8; MAX_PROVINCE_ID]`
    3. `epidemic: [f32; MAX_PROVINCE_ID]`
    4. `epidemic_cooldown: [u8; MAX_PROVINCE_ID]`
    5. 按 `tag` 升序排列的 `country_auto_invest`（`u32 count` + `count * (u64 tag, u8 level)`）
    6. 按 `tag` 升序排列的 `country_relief`（`u32 count` + `count * (u64 tag, u8 enabled)`）
  - **向前兼容**：加载 `version < 5`（v1..=v4）存档时自动将上述数组归零、清空政策映射表，且保留原有 `rebind_country_tags` 对 `country_auto_invest` / `country_relief` 的动态标签重绑定支持。排序序列化确保快照字节级确定性。

### 2.5 内存桥接层接入（`crates/tau_winmm/src/bridge.rs`）

- `COUNTRY_VAR_COUNT` 由 `55` 增至 `60`，在 `country_writes` 追加 5 个国家变量：
  - `TAU_est_stance`（`est_stance * 1000`，供脚本层读取应用修正）
  - `ne_ec_c_est_stance`（`est_stance * 1000`，供 UI 层阶层矩阵显示）
  - `ne_ec_c_war_loss`（`war_loss_fp`）
  - `ne_ec_c_crisis_provs`（`crisis_provs_fp`）
  - `ne_ec_c_relief_cost`（`relief_cost_fp`）
- `mt_writes` 固定写入 `TAU_crisis_mask`（`crisis_mask * 1000`），仅当 `state_build_cmd != 0` 时写入 `TAU_state_build_cmd`（`state_build_cmd * 1000`），并严格保持 `TAU_mt_dirty = 1000` **最后写入**作为原子发布栅栏。
- 抽出 `write_country_feedback` 复用方法；处理 `RpcCommand::Battle` 时立即将更新的省反馈与国家反馈写入 EU4 内存，并在当前选中该省时刷新 UI 投影。
- `SetAutoInvest` / `SetFamineRelief` 当 `country_tag == 0` 时自动用 `scope_owner` 解析目标国家。

---

## 3. 关键设计考量与跨泳道契约对接

1. **修正 `clout` 索引细节（防止错位 Bug）**：任务说明草稿曾写 `clout[1] + clout[2]`，实际核查 `CountryAcc` 后确认 `clout[0]` 为贵族（`w[2] * 0.6`）、`clout[1]` 为教士（`literacy * pop * 0.1`）、`clout[2]` 为市民、`clout[3]` 为农民，因此严格实现为 `(c.clout[0] + c.clout[1]) / clout_sum`，并通过 `tier2_estate_centralization_stance_thresholds` 单测锁定四档边界。
2. **跨泳道变量与指令契约 100% 对齐**：
   - **对接 Lane 2（脚本与修正）**：消费 `TAU:CMD:BATTLE:0/1/2`、`TAU:CMD:AUTOINV:0/1/2`、`TAU:CMD:RELIEF:0/1`；产出 `TAU_crisis_mask`（0..3）、`TAU_state_build_cmd`（1..3）、`TAU_est_stance`（-2..1）及发布栅栏 `TAU_mt_dirty = 1000`。
   - **对接 Lane 3（国家界面 UI）**：产出 `ne_ec_c_est_stance`、`ne_ec_c_war_loss`、`ne_ec_c_crisis_provs`、`ne_ec_c_relief_cost`（全为 EU4 定点数 × 1000），与国家经济/阶层/军事三屏 `GetValue` 展示单位严丝合缝。
3. **热路径零堆分配与 `rebind_country_tags` 防护**：在 `Scratch` 预分配 `epidemic_spread` 缓冲，`state_auto_invest` 使用栈数组 `[_; 3]`；并在国家标签重绑定时同步迁移 `country_auto_invest` 与 `country_relief`，防止跨读档/国家成立后玩家设置丢失。

---

## 4. 完整自动化验证结果

全部验证均在 `$env:CARGO_TARGET_DIR='C:\tau_target'; $env:RUSTFLAGS='-Dwarnings'` 严格零警告条件下执行：

### 4.1 单元测试与集成测试（`cargo test --workspace --offline`）

- **总结果**：**42/42 全部通过，0 失败，0 警告**
  - `tau_bridge_api` 单元测试：**2/2 通过**（含 `BATTLE` / `AUTOINV` / `RELIEF` 合法与非法格式全覆盖）
  - `tau_core` 单元测试：**11/11 通过**（含新增 `tier2_estate_centralization_stance_thresholds`、`tier2_state_auto_investor_top_roi_and_priority`、`tier2_famine_epidemic_spread_cooldown_and_relief`、`v5_round_trip_retains_tier2_crises_war_loss_and_policies`、`v1_v2_v3_and_v4_have_compatible_defaults`）
  - `tau_core` 集成测试（`tests/engine_tests.rs`）：**22/22 通过**（含新增 `tier2_battle_casualties_occupation_drain_auto_invest_and_relief_rpc`，实测大明 6.0k/2.5k 伤亡封顶、月度敌占损耗、1 月归零、自动投资 3 省发令与 2 月清零）
  - `tau_winmm` 单元测试：**7/7 通过**（含更新后的 `feedback_keys_encode_fixed_point_and_publish_dirty_last`，验证 `TAU_crisis_mask`、`TAU_state_build_cmd`、`TAU_mt_dirty` 末位发布及 60 个国家变量映射）

### 4.2 性能基准测试（`bench_world --diag`，3800 省 / 93 域 / 480 月）

| 模式 | p50 | p95 | p99 | max | mean | 判定（目标 `p99 < 5.0ms`） |
|---|---:|---:|---:|---:|---:|---|
| Parity | `1.502ms` | `1.847ms` | `2.138ms` | `2.619ms` | `1.558ms` | **PASS** |
| Vic3 | `2.365ms` | `3.349ms` | `3.691ms` | `6.332ms` | `2.543ms` | **PASS**（`< 5.0ms`） |

- Vic3 分月均值在 `2.46ms ~ 2.60ms`（1 月含私人投资 + 国家自动投资为 `2.60ms`），分十年均值 `2.45 -> 2.54 -> 2.57 -> 2.62ms`，无内存退化或抖动。

### 4.3 50 年 / 100 年历史真实性长测（`realism_report`）

| 场景 | 全球人口演化 | 底层平均 SoL | 最大质量残差 | 算力延迟 | 状态完整性 |
|---|---|---:|---:|---|---|
| Parity 50 年（600 月） | `152383.5k -> 94980.5k (-37.67%)` | `4.87` | `6.40e-10` | `p50=1.496ms, p99=1.962ms` | `State valid: true` |
| Vic3 50 年（600 月） | `152383.5k -> 205462.1k (+34.83%)` | `6.56` | `1.34e-9` | `p50=2.331ms, p99=3.692ms` | `State valid: true` |
| Vic3 100 年战占压力测试（1200 月） | `152383.5k -> 269045.5k (+76.56%)` | `6.07` | `1.51e-9` | `p50=2.402ms, p99=3.766ms` | `State valid: true` |

- 第 40 年南京/君士坦丁堡 10 年战争占领压力测试结束后（南京 `308.2k`，君士坦丁堡 `269.9k`），战后均平稳复苏至第 100 年（南京 `660.7k`，君士坦丁堡 `742.4k`），无任何 NaN、负值或数值发散。

### 4.4 Release 构建与导出符号核验（`.\scripts\build_release.ps1`）

- **暂存产物路径**：`C:\Users\阚浩伟\Documents\ChatGPT\知识库构建\projects\the_azure_unbound\native_engine\dist\winmm.dll`
- **导出表校验**：`dumpbin` 验证全部 **180 个具名 WinMM 导出 + 1 个无名序数 `@2`** 完整无误
- **DLL SHA-256**：`FAB918AEFEE0D6E2EAB11B35A70816D800823BE1C5764AC76F2A2D6B1D80F20F`
- **Git Commit**：`198ed41dadbe5a415fde80cfbc306d8cd9075e25`
