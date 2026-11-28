# 外部代理工作总结：Codex（系统底层、逆向桥接、MT 玩法调研与 M8 Rust 全接管引擎）

> **代理标识**：`codex`（经 `codeg-mcp` 外部代理调度接入）  
> **所属项目**：《苍龙未缚》（The Azure Unbound，EU4 v1.37.5.0 原生影子经济引擎重构）  
> **报告口径**：本人（Codex 外部代理）基于实际产出的只读研究报告、原生引擎 Git 提交与主会话委派记录整理的完整工作总结。所有路径、地址、提交哈希与实测数据均核对自原始产物。

---

## 一、代理身份、分工定位与派发任务总览

### 1.1 角色与职责边界

在《苍龙未缚》的跨代理并行协作体系中，我（**Codex**）承担 **系统底层与逆向工程主程（Systems & Reverse-Engineering Lead）** 与 **高复杂度 Rust 核心引擎主实现者** 的职责，聚焦四个硬核方向：

1. **二进制静态逆向与工具链核验**：在不触碰游戏运行状态、不修改 `eu4.exe` 与既有汉化补丁 `version.dll` 的前提下，静态测绘 EU4 `v1.37.5.0 Inca` 的 PE 结构、内存布局、`CLogEffect` 入口、原生变量读写 ABI 与选省面板指针链。
2. **零开销 WinMM 代理桥接层（`tau_winmm`）**：用 Rust MSVC 实现 180 具名导出 + 1 仅序号导出（`#2`）的 `winmm.dll` 代理、`CLogEffect::Execute` 26 字节 inline detour、SEH 安全内存读取器及一键构建/安装/卸载脚本。
3. **MEIOU & Taxes（MT v3.0）玩法耦合机制研究**：对标 Workshop `2630437525` 与苍龙实机日志，诊断“只有数据展示、未真影响游戏”的结构性短板，规划 Tier 1 / Tier 2 历史真实闭环路线。
4. **Milestone 8 Rust 全接管核心引擎实现**：将 MT 级实收税、实体贸易值、兵源/军限、水手/海限、官僚维护、围城劫掠、基建投资、阶层自主投资、月度迁移修复、开局全图首日 UI 投影与 `TAUS v4` 战役指纹快照落地到 `native_engine/`。

### 1.2 按阶段/里程碑派发任务时间线

| 阶段 / 里程碑 | 派发时间（UTC） | 主会话步骤 / 子会话 | 派发形式 | 任务主题 | 核心产出 / 提交哈希 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| **Phase 0** | 2026-11-19 19:57 | Step 53 / `conv=7` | `delegate_to_agent`（只读） | Rust Windows x64 工具链与 `eu4.exe` PE/IAT/RTTI 静态侦察 | `scratch/phase0_codex_binary.md`（7,993 B） | 已完成 |
| **Phase 1A** | 2026-11-19 20:17 | Step 107 / `conv=14` | `delegate_to_agent`（只读） | 零开销影子引擎桥接静态逆向规格（RVA/结构体/ABI/WinMM 转发） | `scratch/phase1a_codex_re.md`（13,655 B） | 已完成 |
| **Phase 1B** | 2026-11-19 20:33（Step 193 续跑） | Step 164 / `conv=17` | `delegate_to_agent`（工程） | 实现 `crates/tau_winmm` 代理、Detour、SEH 内存层与部署脚本 | `native_engine@f17c392`（14 文件，+1,921 / -1 行） | 已完成 |
| **M7 后深化调研** | 2026-11-20 09:34 | Step 940 / `conv=28` | `delegate_to_agent`（只读） | MT v3.0 六大闭环机制拆解与苍龙 Tier 1 / Tier 2 玩法耦合方案 | `scratch/codex_report.md`（20,858 B） | 已完成 |
| **Milestone 8（Lane 1）** | 2026-11-20 09:58 | Step 990 / `conv=31` | `delegate_to_agent`（工程） | Rust MT 全接管引擎、3 项实机 Bug 修复、Day-1 全图投影与 `TAUS v4` | `native_engine@030e933`（14 文件，+1,637 / -234 行） | 已完成 |
| **Milestone 9 看板排期** | 2026-11-20 11:14 | Step 1053 | `create_work_task`（Task #3） | M9 Tier 2 MT 真实化待办入队（战损回扣、饥荒疫病、自动投资、阶层阻力） | Codeg Task #3（后续在主线 M9 `198ed41` 接续落地） | 已排期交接 |

