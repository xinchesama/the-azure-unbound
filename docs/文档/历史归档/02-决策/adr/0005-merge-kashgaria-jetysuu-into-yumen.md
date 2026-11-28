# 喀什噶尔、七河两区整省并入西域（`yumen`）贸易节点

`kashgaria_area`（喀什噶尔，4 省）与 `jetysuu_area`（七河，7 省）在 `map/area.txt` 里是两个完整的区域，但在贸易节点表里被拆散：两区 11 省中 4 省在 `yumen`（西域），7 省在 `samarkand`（撒马尔罕）。其中喀什噶尔正是 `yumen` 的锚点所在（`location = 739`），而七河诸省在西域公司名下、节点却属撒马尔罕——两套表长期不一致。决定把两区整省并入 `yumen`。

**Status**: accepted

**决策**：

- `kashgaria_area` 4 省全部归 `yumen`（其中 739 喀什噶尔、4861、2125 科奇科尔 本就在；仅 4210 英吉沙 从 `samarkand` 迁入）
- `jetysuu_area` 7 省全部归 `yumen`（其中 5207 本就在；459 怛罗斯、477 纳德姆、2126 楚河、461 阿拉木图、2368 卡拉门根、2364 塔拉斯 从 `samarkand` 迁入）
- 共迁 7 省：`yumen` 37 → 44，`samarkand` 35 → 28
- 不动 `map/area.txt`：区域定义与贸易节点是两套独立分组，本次只改节点侧
- 不动 `yumen` 的出边（仍 →`samarkand`）：箭头起点 739 现在本就在西域境内，无需重画

**Considered Options**：

- 只并喀什噶尔（锚点所在、地理上纯属南疆）：改动最小，但七河仍被劈成两半，同一区域跨两个节点
- 连 `trade_company_samarkand` 里的 2364 塔拉斯一起改到 `trade_company_yumen`：能让七河区域的公司归属也统一，但超出「加入西域贸易区」的范围，留待用户单独定
- 顺带重画 `yumen → samarkand` 箭头：迁入 7 省后箭头会穿过自家省，但 path 只影响观感、不影响贸易流向，本次不动

**Consequences**：

- **表与表的不一致被修掉大半**：两区 11 省里 **10 省早就在 `trade_company_yumen`（西域公司）名下**，只是节点挂在 `samarkand`；这次把节点追平公司。剩 2364 塔拉斯 仍在 `trade_company_samarkand`
- `samarkand` 从 35 省降到 28 省，西域侧从 37 升到 44 省；两节点规模趋近（全库均值 40.4）
- 旧存档不保证兼容：商人位置与贸易路线可能错位，以新开 1444 档为准
- `map/provincegroup.txt` 未同步：`hf_trade_node_yumen` 缺 7 省、`hf_trade_node_samarkand` 多 7 省，欠账并入工单 04
- 全库成员总条目 3800 守恒，跨节点重复 0，悬空出边 0
