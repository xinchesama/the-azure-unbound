# 总控架构师（Antigravity）完整工作总结

- **项目名称**：苍龙未缚 · The Azure Unbound（EU4 v1.37.5.0 深度重构）
- **角色定位**：总控架构师（Orchestrator）与端到端交付负责人
- **工作周期**：2026-11-19 至 2026-11-21
- **核心仓库与最终基线**：
  - `native_engine`（`main`）：`198ed41`（Rust 原生影子经济引擎 + WinMM 零开销桥接 DLL）
  - `wt_native_bridge`（`feat/native-shadow-engine`）：`2dfb995`（EU4 脚本、建筑钩子、修正与 6 屏 UI 生成器；保持 `gameplay_ui/main` 零污染于 `e10cc73`）
  - `assets_map`：`2befd4d`；`history`：`1d2a976`
  - 实机同步快照 `EU4/mod/the_azure_unbound`：`237e801`
  - 实机部署 DLL：`E:\SteamLibrary\steamapps\common\Europa Universalis IV\winmm.dll`（180 命名导出 + `@2 NONAME`，SHA-256 `FAB918AEFEE0D6E2EAB11B35A70816D800823BE1C5764AC76F2A2D6B1D80F20F`；严守红线，未触碰 `version.dll` 汉化补丁与 `eu4.exe`）

---

## 一、总体架构目标与演进路线

本项目围绕**「在 EU4 v1.37.5 引擎上实现堪比 MEIOU & Taxes v3.0（MT）与 Victoria 3 / EU5 的历史经济/人口/阶层真实性，同时把月度核心计算耗时控制在 5ms 以内」**这一目标，完成了从纯脚本重构调研到原生 Rust 影子引擎落地、激进 MT 全接管、苍龙真实建筑体系对接、原版风多屏 UI 像素级重建、以及 MT 二阶历史真实机制闭环的全链路工程交付。

### 核心架构原则
1. **零侵入双模兼容**：通过 Windows DLL 搜索顺序加载私有 `winmm.dll` 代理，仅拦截 `CLogEffect` 特定 `TAU:*` 协议前缀，绝不修改 `eu4.exe` 或 `version.dll`；若未安装 DLL，模组脚本自动按 `TAU_native_active` 哨兵无缝回退至纯脚本路径。
2. **Rust 影子计算 + EU4 增量回写**：全图 3,800 省 × 93 市场 × 8 类商品 × 3 社会阶层的月度市场出清、价格发现、生产消费、人口迁移与危机演化全部在 Rust `tau_core` 内核中完成（`p99 < 3.7ms/月`）；仅将发生变化的变量与脏省位掩码差量回写至 EU4 内存。
3. **单一真相源与生成器驱动**：所有 GUI 界面、自定义脚本控件与本地化严禁手改生成产物，统一由 `tools/build_economy_ui.py` 与 `tools/build_country_ui.py` 幂等生成，并执行 `verify_economy_ui.py`、包围盒防重叠、470 项跨泳道符号对齐与 `kb-lint.mjs` 自动化门禁。
4. **多代理并行泳道调度**：通过严格的只读调研先行 + 无文件重叠的三泳道并行开发（泳道 1 Rust 引擎 / 泳道 2 EU4 脚本与建筑 / 泳道 3 UI 生成器），把端到端迭代周期大幅压缩并确保每次集成零冲突。

---

## 二、全阶段与里程碑完成清单（Phase 0 → Milestone 9）

### 阶段 0 & 阶段 1A：底层侦察、契约测绘与架构定型
- 统筹调度 `Codex` 与 `OpenCode` 完成 EU4 v1.37.5 二进制/工具链侦察、既有重构失败档案复盘（`phase0_prior_re_postmortem.md`）、361+ UI 变量契约盘点（`phase0_opencode_contract.md`）、重脚本瓶颈审计（`phase0_opencode_forensics.md`）、`CLogEffect` 与内存结构体静态逆向（`phase1a_codex_re.md`）、P1a/P2a 精确数学模型提取（`phase1a_opencode_ui_math.md`）与 Vic3 历史真实架构蓝图（`phase1a_opencode_vic3.md`）。
- 亲自初始化 `native_engine` Workspace 与 `tau_bridge_api` 跨模块契约（`4b13e83`），提取并固化 3,800 省拓扑注册表、贸易拓扑与 180+1 WinMM 导出表（`81c68e1`）。