---

## 二、各阶段详细完成的工作内容

### 2.1 Phase 0：二进制与工具链只读侦察（`phase0_codex_binary.md`）

在零修改、不启动游戏的前提下，我对本机编译环境和目标二进制 `E:\SteamLibrary\steamapps\common\Europa Universalis IV\eu4.exe` 进行了系统静态核查：

- **双 Rust x64 `cdylib` 工具链确认**：
  - **首选 `x86_64-pc-windows-msvc`**：`rustc` / `cargo 1.100.0`、`rustup 1.29.3`，VS 2022 Build Tools `17.14.45`（含 x64 `cl.exe` 与 `link.exe 14.44.35230.0`），Windows SDK `10.0.19041.0` 与 `10.0.26100.0` 齐全，仅需通过 VS 2022 x64 开发者环境注入 `link.exe`。
  - **备选 `x86_64-pc-windows-gnu`**：本机 `ascii-gnu` 工具链（`E:\kanhw\_rust-gnu`，MinGW-w64 GCC `14.2.0` / GNU ld `2.44`）与 `C:\Program Files\LLVM\bin`（`lld-link 23.1.5`、`llvm-objdump 23.1.5`）均可用。
- **目标样本 PE 与依赖测绘**：
  - 样本大小 `39,429,120` 字节，SHA-256 `97dd63a811487fbe2c917f2c15b1e68f7222bef74a833889cf943c8010049d5e`，AMD64 PE32+，`ImageBase 0x140000000`，入口 `0x1A337C8`，时间戳 `2024-10-03 09:58:17 UTC`，Steam App `236850` / Build `15918133`。
  - 直接导入表含 **22 个 DLL、756 项导入**（无延迟导入），包含 `VERSION.dll` 与 `WINMM.dll`；同时发现游戏根目录已存在 966,144 字节的 x64 `version.dll`（PDB 指向 `EU4-Unicode-Patch`），明确提出绝不能占用 `version.dll` 的边界。
- **字符串、RTTI 与入口定位**：
  - `.data` 中识别 507 个 MSVC `TypeDescriptor`，确认 `CProvince` 等核心游戏类未保留精确 RTTI，但定位到 `on_monthly_pulse`（`0x1CCD2F8` → 注册例程 `0x946E00`）、`CSetVariableEffect::Execute`（`0x66329D`）、`CChangeVariableEffect::Execute`（`0x663773`）、控制台 `run`（`0xE4F1D0`）及 `open_province_view` / `province_view` 引用。
- **桥接策略前瞻建议**：针对此前原生人口方案比脚本慢的历史教训，率先提出 **“Rust 自有连续状态 + 低频月边沿批量采样 + 单省按需 UI 投影 + 每帧渲染零回调”** 的架构方向。

### 2.2 Phase 1A：零开销影子引擎静态逆向规格（`phase1a_codex_re.md`）

结合 `llvm-objdump 23.1.5` 静态反汇编与历史 C 原型提交 `9e4042f6` 交叉校验，我输出了可直接指导 Rust 编码的精确二进制规格：

