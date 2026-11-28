# 中华文化组细化：只做民系辨识度，不做文化修正

`east_asian`（中华组）现有 17 个汉地文化，但内容是从原版 EU4 继承来的**同一份名单的复制**：
燕吴闽客江湘蜀淮梁齐 10 个逐字相同（267 男 / 19 女 / 0 王朝），凉楚共用另一份（182 男），
秦汉和沅黔云西域琉身毒印度天竺 11 个共用第三份（1343 男 / 1050 女 / 747 王朝）。
12 个汉地文化 `dynasty_names` 为空。秦/夏/滇 三个文化有国家却没有一个省份。

本轮把中华组从「空壳复制的集合」改成「按史实与语言学划出的民系集合」。

**Status**: accepted（文化清单待定，见文末）

**决策**：

- **落地走 ADR-0007 的 submod 管线**：`mod/canglongweifu_culture` + 生成器
  `canglongweifu/tools/sync_culture_submod.py`。主 mod 的 `common/cultures/` 与
  `history/provinces/` 一行不改
- **做三件事**：① 每文化独立人名/王朝表；② 省份重划（含 0 省文化补省、错配省改回）；
  ③ 增删文化（如把「越」还给浙江南部、单列「辽」）
- **不做文化修正**（`country = { shock_damage / fire_damage / meritocracy }` +
  `province = { local_friendly/hostile_movement_speed }`）。原苍龙 zip 的
  `00_cultures.txt` L190–660 有一整套注释掉的设计表，**不启用**
- **人名表来源**：明代人物按籍贯（《明史》列传 + 地方志），与女真组同一体例（中文名 + 拼音对照）
- **王朝表来源**：现代方言区大姓分布，每文化 12–20 条
- **组边界不动**：`japanese_new` / `india_shendu` / `india_indu` / `india_tianzhu`
  继续留在 `east_asian` 里
- **文化键名与组 id 一律不改**：`culture_group = east_asian` 有 273 处引用（40 个文件），
  单个文化键被引用 23–72 次

**为什么不做修正**：

原苍龙那张表是真实可用的（`shock_damage`/`fire_damage`/`meritocracy`/
`local_friendly_movement_speed`/`local_hostile_movement_speed` 五个键在 vanilla
`common/` 下分别有 17/16/42/23/18 处实际使用），但它在原苍龙里**从未启用过**——
整段是注释。文化级 `country = {}` 作用于**主文化为该文化的国家**（原版 `has_banners`
就是这么用的），±0.2 冲击伤害等于给一整个文化圈的国家加两成战斗力，量级远超本轮要解决的问题。
本轮目标是「让玩家看得出这是粤人、那是闽人」，不是调平衡。修正若要做，属另案。

**Considered Options**：

- **照抄原苍龙修正表**：闽/客/江/蜀 四个完全同值，燕/楚 同值，梁/齐 同值——15 个文化只有
  7 种手感，照抄等于没做；且会把平衡改动混进内容改动里，出问题分不清是哪一类
- **只做名单、不动省份**：最省事，但秦/夏/滇 三个 0 省文化仍然存在，辽东仍在齐文化手里，
  名单改得再细，地图上还是错的
- **新建 `chinese` 组重排、或按语言系（官话/吴/粤/闽/客/赣/湘/晋/徽）建组**：
  语义最干净，但 `culture_group = east_asian` 的 273 处引用要逐条判断，
  汉化机制（`chinization_mechanic`）、中华帝国决议、八股/宗藩等系统全部依赖这个组 id

**Consequences**：

- 生成器当前只支持 `primary` / `banners` / 三张名单，本轮**不需要**扩 `modifiers` 字段
  （因为不做修正）；新增文化靠 `NEW_LOC` + 组内插入，迁省靠 `PROVINCE_CULTURE`，
  改主文化靠 `COUNTRY_CULTURE`。改显示名沿用 ADR-0010 的先例（`korean` 朝鲜→畿湖）
- `liaodong:0 "辽"` 是主 mod 里的**死键**（本地化有、文化文件无此文化），本轮新建该文化后自动生效
- 旧存档不保证兼容（文化键归属变化）

**已拍板的文化清单**（22 个汉地文化；键名与组 id 一律不改）：