### 阶段 1B → Milestone 1：原生影子引擎首版打通与实机联调
- 协调完成 `tau_core` 影子引擎（`924f432`）、`tau_winmm` 180 导出 WinMM 代理与 SEH 安全内存扫描（`f17c392`）以及 `wt_native_bridge` 独立工作树接线（`8910ca5`）。
- 主导清理 12,818 行死脚本（`NE_zizhi` 及未引用 `NE_pg/NE_pgn`，`79cdabe`）、消除 3,800 省开局变量膨胀并支持 `-observe` 观察者模式（`8f302ba`）、打通 Vic3 MAPI 定价、稀疏反馈回写与侧车存档自动恢复（`30d5435`、`9bd038e`）。

### Milestone 2 → Milestone 6：Vic3 多部门经济深度演进与全模组性能治理
- **Milestone 2（`ec2d556` / `f63e6c0`）**：落地多部门经济、恩格尔定律（Engel's Law）、循环融合优化（`p99 < 4.6ms`）、EU5 `proximity` 接入 MAPI、按国家区分的税率/关税/补贴政策及有机发展度反馈。
- **Milestone 3（`449dcad` / `6be9116`）**：实现 Vic3 AI 经济总督、O(1) `prov_tax_rate` 查询、识字率驱动的原工业化、规模归一化激进/工业修正与 `TAUS v2` 快照。
- **Milestone 4（`4e964c5` / `545224d`）**：加入识字率 TFP、收成季节性、战争占领冲击、跨域人口迁移、p99 尾延迟平滑、四大阶层霸权/财政修正与动态 Vic3 经济事件。
- **Milestone 5（`cf532c0` / `2624401`）**：扩充 `realism_report` 至 100 年大分流与战争占领压测；补齐国家 Vic3 账簿事件、首都 PM 切换、战时经济复员与完整 v1.37 本地化。
- **Milestone 6（`8234d3a` / `37764f2`）**：实现四时代长期演化与区域气候波动、将缓存占用压至 `1.5MB/月`；同时彻底治理全模组非经济脚本瓶颈——清除 O(N²) `on_yearly_pulse` 与 19,931 行 `MTTH=1` 轮询事件（净删 18,137 行脚本）。

### Milestone 7：用户实机 5 大问题集中修复与政府改革接管（`1a88726` / `89ef7f3`）
针对用户实机截图与反馈的 5 项问题逐一闭环：
1. 修复人口年净变化错误显示为总人口、且点击“计算本省”篡改人口的问题（引入 `pop_year_start` 锚点与 `TAUS v3`）；
2. 将 22 项苍龙既有政府改革法律直连 Rust 引擎，新增 15 项可见 `TAU_law_*` 国家修正取代临时决议；
3. 将经济刷新改为月度自动刷新，开局 Day-1 自动全图快照，打开经济面板不再需每次手点“计算本省”；
4. 修正杭州 `#684` 城市岗位承载力与面板货币/占比/就业口径，止住生活水平异常持续滑坡；
5. 调度 WorkBuddy 将经济面板底层框 `NE_ec_frame` 改为 `alwaystransparent = no` 彻底阻断鼠标穿透点击背后省份。

### Milestone 8：激进 MT 全接管 + 3 项实机 Bug 修复 + 6 屏原版风 UI 扩展（`030e933` / `96abd56`）
- 统筹 Codex（MT v3.0 架构深度调研 `codex_report.md`）、WorkBuddy（EU4 UI 通用制作方法论与原版素材调研 `workbuddy_ui_report.md`）与 OpenCode（实机三 Bug 诊断），制定激进 MT 全接管方案并分三泳道落地：
  - 归零 `NE_static_modifiers.txt` 基础发展度自带产出，由 Rust 二进制修正全权驱动税收、商贸值、兵源、陆海上限、官僚州维护与军需紧缺；
  - 根治生产页单位混排、换省空白/表头 `[This.GetTradeNodeName]` 显示异常及湖州 `#5299` 人口月度迁移率未 `/12.0` 导致的异常负增长；
  - 接入围城劫掠（`on_siege_won_province` → `TAU:CMD:SIEGE`）、私人阶层自主投资、工坊 PM 切换与 `TAUS v4` 战役指纹；
  - 扩展 `provinceview`、`NE_ec_panel`、`countryeconomyview`、`countryestatesview`、`countrymilitaryview`、`topbar` 共 6 屏 UI。

