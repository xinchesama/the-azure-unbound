# 铁律 · EU4 脚本与作用域

> **一句话**：EU4 最狠的不是报错，是**静默失效**——写错了游戏照跑，那段逻辑永远不执行，日志里可能只有一行。
> **什么时候读**：动任何 `common/` `events/` `missions/` `decisions/` 下的脚本之前，第 1 节必看。
> **怎么用**：写扫描工具、排查「改了没生效」、设计作用域跳转时按节查。

---

## 1. 静默失效清单（动手前先过一遍）

| 写法 | 症状 | 正解 |
|---|---|---|
| **注释里写 `$参数$`** | `metascript.cpp:96 missing args`，**整个 scripted_effect 被跳过**，日志只有一行 | 注释里把 `$D$`/`$M$`/`$K$` 改成 `X` 或中文描述 |
| `set_variable = { which = X value = <变量名> }` | 变量名被当 0 | 复制变量用双 `which`：`{ which = X which = Y }` |
| 在 `scripted_effect` 顶层或 `sea_zone` 作用域裸写 `limit` | `persistent.cpp:88 Unknown effect type. Key: limit`，**整块失效** | `limit` 只对 `if`/`else_if`/`else`/`while`/迭代器合法 |
| `trade_good = grain`（单数） | 不报错、不成立 | 复数 `trade_goods = grain` |
| 修正键名写错 | error.log 一行 `Unknown modifier`，游戏照跑、修正不生效，**查询成本照付** | 改完 grep 键名；定期清 error.log |
| `is_month = N` 当精确月份 | **≥ 语义**（0 基），1 月命中全部 12 个月 | `is_month = N` 且 `NOT = { is_month = N+1 }`（12 月不用上界）；`year` 同样 ≥ |
| `check_variable` 当 `==` | 也是 **≥ 语义**，`>` 被误判成「相等」 | 判等写两个方向，或「≥N 且 <N+1」 |
| `on_actions` 触发的 `is_triggered_only` 事件靠 trigger 门控 | trigger 是否生效没有保证 | 频率/月份门控写进脚本效果的 `if` 里 |
| 清牌（清 token/旗）条件覆盖了脉冲月 | 脉冲期间反复清牌，token 被打穿 | **凡清牌先查牌在几月被设**，清除窗口远离脉冲窗口 |
| 想「省 ID 存进变量」 | `export_to_variable` 没有 `province_id` | 不可行，只能存类型/计数 |
| 空体 `if = { limit = { ... } }` | 全树 0 先例，禁止 | 条件反转写单个 `if`，跳过即无 else |
| 单行超 20KB | `Quoted string doesn't close`，**整个文件解析中断**，报错指向无关处 | vanilla 风格 200–400 字节/行 |

---

## 2. 变量与作用域

### 2.1 跨作用域只能读同名变量

```eu4
set_variable    = { which = X which = ROOT }   # ROOT 上的 X 拷到当前作用域的 X
change_variable = { which = X which = PREV }   # 当前 X += PREV 上的同名 X
```

第二个 `which` 是**作用域令牌**（ROOT/PREV/FROM），不是变量名。跨域读不同名变量没有直接语法——在同名国级变量里中转，或把计算搬到数据所在作用域。`value =` 只接受数字。
推论：要在 A 上累加成员 B 的量，两处变量必须同名；A 自己也是成员时，先备份自己的份额、清零当累加器、累加完再补回。

### 2.2 `export_to_variable`

```eu4
export_to_variable = { which = X value = trigger_value:Y who = PREV }  # 读 PREV 的 Y，写当前 X
export_to_variable = { which = V value = modifier:<键> }               # 读该作用域所有来源之和
```

`who` 只改读取侧不改写入侧；`local_*` 键必须在省域读。在 `every_province` 内 `who = PREV` 逐省读国级修正是老代码的性能坑。

### 2.3 循环里的作用域

- `every_province` / `every_owned_province` 内 **PREV = 进入循环前的作用域**，`ROOT` 恒为效果执行根
- 省循环里往国级累加必须 `ROOT = { change_variable = ... }` 显式包裹，否则写的是省变量
- `on_startup` 里 `every_owned_province` **只覆盖 ROOT 一国**；要全图必须 `every_country` 包一层

