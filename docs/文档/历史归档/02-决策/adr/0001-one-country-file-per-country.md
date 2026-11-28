# 一国一文件：人名表补进作者既有壳，不另建并行文件

苍龙未缚的国家数据遵循「一国一文件」：`common/countries/` 下每个国家只应有一个文件，由 `common/country_tags/*.txt` 的 tag 声明指名。遇到 `ZZ_Region_*` 这类只有 `graphical_culture` + `color` 两行的半成品壳时，正确做法是把缺的人名表补进那个壳，而不是新建 `<TAG>.txt` 再把声明改指过去——后者会让作者的壳沦为无人引用的死数据，还得另配一套颜色。

**Status**: accepted

**Considered Options**:

- 另建 `<TAG>.txt` 并改声明（`2c497d9b` 实际采用）：能消掉 `countrydatabase` 的 60×3 报错，但作者的 60 个颜色变成死数据，需自配替代色
- 补进作者既有壳，声明保持原样：一国一文件，颜色与兵模文化沿用作者原值，无死数据

**Consequences**:

`2c497d9b` 的提交说明称「`ZZ_Region_*.txt` 这 60 个文件 mod 里一个都不存在（ls 计数 0）」，此陈述失实——那些文件当时已存在（60 个，10-20 12:23，各两行 `graphical_culture` + `color`），同次排查中自己也打出过 `ls | grep -c "^ZZ_Region_"` → 60。真实缺口是壳里没有人名表，不是文件不存在。该笔历史不改写，由本 ADR 与后续 commit 更正记录。

另：`add_core = ---` 在原版与本 mod 均无先例，清核心用标准的 `remove_core = <TAG>`。
