# 女真文化组：evenks 就地改女真，西伯利亚民族另立一组，manchu 在 1444 不给省份

原 `evenks` 组（本地化早已叫「女真」）里混着雅库特、尤卡吉尔、布里亚特、尼夫赫、鄂温克、通古斯——六个与女真无亲缘关系的民族。而真正的女真三分（`jianzhou` / `haixi` / `donghai`）是三个**除键名外逐字节相同**的空壳副本，`jianzhou` 与 `donghai` 一个省份都没有，`haixi` 只有 1 个。

**Status**: accepted

**决策**：

- **`evenks` 组就地改成女真组**，成员 6 个：`manchu` / `jianzhou` / `haixi` / `donghai` / `sibe`（新增）/ `hezhen`（新增）。
  **组 id 不改**，因为本地化 `evenks:0 "女真"` 本来就是这个组名，且 `culture_group = evenks` 有 8 处引用（ManchuDecisions ×4、estates ×2、on_actions ×2、government_reforms ×1）
- **新建 `siberian` 组**（本地化「西伯利亚」），收 `evenk` / `yakut` / `yukagyr` / `buryat` / `tungus` / `nivkh`，六个块从主 mod **原样搬过去**，人名表一个人名都不改；组级 `dynasty_names`（霍林特/塔班古特/达斡尔/科尔沁，是布里亚特—蒙古系的表）一起搬走
- **组级 `graphical_culture` 由 `inuitgfx` 改为 `asiangfx`**（原值让女真骑兵用因纽特兵模）
- **`manchu` 在 1444 不给任何省份**。「满洲」是天聪九年（1635）皇太极废「诸申」后才定的族称；1444 年只有建州 / 海西 / 野人东海三分。成立满洲的决议（`ManchuDecisions.txt:101-105`）会把整个女真组转成 `manchu`，所以这个文化由决议产生，不在开局地图上
- **48 个省份改文化**：`jianzhou` 15、`haixi` 8、`donghai` 20、`hezhen` 4、`sibe` 1（明细见生成器 `PROVINCE_CULTURE`）
- 修掉三个文化 `primary` 全是 `MJZ` 的错误：`jianzhou`→`MJZ`、`haixi`→`MHX`、`donghai`→`NHX`、`manchu`→`MCH`

**依据**：

- **史实**：明代女真分建州、海西、野人（东海）三部。建州八部 = 满洲五部（苏克素护河/浑河/完颜/董鄂/哲陈）+ 长白山三部（讷殷/珠舍里/鸭绿江）；海西 = 扈伦四部（叶赫/哈达/乌拉/辉发）；野人 = 渥集/瓦尔喀/库尔喀。`manchu` 作为**部名**（满洲部）1444 年已存在，作为**民族名**要到 1635 年
- **语言学**：满-通古斯语族二分，南支（满语支）= 满语 / 锡伯语 / 赫哲语，北支 = 鄂温克语 / 鄂伦春语。**尼夫赫语是孤立语言**，与通古斯无亲缘。所以 `sibe` / `hezhen` 进女真组有语言依据，`evenk` / `tungus` / `nivkh` 不该进
- **代码**：`ManchuDecisions.txt:346` 是 `every_province { limit = { culture_group = evenks } change_culture = manchu_new }`——拆组前，成立满洲/清会把雅库特、尤卡吉尔、布里亚特、尼夫赫的省份一并改成「满」文化

**Considered Options**：

- **新建 `jurchen` 组、`evenks` 只留西伯利亚民族**：语义最直白，但 `evenks` 的本地化必须从「女真」改成「西伯利亚」（否则两个组同名），且 8 处 `culture_group = evenks` 要逐条判断改不改。改动面大、回归风险高，收益只是 id 好看
- **保留 `manchu` 的 5 省核心**（赫图阿拉/建州/浑河/苏完/呼兰哈达）：能避免 `provinces_to_highlight` 里 `culture = manchu` 条件恒假，但那一处只影响高亮，真正的门槛是 `allow` 里的 `culture_group = evenks`（20 省），不受影响；而留省会让 1444 地图上出现「满洲」这个 1635 年才有的认同
- **`buryat` 移入 `altaic` 组**：布里亚特是蒙古语族，挂在「女真」名下是明确的史实错误。但它移进 `altaic` 会改变 `culture_group = altaic` 的判定（该组被 67 处引用），且与「本次只做女真」的范围不符，暂留在 `siberian`
- **新增 `udege`（乌德盖/恰喀拉）**：语言学上独立，但 1444 年的族群独立性不如锡伯、赫哲明确，加了会让文化粒度比省份粒度还细
- **辽东 4 省（沈阳/定辽/铁岭/辽河套）与朝鲜 3 省（咸兴/六镇/镜城）单列 `liaodong` / `korean`**：史实上更准（前三省是明辽东都司汉地、咸兴是朝鲜咸兴府），但用户明确要求这 7 省按女真文化主导处理，最终归 `jianzhou`（沈阳、定辽）、`haixi`（铁岭、辽河套）、`donghai`（咸兴、六镇、镜城）

**Consequences**：

- `culture_group = evenks` 的 8 处引用**一个字不用改**，语义自动变正确：成立满洲只转女真省份，不再把西伯利亚转成「满」文化
- `manchu` 文化开局 0 省、`manchu_new` 0 省。5 个国家的主文化仍是 `manchu`（DNE 胡里改 / HEZ 黑水 / HRH 虎尔哈 / MCH / NYN 温火卫），它们的省份现在是 `jianzhou` / `donghai` / `hezhen` —— **国家主文化与省份文化不一致，尚未处理**（见票据 05）
- `sibe` 的 `primary` 指向 `SSB`（锡伯 tag）、但 SSB 自己的 `primary_culture` 仍是 `manchu`；`hezhen` 无对应 tag，`primary` 留空
- `nivkh` 从 5 省减到 3 省（4214 乌尔奇、5125 格楞划给 `hezhen`）
- 全部改动落在 submod `mod/canglongweifu_culture/`，主 mod 的 `common/cultures/` 与 `history/provinces/` 一行不改；主 mod 文化文件一旦变化，submod 那份就是旧数据，须重跑 `canglongweifu/tools/sync_culture_submod.py`（落地方式见 ADR-0007）
- 旧存档不保证兼容（文化键的归属组变了）
