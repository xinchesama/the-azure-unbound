# 地图美术：着色器层换回原版，用独立 submod 承载

地图几何继承自「万方景明」(`2334831204`)，美术资源也整套跟了进来——`gfx/FX/` 与
`map/terrain/` 下 **306 个同路径文件与万方逐字节相同**（2026-10-27 实测 md5 全等）。
其中万方 `pdxmap.shader` 自带一套「纸张效果」：相机高 ≥380 起渐变、≥500 全开的远景风格化，
把地块压成平灰 `(148,145,141)`、政治色降饱和到 0.9 并加暖调 `(1.06,1.0,0.90)`。
原版着色器**完全没有**这套（`grep -i paper` 原版 0 命中）。用户要的是原版观感。

**Status**: accepted（2026-10-27，用户逐项确认：Q1(b) 换着色器 / Q2(a) 独立 submod / Q3(a) 贴图先不动 / Q4(a) 进游戏截图验收）

**决策**：

1. **只换着色器层**：新建 submod `mod/canglongweifu_vanillaart`（显示名「苍龙未缚 · 原版美术」），
   `dependencies = { "苍龙未缚" }`，内含原版 `gfx/FX` 的 45 个文件 + 本体 `gfx/FX` 树里
   27 个同相对路径的「影子覆盖」（`bkup/` `eu5white/` `waves/` `zoom paper effect/` 等子目录）。
   **本体一个文件都不改**（红线 1）。
2. **贴图这一轮不动**：`map/terrain/` 全部保留万方原样。
3. **几何锁定贴图永不换原版**：`colormap_*.dds`（3200×1280 = 地图 6400×2560 的一半）、
   `terrain/heightmap/trees/rivers/world_normal/minimap_base.bmp`（均 6400×2560）。
4. **地图中文字体不换**：`gfx/fonts/zh-hans-map.*` 是本 mod 自有的，原版没有中文地图字体。

**依据**：

- `gfx/FX/{pdxmap,pdxwater,river,pdxmesh}.shader` + `constants.fxh` + `standardfuncsgfx.fxh`
  等 10 个顶层文件与万方 md5 全等，万方相对原版的改动集中在三块：
  Paper 系统（`constants.fxh:122-176`）、FOW 定制（`FOW_COLOR` 白、`FOW_OPACITY 0.875`）、
  WAVES 常量；`pdxmap.shader` 另加省色叠层 `ProvinceColorMap` 与 `TerrainColorTint` 季风水面
- `MAP_SIZE_X/Y` 是引擎常量，**不在 `constants.fxh` 里硬编码**（全目录 grep 只有引用、无定义）
  → 原版着色器拿到 6400×2560 的地图不会算错 UV，这是"能换"的前提
- 原版 `gfx/FX` 只有 45 个文件 / 280 KB，整目录覆盖成本可忽略
- 着色器之间**没有 `#include`**（引擎把 `gfx/FX` 顶层文件合起来编），所以必须整目录覆盖，
  不能只换 `pdxmap.shader`
- `constants.fxh` 有 `#ifndef CONSTANTS_H_` 头保护：多个副本谁先加载谁生效 → 子目录里的
  万方副本可能抢先，因此对本体 `gfx/FX` 树里**每一个**同相对路径文件都放原版影子

**Considered Options**：

- **只调 `PAPER_*` 旋钮**（`PAPER_NEAR_SATURATION=0`、`WARMTH=(1,1,1)`、`PAPER_HEIGHT_MIN=999`）：
  5 分钟、零风险，但省色叠层、季风水面、FOW 定制都还在，观感仍是"像万方"
- **直接删本体 `gfx/FX`**：最干净（游戏自然回退原版），但本体就变了，只能靠 git 回退，
  且违反红线 1
- **连 `map/terrain/` 贴图一起换**：`atlas0.dds` 是 4×4=16 格图集，苍龙有 46 种地形
  （原版 42，且在 `steppe` 后插了 `himalaya_mnt` / `tibetan_plateau` / `siberia` / `great_wall`），
  换图集有格号错位风险；`map_overlay_tile.dds` 原版 1876×2048 与纸效果的
  `PAPER_TEXTURE_SIZE=2048²` 冲突。留作下一轮单独立项

**Consequences**：

- 启动器里多一个可勾选项：勾上 = 原版观感，取消 = 万方观感，A/B 对比零成本
- `reloadfx` 类命令不会生效——mod 集在启动时确定，**必须重启游戏**才能看到效果
- 地形贴图仍是万方的（`atlas0.dds` 等），所以"原版"只到着色器层；要更彻底得走贴图轮
- 若将来万方更新了 `gfx/FX`，本 submod 仍钉在 2026-10-27 的原版快照上，不受影响
- 术语见 `GLOSSARY.md` §地图美术（纸张效果 / PAPER_* 旋钮 / 几何锁定贴图 / 可换贴图 / 地形图集）