### Milestone 8.5：真实苍龙建筑全接入 + 兵限/人力双重自治惩罚根治 + 4 国家界面像素级重构（`00036b2` / `17b9d17`）
针对用户 M8 实机反馈的 7 张截图，亲自主导 2 路只读深度调研 + 3 路并行重构：
1. **彻底替换重复基建修正**：删除全部 9 项 `TAU_infra_*` 修正，接入苍龙 31 座真实建筑（道路 4 级、水利 3 建筑免槽位、港口 4 级、工坊/市场/行政/文教/医馆/军营）的事件同步（`TAU_bldg_econ` / `TAU_bldg_civic` + `TAU:CMD:BLDG`），所有玩家与阶层投资改为真实 `add_building`。
2. **根治大明陆军上限=5、开局人力=600 与单位错乱**：定位并移除 `mt_outputs()` 对 `proximity` 的双重自治惩罚，按苍龙高自治与天命度结构重标定 4 组 MT 二进制位权；新增次日一次性全图 50% 初始人力/水手补齐事件 `TAU_bootstrap.1`；修正国家军事面板有效自治加权与单位（彻底消除 `99500k` / `44.75k`）。
3. **像素级无重叠重建 4 个国家界面**：参照 MT v3.0、万方景明、安本纳尔、MIIDE、PopDisplay 五大标杆 Mod，将 `topbar.gui` 全国人口迁至 `(924, 6)` 右侧外挂徽章并加同名哑 `custom_button` 根治 `scriptable_gui.cpp:38` 刷屏；三大国家界面全员撤出 `y=31..72` 顶栏标签禁区，子页签统一移至标题带右侧空位，所有动态文本框改 `text = ""` + `ne_ec_c_pop >= 0.001` 门控根治 `ck2text.cpp:267`。

### Milestone 9：MT 二阶历史真实机制闭环 + 国家自动基建投资器 + `TAUS v5`（`198ed41` / `2dfb995`）
继续以三泳道并行交付 MT 二阶历史真实机制：
1. **战场伤亡与占领人口损耗**：`on_battle_won_province` / `on_battle_lost_country` / `on_battle_won_country` → `TAU:CMD:BATTLE:0/1/2` + 月度占领人口损耗，实时统计年度战损人口 `ne_ec_c_war_loss`。
2. **饥荒、疫病波状传播与官方赈灾**：在 `topology.rs` 建立 O(1) CSR 邻省邻接表，实现粮食缺口饥荒累积、确定性疫病爆发与沿邻省波状传播（受 `NE_clinic`/`NE_hospital` 与水利抑制、10 年免疫冷却）、可见 `TAU_famine_severe` / `TAU_epidemic_outbreak` 省修正与 `TAU:CMD:RELIEF` 官方赈灾开关。
3. **阶层集权阻力与政通人和**：基于贵族/教士权势占比、满意度与激进派输出 `TAU_est_stance`（`-2..+1`），映射可见 `TAU_est_friction_2`（强藩抗命）/ `TAU_est_friction_1`（豪强掣肘）/ `TAU_est_harmony_1`（政通人和）修正并在阶层矩阵页展示。
4. **国家自动基建投资器（MT Auto-Investor）**：在经济关税·补贴页新增「关闭 / 保守 / 积极」与「官方赈灾」四枚互动按钮；每年 1 月由 Rust 按 `人口 × (1 - 自治)` 自动挑省下发 `TAU_state_build_cmd`，守住国库安全红线后扣真国库造真实苍龙建筑。
5. **持久化升级**：升级 `TAUS v5` 完整保存二阶危机/战损/政策状态，并保持对 v1..v4 存档 100% 向后兼容。

---

## 三、全量集成验证与实机部署记录

