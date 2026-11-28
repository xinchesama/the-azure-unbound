# 外部代理工作总结：WorkBuddy（EU4 v1.37 界面方法论取证、五页经济面板改造与 6 屏原版风 UI 生成器）

> **代理标识**：`code_buddy`（WorkBuddy，经 `codeg-mcp` 外部代理调度接入）  
> **所属项目**：《苍龙未缚》（The Azure Unbound，EU4 v1.37.5.0 原生影子经济引擎与原版风多屏界面改造）  
> **报告口径**：本人（WorkBuddy 外部代理）基于实际产出的实机 UI 深度调研报告、生成器改造与多屏界面提交记录，以及主会话委派/验收记录整理的完整工作总结。所有日志数字、DDS 像素尺寸、控件名、提交哈希与后续 M8.5/M9 演进情况均核对自原始证据。

---

## 一、代理身份、分工定位与派发任务总览

### 1.1 角色与职责边界

在《苍龙未缚》的跨代理协作体系中，我（**WorkBuddy / `code_buddy`**）承担 **EU4 v1.37 UI 架构与方法论专家、实机渲染/日志故障取证员、以及零新美术 6 屏原版风 UI 生成器主程** 的职责，核心守住四条工程原则：

1. **生成器唯一真源（Generator-as-Source-of-Truth）**：所有五页经济账本与 4 个国家屏生成物均严格通过 `tools/build_economy_ui.py` 与 `tools/build_country_ui.py` 幂等生成，严禁手改生成产物，每次变更均过 `verify_economy_ui.py` 与 `kb-lint.mjs`。
2. **零新增 DDS 贴图**：严格遵循《EU4 UI 通用制作方法论》素材优先序（原版 sprite → 项目既有 `cw_economy` 图集 → 必要时才补素材），零新美术实现 6 屏视觉统一。
3. **实机证据驱动排障**：不凭猜测改 UI，直接核对实机 `error.log`、`tau_native.log`、`eu4.exe` 命令字符串表、原版 `.dds` 文件头与 MT v3.0 生产源码，精准根治“数值空白 / 换省空白 / 表头无字”三大顽疾。
4. **严格文件边界并行开发**：在 M7、M8 并行泳道中严格限定在 UI 层文件（`tools/build_*.py`、`interface/*.gui`、`common/custom_gui/*.txt`、`localisation/NE_*.yml`、`localisation/TAU_country_ui_l_english.yml`），与 Codex（Rust 引擎）和 OpenCode（EU4 玩法脚本/修正）零冲突协作。

### 1.2 按阶段/里程碑派发任务时间线

| 阶段 / 里程碑 | 派发时间（UTC） | 主会话步骤 / 子会话 | 派发形式 | 任务主题 | 核心产出 / 提交哈希 | 状态 |
| --- | --- | --- | --- | --- | --- | --- |
| **Phase 0** | 2026-11-19 19:57 | Step 53 / `conv=10` | `delegate_to_agent`（只读） | `gameplay_ui/tools/` 基准与验证工具链审计 | 在 Codeg 工具权限审批弹窗处暂停；为保进度由 OpenCode（`conv=13`）接棒完成 | 未执行完（已转交） |
| **Milestone 7** | 2026-11-20 08:16 | Step 883 / `conv=24` | `delegate_to_agent`（工程） | `build_economy_ui.py` 4 项外科改造（防穿透底板 + 原生刷新钩子 + 重生校验） | 合入 `wt_native_bridge@89ef7f3`（`build_economy_ui.py` +22/-6 及 4 生成物） | 已完成（130s） |
| **M7 后深度调研** | 2026-11-20 09:34 | Step 940 / `conv=29` | `delegate_to_agent`（只读） | EU4 v1.37 界面方法论、实机 `error.log` 根因取证、MT v3.0 模式分析与 6 屏设计 | `scratch/workbuddy_ui_report.md`（29,913 B / 376 行） | 已完成 |
| **Milestone 8（Lane 3）** | 2026-11-20 09:58 | Step 990 / `conv=33` | `delegate_to_agent`（工程） | 6 屏原版风 UI 全扩展（新建 `build_country_ui.py` + 升级 `build_economy_ui.py` + 清理孤儿定义） | 合入 `wt_native_bridge@96abd56`（13 个 UI 相关文件变更） | 已完成 |
| **Milestone 10 看板排期** | 2026-11-20 11:14 | Step 1053 | `create_work_task`（Task #4） | M10 实机 `error.log` 零报错清零（小写别名）与 6 屏多分辨率 UI 精修 | Codeg Task #4（其中多项实机问题已于 M8.5 `17b9d17` 抢先根治） | 已排期交接 |

