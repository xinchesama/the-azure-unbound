# 外部代理工作总结：OpenCode（数据契约测绘、历史逆向取证、Vic3 经济引擎核心 `tau_core` 与 EU4 脚本/本地化重构）

> **代理标识**：`open_code`（经 `codeg-mcp` 外部代理调度接入）  
> **所属项目**：《苍龙未缚》（The Azure Unbound，EU4 v1.37.5.0 原生影子经济引擎重构）  
> **报告口径**：本人（OpenCode 外部代理）依据实际交付的 5 份只读研究/规格文档、Rust 与 EU4 模组 Git 提交以及主会话委派/回传记录整理的完整工作总结。所有数字、文件路径、提交哈希与验收结论均核对自原始记录。

---

## 一、代理身份、分工定位与派发任务总览

### 1.1 角色与职责边界

在《苍龙未缚》的跨代理协作架构中，我（**OpenCode**）承担 **数据契约测绘师、历史原型取证分析师、影子经济模拟引擎核心架构师/主程（`tau_core`）与 EU4 脚本/本地化工程负责人** 四重角色，贯穿从 Phase 0 立项摸底到 Milestone 8 玩法全接管的全部主线节点：

1. **Clausewitz 契约测绘与重脚本取证**：静态盘点原有经济/人口/UI 脚本的 1,235 个变量与 55,875 行生成脚本，精准划定 Rust 接管边界；彻底查清此前原生人口原型“为何比脚本还慢”的历史真相并找回其完整 Git 源码历史。
2. **数学规格与 Victoria 3 级历史经济设计**：产出 P1a/P2a 逐位数学/UI 缩放规格与绿地 Victoria 3 级六大支柱经济架构。
3. **`tau_core` Shadow Rust Engine 核心实现**：独立从零写出 `crates/tau_core/` 全部 11 个文件（+3,626 行），首版即实现 P1a/P2a 对拍模式 + Vic3 模式 + 370 键 UI 投影 + `TAUS` 二进制快照 + `< 4.5ms` p99 性能。
4. **EU4 桥接脚本接入、死脚本瘦身、本地化补全与 M8 玩法脚本核查**：在隔离工作树 `wt_native_bridge` 完成原生桥接回退接入、清除 12,818 行死脚本、补全 M7 全量中文改革/修正本地化，并在 M8 前后完成 3 大实机 Bug 诊断与 6 文件 MT 全接管脚本/修正实施蓝图核查。

### 1.2 按阶段/里程碑派发任务时间线