| 键 | 显示名 | 依据 | 省数 |
|---|---|---|---|
| `chihan` | 燕 | 北京官话：顺天府及京东 | 6 |
| `ji` | 冀 | 冀鲁官话：北直隶中南部 | 9 |
| `shandong_culture` | 齐 | 胶辽官话登连片：胶东半岛 | 7 |
| `lu` | 鲁 | 冀鲁官话：山东内陆 | 7 |
| `liaodong` | 辽 | 辽东都司，胶辽官话 | 8 |
| `zhongyuan` | 豫 | 中原官话：河南大部 + 鲁西南 + 皖北 + 苏北 | 25 |
| `jin` | 晋 | 晋语区，含豫北邯新片 | 23 |
| `wu` | 吴 | 北部吴语太湖片 | 13 |
| `yue` | 越 | 南部吴语（瓯江/台州/婺州/处衢片），明温处台金衢五府 | 6 |
| `hui` | 徽 | 徽语区：徽州府、宁国府、严州府 | 3 |
| `gan` | 江 | 赣语（名字不动） | 12 |
| `xiang` | 湘 | 湘语 | 9 |
| `hubei` | 楚 | 西南官话湖广片（名字不动） | 13 |
| `sichuanese` | 蜀 | 西南官话川渝片 | 18 |
| `jianghuai` | 淮 | 江淮官话 | 18 |
| `cantonese` | **粤**（原「越」） | 粤语：广府片 + 邕浔片 + 高阳片 | 13 |
| `hakka` | 客 | 客家话 | 9 |
| `chimin` | 闽 | 闽语闽东/闽北/闽中/莆仙片 | 7 |
| `minnan` | **闽南** | 闽南语：泉漳潮雷琼 | 10 |
| `qin` | 秦 | 关中 + 宁夏 area 中华文化省 | 8 |
| `xibei` | 凉 | 河西/陇右 | 18 |
| `xinan` | 滇 | 西南官话云南片，**仍 0 省**（见下） | 0 |

**改名只动两处**：`cantonese` 越→粤、`zhongyuan` 梁→豫。其余显示名一律不动
（`gan` 保持「江」、`hubei` 保持「楚」、`shandong_culture` 保持「齐」、
`chihan` 保持「燕」）。**`xia_culture` 整个键删掉**——它的 `primary = MN5` 是贵州 tag，
注释却写「元文化」，TG3 主文化改 `qin`（首都 700 西安）。

覆盖已有 localisation key 的做法沿用 ADR-0010 的先例（`korean` 朝鲜→畿湖 就是
这么改的），不再改 ADR-0007。

**依据**：

- **语言学**：汉语十大方言（官话/晋/吴/徽/赣/湘/闽/粤/客/平话）落到 1444 年该有的粒度。
  冀鲁官话 vs 胶辽官话分开（齐/鲁/冀），北京官话与冀鲁官话分开（燕/冀），
  南部吴语四片单列（越），徽语单列（徽），闽语按闽南与其余分开
- **明代府州建置**：辽东都司独立（辽）、关中属西安府凤翔府（秦）、
  宁夏 area 内三个中华文化省随关中（秦）
- **代码**：`culture_group = east_asian` 273 处引用、文化键 23–72 处引用 → 键名与组 id 不动

**Considered Options**：

- **闽语继续拆到闽东/闽南/莆仙/闽北**：莆仙话确实是独立方言，但每个都只有 1–3 省，
  文化粒度比省份粒度还细，玩家感知不到
- **官话再拆到 燕 / 冀鲁 / 胶辽 / 中原 / 江淮 / 西南 / 兰银 / 北京**：
  与已定的齐/鲁/冀/燕/豫/淮/蜀/凉一致，剩下的北京官话只 6 省，单列不如并入燕
- **`india_shendu` / `india_indu` / `india_tianzhu` 合并成一个**（用户第一版拍板）：
  三键分别挂 dravidian / bengali / hindusthani 三个不同语系来源，
  而 `india_shendu` 被 `decisions/NE_sinicized.txt:441` 的汉化决策引用，
  合并要连带改决策文件。**本轮不动**，另开票

**Consequences**：

- 53 个省改文化，明细见 `tools/plan_chinese_culture.py` 与它生成的
  `tools/_culture_plan/chinese_province_culture.csv`（每行带依据）
- 生成器要新增 `CHINESE_GROUP` 表（22 个文化的人名/王朝表）与 53 行
  `PROVINCE_CULTURE`、TG3 一行 `COUNTRY_CULTURE`、`xia_culture` 的删除能力
- `xinan`（滇）仍 0 省但 FW7 一国用它——云南汉地省份当前是 `bai`（白族）文化，
  要么补省要么合表，**待定**
- 543 庄浪（甘肃）与 `DRI/543 - Velanadu.txt`（安得拉）**撞省 ID**，
  且庄浪身上挂着 `krishna_estuary_modifier`（克里希纳河口，印度的永久修正）。
  这是地图重构留下的污染，属地图问题，**不在本轮范围**，另开票
- 旧存档不保证兼容

## 实施记录（2026-10-25 落地）

新增 `tools/apply_chinese_patch.py`（第三步补丁，已注册进
`tools/build_culture_submod.py` 的 `STEPS`，排在 `sync_culture_submod.py`
与 `apply_altai_patch.py` 之后）。**不改对方的脚本**——前者会整份重写
`00_cultures.txt` 并 rmtree `history/provinces`、`history/countries`，
改它必然被覆盖。三步都幂等，可反复重跑。