---

## 二、各阶段详细完成的工作内容

### 2.1 Milestone 7：五页经济账本防穿透与原生刷新改造（合入 `wt_native_bridge@89ef7f3`）

在 M7 阶段，我严格在 `tools/build_economy_ui.py` 内完成 **+22 / -6 行** 的外科手术修改，并由脚本重跑同步 4 份生成物（`interface/provinceview.gui`、`common/custom_gui/NE_ec_ui.txt`、`common/custom_gui/NE_province_ui.txt`、`localisation/NE_ec_l_english.yml`），未触碰 OpenCode 并行维护的 `TAU_native_l_english.yml`：

- **点击拦截防穿透**：为 `Ledger.icon()` 新增 `transparent=True` 参数，在 `Ledger.shell()` 首行将面板底板 `NE_ec_frame` 设为 `alwaystransparent = no`（对齐原版 `provinceview_bg` / `celestial_bg` 规范），根治打开经济面板后点击穿透到下层地图或省份窗口的问题。
- **原生引擎按需刷新接入**：在生成器顶部新增 `NATIVE`（`1 = { check_variable = { which = TAU_native_active value = 1 } }`）与 `NATIVE_REFRESH` 门控块：
  - 给 5 个页签按钮追加 `NATIVE_REFRESH`（原生模式下置位 `NE_ec_inited` 并调用 `TAU_bridge_ui = yes`）；
  - 重写「计算本省」按钮（此前只跑 90 段 legacy `province_group` 循环、完全没有调用原生桥）与入口按钮 `sync_entry`，实现原生模式直连 `TAU_bridge_ui = yes`、无 DLL 时无缝保留原 90 段 legacy / `NE_ec_bootstrap` 回退。
- **副标题临时替换**：将 `NE_ec_domain` 由 `[This.GetTradeNodeName]` 调整为 `[This.GetRegionName] · [This.GetAreaName]`（随后在 M7 后实机调研中进一步追查出该框不出字的真正根因并非命令名，而是缺少 `scripted = yes`）。

### 2.2 M7 后深度只读调研：EU4 v1.37 界面扩展研究（`workbuddy_ui_report.md`）

针对实机试玩中暴露的“数字不显示、换省空白、表头无字”与“允许改动原版多个界面展示更多数据”的需求，我系统通读了三份知识库 UI 方法论笔记、原版 1.37.5.0 游戏资源、MT v3.0（Workshop `2630437525`）、`wt_native_bridge` 源码与本机实机 `error.log` / `tau_native.log`，产出 **29,913 字节（376 行）** 的决定性调研报告：

1. **揪出三大 P0/P1 实机阻塞的真正根因**：
   - **P0-A（`[This.NE_ec_*.GetValue]` 全线解析失败）**：实测本机 `error.log` 存在 **`53,695` 条** `ck2text.cpp:267: Unknown text property 'GetValue]'`，去重后 **99 个变量全部为大写开头的 `NE_ec_*`**；对比同一播放集下的小写变量（`population`、`population_show`、`src_growth_tax`、MT `[This.aaa.GetValue]`、Anbennar 以及全工坊 12,365 个变量统计），排除长度与下划线干扰后，实证 **EU4 方括号标签解析只接受全小写标识符**，并提出“桥接层同步发射全小写别名 `ne_ec_*`、UI 仅读小写”的零破坏根治方案。
   - **P0-B（换省必空白的门控缺陷）**：查验 `tau_native.log` 已有 `UI province=1816 writes=370 ui_us=295`、`UI province=2147 writes=370 ui_us=154`，证明原生桥数据早已就位；空白根因是五页 `custom_window` 用必须手动点击按钮才置位的省 flag `NE_ec_inited` 门控。对照 MT 工业页机制，提出改用省变量存在性 `check_variable = { which = ne_ec_ready value = 1 }` 门控，使 `potential` 随切省自动重算，彻底告别手动点「计算本省」。
   - **P1（表头 `[This.GetRegionName]` / `[This.GetTradeNodeName]` 静默为空）**：反查 `eu4.exe` 字符串表 `@30258968` 确认 `GetAreaName / GetRegionName / GetTradeNodeName` 命令均存在，且 `map/area.txt` / `region.txt` 数据齐全、`error.log` 零报错；最终锁定根因是 `NE_ec_domain` 是整个 `NE_ec_panel` 中**唯一漏掉 `scripted = yes` 与 `custom_text_box` 注册**的文本框，导致拿不到省份 `This` 作用域。
