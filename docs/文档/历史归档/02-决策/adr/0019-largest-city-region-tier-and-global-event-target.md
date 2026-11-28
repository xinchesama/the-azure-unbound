# 最大城市：第一层改用 map region，事件目标三件套统一 global

2026-10-29 用户裁决：**1A**（事件目标三件套改 global）/ **只用陆地 region** /
**token 泄漏同批修** / **旧存档不管** / **做完不提交**。

## 一、根因：选举的重置是空操作

`calculate_largest_city` 的四个 worker 都是「清空目标 → 首个合格省当选 → 后来者更高才替换」。
但清空那一步写错了命名空间：

| 步骤 | 原写法 | 实际作用对象 |
|---|---|---|
| 存 | `save_event_target_as` | **作用域内**事件目标 |
| 查 | `has_saved_event_target` | 同上 |
| 清 | `clear_global_event_target` | **global** 命名空间 |

三者不配对 → 清不掉。于是选举退化成「只升不降」的棘轮：同一个 chunk 里所有 worker
共用一个目标，只有**刷新发展度纪录**的省拿到头衔，其余区域全被跳过。

**证据（1591.1.1 存档 `autosave.eu4`）**

- 头衔省：region 8 / superregion 4 / continent 0 / world 1（应为 ~79 / 16 / 5 / 1）
- `logs/error_old.log` 有 **19,845 条** `Trying to remove undefined event target:
  largest_city_{region,superregion,continent}_target`（15,015 / 3,680 / 1,150）
  —— clear 被调用（说明 `has_saved_event_target` 返回真）但永远找不到目标。
- 按 chunk 顺序复算「只升不降」棘轮，能**逐省复现**那 13 个头衔：
  chunk1 → 1147/1177/4457/1948/600/248/12；chunk2 → 104；chunk3 → 410/4341/2999；
  chunk4 → 1948/1821/600/735/104；大洲全 0。
- 1589/1590/1591 三个存档头衔集合完全相同（冻结）。

**决策**：三件套统一改 global——`save_global_event_target_as` /
`has_saved_global_event_target` / `clear_global_event_target`。

## 二、第一层从「贸易公司省表」改为 map region

原第一层传的是 `trade_company_*`，参数名却叫 `REGION`，名实不符；而且 70 份省表是
`area.txt`/`region.txt` 已有信息的第二份副本，改地图时要手工同步。

**为什么不能直接把贸易公司省表变成 region**：`map/region.txt` 首行写着「一个省只能属于
一个 region」，实测跨区省 = 0。现有 98 个 region（79 个陆地）已把 4092 个省分完；
70 个贸易公司形状与之不对齐（只有 chengdu / east_africa / polynesia / wien 是 1:1，
其余跨 2~4 个 region）。要按贸易公司重裁 region，全库 **868 处 `region = X` 引用**
和 `map/superregion.txt` 的分组都要跟着重排——回归风险远大于收益。

**决策**：第一层改用 map region（79 个陆地 region），只删掉「借贸易公司当地理层」这件事。
贸易公司定义本身保留（那是贸易公司机制要用的）。

**副作用（已知且接受）**

- 「区域中心城市」的划分从贸易区变政区：Lubeck 区不再存在，吕贝克要跟北德其他城市比。
- 6 个陆地 region 在 1444 没有贸易中心（east_siberia / southeast_america / california /
  cascadia / hudson_bay / rio_grande）→ 按现有门槛没有冠军，属预期。
- 19 个纯海 region（16 个整块海域 + north_atlantic / american_east_coast / east_china_sea
  这三个只有湖泊与 UnusedLand 的）不进 worker 名单。
- **省次不变**：每轮 4 个 tier 各扫一遍全图 ≈ 4 × 4092，与第一层怎么切无关。
  这次改造解决的是「名实不符」和「省表重复」，不是省次。

## 三、superregion worker 不能用 metascript 参数

改造后发现超区层一个头衔都没有，`error.log` 34 条：

```
Compiling source for calc_superregion_lc failed for missing args: SUPREG
```

`$REGION$`（值 `france_region`）与 `$CONTINENT$`（值 `europe`）都正常，只有传
**超区名**时编译失败。已排除：参数名（改成 `SUPREG` 仍失败）、效果名长度（改短仍失败）、
调用行字节（与 region 调用逐字节同构）、效果体结构（与 continent 体逐块同构）。

**决策**：超区层不用参数，改成在调用点进入作用域，拆三段：

```
calc_superregion_begin = yes                                  # 国家作用域：清目标 + 计数
china_superregion = { calc_superregion_elect = yes }          # 超区作用域：逐省选举
calc_superregion_apply = yes                                  # 国家作用域：给冠军加修正
```

region / continent 两层继续用参数（它们本来就能编译），不做无谓改动。

## 四、分块改为「一层一块」

旧分块把 79 个 region 摊到前 3 块（27/27/25）、17 超区 + 6 大洲 + 世界全塞进第 4 块：

| 分块 | 省次 |
|---|---|
| 1 | ≈1,400 |
| 2 | ≈1,400 |
| 3 | ≈1,400 |
| 4 | ≈12,000 |

四层各自恰好覆盖全图一次（region / superregion / continent / world 都是 4,092 省次），
所以**一层一块天然等成本**，还顺带保持了「region → superregion → continent → world」
的分级顺序。改为：

- chunk 1 = 79 个陆地 region
- chunk 2 = 18 个超级区（begin / elect / apply 三段）
- chunk 3 = 6 个大洲
- chunk 4 = 世界

单次脉冲的峰值成本从 ≈12,000 省次降到 ≈4,092，卡顿均匀化。

## 五、token 泄漏：加确定性优先路径，不追求 exactly-once

实测新开局 1.5 游戏年内相位跑了 5 次（5 个国家各 1 次），设计值 0.2 次/年。
成因：EU4 按批处理国家 on_action，同批内多个国家都看到全局旗未置位，
**单靠 `set_global_flag` 做不到 exactly-once**。

修法（`common/on_actions/proximity_on_actions.txt`）：

```
if = { limit = { is_ai = no }  set_global_flag = ...  calculate_largest_city_phase = yes }
if = { limit = { is_ai = yes  NOT = { has_global_flag = ... } }
       set_global_flag = ...  calculate_largest_city_phase = yes }
```

人类/观察者国家先跑并置旗，AI 只在旗仍未置位时补位。**两条路径都置旗，所以不会静默**；
有玩家时重复次数只会更少。6 月的清除条件不变（`NE_dev_on_actions.txt`）。

**没有采用的方案**：用「整轮上限」把每脉冲压到 ≤4 次——那会把设计频率从 0.2 次/年
抬到 0.8 次/年，等于把泄漏制度化，不如减少重复本身。

## 六、遗留

1. 旧存档里 13 个陈旧头衔按用户裁决不管（永久修正会在下一轮被各区 worker 清掉）。
2. 残余的 token 重复是引擎批处理行为，本方案只保证「不静默、只减不增」，不保证恰好一次。
