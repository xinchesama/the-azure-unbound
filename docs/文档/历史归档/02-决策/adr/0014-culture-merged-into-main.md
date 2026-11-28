# 文化 submod 退役，文化改动直接进主 mod

`canglongweifu_culture` 这个 submod 已把全部内容合并进主 mod，随后归档为
`mod/_retired_canglongweifu_culture/`。从此**文化类改动直接改主 mod**，
不再经过「生成器 → submod → 再合并」这条链路。

取代 ADR-0007。

## 为什么现在合

ADR-0007 让文化改动走 submod，理由是「文化是高风险管理改动，隔离起来方便回滚」。
这个理由在文化细化做完之后失效了：

- 隔离期的收益是「随时能整份丢弃」，但文化细化已经是既成事实（300 省 + 35 国 +
  `00_cultures.txt` 重构），不存在「整份丢弃」这个选项了
- 隔离的成本开始显现：submod 和主 mod 各有一份 `00_cultures.txt`，**同一路径只能有一个生效**，
  主 mod 那份一变，submod 那份就是旧数据并静默回滚（ADR-0007 自己写下的后果）
- 生成器要同时维护「源」和「目标」两份状态，每加一个文化组就要重跑全链路

## 合并时守的两条硬约束

1. **游戏内显示名一个字都不变**。submod 的 `zz_` / `zzz_` 前缀排在 `NE_` 之后，
   冲突 key 一直是 submod 值生效。合并时 4 个冲突 key 全部取 submod 值：
   `gan` 江→赣、`chongsheng` 硫球→琉球、`cantonese` 越→粤、`zhongyuan` 梁→豫。
   前三个是修错字/改标准简称，第四个是行为保持（见下「遗留」）。
2. **只搬真改动的文件**。300 个省文件里 271 个真改了 `culture` 行、29 个与主 mod 完全相同；
   35 个国文件里 28 个改了 `primary_culture`、7 个相同。相同的 36 个是生成器整份复制的副产物，不搬。
   回收站 `_trash_*`、`README.md`、`descriptor.mod` 同样不搬。

## 本地化不再单独成文件

原来 3 份（`zz_clwf_culture_submod` / `zzz_clwf_altai` / `zzz_clwf_chinese`）共 63 个 key，
已并入 `localisation/NE_cultures_l_english.yml`（52 个原有 + 30 个新增，改值 4 个）。
理由是这三份文件的存在只是为了在 submod 里自带显示名，submod 退役后它们没有独立价值。

**Status**: accepted

**Considered Options**:

- 保留 submod 并继续维护（ADR-0007 原样）：隔离性还在，但两份 `00_cultures.txt` 的漂移风险
  永远存在，且每次改文化都要「生成 → 合并 → 删 submod 副本」三步
- 合并进主 mod，submod 归档（本次采纳）：单一来源，代价是文化改动进入主 mod git 历史，
  回滚粒度从「整份丢弃」变成「逐文件 checkout」
- 合并但保留 submod 在播放集：**不可行**。内容一致时无害，但一旦有人在主 mod 改文化，
  submod 会把它覆盖回去，表现为「改了没生效」

**Consequences**:

- **以后改文化直接改主 mod 的 `common/cultures/00_cultures.txt` 和 `history/provinces`**，
  不要再找 submod。新增文化组的检查清单见 `GLOSSARY.md`
- 6 个生成器（`sync_culture_submod.py` / `apply_altai_patch.py` / `apply_chinese_patch.py` /
  `apply_missing_data_patch.py` / `build_culture_submod.py` / `chinese_names_data.py`）
  已移到 `_retired_canglongweifu_culture/_generators/`。**不要原地复活**：
  它们的目标路径写死为 `canglongweifu_culture`，且 `sync_culture_submod.py` 第一步会
  `rmtree` 目标目录的 `history/provinces` 再整份重写。真要重跑，必须先把目标路径改到主 mod，
  并删掉 rmtree 那一段
- 本地化并入 `NE_cultures_l_english.yml` 后，**再新增文化要直接往这个文件加 key**，
  不要新建 `zz_*` 文件
- 合并前快照 `mod/_before_merge_20261028_1819.zip`（849 MB，含 `.git`，验证过是合并前状态）。
  另一个 `_1817.zip` 是压缩中断的残骸，已删除
- 合并前的 submod 目录本身没有对应最终版本的完整备份（`_culture_backup_20261028_0140.zip`
  是 01:40 的旧版），所以归档而非删除

## 遗留（未解决，另案处理）

- `zhongyuan` 的显示名：本 ADR 取「豫」是为了保持游戏内现状不变，但 `NE_cultures_l_english.yml`
  原作者写的是「梁」，`apply_chinese_patch.py` 的注释也写 `# —— liang（zhongyuan）`，
  而 2026-10-28 第五批把江苏北部划进 `zhongyuan` 时用户口头说的是「梁」。三处指向「梁」，
  只有脚本值写的是「豫」。**要改得单独拍板**
- `shaybani` 是双重身份：`text_l_english.yml` 里是雇佣骑兵单位「昔班尼骑兵」，
  文化本地化里是「昔班」。EU4 的 localisation 是全局 key 空间，同 key 只能有一个显示名，
  所以雇佣兵名现在是「昔班」。这是 submod 引入的既有问题，合并原样带过来了