2. **提炼 MT v3.0 九大可复用模式与明确反例**：
   - 总结出整块替换 `province_tab1`、分节子窗口按 `y` 堆叠、页签快捷键 `1..4`、页签状态挂 `owner = { }`（纠正苍龙 `NE_province_ui.txt` 作用域错误）、逐省状态自动重算 `potential`、`defined_text` 三层格式化兜底、阶层透明叠加卡、顶栏侧栏与 `macrobuildinterface.gui` 扩容等 9 大模式；
   - 明确指出**反例**：不照抄 MT 将 `countryeconomyview.gui` 掏空全塞进 topbar 侧栏的做法。
3. **盘点苍龙既有界面与发现零新美术关键事实**：
   - 核验苍龙 10 份核心 GUI / `custom_gui` 文件，揪出 `NE_province_ui.txt:303-732` 残留约 **70 个孤儿 `NE_pgn_*` 定义**（`provinceview.gui` 中零对应控件，白占每帧 `potential` 求值）；
   - 实测 DDS 文件头证实原版 `country_economy_view_bg.dds` 与五页底板 `country_mission_view_bg.dds` **同为 `576×590`**，配合原版 12 个已验证 sprite 与项目既有 `cw_economy` 图集（`frame 576×590`、`tab 208×30` 2 帧、`picker 168×24` 2 帧、`row 172×23` 2 帧、6 种宽度 `slot`、32 帧商品图标），**无需制作任何新 DDS 贴图**即可扩展全 6 屏。
4. **制定 6 屏像素级方案与 P0–P5 验收路线**：逐一给出省份卡 3×3 提案 A（不改 `474×193` 底图尺寸）、五页增段与 `y=525` 底部实际影响条、国家经济页 3 页签、阶层页 2 页签 4×4 矩阵、顶栏总人口与军事页兵役条坐标规划，并明确 7 项待实机验证风险点（含阶层页 590/743/928 三档缩放偏移与顶栏 `x 660–725` 窄空档风险）。

### 2.3 Milestone 8 泳道 3：6 屏原版风 UI 全扩展与 3 项 Bug 修复（合入 `wt_native_bridge@96abd56`）

在 M8 三线并行开发中，我独立负责 Lane 3（全部 UI 生成器、`.gui`、`custom_gui` 与 UI 本地化文件），严守文件边界并与 Codex / OpenCode 契约精确对接：

1. **五页经济面板与省份卡全面升级（`tools/build_economy_ui.py`，diff 1,335 行变更）**：
   - **根治表头与换省空白**：给 `NE_ec_domain` 补全 `scripted = yes` 与 `custom_text_box` 定义并恢复显示真实 `[This.GetTradeNodeName]`；将五页 `potential` 切换为 `ne_ec_ready` 变量门控（保留兼容），切省/观察者模式即刻出数。
   - **人口页**：升级展示 **自然增长（`pop_nat_ytd`）+ 本年净迁移（`pop_mig_ytd`）= 本年净变化** 拆解，直观消除人口变化黑箱。
   - **生产页**：新增全 8 组商品 **本省/域内产量与占比（千分单位）** 及 **本省/域内产值（面板货币）** 同口径对照（彻底修复 Bug 1）；新增 3 档工坊生产方式按钮（`TAU:CMD:PM:0/1/2`）与 3 项 60 金国库基建投资按钮（官道/港埠/水利 `TAU:CMD:INVEST:0/1/2`）。
   - **全页底部「本省实际影响条」**：在 `y=525..547` 真空带统一展示本省实收税、人力、水手与叛乱度等真实 EU4 耦合效果。
   - **省份卡 `NE_govern_panel` 重排与清理**：在 `provinceview.gui`（diff 416 行）与 `common/custom_gui/NE_govern.txt`（diff 160 行）按 3×3 网格补齐 SoL、净迁移、基建与税产展示；彻底清理 `common/custom_gui/NE_province_ui.txt` 中的孤儿 `NE_pgn_*` 定义（净删 430 行）。