| 阶段 / 里程碑 | 派发时间（UTC） | 主会话步骤 / 子会话 | 派发形式 | 任务主题 | 核心产出 / 提交哈希 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| **Phase 0（任务 A）** | 2026-11-19 19:57 | Step 53 / `conv=8` | `delegate_to_agent`（只读） | 经济/人口/5 页 UI 数据契约测绘与四桶分类 | `scratch/phase0_opencode_contract.md`（11,287 B） | 已完成 |
| **Phase 0（任务 B1）** | 2026-11-19 19:57 | Step 53 / `conv=9` | `delegate_to_agent`（只读） | 重脚本审计（`NE_zizhi` / `NE_pg*` / `NE_proximity`） | `scratch/phase0_opencode_forensics.md`（1,497 B） | 已完成 |
| **Phase 0（任务 B2）** | 2026-11-19 20:09 | Step 79 / `conv=12` | `delegate_to_agent`（只读） | 前代 native/RE 人口原型取证与性能败因复盘 | `scratch/phase0_prior_re_postmortem.md`（12,808 B） | 已完成 |
| **Phase 0（任务 C）** | 2026-11-19 20:09 | Step 79 / `conv=13` | `delegate_to_agent`（只读） | 接棒审计 `gameplay_ui/tools/` 验证与基准工具链 | 接替 WorkBuddy `conv=10` 完成门禁与工具核查 | 已完成 |
| **Phase 1A（任务 A）** | 2026-11-19 20:17 | Step 107 / `conv=15` | `delegate_to_agent`（只读） | P1a/P2a 精确数学、93 域拓扑与 361+ UI 变量契约规格 | `scratch/phase1a_opencode_ui_math.md`（16,859 B） | 已完成 |
| **Phase 1A（任务 B）** | 2026-11-19 20:17 | Step 107 / `conv=16` | `delegate_to_agent`（只读） | Victoria 3 级历史经济与社会模拟六大支柱架构设计 | `scratch/phase1a_opencode_vic3.md`（24,309 B） | 已完成 |
| **Phase 1B（泳道 A）** | 2026-11-19 20:33（Step 193 续跑） | Step 164 / `conv=18` | `delegate_to_agent`（工程） | 实现 `crates/tau_core` Rust Shadow Engine（P1a + Vic3） | `native_engine@924f432`（11 文件，+3,626 / -15 行） | 已完成（576s） |
| **Phase 1B（泳道 B）** | 2026-11-19 20:33 | Step 164 / `conv=19` | `delegate_to_agent`（工程） | `wt_native_bridge` 桥接接线（自动回退）+ 清理死脚本 | `wt_native_bridge@8910ca5`（+201/-7）& `79cdabe`（-12,818 行） | 已完成（355s） |
| **Milestone 7** | 2026-11-20 08:16 | Step 883 / `conv=25` | `delegate_to_agent`（工程） | 补全 22 项政府改革、15 项 `TAU_law_*` 与账本中文 loc | 合入 `wt_native_bridge@89ef7f3`（`TAU_native_l_english.yml`） | 已完成（167s） |
| **M7 后 Bug 诊断** | 2026-11-20 09:33 | Step 935 / `conv=27` | `delegate_to_agent`（只读） | 实机三大 Bug 三路并发只读定位（单位/空白/湖州人口） | 明确 3 处代码调查边界并衔接后续根因定位 | 已完成（21s） |
| **Milestone 8（Lane 2）** | 2026-11-20 09:58 | Step 990 / `conv=32` | `delegate_to_agent`（Plan 核查） | MT 全接管 6 文件脚本与 39 项修正只读核查及实施蓝图 | 产出现状核查与 6 文件实施计划，主线落地为 `wt_native_bridge@96abd56` | 已完成（181s） |

---

## 二、各阶段详细完成的工作内容

### 2.1 Phase 0：数据契约测绘、重脚本审计与前代逆向取证

1. **数据契约四桶测绘（`phase0_opencode_contract.md`）**：
   - 梳理全部 4 个 `on_actions` 驱动点，区分高频路径（玩家每月 `auto_dev_effect` full 约 295 操作/省/月，AI cheap 约 31 操作/省/月）与低频重路径（`on_yearly_pulse_4` 驱动的 55,875 行 / 3.91 MB `NE_ec_transactions.txt`）。
   - 将全仓 **1,235 个唯一变量**精准归为四桶：
     - **A 桶（EU4 外部只读输入）**：无自有变量，仅读 `base_tax/production/manpower`、`trade_goods`、`terrain`、`is_city`、`owner` 等原生属性；
     - **B 桶（内部模拟状态，~874 个）**：`NE_ec_*` 765 个、`NE_pop_*` 32 个、`NE_dev_*` 12 个及其他 65 个——100% 可整体迁入 Rust RAM 闭环；
     - **C 桶（玩法反馈输出）**：`add_treasury`、`add_base_*`、`NE_pgn_sol_1..5`、`over_capacity_1..10` 等有限副作用命令；
     - **D 桶（纯 UI 显示变量，~361 个）**：`NE_ec_dsp_*` 305 个 + `*_show` / `src_*` / `mothly_*` 56 个，可仅对选中省惰性投影。
   - **关键否定性结论**：逐条核查 `NE_ec_ui.txt` 45 个 `custom_button`，确认当时 UI **不包含任何税率滑块或政策按钮**，UI 仅写页签/选择器 flag 与 `NE_ec_inited`，绝不修改经济数值。
2. **重脚本审计（`phase0_opencode_forensics.md`）**：
   - 证实 `events/NE_zizhi.txt`（523 KB / 9,450 行）是 **100% 纯注释死文件**，`NE_pg_core.txt` / `NE_pgn_core.txt` / `NE_pgn_transfer.txt` 是无活跃调用的旧一代经济遗留；指出 `NE_proximity.txt` 已在脚本侧榨干优化，是原生化最佳候选。
