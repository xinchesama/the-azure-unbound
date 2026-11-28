# 合并 mekong 贸易节点入 gulf_of_siam，660/587 划归 yunnan

东南亚同时存在两个地理高度重叠的贸易节点：`mekong`（内陆，锚点 2380）与 `gulf_of_siam`（沿海，锚点 1365）。两者的成员省合起来就是整个中南半岛，人为切成两块只让贸易额摊薄、AI 商人来回跳。决定合并为一个节点，并把 660 西双版纳、587 景栋从 `mekong` 划给 `yunnan`。

**Status**: accepted

**决策**：

- 保留 key `gulf_of_siam`、`location = 1365`（沿海）不变，显示名维持现状不动，删除 `mekong` 节点整块
- `mekong` 的 30 个成员中，28 个并入 `gulf_of_siam`，660 / 587 并入 `yunnan`
- 出边只保留 `gulf_of_siam` 原有的两条（→malacca、→canton）；`mekong` 的 →canton、→malacca、→gulf_of_siam 三条随节点一并删除
- 结果：节点 96 → 95，`gulf_of_siam` 26 → 54 成员，`yunnan` 27 → 29 成员，全库成员总条目 3800 保持不变

**Considered Options**:

- 保留 `mekong` 作主体（锚点改 1365、去掉 `inland=yes`）：锚点同样落在沿海，但要改所有引用 `mekong` 的地方，且 `mekong` 本无上游、`gulf_of_siam` 有 `burma` 上游边，改动面反而更大
- 保留 `gulf_of_siam` 但改名「中南半岛」：合并后含湄公河内陆，叫「暹罗湾」名不副实；但改名要动 `EU4_l_english.yml` 的裸键，用户选择保持现名、不引入新词
- 两条出边取 `mekong` 版本（→malacca 经 2376 湄公河三角洲，覆盖更全）：流向图更完整，但起点离锚点 1365 更远，且 →canton 路径更短
- 走 submod 覆盖：需整份复制 2660 行 `00_tradenodes.txt`，从此与本体永久分叉；这是数据修正而非加功能，不适用红线 1

**Consequences**:

- **旧存档不保证兼容**：节点结构变了，旧档里的商人位置与贸易路线可能错位，以新开 1444 档为准
- **`map/provincegroup.txt` 本次未同步**（用户决定留待后续统一处理）：`hf_trade_node_mekong` 组仍在，已成指向不存在节点的死组；`hf_trade_node_yunnan` 缺 587；`hf_trade_node_burma` 仍含 587。这些组目前无任何 `.txt` / `.py` 引用，不影响运行，但两套表继续分叉，已登记为待办
- 660 / 587 的流向 path 未重画：归属已变，但 `yunnan → burma` 的箭头不经过这两省
- `trade_company_yunnan` 本来就含 660，本次未把 587 加进去
- 660 是 1 级贸易中心（茶、shan 文化），划归后云南节点的贸易额与中心集中度上升
- 节点显示名走**裸键**本地化（官方 wiki：`comorin_cape:0 "Ceylon"`）。所以 `gulf_of_siam` 的实际显示名是「暹罗」（`EU4_l_english.yml:2066`），不是 `NE_tradenodes_l_english.yml` 里那条「暹罗湾」——后者的 `tradenode_*` 前缀引擎不认，96 条全是死数据。本次仍删掉 `tradenode_mekong` 一行（不继续堆死数据），但**未改显示名**；要改叫「暹罗湾」必须动 `EU4_l_english.yml` 的裸键