2. **全新编写幂等国家界面生成器（`tools/build_country_ui.py`，411 行）**：
   - 采用“从原版 `.gui` 读取 + 标记块 `# >>> TAU country UI ... # <<< TAU country UI end` 幂等注入”设计，不破坏任何原版控件名与行为，仅复用原版 `GFX_country_subject_list_overlay_bg_large`（`533×429` 不透明底卡）与 `cw_economy` 图集（`GFX_CWUI_picker`、`GFX_CWUI_row`、`GFX_CWUI_slot*`、`GFX_CWUI_banner`），一次性产出 4 个国家界面 + `common/custom_gui/TAU_country_ui.txt`（279 行）+ `localisation/TAU_country_ui_l_english.yml`（106 行）：
     - **`interface/countryeconomyview.gui`（1,384 行）**：`576×590` 三页签（预算页保留全部原版收入/支出列表并增顶条 GDP/实收税/行政费；阶级财政 4×4 矩阵：贵族/教士/市民/平民 × 收入/税负/财富/产权；关税·补贴·净账与政策概览）。
     - **`interface/countryestatesview.gui`（550 行）**：新增第 2 页签，展示四大阶层权势（Clout）/财富/资产占比/自主投资 4×4 矩阵与政治满意度、激进派、忠诚派指标。
     - **`interface/countrymilitaryview.gui`（2,182 行）**：新增实役兵池、实役水手、陆/海军上限贡献与军需供给率面板。
     - **`interface/topbar.gui`（+15 行）**：在顶栏空位挂载全国总人口读数，悬停 tooltip 查看平均 SoL 与全国 GDP。

---

## 三、技术原理与关键决策

1. **为什么把五页从“点击置 flag”重构为“变量存在性 `potential` 门控”？**
   - EU4 的 `custom_window` 仅在对象切换或帧更新时重新求值 `potential`，不会自动触发按钮 `effect`。旧版用省 flag `NE_ec_inited` 门控且只在点按钮时置位，导致换省必然整页空白。改为 `check_variable` 检测 Rust 侧写入的 `ne_ec_ready = 1` 后，`potential` 随点击地图任意省自动成立，无需玩家手动点刷新。
2. **为什么坚持编写幂等生成器 `build_country_ui.py` 而非直接手改 4 个 `.gui` 文件？**
   - 四个国家 `.gui` 文件总计超过 4,100 行，且与 `TAU_country_ui.txt`（279 行）和 `TAU_country_ui_l_english.yml`（106 行）存在严格的 1:1 控件名与本地化键耦合。通过 `Screen` 类封装 `_name()` 查重、标记块替换与集中导出，保证重跑 100% 幂等、杜绝“漏写 `custom_gui` 导致静默失效”，也让后续 M8.5/M9 的像素级重排和按钮追加可以分钟级安全迭代。
3. **为什么不修改原版控件名、仅以不透明叠加卡方式扩展国家界面？**
   - EU4 硬编码 C++ 视图类（`CCountryEconomyView`、`CCountryMilitaryView`、`CCountryEstatesView`）按精确字符串名查找 `incomes_listbox`、`expenses_listbox`、`balance`、`estate_item` 等原生控件。原名原位保留原生控件、用 `alwaystransparent = no` 的叠加窗口承载新页签，是避免 CTD 与数据丢失的最稳妥路径。

---

## 四、实测验证结果与遗留/后续交接项

### 4.1 实测验证结果