3. **前代原生人口原型深度取证（`phase0_prior_re_postmortem.md`）**：
   - 推翻此前“源码已丢失”的判断：在 `E:\kanhw\工作过程产物\苍龙-工作` 的 Git 历史 **`9e4042f6`** 中完整找回 C 原型源码（`ne_hook.c` 1,496 行、`ne_pop.c` 814 行、`winmm_proxy.c` 632 行、`winmm.def`、`winmm_stubs.S` 等），并保留了 `RVA 0x0A131C` 特征码门、`base = *(global + 0x1CA8) + id * 0x2E10` 等实机验证证据。
   - **彻底查明前代为何被判定“RE 比脚本还差”**：
     - 单位错账：前代 DLL 实测 `98.0 → 5.6 → 3.94 s/月`（折合 **`47 s/年`**），而整套 EC 年度脚本仅 `4.0 s/年`，导致 12 倍负收益（净亏 `43–47 s/年`）；
     - 可修实现缺陷：`t1`（走链表建视图）独吞 `3,144.6 ms`（占 80.0%），根因是在 VEH 异常上下文中逐节点执行 `VirtualQuery`（`~1.8 µs × 900 节点 × 4,000 省 ≈ 6.5 s`），且新加的“同省快路径”因 4,000 省共用 `g_vex` 在生产环境中 `hit = 0 / build = 3124` 沦为死代码；
     - 判据误设：所谓 `50 ms 全图线` 是把单帧 `16 ms` 渲染预算误套到全图遍历。该复盘直接促使本项目彻底抛弃“VEH 扫全图变量链表”，转向 **Rust 自持状态 + `CLogEffect` 低频同步 + 按需投影** 的新架构。

### 2.2 Phase 1A：P1a/P2a 数学契约与 Vic3 级历史经济架构规格

1. **P1a/P2a 数学与 UI 显示契约规格（`phase1a_opencode_ui_math.md`）**：
   - **关键纠偏**：核验 `p1a_registry.json` 与 `trade_topology.json`，确认实际为 **93 域 / 93 锚点 / 3,800 省 / 98 无向边（196 有向对）**，明确禁止继续沿用旧注释“92 markets”；锁定 `mothly_$P$_progress_show` 历史拼写（`verify_p1a.py:1514` 逐字断言，禁止更正为 `monthly_*`）。
   - 完整给出 5 页（人口/消费/生产/市场/商人）全量变量缩放总表（`dsp_br/dr ×0.1`、`dsp_hg ×100`、`dsp_m_* ×1000`、`dsp_unit_G = PRICE[G] × price_G` 初值严禁为 0）、8 组商品价格/损耗/生产常数、3 轨阶层 `NEEDS` / 串行四档消费阈值（`SERIAL_TIER_EPS=0.999`、`OVER_CAP=2.0`）、商人三段结算顺序与 `build_pulse()` 9 步精确不等式断言。
   - 划定 **两条不可触碰硬门禁**（`verify_economy_ui.py` 与 `kb-lint.mjs`，生成器尺寸 `W, H = 576, 590`）与推荐的 Shadow-write 切换策略。
2. **Victoria 3 级历史经济六大支柱绿地架构（`phase1a_opencode_vic3.md`）**：
   - **运行时骨架**：设计全 `f64`、dense index、SoA（Structure of Arrays）零分配内存布局与 6 阶段单线程月度流水线（估算 `~0.66M ops/月 ≈ 1.3–2.0 ms`，远低于 `< 5 ms` 红线），热路径禁用 `HashMap` 与 `powf`，迁移 softmax 采用 max-subtraction 防溢出。
   - **六大支柱数学模型**：
     - Pillar 1：16 专业内部粒度（Peasant ~ Intellectual）+ 识字门槛流动 + 严格向三轨（`pop_tax/production/manpower`）聚合；
     - Pillar 2：8 类建筑槽 + 从既有产量锚反解的 PM 生产函数 + 带上下行摩擦的工资雇佣与 PM 盈利升级；
     - Pillar 3：L0 局部价（shrink 稳态）+ L1 区域价 + L2 MAPI 混合价（接 EU5 Proximity、地形、河/路/港、荒废度）；
     - Pillar 4：五税制（所得税/人头税/田赋/消费税/关税+劳役，默认可退化为 0 行为基线）+ 原样八组阶梯消费与 `SoL_raw` / `SoL_eff` 分离；
     - Pillar 5：Bucket C 轻量反馈（约 16 新增变量/国，含动态 dev、财政净入、激进/忠诚、阶层 Clout、兵池）；
     - Pillar 6：五页 UI 零破坏兼容映射与幂等 `TAU:CMD:*` 扩展指令协议。