### 2.4 省域变量是全局的，不按国家隔离

`distance` / `proximity` / `alt_change` / 自治度按**省号**存储，所有国家共用（宗主/附庸/HRE 同伴都写同一省）。跑 Dijkstra 必须自己限定覆盖集，否则读到上一个国家的残留值。现行解法：`NE_prox_prepass` 预扫 + 覆盖集 = 本国 + 附庸 + 宗主 + HRE。

### 2.5 HRE 与枚举

`emperor = { }` 是合法作用域，但切到的是「皇帝这一个国家」，**不省遍历**。枚举 HRE 成员省用 `every_country = { limit = { is_part_of_hre = yes } every_owned_province }`。

### 2.6 `provincegroup` 是 dual scope

`map/provincegroup.txt`（注意在 `map/` 不在 `common/`）定义的组，效果域里直接写组名 = `every_<scope>`，支持 `limit`（1.14+）。实测海路 argmin 从全图 5590 降到 816，累计省迭代 −93%。

---

## 3. 解析器与格式

| 项 | 规则 |
|---|---|
| 单行上限 | 约 20KB，超了整文件中断，报错位置无关 |
| 单行块内多 pair | 靠**空白分词**，值在第一个空白或 `}` 处结束。扫描工具按此切分，别按行 |
| `or`/`OR`、`not`/`NOT` | 大小写都认 |
| `scripted_effects` 命名空间 | **全局**，名字被外部引用，**严禁重命名**（含历史拼写）。自制效果统一 `NE_` 前缀 |
| `.txt` | UTF-8 **无 BOM** + CRLF（带 BOM 会报 `bad name at 0`）；Python 处理：读 `utf-8`，写 `utf-8` + `newline="\r\n"` |
| `.yml` | UTF-8 **带 BOM** |
| 中文注释 | 勿走 bash heredoc（中英混排会损坏），用 Write 工具写文件 |

---

## 4. 事件目标三件套必须配对（2026-10-29 裁决：统一 global）

存/查/清三步必须用**同一命名空间**的写法，混用会让「清」变成空操作：

| 步骤 | global 三件套（现行标准） | 作用域内版本 |
|---|---|---|
| 存 | `save_global_event_target_as = X` | `save_event_target_as = X` |
| 查 | `has_saved_global_event_target = X` | `has_saved_event_target = X` |
| 清 | `clear_global_event_target = X` | `clear_event_target = X` |

**踩过的坑**：存/查用作用域内、清用 global → 永远清不掉，选举退化成「只升不降」的棘轮；
error.log 大量 `gamestate.cpp:7688 Trying to remove undefined event target: X_target`
（clear 被调用、说明 `has` 返回真，但目标根本不在 global 命名空间）。看到这类报错先查三件套是否同命名空间。
另：`save_event_target_as` 在 `verify_annual` 门禁名单里，新脚本用 global 三件套不再触禁。

---

## 5. 本地化与面板

- 脚本化本地化（`customizable_localization/*.txt`）的 `text` 分支**必须降序**（trigger 里 `check_variable` 是 `>=`）
- 面板显示变量：`KEY:0 "[This.<变量>.GetValue]"`。变量不存在会报 `Unknown text property` → 控件 `potential` 要门控；`province_window` 的 ROOT = 被点省份，国家操作要 `owner = { }` 包一层
- 本地化是 32 位 jenkins 哈希，13 万键下有 2 组碰撞（与 `localize.cpp:671` 数量吻合），可复现，非缺陷
- `common/estates_preload/` 是**追加**不是覆盖，可单独建文件注册自定义键

---

## 6. 省份历史文件

- 省份历史**按键合并**：mod 不写某键就继承原版 → **要清归属必须显式写 `---`，删行无效**
- `owner = ---` / `controller = ---` 是官方写法；`tribal_owner = ---` 原版无先例但引擎接受
- `owner`/`add_core` 的 tag 必须是已存在的国家；删掉某省，以它为首都的国家都会报「首都不存在」
- 正则替换会粘行：先分离 `\r\n` 只替换行首片段，否则出现 `owner = ---controller = ---`

