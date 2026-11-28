# 拼写统一：canglangweifu → canglongweifu

「苍龙未缚」的拼音是 Cānglóng Wèifù，正确罗马化是 `canglongweifu`。2026-10-25 之前，部署目录、`.mod` 描述符、启动器 `dlc_load.json`、全部工具脚本与知识库文档一致使用错拼 `canglangweifu`，且铁律 §2.2 曾明写「目录名 lang ≠ long」把错拼固化成规矩。现决定全量统一为 `canglongweifu`：部署目录本体、`.mod` 描述符、启动器启用列表、存档内 mod 引用、GitHub 远端仓库名，以及五棵工作树（部署树 / 欧陆风云4mod / 省份重构 / 苍龙未缚存档 / 知识库）里的全部文本引用，约 1200 处。

**Status**: accepted

**Considered Options**:

- 维持 `canglangweifu`（铁律 §2.2 的既有结论）：零改动成本，但错拼永久固化，每次跨会话协作都要多解释一遍「lang 不是拼错」，且与缩写 `clwf_*`（CangLongWeiFu，本来就是正确拼写）自相矛盾
- 全量改为 `canglongweifu`（本次采纳）：一次性成本约 1200 处文本 + 12 个文件名/目录名 + 启动器链路，换来今后搜 `canglong` 命中全部资产、新人不再被两种拼写带偏

**Consequences**:

- 铁律 §2.2「目录名 `canglangweifu`（lang ≠ long）」作废，以本条为准；`clwf_*` 系列 submod 缩写本就是正确拼写，无需改动
- 有意保留旧拼写的白名单：本 ADR、术语表与变更日志中作为历史对照出现的 `canglangweifu` 字样不参与替换，其余一律替换
- 技能五件套两份副本（`.workbuddy-ai/skills/` 生效副本 + `.workbuddy/skills/` 旧副本）目录与内容同步改名，调用名变为 `canglong-*`
- 冻结旧工作区（Claw / error修复 / 杂事 共 29 处）按红线第 7 条不参与替换；`agent-任务相关` 任务枢纽的 1 处活跃票根随之改正
- `canglangweifu.zip` 与存档区 `_backup/` 只改文件名/目录名，内容不动（备份保真优先）；`.git` 历史不重写，仅 `git remote set-url` 同步改名后的远端
- GitHub 仓库改名后旧地址自动重定向；本地 remote 需 `git remote set-url` 同步，`.git` 历史不重写
- 四棵非 git 树（欧陆风云4mod / 省份重构 / 苍龙未缚 / 知识库）无版本控制，执行前必须先整树备份