| 验证项 | 实测结果 |
| --- | --- |
| **M7 生成器校验（`89ef7f3`）** | `build_economy_ui.py` 重跑产出的 4 个文件通过 `verify_economy_ui.py`，`NE_ec_frame` 确认 `alwaystransparent = no`，5 页签/计算/入口按钮全部挂载原生优先 + legacy 回退分支。 |
| **M8 经济面板与变量绑定审计（`96abd56`）** | `verify_economy_ui.py`：**PASS**（15 精灵、5 页、**930 唯一 GUI 元素**）；跨泳道全量 **466 项 UI 变量绑定审计** 0 缺失；`kb-lint.mjs` **PASS（0 错误）**。 |
| **M8 6 屏产物规模（`96abd56`）** | 新增 `build_country_ui.py`（411 行）、`TAU_country_ui.txt`（279 行）、`TAU_country_ui_l_english.yml`（106 行）、`countryeconomyview.gui`（1,384 行）、`countryestatesview.gui`（550 行）、`countrymilitaryview.gui`（2,182 行）、`topbar.gui`（+15 行），删除 `NE_province_ui.txt` 孤儿定义 430 行，全程 **0 张新增 DDS 贴图**。 |

### 4.2 实机复测暴露的遗留问题与后续 M8.5 / M9 交接承接情况

在 M8 部署后的实机测试中，我产出的初版 6 屏界面暴露出若干只有真机渲染才能发现的 EU4 引擎特性与坐标冲突；这些问题已完整记录并在后续 **Milestone 8.5（`wt_native_bridge@17b9d17`）** 与 **Milestone 9（`wt_native_bridge@2dfb995`）** 中基于我的生成器体系完成升级根治：

1. **顶栏坐标碰撞与 `scriptable_gui.cpp:38` 引擎缺陷（已在 M8.5 `17b9d17` 修复）**：
   - 我在调研报告里标记的顶栏窄空档 `x=660..725` 在实机中与力量投射（`x=666..715`）发生碰撞，且顶栏 `scripted = yes` 文本框触发了 EU4 已知引擎缺陷（缺少同名 `custom_button` 导致每帧刷 `Scripted button ... hasn't been defined`）。
   - **M8.5 修复**：移至顶栏右侧外挂徽章 `TAU_tb_pop_window @ (924, 6)`，并附带同名哑 `custom_button` 彻底清零刷屏。
2. **国家三屏 `y=31..72` 顶部标签禁区冲突（已在 M8.5 `17b9d17` 重建）**：
   - M8 将军事/经济/阶层三屏的子页签与兵役条放入 `y=31..72`，实机中被原版 14 个顶部国家标签遮挡。
   - **M8.5 修复**：全部退出 `y=31..72` 禁区，改建至标题带右侧空位（`y=74..98` / `y=80..104`）、居中不透明卡 `(18, 114/122)` 及经济底条 `y=541..570`，并通过包围盒零重叠自动化校验。
3. **动态文本框第 0 帧 `GetValue]k` 告警与军事单位误拼（已在 M8.5 `17b9d17` 修复）**：
   - M8 生成的动态文本框默认填了 `text = "{name}"` 导致第 0 帧变量尚未就绪时刷 `ck2text.cpp:267`，且军事页给原始人头/军限误拼了 `k`（显示 `99500k`、`44.75k`）。
   - **M8.5 修复**：统一改为 `text = ""` + `ne_ec_c_pop >= 0.001` 门控并修正有效单位口径。
4. **M9 在 `build_country_ui.py` 骨架上的平滑扩展（`wt_native_bridge@2dfb995`）**：
   - M9 直接复用我建立的 `build_country_ui.py` 幂等生成框架（+91/-12 行），零重构地在经济关税·补贴页新增「自动基建投资（关/保守/积极）」与「官方赈灾」4 枚按钮、在阶层矩阵页新增「集权态势」实时读数、在军事页底行升级「军需供给 / 年度战损人口 / 疫荒省数」三列卡，6 份生成物 100% 幂等且 0 重叠。
5. **待续项（Codeg Task #4 / M10）**：五页旧有 `NE_ec_*` 大写变量在实机 `error.log` 中的历史告警彻底清零（全量迁移小写别名）、外邦切省月度实时投影打磨、以及 `1080p/1440p` 多 UI 缩放档位实机截图回归验收，仍保留在 Task #4 待办中供后续收尾。