---

## 7. 存档读数（比看日志可靠）

```python
import zipfile
z = zipfile.ZipFile("autosave.eu4")
gamestate = z.read("gamestate").decode("utf-8")   # 纯文本
meta      = z.read("meta").decode("utf-8")        # 含 date=
```

- **省份块键是 `\n-<id>={`（前导减号）**，`-991` = 省 991。漏了负号会得出相反结论（踩过）
- 国家块是 `\n\t<TAG>={`；全局旗在文件头部平铺
- **累计计数器跨存档会倒退**：用户重载更早存档时差值无意义 → 做差前核对 `meta` 的 `date`
- 判断新脚本是否被加载：查只有新版本才写的诊断变量，存在 = 已加载，不存在 = 游戏没重启
- 量频率：埋「只增不清」的累计计数器，两个不同日期存档做差 ÷ 年数

---

## 8. 等价改造怎么证明（不靠跑存档）

- 两局独立推演必然分叉（省域 `proximity` 有大量差异属正常 RNG）→ **存档比对不能当等价性证据**
- 正确做法：`git show HEAD:<file>` 取原链当基线，新链按「缓存写入段 + 定点拷贝段」提取，用迷你解释器同输入跑两边、逐格比输出变量（`sim_equiv.py` 的做法）
- 域外语法（如 Dijkstra 主结构）靠**静态论证**：候选集包含关系 + 更新条件一致 ⇒ 结果不变。**删死代码前必须写清这条论证**

---

## 9. 速查卡

```
注释里不写 $X$
limit 只给 if/while/迭代器
is_month / check_variable 都是 ≥
跨域只能读同名变量，双 which
trade_goods 是复数
清归属写 --- ，删行无效
scripted_effects 名不许改
省 ID 进不了变量
事件目标三件套统一 global
```

---

## 追加区

- 2026-10-31｜`on_startup` 里不能包 `effect = { }`：写成 `on_startup = { effect = { … } }` 会报 CW263「effect is unexpected in on_startup」，整段被静默跳过、开局什么都不发生；正确写法是直接在 on_action 里写效果语句（与原版 `common/on_actions/00_on_actions.txt` 一致），`events = { }` 是另一种块｜`canglongweifu_law/common/on_actions/NE_law_startup.txt`；Paradox 语法检查器报 CW263
- 2026-10-31｜`on_actions` 同名 key 是**合并**不是覆盖：多文件定义同一个 `on_startup` 会全部执行，所以 submod 只写自己那段即可，不必整份复制原版 6571 行｜实证：万方 `2334831204/common/on_actions/hf_estate_faction_alignment_on_actions.txt` 单独定义 `on_startup`，原版天命逻辑仍在

## 来源

- 旧库 `02-铁律/EU4脚本语法.md`（本文件的主体前身，已删减；冷备在 `E:/kanhw/工作过程产物/苍龙-工作/08-冷备/旧库正文删减前冷备-20261029.zip`）
- 旧库 `03-操作手册/清error.md`（负号省份键、粘行坑、哈希碰撞；已删减，冷备同上）
- `C:/Users/阚浩伟/Documents/Paradox Interactive/Europa Universalis IV/mod/canglongweifu/01-知识/专题/02-铁律/EU4脚本与作用域.md`（≥ 语义、解析器、存档读数）
- `C:/Users/阚浩伟/Documents/Paradox Interactive/Europa Universalis IV/mod/canglongweifu/02-决策/adr/0019-largest-city-region-tier-and-global-event-target.md`（事件目标三件套配对）
- 2026-11-02｜**跨两级作用域读 `PREV` 不可靠**：在 `{锚点省} = { PREV = { … which = PREV } }` 里读回系数，实测被读成 0——591 省全停产、需求崩到 79%（`_test_cal_20261102`）。组作用域（成员省 → 锚点）那一跳有 L4 证据，锚点 → 国家这一跳没有。规矩：跨两级作用域必须有 L4 证据，不能靠「上一跳能行」类比｜ADR-0080，commit `a5704d3`
