# 合并 longxi 贸易节点入 xian，4223/4670 划归 taiyuan

西北同时存在两个地理相连的贸易节点：`longxi`（陇西，内陆，锚点 5273 河西走廊）与 `xian`（陕甘，内陆，锚点 700 关中）。两者的成员省合起来就是整个西北贸易走廊，切成两块只让贸易额摊薄。另外 4223 河套、4670 乌拉特 的贸易公司归属早就是 `trade_company_shanxi`（晋绥公司），节点却挂在 `longxi`——两套表本来就不一致。决定合并为一个节点，并把这两省划给 `taiyuan`。

**Status**: accepted

**决策**：

- 保留 key `xian`、`location = 700`（西安）、颜色与显示名「陕甘」均不变，删除 `longxi` 节点整块
- `longxi` 的 32 个成员中，30 个并入 `xian`，4223 河套 / 4670 乌拉特 并入 `taiyuan`
- `xian` 出边：保留原有 →`kaifeng`（东出潼关），并把 `longxi` 原有的 →`yumen`（西出河西走廊）整条 path + control 搬过来，形成东出中原、西出玉门的双出口
- `taiyuan` 原有两条指向同一区域的重叠出边（→`xian`、→`longxi`），删掉 →`longxi` 那条，保留东向 →`xian`
- `altai_node` 的 →`longxi` 改指 →`taiyuan`，path 重画为 `719 720 5439 2190 4670 4223 697`（经乌拉特、河套入晋绥），control 取沿线各省城市坐标
- 结果：节点 95 → 94（叠加 ADR-0003 的 mekong 删除，工作区合计 96 → 94），`xian` 25 → 55，`taiyuan` 24 → 26，全库成员总条目 3800 保持不变

**Considered Options**:

- 保留 `longxi` 作主体：成员更多（32 vs 25）、→yumen 不用搬、altai 入边不用改；但「陇西」只是甘肃西部，合并后含整个关中，名不副实，且 `do_kham`→`xian`、`chengdu`→`xian` 两条入边要改指，`trade_company_xian` 也与节点名脱节
- 保留 `xian` 的 key 但显示名改成「关陇」：更贴合合并后范围，但要动裸键本地化，玩家旧认知全断
- 出边只留 →`kaifeng`：合并节点变终点，河西走廊成死水
- 出边只留 →`yumen`：中原方向改由别处承担，等于把西北贸易整体西推
- `altai_node` 入边改指合并后的 `xian`（原推荐）：语义不变、改动最小；用户选择指向 `taiyuan`，理由是河套/乌拉特划归晋绥后，北线入口应落在晋绥
- `altai_node` 入边直接改指 `yumen`：跳过合并节点，实质改变西北贸易格局，超出「合并两个区」的范围
- 同步改 `map/provincegroup.txt` 的 `hf_trade_node_xian` / `hf_trade_node_taiyuan`：与 ADR-0003 保持同一处置口径（留待统一处理，见工单 04），避免两单做法分叉

**Consequences**:

- **旧存档不保证兼容**：节点结构变了，旧档的商人位置与贸易路线可能错位，以新开 1444 档为准
- `altai_node` 现在同时有 →`mongol` 与 →`taiyuan` 两条出边，而 `mongol`→`taiyuan` 也存在，等于给「阿尔泰→晋绥」开了一条与「经蒙古」并行的捷径，`mongol` 节点的相对权重会下降
- `xian` 成 55 省的大节点（全库均值 40.4；`mexico` 77、`mississippi_river` 72、`ivory_coast` 68 仍更大）；贸易额集中度上升，AI 商人更倾向在此设点
- 4223 / 4670 的公司归属（`trade_company_shanxi`）与节点归属终于一致，此前是「公司属晋绥、节点属陇西」
- `trade_company_xian` 省份列表未动：它本就含 `longxi` 的 20 省 + `xian` 的 23 省，合并后自然收拢为一个节点（仍跨 `hangzhou` 1 省，属既有常态）
- `map/provincegroup.txt` 未同步：`hf_trade_node_xian` 缺并入的 30 省、`hf_trade_node_taiyuan` 缺 4223/4670；`longxi` 原本就没有对应组，所以没有新增死组。该表无任何脚本引用，不影响运行，欠账并入工单 04
- 删除 localisation 的 `tradenode_longxi` 一行（死键，不继续堆）；显示名走裸键，`xian` 的实际显示名仍是「陕甘」
- 工作区副本 `E:/kanhw/WorkBuddy/默认工作空间/欧陆风云4mod/` 已不存在，本次无需 cp 同步
