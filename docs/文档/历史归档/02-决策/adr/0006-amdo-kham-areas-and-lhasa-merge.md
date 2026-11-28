# 安多/康/岷山/川南按 area 划归陕甘与四川，拉萨合并朵甘

贸易节点重画的延续。藏彝走廊一带的省份原本散落在 `do_kham` 与 `yunnan` 名下，与它们实际所属的 area 对不上。按「以 area 为单位整体归属」的原则，把这些 area 划给邻近的大节点；`do_kham` 剩下的部分整体并入 `lhasa`。

**Status**: accepted

**决策**：

- **安多 area**（2134 5136 5155 5147 5586）→ 陕甘 `xian`（5147 本来就在）
- **康 area**（678 2133 2135 5139 2777）→ 四川 `chengdu`
- **岷山 area**（2044 5148）→ `chengdu`
- **川南 area**（675 5381 4213 2128 2748）→ `chengdu`（675/5381/4213 本来就在；2128 从 `do_kham`、2748 从 `yunnan` 移入）
- **`do_kham` 剩余 12 省**（2130 2131 2132 4403 4522 4938 5137 5141 5144 5145 5146 5151）→ `lhasa`，`do_kham` 节点删除
- `lhasa` 继承 `do_kham` 的三条出边（→yunnan、→chengdu、→xian），`path` 与 `control` 从 `lhasa` 锚点 677 起、接上原 `do_kham` 出边的后半段
- `lhasa` 原有的 `→do_kham` 出边删除（目标已不存在）

**结果**：节点 94 → 93；`lhasa` 37 → 49；`xian` 55 → 59；`chengdu` 31 → 40；`yunnan` 29 → 28；全库成员总条目 3800 守恒；跨节点重复 0、悬空出边 0、自引用 0、循环 0、顺序约束全部满足。

**Considered Options**:

- 给 `do_kham` 换锚点保留：它的锚点省 5148 打箭炉在岷山 area 里、已划给四川，必须换；而剩余只有 12 省，不到周边节点（lhasa 49、chengdu 40）的一半，留着只是个空壳
- 照搬 `do_kham` 的 `path` 不拼接：省事，但箭头会从打箭炉（已属成都）开始画，地图上看起来像成都的支线而不是拉萨的干线
- 岷山 area 只移 2044、把 5148 留给 `do_kham` 当锚点：违反「整个 area 归属」，且 `do_kham` 依旧过小

**Consequences**:

- `lhasa` 变成 49 省、5 条出边（→lahore、→ganges_delta、→yunnan、→chengdu、→xian），是西藏方向唯一的出口节点；流向图上会看到拉萨同时向印度、云南、四川、陕西四个方向发散
- 拼接的 `path` 在原 5148 接缝处可能有轻微折角（`control` 是两段贝塞尔直接串联，未做平滑）
- `map/provincegroup.txt` 的 `hf_trade_node_do_kham` 组成为**第二个死组**（连同 `mekong`），`hf_trade_node_lhasa` 组缺新增的 12 省，`hf_trade_node_xian` 缺安多 4 省、`hf_trade_node_chengdu` 缺 9 省 —— 一并记入票据 04
- 旧存档不保证兼容
