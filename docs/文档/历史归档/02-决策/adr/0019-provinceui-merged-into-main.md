# 统治页 submod 退役，并入主 mod

`canglongweifu_provinceui`（显示名「苍龙未缚 · 统治页」）已把全部内容合并进主 mod，
随后归档为 `mod/_retired_canglongweifu_provinceui/`。从此**省份界面的改动直接改主 mod**。

与 ADR-0014（文化 submod 并入主 mod）同一套理由，不再重复论证。

## 为什么现在合

submod 与主 mod 各有一份 `interface/provinceview.gui`，**同路径只能有一个生效**。
submod 排在播放集后面，它那份**整份覆盖**主 mod 的：

- 主 mod 里 2026-10-22 提交的「省份详览 v7」在游戏里**早已不可见**——submod 的
  `provinceview.gui` 把整块 `NE_province_panel` 换成了 `NE_govern_panel`
  （v6 备份 2026-10-27 01:58 里就已经没有详览面板了）
- 于是「改主 mod 的省界面」等于白改，表现成「改了没生效」。这正是 ADR-0007 记下的同款病

## 合并时守的三条硬约束

1. **行为保持**：合并后主 mod 单独加载 = 现在启用 submod 时的表现。
   做法是只把那一块**整段替换**进主 mod 的 `provinceview.gui`，然后校验
   「归一化后与 submod 那份逐行相同」（含花括号平衡）。校验不过就不写盘。
2. **只搬真改动的文件**。submod 22 个文件里只有 9 个有用：

   | 搬 | 不搬 |
   |---|---|
   | `interface/provinceview.gui` 的替换块 | `common/event_modifiers/NE_govern_state.txt`（死文件：`NE_govern_closed` 全 submod 零引用，且注释与 `NE_govern.txt` 自相矛盾） |
   | `common/custom_gui/NE_govern.txt` | 7 张未引用 dds：`NE_govern_panel_{l,m,r,new}.dds`、`NE_govern_tab.dds`、`pop_bg.dds`、`provinceview_bg_large.dds` |
   | `interface/NE_govern.gfx` | 2 个 `.pdn` 工程（`参考目标`、`NE_govern_panel_new`） |
   | `localisation/NE_govern_l_english.yml` | `gfx/interface/NE_govern/ui要求.txt`（美术提示词） |
   | `NE_govern_panel.dds` + `NE_icon_{rule,dev,pop,heart}.dds` | `interface/provinceview.gui.bak_v6`、`descriptor.mod` |

3. **格式按主 mod 原文件**：主 mod 的 `.gui` 是**无 BOM + CRLF**，submod 那份是 BOM + LF。
   整份覆盖会让 git diff 从 3 个 hunk 涨到 7,777 行。写盘一律按原文件回写。

## 逐项裁决（2026-10-29 用户拍板）

| # | 问题 | 结论 |
|---|---|---|
| 1 | 详览面板 `NE_province_panel` 去留 | **退役**。合并后主 mod 单独加载 = 现在的样子 |
| 2 | 详览面板的遗留资产 | **全部保留**，只在本文登记为已知孤儿，不删 |
| 3 | 开关按钮语义 | 用 **submod v6.1 版：各国独立**（不用主 mod v7 的 `every_country` 全局唯一） |
| 4 | 副产物 | 按上表排除，不搬 |
| 5 | submod 目录与播放集 | 归档 + 从 `dlc_load.json` 移除 |

第 1、3 两条不是本次新拍的，设计工作区早有记录，本次只是把它们落进主 mod：

- **`省份面板重建/docs/adr/0006-取代详览面板只留一颗入口.md`**：两块面板数据完全重叠，
  不能让它们同时在屏幕上；入口只留 (478,192) 那一颗，语义改成「新界面 ↔ 原版界面」
- **`省份面板重建/docs/adr/0009-各国面板互不影响.md`**：2026-10-28 决定改成各国独立，
  并去掉 `potential` 里的 `ai = no`（旧面板本来就能开在外国省份上）。
  **代价已记在那条 ADR 里：开 N 个国家＝N 个国家全程整跑，开得越多越卡**，
  只有 `duration = 1095` 到期才收回


## 合并后的依赖关系（为什么主 mod 能单独跑）

统治页**没有新建任何机制**，全部挂主 mod 现成的东西：

- 状态位 `NE_panel_open`（主 mod 的空修正，`common/event_modifiers/NE_panel_state.txt`）。
  开面板 ⇒ `NE_development.txt:571` 不再跳过该国、`NE_panel_fmt.txt:412` 切到 `_full` 口径
- 32 个文本框的值全部引用主 mod 已有的 `[This.xxx_value_text]` / `[This.xxx_show.GetValue]`
- 18 个 tooltip 里 14 个复用 `NE_province_panel_l_english.yml` 的 `*_tt` 键
- 入口按钮复用 `GFX_NE_province_panel_tab`（`interface/NE_provincepanel.gfx`）

**Status**: accepted

**Considered Options**:

- 保留 submod 并继续维护：两份 `provinceview.gui` 的漂移风险永远存在，且改主 mod 等于白改
- 合并进主 mod，submod 归档（本次采纳）
- 合并但保留 submod 在播放集：**不可行**（同 ADR-0014）。内容一致时无害，一旦改主 mod 就被覆盖回去

**Consequences**:

- **以后改统治页直接改主 mod 的** `interface/provinceview.gui`（`NE_govern_panel` 块）、
  `common/custom_gui/NE_govern.txt`、`interface/NE_govern.gfx`、`localisation/NE_govern_l_english.yml`
- **生成器是地雷**：`E:/kanhw/Deep Seek harness - 工作区/省份面板重建/src/build_submod.py`
  的 `MOD` 常量写死 `mod/canglongweifu_provinceui`（已改名）。重跑会**凭空造一个新 submod
  目录并覆盖主 mod 的改动**。真要重跑，先把 `MOD` 改成 `mod/canglongweifu`，
  并确认它只替换 `NE_govern_panel` 那一块
- **已知孤儿（保留，勿误删）**：详览面板退役后，下面这些定义不再被任何 `.gui` 元素引用
  - `common/custom_gui/NE_province_ui.txt`：1 个 `custom_window` + 2 个 `custom_button` + 23 个 `custom_text_box`
  - `interface/NE_provincepanel.gfx`：8 个 sprite（4 分件 `cloth/band/rule/well` + 4 个人口图标）。`GFX_NE_province_panel_tab` 仍在用
  - `gfx/interface/custom_gui/`：8 张 dds（同上）。`NE_province_panel_tab.dds` 仍在用
  - `localisation/NE_province_panel_l_english.yml`：42 个键里 28 个是纯显示键（孤儿），
    **14 个 `*_tt` 仍被统治页的 tooltip 引用，不能删**
- `NE_panel_open` 现在是两块面板共用的状态位（详览面板已退役，实际只剩统治页在用）
- 合并前快照：`mod/_before_provinceui_merge_20261029_0115.zip`（2.6 MB，
  含 submod 整目录 + `.mod` + 主 mod 的 `provinceview.gui` 与面板本地化 + `dlc_load.json`）
- 校验脚本：`<苍龙未缚工作区>/tools/merge_provinceui_gui.py`（合并）、
  `verify_provinceui_merge.py`（元素↔custom_gui↔sprite↔loc 四向对齐 + 括号平衡 + 重名）