### 2.3 Phase 1B 双线工程实现：`tau_core`（`924f432`）与 `wt_native_bridge`（`8910ca5`、`79cdabe`）

1. **泳道 A：`tau_core` Rust Shadow Engine 核心（`native_engine@924f432`，11 文件，+3,626 / -15 行）**：
   - 在完全离线、零第三方重依赖约束下，我独立实现了整套 Rust 模拟核心：
     - `crates/tau_core/src/world.rs`（1,538 行）：完整实现 **Parity 模式**（与 P1a/P2a 数学、两遍贸易、商人三段、串行消费、定价、SoL、极点迁移逐位对齐）与 **Vic3 模式**（16 专业、建筑 PM、MAPI 价格混合、五税与国家财政、激进/忠诚、阶层财富与 Clout），全程使用预分配 scratch 零热路径堆分配。
     - `crates/tau_core/src/persist.rs`（446 行）：实现 `TAUS` 二进制快照序列化/反序列化，带 magic 校验、字节级往返一致性与损坏输入拒绝。
     - `crates/tau_core/src/ui_project.rs`（291 行）与 `ui_keys.rs`（129 行）：构建 **370 个唯一 UI 键**的按需投影器，严格遵守 Phase 1A 缩放表、`mothly_*` 历史拼写与 `dsp_unit_* > 0` 约束。
     - `crates/tau_core/src/json.rs`（270 行）与 `topology.rs`（247 行）：零外部依赖手写 JSON 解析器，编译期嵌入并加载 93 域 / 98 边 / 3,800 省拓扑。
     - `crates/tau_core/src/params.rs`（188 行）、`lib.rs`（235 行）、`tests/engine_tests.rs`（208 行）与 `examples/bench_world.rs`（88 行）。
   - **关键借用检查攻关**：将 `credit_producer` 重构为接收 7 个不相交可变切片引用，消除遍历 `province_slice` 时的 `E0502` 借用冲突且避免任何成员数组克隆；重构 `topology.rs` 边收集顺序解决借用冲突。
2. **泳道 B：`wt_native_bridge` 桥接脚本接线与死脚本清理（两笔原子提交）**：
   - **Commit 1：`wt_native_bridge@8910ca5`（6 文件，+201 / -7 行）**：
     - 新建 `common/scripted_effects/TAU_native_bridge.txt`（59 行）、`decisions/TAU_native_control.txt`（65 行）、`localisation/TAU_native_l_english.yml`（17 行）；
     - 接入 `common/on_actions/NE_dev_on_actions.txt`、`NE_pg_on_actions.txt` 与 `common/scripted_effects/NE_ec_core.txt`，实现 **有 DLL 走原生引擎、无 DLL 无缝回退至原纯脚本** 的双轨安全机制，严格未触碰 4 个受保护 UI 文件。
   - **Commit 2：`wt_native_bridge@79cdabe`（4 文件，-12,818 行）**：
     - 对全仓 **1,559 个文件**逐一检索确认 0 处外部有效调用后，安全删除 `events/NE_zizhi.txt`（9,450 行纯注释）及 `NE_pg_core.txt`（713 行）、`NE_pgn_core.txt`（978 行）、`NE_pgn_transfer.txt`（1,677 行）。

### 2.4 Milestone 7：政府改革与法律本地化补全（合入 `wt_native_bridge@89ef7f3`）