1. **`CGameState`、省份数组与日期固定链**：
   - `gs = read_ptr(exe + 0x233FE78)`（`0x74C080` 分配 `0x7518` 字节并写入该全局槽）。
   - `province_base = read_ptr(gs + 0x1CA8)`，`province = province_base + province_id * 0x2E10`。
   - **关键纠偏**：纠正历史早期探针的偏移误解——以原生数组槽位为基准，省份 ID 位于 **`+0x20`**（非 `+0x00`），变量容器 `variable_list` 位于 **`+0x238`**（哨兵 `+0x250`、计数 `+0x258`），国家变量容器位于 `country + 0x330`；遍历上界由 `([gs+0x1C98] - [gs+0x1C90]) / 8` 给出。
   - 游戏日期小时数位于 `[gs + 0x1DD0]`（初值 `0x029C77F8` 对应 `1.1.1`，每天 24 小时、每年 365 天），同时修正历史注释中写入指令地址 `0x74C8D6` 的笔误为 `0x74CED6`。
   - 确认 20 字节特征码门位于 `RVA 0x0A131C`（fail-closed 版本校验门）。
2. **`CLogEffect::Execute` 与 Win64 ABI**：
   - 从 `.data` token `0x29B7`（`"log\0"`）追至工厂 `0x5DEC50` → 虚表 `0x1C90308` → `+0x78` 执行方法 **`RVA 0x6AE3F0`**。
   - 核验前 32 字节指令：最短可容纳 14 字节绝对跳转的完整边界为 19 字节（`0x6AE403`），覆盖完整栈帧序言为 **26 字节**（续执行 `0x6AE40A`），均无 RIP 相对操作数或相对分支，可直接安全搬迁至 trampoline。
   - 定位 `this + 0x38` 的 32 字节 SSO 字符串布局（`cap < 16` 内联、`+0x10 len`、`+0x18 cap`），支持在进入本地化与日志格式化之前 O(1) 拦截 `TAU:` 前缀指令。
3. **`CEventScope` 与原生变量读写 ABI**：
   - 省作用域取 `i32[scope + 0x28]`；国家通过 `country_table = read_ptr(read_ptr(exe + 0x233D8D0) + 0x118)` 与 `sign_extend_i16((tag >> 32) & 0xFFFF)` 查表。
   - 定位原生变量写入口 **`RVA 0xD7C450`**（`RCX=variable_list*`, `RDX=&key_str`, `R8=&i32_fp`）与读入口 **`RVA 0xD7C3B0`**（缺键写 `0`），证实节点大小为 `0x38` 字节（历史探针 `0x40` 步长会漏节点），且缺键插入由游戏自身分配器完成，避免跨 CRT 堆破坏。
4. **省份固定只读字段与客户端选省链**：
   - 从 `CProvince` 存档写方法 `0x9D6E60` 核验：`+0x3E0/+0x3E4/+0x3E8`（基础人力/税/产 `i32×1000`）、`+0x428`（存档自治度）、`+0x42C`（荒废度）、`+0x458`（贸易品对象指针，`+0x10` 为 ID）、`+0x468/+0x470`（拥有者/控制者 tag）、`+0x958` bit `0x10`（`is_city`）。
   - 核验常规客户端选省固定链：`gs+0x1E00`（虚表 `0x1CB8460`）→ `+0x1220`（manager）→ `+0x10`（view）→ `+0x958`（当前选中 `CProvince*`），并附可见性虚方法 `0x1348370`。
5. **WinMM 转发安全边界**：
   - 实查系统 `System32\winmm.dll` 为 **180 个具名导出 + 1 个仅序号导出 `#2`**；明确禁止在持有加载器锁的 `DllMain` 内调用 `LoadLibraryExW`，确定采用冷桩懒解析 + 间接跳转表设计。

### 2.3 Phase 1B：`tau_winmm` 代理与原生桥接实现（`native_engine@f17c392`）

基于 Phase 1A 规格，我在 `native_engine/crates/tau_winmm/` 与 `native_engine/scripts/` 下完成了 **14 个文件、+1,921 / -1 行** 的完整系统层交付：