由总控架构师在每个里程碑合拢后亲自执行跨泳道集成审计与发布：
- **跨泳道符号绑定审计**：全部 **470 / 470** 条 UI 本地化变量引用 100% 匹配 Rust 与 EU4 脚本，零缺漏；全部 RPC 命令与共享变量双端一致。
- **Rust 全量测试与基准**：`cargo test --workspace --offline`（`-Dwarnings`）**42 / 42 PASS，0 警告**；`bench_world --diag`（3,800 省 × 93 市场，480 月）Parity `p99 = 2.138ms`、Vic3 **`p99 = 3.691ms`**（稳居 `< 5.0ms` 预算内）；`realism_report` 50 年人口 `+34.83%`、100 年战争占领压测 `+76.56%`，最大守恒残差 `1.51e-9`。
- **UI 与知识库门禁**：`verify_economy_ui.py` PASS（930 控件）；6 份国家界面生成物二次运行 100% 字节幂等、两两包围盒 0 重叠；`kb-lint.mjs` PASS（23 篇笔记、156 相对链接、163 双链，0 错误）。
- **实机安全部署**：核验 `eu4.exe` 已退出后执行 `uninstall_native.ps1` + `install_native.ps1`（SHA-256 双向核对一致）与 `sync_to_eu4.ps1 -GameplayPath ..\wt_native_bridge`（快照 `237e801`），更新 `.ai/progress.md` 与 `.ai/feature_list.json`。

---

## 四、所有已派发代理的工作总结索引

本目录下已完整归档所有参与过本项目的外部协作代理与内部并行子代理的独立工作总结：

| 编号 | 文件名 | 代理角色 | 覆盖阶段 |
|---|---|---|---|
| 00 | `00_总控架构师_Antigravity_完整工作总结.md` | 总控架构师（本文档） | Phase 0 → Milestone 9 全程 |
| 01 | `01_外部代理_Codex_完整工作总结.md` | 外部代理 Codex（逆向 / WinMM / MT 架构 / M8 Rust） | Phase 0 / 1A / 1B / M8 |
| 02 | `02_外部代理_OpenCode_完整工作总结.md` | 外部代理 OpenCode（契约 / `tau_core` / M7 & M8 脚本） | Phase 0 / 1A / 1B / M7 / M8 |
| 03 | `03_外部代理_WorkBuddy_完整工作总结.md` | 外部代理 WorkBuddy（EU4 UI 方法论 / M7 & M8 6 屏 UI） | Phase 0 / M7 / M8 |
| 04 | `04_子代理_M8.5_UI调研研究员_工作总结.md` | UI 架构调研研究员（5 大 Mod 对照蓝图） | Milestone 8.5 调研 |
| 05 | `05_子代理_M8.5_建筑与MT平衡研究员_工作总结.md` | 苍龙建筑与 MT 数值平衡研究员 | Milestone 8.5 调研 |
| 06 | `06_子代理_M8.5_Rust引擎工程师_工作总结.md` | 泳道 1：Rust 引擎工程师（真实建筑同步与兵限校准） | Milestone 8.5 实施 |
| 07 | `07_子代理_M8.5_EU4建筑与脚本工程师_工作总结.md` | 泳道 2：EU4 建筑与脚本工程师（31 建筑钩子与次日人力） | Milestone 8.5 实施 |
| 08 | `08_子代理_M8.5_UI像素级重建工程师_工作总结.md` | 泳道 3：UI 像素级重建工程师（4 国界 + 生产页建筑按钮） | Milestone 8.5 实施 |
| 09 | `09_子代理_M9_Rust引擎工程师_工作总结.md` | 泳道 1：Rust 引擎工程师（二阶 MT 机制与 `TAUS v5`） | Milestone 9 实施 |
| 10 | `10_子代理_M9_EU4脚本与修正工程师_工作总结.md` | 泳道 2：EU4 脚本与修正工程师（疫荒/集权/战役钩子） | Milestone 9 实施 |
| 11 | `11_子代理_M9_国家界面UI集成工程师_工作总结.md` | 泳道 3：国家界面 UI 集成工程师（自动投资/赈灾/战损 UI） | Milestone 9 实施 |