在 M7 并行协作中，我负责补全 `localisation/TAU_native_l_english.yml`（严格保持 UTF-8 with BOM `\ufeff`、LF 换行、`l_english:` 头）：
- 最终输出 **122 / 122 唯一键**（0 重复键、0 引号/颜色标记失衡）：
  - 全部 **22 / 22** 项政府改革 `_tau_tt` 提示与 `NE_law_00_common.txt` 逐一对齐，标注精确的 `TAU:CMD:TAX`（0–30%、战时 32% 覆盖）、关税/运费（自由 2%/3%、均衡 5%/5%、保护 12%/8%）与工坊补贴（0/250/400/600）数值，且如实注明 `law_econ_currency_convert_tau_tt` 引擎侧无对应修正；
  - 全部 **15 / 15** 项 `TAU_law_*` 修正标题与描述、`12 + 12` 项 `TAU_vic3_*` 修正及原有 70 个控制台/决议/事件键完整保留；
  - **主动防错核验**：查证提示词中提及的 `[Root.TAU_tax_rate.GetValue]` 与 `[Root.TAU_avg_sol.GetValue]` 在全仓并不存在，果断保留现行有效的 11 个 `NE_ec_*` 占位符，避免引入实机无效宏。

### 2.5 M7 后实机 Bug 诊断与 Milestone 8（Lane 2）MT 全接管脚本规划

- **Step 935（实机三 Bug 只读诊断）**：针对杭州 `#684` 生产页单位口径混排、换省空白与表头异常、湖州 `#5299` 人口异常流失三项实机问题，拆分三路代码调查范围（`ui_project.rs` / `NE_ec_core.txt`、`bridge.rs` / `build_economy_ui.py` / `NE_province_ui.txt`、`world.rs` 迁移与年度起点时点）协助快速锁定根因。
- **Step 990（M8 Lane 2 核查与实施蓝图 → 落地于 `wt_native_bridge@96abd56`）**：
  - 在 Plan 模式下对全部 6 个目标脚本文件完成了逐行只读核验并给出精确施工方案：
    1. 核对 `common/static_modifiers/NE_static_modifiers.txt` 与原版 `00_static_modifiers.txt:273-285` 的 `development` 块差异，规划将 `provincial_tax_income` / `provincial_production_size` / `manpower` / `development` 的直接税/产/兵/水手/军限收益归零；
    2. 核验 `NE_on_actions.txt:601-683` 已存在 `on_siege_won_province`，确定采用**块内合并**而非新建同名块（避免 Clausewitz 覆盖失效）；
    3. 核验 **39 项可见修正**（7 实收税 + 6 贸易值 + 6 兵源军限 + 5 水手海限 + 4 行政维护 + 9 基建 + 2 军需紧缺）与降序 `check_variable`（`>=` 语义）二进制位掩码解码逻辑；
  - 该 6 文件完整方案随后在主线直接按蓝图落地并合入 `wt_native_bridge@96abd56`（`NE_static_modifiers.txt`、`TAU_mt_modifiers.txt`、`TAU_mt_apply.txt`、`TAU_native_bridge.txt`、`NE_on_actions.txt`、`TAU_native_l_english.yml`）。

---

## 三、技术原理与关键决策

1. **从“前代 VEH 扫链失败”到“Shadow Rust SoA 引擎”的范式转移**：
   - 我在 `phase0_prior_re_postmortem.md` 中的量化取证证明：哪怕将前代 VEH 内存扫描优化到极限（`~0.5 s/月 = 6 s/年`），仍比纯 EC 脚本（`4.0 s/年`）更慢。只有将 B 桶全部 874 个状态变量整体迁入 Rust 连续 SoA 内存、彻底消灭对 EU4 链表的全图扫描，才能将单月计算压进 `< 5 ms` 量级。
2. **零外部依赖、零热路径分配的 `tau_core` 工程约束**：
   - 在离线编译环境中手写 `json.rs` 并嵌入 93 域拓扑，用 dense 数组下标替代 `HashMap`，用预分配 scratch 和不相交切片借用替代克隆，使 `tau_core` 从首版起即稳定保持 `< 4.5 ms` p99，为后续 M2–M9 叠加大量 Vic3/MT 复杂机制留足性能余量。
