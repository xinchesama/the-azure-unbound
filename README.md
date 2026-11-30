# 苍龙未缚（The Azure Unbound）

> [!WARNING]
> **项目状态：未完成的大型整合与原生引擎半成品（WIP / Prototype）**  
> 本项目仍在持续迭代与重构中，**尚未达到稳定发布版质量**。公开仓库旨在透明记录架构演进与工程探索，请先阅读下方「已知缺点与当前局限」。

## ⚠️ 已知缺点与当前局限（诚实披露）

1. **主干与原生桥接分支尚未完全合流**：`feat/native-shadow-engine` 分支的增量演进与纯脚本主干仍存在合入待拍板项，双模式在极端玩法分支下的行为一致性尚未全量覆盖。
2. **原生引擎强绑定 EU4 v1.37.* 内存 RVA**：`tau_winmm` 通过硬编码 RVA 挂钩 `CLogEffect::Execute` 与 `SetVariable`，游戏小版本更新或非标准二进制环境会导致挂钩失效甚至崩溃，仅支持 Windows 平台。
3. **部分同步与校验脚本含本机路径默认值**：`外部适配/同步到游戏目录.ps1` 与历史构建脚本中仍残留开发机默认游戏目录与构建缓存路径（如 `C:\tau_target`），跨机器复用需手动修改参数。
4. **全量实机回归与长程平衡性测试不足**：多子仓目录治理迁移后尚未完整重跑全套 `cargo test --workspace --offline`、经济 UI 校验与百年实机自动跑局，中后期经济数值通缩/通胀与 AI 适配仍存在明显调优空间。
5. **体量庞大且依赖较高构建门槛**：仓库包含大量地图拓扑、贴图与历史资产（数百 MB），重新编译原生引擎强依赖 Rust 工具链与 Visual Studio 2022 Build Tools (x64)。

---

> 面向 **《欧陆风云4（Europa Universalis IV v1.37.*）》** 的大型机制整合模组与 **Rust 原生影子经济引擎** 项目（`v1.0.0-wip`）。

本仓库以**完整可运行的 EU4 模组结构**打包发布：根目录即标准 Mod 运行时布局（包含 `descriptor.mod` 及全部脚本、历史、地图、贴图、本地化与音频资源），同时附带 `native_engine/`（Rust 原生影子模拟引擎源码及预编译 `winmm.dll`）、`tools/`（经济 GUI 生成器与自动化校验门禁）以及 `docs/`（项目设计文档与进度记录）。

---

## 核心特性

### 1. MT v3.0 全自主经济与六阶级人口内核（`native_engine/`）
- **零开销同步挂钩（`tau_winmm`）**：通过 `winmm.dll` 代理层挂钩 `CLogEffect::Execute`（RVA `0x6AE3F0`），拦截 `TAU:` 日志并在游戏模拟线程同步执行，无需轮询线程或硬件断点；支持 `tau_native.ini` 一键开关（`enabled=0` 时透明回退纯脚本模式），绝不修改 `eu4.exe` 与 `version.dll`。
- **六阶级人口与劳动力体系（`tau_core::mt_econ`）**：覆盖农民（SF）、游牧（NM）、市民（RE）、商民（BG）、贵族（NO）、教士（CL），人口与发展度彻底解耦，基于工资与生活水平驱动出生、死亡、迁徙与阶层晋升。
- **完整生产、产权与市场清算**：
  - 38 种直接入市商品（含 37 种实货商品）与 16 个替代组（低价优先替代瀑布 + 窄带防抖）；
  - 42 个特化行业（16 槽位）与 7 类产业 × 7 类所有者产权矩阵（含国营 BU）；
  - 6 类连续基础设施（官道 / 港埠 / 市政 / 水利 / 行政 / 驻军）与独立影子国库复式总账。
- **单省懒投影（`ui_project.rs`）**：仅在月度跳变或打开经济面板时，通过原生 `SetVariable`（RVA `0xD7C450`）回写当前选中省份的 522+ 项 `NE_mt_*` 展示变量。