- **180+1 导出 WinMM 零开销代理**：
  - [`crates/tau_winmm/build.rs`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/build.rs)（56 行）：从 `winmm_exports.txt` 自动生成 `.def`、Rust 导出名表 `exports.rs` 及 x64 汇编快/慢桩 `exports.s`。
  - [`crates/tau_winmm/src/proxy.rs`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/src/proxy.rs)（76 行）与 [`crates/tau_winmm/src/x64.s`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/src/x64.s)（94 行）：常规热路径仅执行单次间接跳转；首次冷调用经 `tau_winmm_cold`（含 `.seh_proc` 栈帧展开信息，完整保存 Win64 `rcx/rdx/r8/r9` 与 `xmm0..xmm3`）通过 `GetSystemDirectoryW` + `LoadLibraryExW` + `GetProcAddress` 一次性填充原子跳转槽，彻底规避 `DllMain` 加载器锁死锁。
- **Fail-Closed 特征码门与 `CLogEffect::Execute` Detour**：
  - [`crates/tau_winmm/src/hook.rs`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/src/hook.rs)（391 行）：校验 `RVA 0x0A131C` 20 字节特征码与 `0x6AE3F0` 26 字节序言，失配立即 fail-closed 退出不改动任何代码页；匹配则构建可执行 trampoline 并写入 14 字节绝对跳转，用 `catch_unwind` 包裹回调防止 panic 穿透至 C++ 宿主。