### 名单设计：「共通为主 + 地域为辅」

三条共通池，全部 37 个 east_asian 文化共用：

| 池 | 条数 | 来源 |
|---|---|---|
| `COMMON_SURNAME` | 8 | 王张李刘陈杨赵黄 |
| `COMMON_MALE` | 30 | 主 mod 现成 267 人池（明代宗室命名用字 + 明代士人名） |
| `COMMON_FEMALE` | 18 | 同上 |

每个汉地文化 = 共通池 + 12 条地域姓 + 12 条地域男名 + 3 条地域女名，
即 dyn 20 / male 42 / female 21。重名是设计而非疏漏——「主要是共通的姓名」。

非汉地文化按用户裁决「参照原文化 + 共通池」：`names_from` 指向主 mod 同名文化，
取它的 dynasty（族属特有部分），男名/女名用共通池。这样汉-越/汉-韩/汉-藏一类
Sinicized 文化名从汉字、姓从本部族。

### 顺带重建的四个组

主 mod 的 `tibetan` / `yi` / `bai` / `miao` / `taiwan` 五个文化的名单已被换成
中华共通池（五者逐字节相同），不符合历史与文化，按原版 EU4 同名文化重建：

- **`tibetan_group`**（ali / phunaka / tibetan / kham / qiang）：男名取自原版
  `tibetan` 的 43 条藏语名（Gendun Drup、Ngawang Namgyal、Kelzang Gyatso…），
  五个文化按 9/9/9/9/7 切片；王朝表补 12 个藏族世家（娘氏/韦氏/噶尔/蔡邦…）
- **`yi`**：原版 6 条彝姓（安/奢/刘/陇赞/冯/璞）扩到 12 条
- **`bai`**：原版 3 条（段/高/孟，大理国王族三姓）扩到 8 条
- **`miao`**：原版 21 条 Hmong 拼写宗族名，逐字保留

### 东夷组（用户 2026-10-26 追加裁决）

**`liuqiu` 组与 `taiwan` 合并为「东夷」组，组 id `dongyi`，不细化，姓名全中文。**

用户对「东夷」的说明：东夷是参与华夏初创的东土部族（殷商据说即东夷），
把台湾与琉球并列于东夷之下，用以表明二者同属中华一系——与 mod 里齐国理念
「东夷古国」（`NE_country_l_english.yml:563`「东夷诸部与古华夏部族共同构建了
中华文明……构成了山东的瑰宝」）是同一个向心用法。

组内两个文化：

| 键 | 显示名 | primary | 王朝表 | 男女名 |
|---|---|---|---|---|
| `chongsheng` | 琉球 | RYU | 琉球士族 13 条（尚/蔡/郑/曾/毛/翁/向/马/具志坚/摩文仁/仲村/平安名/伊波） | 尚氏历代国王与按司 30 条，本就是汉字 |
| `taiwan` | 台湾 | 无 | 明代汉文文献 attested 的社群名 20 条（陈第《东番记》新港/萧垄/麻豆/目加溜道…；大肚/沙辘/岸里/鸡笼/淡水/卑南/太巴塱） | 共通池 |

**取舍记录**：台湾 1444 年岛上无汉人政权，史实上应用南岛语名；但用户要求全中文，
而**明代汉文史料不记台湾住民个人名**，把南岛语音译成汉字等于凭空造名，故男女名
用共通池、只把社群名「译成中文」——这是全中文要求下代价最小的解，代价已明记。

`chongsheng` 键必须保留：`decisions/CCC.txt` 4 处、`history/countries/RYU - Ryukyu.txt`
的 `primary_culture` 都引用它。`culture = taiwan` 与 `culture_group = liuqiu` 均 **0 处引用**，
组 id 可自由改——顺带解掉了 `liuqiu` 这个本地化键同时被「组」和「汉-琉球文化」
抢用（原显示「琉」一仆二主）的问题。

四省 738 赤崁 / 2154 淡水 / 2155 大肚 / 5320 奇莱 原为 `polynesian`（地图错误），
全部归 `taiwan`；澎湖 5203 归 `minnan`。上一轮拆出的 siraya / ketagalan / taokas /
amis 四个南岛键按「不细化」删除。

### 校验结果

- `east_asian` 32 → **37** 文化；`evenks` 10→6、`korean_g` 1→6 均为另两单的成果，
  未受影响
- 新增组 2 个（`siberian` 来自阿尔泰单、`dongyi` 本轮），`liuqiu` 换成 `dongyi`，
  **无组意外消失**
- `dongyi` 组 2 个文化（chongsheng + taiwan），姓名**零拉丁字符**（脚本校验）
- 花括号 1853/1853 平衡；`--check` 通过；连跑三次结果一致（幂等）
- 省覆盖 56 个 / 国覆盖 1 个 / 本地化 40 条
- 文件 1,830,500 → 1,517,276 字符（1343 人大表已拆除）