### 2. 单入口 6 页融合省政经济总览界面
- **六页一体省政经济面板（`NE_ec_panel`）**：**总览｜人口｜产业｜产权｜市场｜贸财**，单入口按钮集成于省份界面右侧。
- **生成式 GUI 与自动化校验（`tools/`）**：由 `build_economy_ui.py` 与 `build_economy_art.py` 自动化生成 `interface/provinceview.gui`（`NE_ec_panel`）、`common/custom_gui/NE_ec_ui.txt`、`localisation/NE_ec_l_english.yml`、`customizable_localization/TAU_mt_ui_loc.txt` 与 `interface/CW_economy.gfx`（含 32 枚原版派生美术切图），并由 `verify_economy_ui.py` 执行 522+ 键跨仓契约、国家 TAG 冲突及脚本规范校验。
- **双模式兼容**：加载 `winmm.dll` 时启用完整 MT v3.0 原生模拟；未加载时自动回退至纯 Clausewitz 脚本模式。

### 3. 完整地图、开局历史与玩法脚本
- **`map/`、`gfx/`、`sound/`**：整合地形拓扑、贴图资产（含经济面板美术切图）与音频资源。
- **`history/`**：覆盖开局国家与近五千省份的历史设定。
- **`common/`、`events/`、`decisions/`、`missions/`、`interface/`、`localisation/`**：完整 Clausewitz 机制脚本与界面本地化。

---

## 目录说明

```text
the-azure-unbound/
├── descriptor.mod                 # EU4 模组元数据（v1.0.0 / 支持 v1.37.*）
├── common/                        # 机制脚本、静态修正、自定义 GUI 定义
├── customizable_localization/     # 动态文本映射（含 TAU_mt_ui_loc.txt）
├── decisions/                     # 国家与机制决议
├── events/                        # 机制与触发事件
├── gfx/                           # 游戏贴图与经济面板 32 枚派生切图
├── history/                       # 开局国家与省份历史设定
├── interface/                     # GUI 布局与 sprite 定义
├── localisation/                  # 本地化文本（UTF-8 with BOM）
├── map/                           # 地图与区域拓扑
├── missions/                      # 任务树
├── sound/                         # 音频资源
├── tools/                         # 经济 GUI 生成器（build_economy_ui.py）与校验脚本（verify_economy_ui.py）
├── native_engine/                 # Rust 原生影子经济引擎（Cargo workspace、安装脚本与 winmm.dll）
└── docs/                          # 项目架构、产品规格、技术方案与进度文档
```

---

## 安装与使用（EU4 v1.37.*）

### 1. 安装模组本体
将本仓库目录放置于 EU4 的 Mod 目录（例如 `Documents/Paradox Interactive/Europa Universalis IV/mod/the_azure_unbound`），并在上一级 `mod/` 目录创建对应的 `the_azure_unbound.mod`（内容与 `descriptor.mod` 一致并追加一行 `path="<你的模组绝对路径>"`），即可在 EU4 启动器中勾选 **苍龙未缚 · The Azure Unbound** 启动。

### 2. 安装 Rust 原生影子经济引擎（可选但推荐）
> 若不安装原生引擎，模组会自动以纯脚本模式运行；如需开启完整 MT v3.0 原生引擎（`mode=mt`）：
1. 进入 `native_engine/` 目录，以管理员或当前用户运行安装脚本（目标为 EU4 游戏安装根目录，绝不触碰 `eu4.exe` 与 `version.dll`）：
   ```powershell
   powershell -ExecutionPolicy Bypass -File .\scripts\install_native.ps1
   ```
2. 卸载或秒级关闭原生引擎：
   - 卸载移除 `winmm.dll`：运行 `.\scripts\uninstall_native.ps1`
   - 运行时开关：编辑游戏目录中的 `tau_native.ini`，设置 `enabled=0` 即可透明回退纯脚本模式。

---

## 开发、构建与校验命令

### 经济界面生成与静态校验
```powershell
python .\tools\build_economy_ui.py
python .\tools\verify_economy_ui.py --vanilla
```

### Rust 原生模拟引擎测试与构建（在 `native_engine/` 下执行）
> 需已安装 Rust 工具链与 Visual Studio 2022 Build Tools (x64)。
```powershell
# 运行 Rust 工作区离线测试
cmd /c "`"C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat`" >nul && set CARGO_TARGET_DIR=C:\tau_target&& cargo test --workspace --offline"

# 重新编译 release 版 winmm.dll 并校验导出表
powershell -ExecutionPolicy Bypass -File .\scripts\build_release.ps1
```