3. **双轨自动回退与门禁零漂移纪律**：
   - 在 `wt_native_bridge@8910ca5` 中严格以 `1 = { check_variable = { which = TAU_native_active value = 1 } }` 隔离原生路径与纯脚本回退路径；所有脚本与死代码清理均以 `verify_economy_ui.py` 与 `kb-lint.mjs` 双绿灯作为不可妥协的验收底线。

---

## 四、实测验证结果与遗留/后续交接项

### 4.1 实测验证结果

| 验证项 | 实测结果 |
| --- | --- |
| **`tau_core` 单元测试（`924f432`）** | `cargo test -p tau_core --offline`：**9 passed / 0 failed**（含 93 域/98 边/3,800 省拓扑、370 唯一 UI 键与 `mothly_*` 拼写校验、Parity & Vic3 各 120 月会计残差、`TAUS` 字节级快照往返与指令驱动测试）。 |
| **`tau_core` Release 基准（`924f432`）** | 480 样本 + 24 月预热：Parity **`p50=2.938ms / p95=3.694ms / p99=4.013ms / max=4.431ms`**；Vic3 **`p50=3.152ms / p95=3.849ms / p99=4.313ms / max=5.737ms`**（双模式 PASS `< 4.5ms`）。 |
| **`wt_native_bridge` 接线与清死（`8910ca5` / `79cdabe`）** | 清除 4 文件共 **12,818 行** 零引用死脚本；5 个 `.txt` 均无 BOM 且 `{}` 平衡；`verify_economy_ui.py`（15 精灵、5 页、904 唯一 GUI 元素）PASS；`kb-lint.mjs`（23 笔记、89 相对链接、163 双链、1 实机契约）**0 错误 PASS**。 |
| **M7 本地化校验（`89ef7f3`）** | `TAU_native_l_english.yml` UTF-8 BOM + LF、**122 / 122 唯一键**、22/22 改革提示与 15/15 法律修正 0 缺失、0 颜色/引号失衡。 |
| **M8 脚本蓝图落地（`96abd56`）** | 39 项 MT 修正与 `TAU_mt_apply.txt` 二进制解码、围城与投资钩子全量通过括号、引用与 BOM 校验。 |

### 4.2 遗留问题与后续 M8.5 / M9 交接承接情况

1. **`tau_core` 架构基座持续演进（M2 → M9）**：我建立的 SoA 数据布局、93 域拓扑、370+ UI 投影框架与 `TAUS` 快照体系一路承接了 M2（`ec2d556`）至 M9（`198ed41`）的全部迭代，经历多轮循环融合、气候波动、MT 掩码、真实建筑与疫病传播扩展后，至 M9 依然保持 `42/42` 测试通过与 Vic3 `p99 = 3.691ms`（比初版 `4.313ms` 更快）。
2. **M8 39 项修正的精简与重标定（已在 M8.5 `17b9d17` 完成）**：M8 脚本层落地了 9 项 `TAU_infra_*` 基建修正；实机验证后发现其与苍龙自有建筑体系重复，M8.5 已彻底清除这 9 项修正并改为 `TAU_bldg_econ` / `TAU_bldg_civic` 同步 31 座苍龙真实建筑，同时重标定 `TAU_mt_mp_*`（`0.25k MP / 0.35 FL`）并补充 `events/TAU_bootstrap_events.txt` 解决开局次日 50% 初始人力/水手补齐。
3. **M9 Tier 2 钩子与解码扩展（已在 M9 `2dfb995` 完成）**：在 M8 建立的 `TAU_mt_modifiers.txt` / `TAU_mt_apply.txt` / `NE_on_actions.txt` 骨架上，M9 顺利追加了 5 项饥荒/疫病/阶层集权修正、3 个战役伤亡 `on_actions` 钩子及 `TAU_crisis_mask` / `TAU_state_build_cmd` / `TAU_est_stance` 解码。
4. **M8 Lane 2 代理模式提醒**：我在 Step 990 运行时处于只读 Plan 模式，交付了完整的核查与施工蓝图但未直接写盘，由主代理按蓝图完成最终落盘与提交——后续如需外部代理直接修改脚本，派发时需确认代理处于可写执行模式。