- **SEH 保护内存访问与桥接调度**：
  - [`crates/tau_winmm/src/win32.rs`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/src/win32.rs)（158 行）与 [`crates/tau_winmm/src/eu4_mem.rs`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/src/eu4_mem.rs)（468 行）：基于 SEH 保护封装任意地址读、3,800 省批量采集、选省面板指针解析、以及原生 `0xD7C450`/`0xD7C3B0` 变量读写。
  - [`crates/tau_winmm/src/bridge.rs`](file:///C:/Users/阚浩伟/Documents/ChatGPT/知识库构建/projects/the_azure_unbound/native_engine/crates/tau_winmm/src/bridge.rs)（329 行）、`config.rs`（104 行）、`log.rs`（55 行）：解析 `TAU:` RPC 指令、驱动 `tau_core::World` 步进与按需 UI 投影，并记录微秒级分阶段遥测日志（`tau_native.log`）。
- **一键构建与安全部署脚本**：
  - `scripts/build_release.ps1`、`scripts/install_native.ps1`、`scripts/uninstall_native.ps1`、`scripts/native_install_common.ps1`，严格只部署/卸载 `winmm.dll` 与 `tau_native.ini`，绝不触碰 `version.dll` 与 `eu4.exe`。

### 2.4 M7 后深度调研：MT v3.0 玩法耦合研究（`codex_report.md`）

在 Milestone 7 之后，针对“数据展示充分但未真实耦合 EU4 玩法”的核心批评，我对照本机 Workshop `2630437525`（MT v3.0）源码、三篇知识库笔记与苍龙 `native_engine@1a88726` / `wt_native_bridge@89ef7f3` 及本机实机日志 `tau_native.log`，产出系统化耦合研究报告：

- **拆解 MT 六大真实玩法闭环**：
  1. 财政/生产/贸易：`00_static_modifiers.txt` 压低原版开发度直接收益，经常性税经 `Stat_TaxVal_*` 写入 `tax_income` / `global_tax_income`，州行政维护走 `local_state_maintenance_modifier`，实体贸易经 `TN_TradeVal_*` 写 `trade_value`，现金投资/劫掠走真实 `add_treasury`（AI 留 12 月储备）。
  2. 人口/征募/军限：六大阶层分别建可役池，经 `local_manpower`、`land_forcelimit`、`local_sailors`、`naval_forcelimit` 交还原版征招消耗，军需缺供直接落地为士气/增援/火力/冲击/围城惩罚。
  3. 统治基础/自治/行政：区分 CE 驱动自治变化速度、文官薪资决定行政效率与腐败漏损。
  4. 阶层产权与政治阻力：七类持有人拥有产业股权、真金出资扩缩产、财富权力通过特权与派系阻挡集权改革。
  5. 投资与基建：玩家/AI 扣真国库修路/港/灌溉/城市设施，完工影响行军、CE、造舰、作物产出与承载力。
  6. 围城/劫掠/饥荒/疫病与战后恢复：`on_siege_won_province` 扣毁存货/财富/人口/设施并 `add_devastation` / `add_treasury`。
- **实机性能瓶颈重排**：查验本机 `tau_native.log` 最近 9 次月结实测数据——Rust `compute_us` 仅 **`2.22–2.96 ms`**，而 `SetVariable` 反馈写入高达 **`10.11–12.22 ms`**（月均写入 3.3–4.2 万个变量，`total_us 13.64–21.73 ms`）。据此指出端到端优化的首要任务是 **增量脏省/跨档过滤写入**，而非盲目优化已是 2ms 级的 Rust 计算。
- **提出 Tier 1（5 项优先闭环）与 Tier 2（4 项深层历史机制）路线图**，并明确指出 MT 中**应替换而非照抄**的三类设计（大规模脚本全遍历、微操建筑槽交互、直接照抄 MT 地图专属常数），同时警示现有 sidecar 快照只比对年月存在跨档误恢复风险，接真金前必须加入战役指纹。

### 2.5 Milestone 8 泳道 1：MT 全接管 Rust 引擎与桥接实现（`native_engine@030e933`）

在 M8 三线并行开发中，我独立负责 Lane 1（`native_engine/` 全量改造），提交 `030e933` 共修改 **14 个文件（+1,637 / -234 行）**：

- **接口契约扩展（`crates/tau_bridge_api/src/lib.rs`，+80 行）**：
  - 为 `ProvinceFeedback` 增加 `mt_tax_mask`（7 位）、`mt_trd_mask`（6 位）、`mt_mp_mask`（6 位）、`mt_slr_mask`（5 位）、`mt_adm_tier`（4 档）、`infra_road` / `infra_port` / `infra_granary`、`mt_dirty` 脏标志；
  - 为 `CountryFeedback` 扩展完整国家遥测（`pop_fp`、`sol_fp`、`gdp_fp`、`tax_real_fp`、`admin_cost_fp`、`tariff_real_fp`、`subsidy_real_fp`、`net_treasury_fp`、`tax_rate_fp`、`trade_policy`、4 阶层 `EstateFeedback`、激进/忠诚/政治满意度、兵源/水手池、陆/海军上限、军需供给率与等级）；
  - 新增 `BridgeCommand` / `RpcCommand` 省作用域指令解析（`TAU:CMD:SIEGE`、`TAU:CMD:INVEST:0/1/2`、`TAU:CMD:PM:0/1/2`）。
- **核心模拟引擎升级（`crates/tau_core/src/world.rs` +800 行、`topology.rs`、`ui_keys.rs`、`ui_project.rs`、`lib.rs`）**：
  - **MT 实收与掩码编码**：引入 `coastal_provinces.txt`（沿海省数据）与 `ming_1444.txt`（1444 大明 262 省标定基准），将 Rust 产出的实收税、实体贸易值、可役兵源、水手、官僚维护成本量化为二进制位掩码与脏标记，只在跨档变化时置 `mt_dirty = true`。
  - **真实玩法闭环**：实现围城劫掠结算（扣减人口、本地存货、财富与基建，计算攻方真金战利品 `TAU_siege_loot_ducats`）、国库 60 金基建投资（官道/港埠/水利三级）、每年 1 月阶层盈余自主投资、以及工坊 PM 实时切换。
  - **修复实机 Bug 1 与 Bug 3**：
    - 在 `ui_project.rs` 中新增全 8 组商品本省/域内产量、占比（千分单位）与本省/域内产值（面板货币），彻底解决生产页单位混排误读；
    - 修复 `migrate()` 按年率在月度 tick 直接执行的 12 倍过速漏洞（改为 `/ 12.0`），并将 Vic3 迁移门槛提升至 `0.25` 且受目标岗位余量约束；新增 `pop_mig_ytd` 与 `pop_nat_ytd` 拆分自然增长与净迁移，根治湖州（`#5299`）异常人口流失。
  - **持久化升级（`crates/tau_core/src/persist.rs`，+137 行）**：升级 `TAUS` 快照格式至 **v4**，持久化基建等级、年度账本与战役指纹（防止同年月不同战局误加载旧 sidecar），同时保持向后兼容 v1/v2/v3 快照。
  - **标定与测试资产**：新增 `examples/realism_report.rs`（60 行）与 `tests/engine_tests.rs`（+217 行）覆盖大明 1444 标定、围城/投资/私有投资闭环、迁移守恒与 `TAUS v4` 往返测试。
- **桥接层升级（`crates/tau_winmm/src/bridge.rs`，+337 行）**：
  - 实现 **Day-1 开局全图首日 UI 投影**（向所有活跃省写入完整 UI 变量与 `ne_ec_ready = 1`），根治观察者模式及任意换省面板空白；
  - 引入 **增量写入缓存（write-cache）**，跳过未变化变量的重复 `SetVariable` 调用，大幅削减月度桥接写回耗时。

---

## 三、技术原理与关键决策

1. **为什么选择 `winmm.dll` 懒解析代理而非 `version.dll` 或 VEH/DR 断点？**
   - `version.dll` 已被玩家必备的 `EU4-Unicode-Patch` 汉化补丁占用，零冲突红线要求绝不触碰它；
   - 前代 C 原型采用硬件写断点（DR0–3 + VEH）每月遍历 4,000 省链表并逐节点 `VirtualQuery`，导致高达 `3.94 s/月`（`47 s/年`）的灾难性开销；
   - 我的方案改为 **180+1 导出 `winmm.dll` 间接跳板 + `CLogEffect::Execute` 26 字节 inline detour**，只在脚本显式发出 `TAU:` 协议日志时同步切入 Rust，常规渲染帧与游戏逻辑零侵入、零异常分发开销，且完全避开 `DllMain` 加载器锁。
2. **为什么采用“原生内存只读采集 + 游戏原生 setter 写回 + 二进制位掩码修正”的混合架构？**
   - 直接覆盖 `CProvince` 内部数值字段无法触发 EU4 内部缓存刷新、AI 预算重算与存档一致性；
   - 经由已核验的 `0xD7C450` 原生变量 setter 写入最小脏集（位掩码 + 国家遥测），再由 EU4 脚本在 `TAU_mt_dirty = 1` 时把 39 项修正解码为原生 `tax_income` / `trade_value` / `local_manpower` / `land_forcelimit` / `local_sailors` / `naval_forcelimit`，既保证 100% 合法融入原版 AI、战斗与存档系统，又将脚本复杂度压缩至 O(脏省)。
3. **为什么在 M8 把 `TAUS` 升至 v4 并引入战役指纹与增量写缓存？**
   - 一旦接入真金扣款（投资/劫掠），同年月不同战局误还原旧 sidecar 会造成严重的财政错账，战役指纹在二进制持久化层堵住了这一风险；
   - 实机日志证明 `SetVariable` 写入耗时（10–12 ms）是 Rust 计算（2.2–3.0 ms）的 4 倍以上，增量缓存是平衡“开局全图首日可用”与“月结低延迟”的关键工程支点。

---

## 四、实测验证结果与遗留/后续交接项

### 4.1 实测验证结果

| 验证项 | 实测结果 |
| --- | --- |
| **Phase 1B 交付（`f17c392`）** | `tau_winmm` 编译通过并完成 180 具名 + `#2` 序号导出封装、SEH 读写与一键部署脚本；实机日志稳定输出分阶段微秒计时（Rust 计算 `2.22–2.96 ms`，单省 UI 懒投影 `154–460 µs`）。 |
| **M8 单元测试（`030e933`）** | `cargo test --workspace --offline`（`RUSTFLAGS=-Dwarnings`）：**30/30 PASS，0 警告**。 |
| **M8 性能基准（`bench_world --diag`）** | 3,800 省 × 93 市场 × 480 月：Parity **`p50=1.496ms / p99=2.196ms`**；Vic3 **`p50=2.339ms / p99=3.697ms / max=4.455ms`**（双模式严格 `< 5.0ms`）。 |
| **M8 长期稳定性（`realism_report`）** | 50 年人口 `+35.10%`，100 年 `+77.22%`，最大会计残差 **`3.55e-9`**；湖州 `#5299`：Day 1 `140.6k` → 5 年 `144.4k` → 50 年 `206.1k`（SoL `7.21/10.00/10.00`）→ 100 年 `280.3k`。 |
| **M8 大明 1444 标定** | 大明（262 省）年税 `480.75`（月税 `40.06`、净国库 `38.44/月`）、贸易值 `178.00`、兵源 `92.7k`（上限 `102,700`）、水手 `9,100`；杭州 `#684` 年税 `5.00` / 贸易 `4.25` / 兵源 `2.0k` / 水手 `500`。 |
| **M8 Release `winmm.dll`** | 180 命名导出 + `@2 NONAME` 全量校验通过，SHA-256 `C884F96759C08A3357701D28F4B668A5AF768CCE2E3624BEF92D172ECE3D595B`，已验证不触碰 `version.dll` 与 `eu4.exe`。 |

### 4.2 遗留问题与后续 M8.5 / M9 交接承接情况

在 M8 实机试玩后，我交付的基础架构与研究蓝图在后续 **Milestone 8.5（`native_engine@00036b2`）** 与 **Milestone 9（`native_engine@198ed41`）** 中得到直接承接与深化修复：

1. **双重自治惩罚与大明陆军上限过低（已在 M8.5 `00036b2` 修复）**：M8 的 `mt_outputs()` 对苍龙 `proximity` 做了一次乘算，叠加苍龙大明平均 `85.9%` 原生自治度与满天命 `-40%~-60%` 修正后形成双重折减，导致实机大明开局陆军上限仅 `5`、初始人力仅 `600`。M8.5 移除了 `mt_outputs()` 的重复自治乘算、重标定 `TAU_mt_mp_*` 权重（大明有效人力 `~104.3k`、陆军上限贡献 `~83.5`、水手 `~16,892`），并配套次日初始人力补齐事件。
2. **基建重复修正改为苍龙真实建筑同步（已在 M8.5 `00036b2` 优化）**：M8 采用 `TAU_infra_road/port/granary` 9 项事件修正承载基建，M8.5 彻底移除这 9 项重复修正，改为 `TAU_bldg_econ` / `TAU_bldg_civic` 位掩码与 `TAU:CMD:BLDG` 事件钩子同步 31 座苍龙真实建筑，玩家投资与阶层自建统一转为 `add_building`。
3. **国家军事面板有效口径与单位修正（已在 M8.5 `00036b2` 修复）**：修复了 M8 输出给国家界面的原始人头与军限单位在 UI 端误拼 `k`（出现 `99500k`、`44.75k`）的口径偏差。
4. **Tier 2 MT 历史机制全面落地（已在 M9 `198ed41` 兑现）**：我在 `codex_report.md` §四 规划并排入 Codeg Task #3 的全部 Tier 2 机制——战场伤亡与占领人口损耗（`TAU:CMD:BATTLE:0/1/2`）、基于 CSR 邻省图的饥荒/疫病波动传播与国家赈灾（`TAU:CMD:RELIEF`）、阶层集权阻力与和睦动态修正（`TAU_est_stance`）、国家自动基建投资器（`TAU:CMD:AUTOINV:0/1/2`）及 `TAUS v5` 快照——均已在 M9 完整实现并通过 `42/42` 测试与 `p99 = 3.691ms` 基准验收。
