"""Author the unified 6-page vanilla-art Province Overview & MT v3.0 Economy UI."""
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
W, H = 576, 590
OPEN_FLAG = "NE_ec_ledger_open"
OPEN = f"is_city = yes FROM = {{ has_country_flag = {OPEN_FLAG} }}"
READY = "OR = { has_province_flag = NE_ec_inited check_variable = { which = ne_ec_ready value = 1 } }"
NATIVE = "1 = { check_variable = { which = TAU_native_active value = 1 } }"
NATIVE_REFRESH = f"hidden_effect = {{ if = {{ limit = {{ {NATIVE} }} set_province_flag = NE_ec_inited TAU_bridge_ui = yes }} }}"

TABS = (
    ("ov", "总览"),
    ("pop", "人口"),
    ("ind", "产业"),
    ("prp", "产权"),
    ("mkt", "市场"),
    ("trd", "贸财"),
)

MT_CLASSES = (
    ("sf", "农民 SF"),
    ("nm", "游牧 NM"),
    ("re", "市民 RE"),
    ("bg", "商民 BG"),
    ("no", "贵族 NO"),
    ("cl", "教士 CL"),
)

PROP_CATS = (
    ("agr", "农业", "农田"),
    ("for", "林业", "林业"),
    ("ext", "采矿", "矿盐"),
    ("fish", "渔业", "渔场"),
    ("ind", "工业", "工坊"),
    ("comm", "商业", "商产"),
    ("acad", "学术", "学产"),
)

PROP_OWNERS = (
    ("sf", "农 SF"),
    ("nm", "牧 NM"),
    ("re", "市 RE"),
    ("bg", "商 BG"),
    ("no", "贵 NO"),
    ("cl", "教 CL"),
    ("bu", "国 BU"),
)

INFRA_LIST = (
    ("path", "官道 Pathing"),
    ("harb", "港埠 Harbour"),
    ("amen", "市政 Amenities"),
    ("irri", "水利 Irrigation"),
    ("capi", "行政 Capitol"),
    ("garr", "驻军 Garrison"),
)

# 37 physically traded MT direct goods (IDs 0..36 match `mt_econ/goods.rs`)
GOOD_NAMES = (
    "谷物", "牲畜", "鱼类", "食盐", "羊毛", "棉花", "毛皮", "木材", "煤炭", "热带硬木",
    "铁矿", "铜矿", "布匹", "日用品", "酒类", "茶叶", "咖啡", "蔗糖", "烟草", "纸张",
    "玻璃", "船材", "船舶", "工业品", "军备", "丝绸", "瓷器", "宝石", "象牙", "染料",
    "香料", "丁香", "可可", "焚香", "黄金", "奴隶", "知识",
)

# 16 substitution groups split cleanly into 2 vanilla 8-row tables (Life-8 & IndLux-8).
# Format: (sg_idx, key, label, goods_icon_frame_1based, top3_good_ids, all_member_ids)
SUB_GROUPS_LIFE8 = (
    (0,  "food",   "粮食", 1,  (0, 1, 2),    (0, 1, 2)),
    (1,  "salt",   "食盐", 3,  (3,),         (3,)),
    (2,  "fiber",  "纤维", 5,  (4, 5, 6),    (4, 5, 6)),
    (3,  "fuel",   "燃料", 7,  (7, 8),       (7, 8)),
    (4,  "ccloth", "布革", 4,  (12, 13, 6),  (12, 13, 6)),
    (5,  "drink",  "饮品", 2,  (14, 15, 17), (14, 15, 16, 17, 18)),
    (6,  "timber", "木料", 8,  (7, 9),       (7, 9)),
    (13, "know",   "知识", 15, (36,),        (36,)),
)
SUB_GROUPS_IND8 = (
    (7,  "metal",  "金属", 11, (10, 11),     (10, 11)),
    (8,  "pglass", "纸玻", 18, (19, 20),     (19, 20)),
    (9,  "naval",  "海事", 13, (21, 22),     (21, 22)),
    (12, "indg",   "工品", 14, (23,),        (23,)),
    (10, "luxc",   "奢工", 29, (25, 26, 27), (25, 26, 20, 27, 28, 34, 29)),
    (11, "luxe",   "异奢", 16, (30, 31, 33), (30, 31, 32, 33, 9)),
    (14, "arms",   "军备", 12, (24,),        (24,)),
    (15, "slave",  "奴隶", 9,  (35,),        (35,)),
)

# 42 MT industry specializations (IDs 0..41 match `mt_econ/industry.rs`)
INDUSTRY_NAMES = (
    "谷物农田", "水稻农田", "定居牧场", "游牧牧场", "近海渔场", "制盐工场",
    "林场原木", "热带硬木", "皮毛猎场", "象牙猎场", "煤矿开采", "铁矿开采",
    "铜矿开采", "金矿开采", "宝石开采", "葡萄酿酒", "茶园种植", "咖啡种植",
    "甘蔗种植", "烟草种植", "可可种植", "香料种植", "丁香种植", "焚香采集",
    "染料种植", "桑蚕养殖", "棉花种植", "船材采办", "奴隶贸易", "乡村手织",
    "日用器皿", "都市纺织", "金属冶锻", "军械工坊", "造船工坊", "造纸作坊",
    "玻璃工坊", "瓷器窑坊", "奢华织造", "都市商贸", "宗教学术", "高等书院",
)

TERRAIN_NAMES = (
    "良田", "草原", "林地", "海岸", "旱地", "丘陵", "稀树草原", "森林", "沼泽",
    "丛林", "高地", "大草原", "海岸荒漠", "山地", "青藏高原", "沙漠", "西伯利亚",
    "喜马拉雅", "冰川",
)
CLIMATE_NAMES = ("温带", "干旱", "热带", "寒带")
PORT_NAMES = ("内陆", "河港", "沿海", "商埠 Lv.1", "商埠 Lv.2", "商埠 Lv.3")
SOL_TIER_NAMES = ("饥馑 (1级)", "窘迫 (2级)", "温饱 (3级)", "宽裕 (4级)", "丰裕 (5级)")

BUTTON_ASSETS = ("tab", "sync", "btn70", "btn74", "btn81", "btn90", "btn106")

ASSETS = {
    "frame": (W, H),
    "close": (30, 34),
    "goods": (22, 22),
    "tab": (86, 30),
    "sync": (100, 28),
    "btn70": (70, 22),
    "btn74": (74, 22),
    "btn81": (81, 28),
    "btn90": (90, 22),
    "btn106": (106, 22),
    "banner": (520, 27),
    "banner_left": (228, 27),
    "banner_right": (282, 27),
    "slot68": (68, 22),
    "slot70": (70, 22),
    "slot74": (74, 22),
    "slot78": (78, 22),
    "slot82": (82, 22),
    "slot86": (86, 22),
    "slot92": (92, 22),
    "slot96": (96, 22),
    "slot112": (112, 22),
    "slot122": (122, 22),
    "slot136": (136, 22),
    "slot146": (146, 22),
    "slot160": (160, 30),
    "slot160h22": (160, 22),
    "slot164": (164, 22),
    "slot170": (170, 22),
    "slot180": (180, 22),
    "slot276": (276, 36),
    "slot392": (392, 22),
}


def value(name, suffix=""):
    return f"[This.{name}.GetValue]{suffix}"


def readout(label, variable, suffix=""):
    return f"{label}　{value(variable, suffix)}"


def hover(title, *lines):
    return "\n".join((f"§Y{title}§!", *lines))


def page_flag(tab):
    return f"NE_ec_ui_tab_{tab}"


def active(tab):
    return f"FROM = {{ has_country_flag = {page_flag(tab)} }}"


def page_when(tab):
    if tab == TABS[0][0]:
        return " ".join(f"NOT = {{ {active(t)} }}" for t, _ in TABS[1:])
    return active(tab)


def selector_flag(group, key):
    return f"NE_ec_ledger_{group}_{key}"


def selection_when(group, key, keys):
    if key == keys[0]:
        return "FROM = { " + " ".join(
            f"NOT = {{ has_country_flag = {selector_flag(group, k)} }}" for k in keys[1:]
        ) + " }"
    return f"FROM = {{ has_country_flag = {selector_flag(group, key)} }}"


def select_effect(group, key, keys):
    clears = [f"clr_country_flag = {selector_flag(group, k)}" for k in keys[1:] if k != key]
    if key != keys[0]:
        clears.append(f"set_country_flag = {selector_flag(group, key)}")
    return "FROM = { " + " ".join(clears) + " }"


class Ledger:
    def __init__(self):
        self.layout = []
        self.pages = {}
        self.custom = [f"custom_window = {{ name = NE_ec_panel potential = {{ {OPEN} }} }}"]
        self.loc = {}
        self.names = set()
        self.page = None

    def begin(self, page):
        self.page = page
        self.pages[page] = []
        self.custom.append(
            f"custom_window = {{ name = NE_ec_page_{page} potential = {{ {READY} {page_when(page)} }} }}"
        )

    def name(self, key):
        name = f"NE_ec_{key}"
        if name in self.names:
            raise ValueError(f"Duplicate control: {name}")
        self.names.add(name)
        return name

    def render_item(self, kind, name, x, y, width, height, properties, condition, definition):
        if not (0 <= x and 0 <= y and x + width <= W and y + height <= H):
            raise ValueError(f"Outside the ledger: {name} at {(x, y, width, height)}")
        scripted = bool(self.page or condition or definition)
        target = self.pages[self.page] if self.page else self.layout
        target.append(
            f'\t{kind} = {{ name = "{name}" position = {{ x = {x} y = {y} }} '
            f'{properties} orientation = "UPPER_LEFT"' + (" scripted = yes" if scripted else "") + " }"
        )
        if scripted:
            custom_kind = {
                "iconType": "custom_icon",
                "instantTextBoxType": "custom_text_box",
                "guiButtonType": "custom_button",
            }[kind]
            self.custom.append(f"{custom_kind} = {{ name = {name} potential = {{ {condition} }} {definition}}}")

    def icon(self, key, asset, x, y, condition="", frame=None, transparent=True):
        name = self.name(key)
        width, height = ASSETS[asset]
        props = f'spriteType = "GFX_CWUI_{asset}" alwaystransparent = {"yes" if transparent else "no"}'
        if frame:
            props += f" frame = {frame}"
        definition = f"frame = {{ number = {frame} trigger = {{ }} }} " if frame else ""
        self.render_item("iconType", name, x, y, width, height, props, condition, definition)

    def text(
        self,
        key,
        text,
        x,
        y,
        width,
        *,
        height=22,
        align="left",
        font="vic_18",
        condition="",
        tip="",
        ext_tip="",
    ):
        name = self.name(key)
        self.loc[name] = text
        definition = ""
        has_tip = bool(tip or ext_tip)
        if ext_tip:
            definition = f"tooltip = {ext_tip} "
        elif tip:
            self.loc[f"{name}_tt"] = tip
            definition = f"tooltip = {name}_tt "
        scripted = bool(self.page or condition or definition)
        gui_text = "" if (scripted and "[" in text) else name
        self.render_item(
            "instantTextBoxType",
            name,
            x,
            y,
            width,
            height,
            f'textureFile = "" font = "{font}" text = "{gui_text}" borderSize = {{ x = 2 y = 2 }} '
            f"maxWidth = {width} maxHeight = {height} format = {align} fixedsize = yes"
            + ("" if has_tip else " alwaystransparent = yes"),
            condition,
            definition,
        )

    def button(self, key, title, asset, x, y, effect, *, selected="", tip="", condition="", trigger=""):
        name = self.name(key)
        width, height = ASSETS[asset]
        self.loc[f"{name}_tt"] = tip or title
        definition = f"trigger = {{ {trigger} }} effect = {{ {effect} }} tooltip = {name}_tt "
        if selected:
            definition += f"frame = {{ number = 2 trigger = {{ {selected} }} }} frame = {{ number = 1 trigger = {{ }} }} "
        properties = f'quadTextureSprite = "GFX_CWUI_{asset}" buttonFont = "vic_18"'
        if title:
            self.loc[name] = title
            properties += f' buttonText = "{name}"'
        self.render_item("guiButtonType", name, x, y, width, height, properties, condition, definition)

    def slot(
        self,
        key,
        text,
        x,
        y,
        asset="slot92",
        *,
        condition="",
        tip="",
        ext_tip="",
        center=False,
        font=None,
    ):
        width, height = ASSETS[asset]
        self.icon(f"{key}_well", asset, x, y, condition)
        use_font = font or ("vic_22" if height == 30 else ("Main_14" if height >= 34 else "vic_18"))
        dy = 4 if height == 30 else (3 if height >= 34 else 1)
        self.text(
            key,
            text,
            x + 4,
            y + dy,
            width - 8,
            height=height - 2,
            align="centre" if center else "right",
            font=use_font,
            condition=condition,
            tip=tip,
            ext_tip=ext_tip,
        )

    def metric(self, key, title, number, x, *, note="", condition="", tip="", ext_tip="", font="vic_22"):
        self.text(f"{key}_label", title, x, 134, 160, height=18, align="centre", font="Main_14", condition=condition)
        self.slot(key, number, x, 155, "slot160", condition=condition, center=True, tip=tip, ext_tip=ext_tip, font=font)
        if note:
            self.text(f"{key}_note", note, x, 187, 160, height=16, align="centre", font="Main_14", condition=condition)

    def banner(self, key, title, x, y, asset="banner", *, condition="", tip=""):
        width, _ = ASSETS[asset]
        self.icon(f"{key}_ribbon", asset, x, y, condition)
        self.text(key, title, x + 14, y + 4, width - 28, height=20, condition=condition, tip=tip)

    def headers(self, labels, xs, y, width=92, *, prefix=None, condition=""):
        tag = prefix or self.page
        for i, (label, x) in enumerate(zip(labels, xs, strict=True)):
            self.text(f"{tag}_col_{i}", label, x, y, width, height=18, align="right", font="Main_14", condition=condition)

    def shell(self, domains):
        # Opaque EU4 vanilla frame plate (swallows clicks)
        self.icon("frame", "frame", 0, 0, transparent=False)
        self.text("title", "苍龙省政经济总览", 29, 31, 256, height=18, font="Main_14")
        self.text("province", "[This.GetName]", 29, 49, 268, height=28, font="vic_22", tip="当前选中的省份")
        self.text(
            "domain",
            "[This.GetTradeNodeName]",
            298,
            53,
            229,
            height=22,
            align="right",
            tip=hover("贸易域与扇区", "本省所属贸易域。市场出清与跨区套利在同国同域扇区上完成。"),
        )
        self.button(
            "close",
            "",
            "close",
            532,
            8,
            f"hidden_effect = {{ FROM = {{ clr_country_flag = {OPEN_FLAG} }} owner = {{ remove_country_modifier = NE_panel_open }} }}",
            tip="关闭总览面板",
        )
        for i, (tab, label) in enumerate(TABS):
            others = tuple(page_flag(t) for t, _ in TABS[1:] if t != tab)
            country_changes = " ".join(f"clr_country_flag = {n}" for n in others)
            if tab != TABS[0][0]:
                country_changes += f" set_country_flag = {page_flag(tab)}"
            self.button(
                f"tab_{tab}",
                label,
                "tab",
                25 + i * 88,
                91,
                f"FROM = {{ {country_changes} }} {NATIVE_REFRESH}",
                selected=page_when(tab),
            )

        calc = []
        for anchor, group in domains:
            calc.append(
                f"if = {{ limit = {{ province_group = {group} }} "
                f"if = {{ limit = {{ province_id = {anchor} }} NE_ec_display_own = yes }} "
                f"else = {{ {anchor} = {{ PREV = {{ NE_ec_display_one = yes }} }} }} "
                "set_province_flag = NE_ec_inited }"
            )
        # Native MT engine covers all 3,580 habitable provinces directly; pure-script fallback checks domains.
        supported = "OR = { " + NATIVE + " " + " ".join(f"province_group = {group}" for _, group in domains) + " }"
        self.button(
            "calc",
            "立即同步",
            "sync",
            446,
            549,
            f"hidden_effect = {{ if = {{ limit = {{ {NATIVE} }} set_province_flag = NE_ec_inited TAU_bridge_ui = yes }} "
            f"else = {{ {' '.join(calc)} }} }}",
            tip=hover(
                "手动同步本省读数",
                "原生引擎开启时切省与换页已自动按需投影全部 6 页数据；",
                "此按钮仅作兜底手动刷新。",
            ),
            condition=supported,
        )
        self.text(
            "waiting",
            "当前省尚未取数，请点击「立即同步」。",
            47,
            162,
            482,
            align="centre",
            condition=f"{supported} NOT = {{ {READY} }}",
        )
        self.text(
            "unsupported",
            "当前省不在经济系统覆盖范围内。",
            47,
            162,
            482,
            align="centre",
            condition=f"NOT = {{ {supported} }}",
        )
        self.text(
            "impact",
            "实效回写：税 +[This.NE_ec_imp_tax.GetValue]   贸 +[This.NE_ec_imp_trade.GetValue]"
            "   温饱 [This.NE_mt_avg_lifec.GetValue]%   叛乱 [This.NE_ec_imp_unrest.GetValue]",
            32,
            524,
            512,
            height=20,
            font="Main_14",
            tip=hover(
                "本省 EU4 实效回写（Rust MT 内核）",
                readout("8位税基回写（tax_income/年）", "NE_ec_imp_tax"),
                readout("6位贸易回写（trade_value）", "NE_ec_imp_trade"),
                readout("人口加权生活满足 FillLifeC", "NE_mt_avg_lifec", "%"),
                readout("民生动乱修正（点）", "NE_ec_imp_unrest"),
            ),
        )

    # -------------------------------------------------------- Page 1: Overview (总览)
    def overview(self):
        self.begin("ov")
        self.metric(
            "ov_prox",
            "统治基础（接近度）",
            "[This.local_proximity_value_text]",
            32,
            note="效率 [This.local_alt_change_modifier_value_text]｜阻力 [This.local_alt_change_value_text]",
            ext_tip="local_proximity_tooltip",
        )
        self.metric(
            "ov_cap",
            "发展承载与压力",
            "[This.local_dev_capacity_value_text]",
            205,
            note="压力：[This.local_diff_value_text]",
            ext_tip="local_dev_capacity_tooltip",
        )
        self.metric(
            "ov_pop",
            "本省人口 · 连续基建",
            f"{value('population', 'k')}",
            378,
            note=f"年变 {value('NE_ec_dpop_total', 'k')}｜基建 {value('NE_ec_infra_lvl')}",
            tip=hover(
                "人口与连续基建总览",
                readout("独立总人口（千人）", "population", "k"),
                readout("本年人口净变化", "NE_ec_dpop_total", "k"),
                readout("6类连续基建总规模", "NE_ec_infra_lvl"),
                readout("省粮仓储备", "NE_mt_granary_m", " 月"),
            ),
        )

        self.banner("ov_dev_head", "发展度 ↔ 可工作职位映射（人口与发展度脱钩）", 28, 214)
        xs = (196, 286, 376, 462)
        self.headers(("EU4发展度", "平滑目标", "岗位规模", "开工率"), xs, 244, 82, prefix="ov_dev")
        dev_rows = (
            ("tax", "税收 → 农业岗位", "EU4 基础税与农村可工作岗位双向相对锚定，不直接折算人口。"),
            ("prod", "生产 → 手工岗位", "EU4 基础生产与城市工商业/学术岗位双向相对锚定。"),
            ("mp", "人力 → 军事岗位", "EU4 基础人力与经济驻军岗位（Garrison）双向锚定，严限经济闭环。"),
        )
        for i, (key, title, desc) in enumerate(dev_rows):
            y = 266 + i * 28
            dtip = hover(
                title,
                desc,
                readout("当前 EU4 发展度", f"NE_mt_dev_cur_{i}"),
                readout("9:1 年度平滑目标", f"NE_mt_dev_exp_{i}"),
                readout("岗位总规模", f"NE_mt_job_sz_{i}"),
                readout("当前开工率", f"NE_mt_job_fill_{i}", "%"),
            )
            self.text(f"ov_dev_{key}_lbl", title, 36, y + 1, 154, height=20, tip=dtip)
            self.slot(f"ov_dev_{key}_cur", value(f"NE_mt_dev_cur_{i}"), xs[0], y, "slot82", center=True, tip=dtip)
            self.slot(f"ov_dev_{key}_exp", value(f"NE_mt_dev_exp_{i}"), xs[1], y, "slot82", center=True, tip=dtip)
            self.slot(f"ov_dev_{key}_sz", value(f"NE_mt_job_sz_{i}"), xs[2], y, "slot82", tip=dtip)
            self.slot(f"ov_dev_{key}_fill", value(f"NE_mt_job_fill_{i}", "%"), xs[3], y, "slot82", tip=dtip)

        self.banner("ov_pop_head", "六阶级独立人口速览", 28, 358)
        for i, (ckey, clabel) in enumerate(MT_CLASSES):
            col, row = i % 3, i // 3
            x = 32 + col * 174
            y = 392 + row * 30
            ptip = hover(
                clabel,
                readout("独立人口", f"NE_mt_pop_{ckey}", "k"),
                readout("生存满足 FillLifeC", f"NE_mt_lifec_{ckey}", "%"),
                readout("本年净变化", f"NE_mt_dpop_{ckey}", "k"),
                "切换至「人口」页查看五层消费满足与劳动力市场明细。",
            )
            self.text(f"ov_p_{ckey}_lbl", clabel, x, y + 1, 66, height=20, font="Main_14")
            self.slot(f"ov_p_{ckey}_val", value(f"NE_mt_pop_{ckey}", "k"), x + 68, y, "slot96", tip=ptip)

        self.banner("ov_geo_head", "地理禀赋与省粮仓", 28, 456)
        geo_text = "[This.NE_mt_geo_terr_text] · [This.NE_mt_geo_clim_text] · [This.NE_mt_geo_port_text][This.NE_mt_geo_coal_text]"
        self.slot(
            "ov_geo_val",
            geo_text,
            32,
            489,
            "slot392",
            center=True,
            font="Main_14",
            tip=hover("静态地理禀赋真源", "驱动农林牧渔矿资源上限、季节曲线、寒地毛皮效用与跨区通商跳数。"),
        )
        self.slot(
            "ov_granary_val",
            f"粮仓 {value('NE_mt_granary_m', '月')}",
            432,
            489,
            "slot112",
            center=True,
            font="Main_14",
            tip=hover("省粮仓储备（farm_reserve）", "丰收月存入 60% 超额口粮，冬春淡季自动释放以平抑自消费饥荒。"),
        )
        self.footer("总览 · 融合原省份详览（接近度/承载/压力）与发展度岗位映射")

    # -------------------------------------------------------- Page 2: Population (人口)
    def population(self):
        self.begin("pop")
        flow_tip = hover(
            "本年人口变化拆分",
            readout("总人口", "population", "k"),
            readout("自然增长（出生−死亡）", "NE_ec_nat_total", "k"),
            readout("本年净迁移", "NE_ec_mig_total", "k"),
            readout("本年净变化合计", "NE_ec_dpop_total", "k"),
        )
        self.metric(
            "pop_total",
            "本省人口（六阶级）",
            value("population", "k"),
            32,
            note=f"年变 {value('NE_ec_dpop_total', 'k')}（自 {value('NE_ec_nat_total')} / 迁 {value('NE_ec_mig_total')}）",
            tip=flow_tip,
        )
        self.metric(
            "pop_lifec",
            "生活满足 FillLifeC",
            value("NE_mt_avg_lifec", "%"),
            205,
            note="温饱：[This.NE_mt_sol_tier_text]",
            tip=hover(
                "人口加权基本生活满足率",
                "中性增长点 = 85%（低于 85% 进入饥荒减员，高于 85% 促进人口自然增长）。",
                readout("民生动乱修正", "NE_ec_imp_unrest"),
            ),
        )
        self.metric(
            "pop_amen",
            "城市承载 Amenities",
            f"{value('NE_mt_amen_re')}/{value('NE_mt_amen_cap')}k",
            378,
            note="市民 RE ／ 市政上限",
            font="vic_18",
            tip=hover(
                "市政设施城市容量（Amenities）",
                readout("当前市民 RE", "NE_mt_amen_re", "k"),
                readout("市政承载上限", "NE_mt_amen_cap", "k"),
                "市民超过承载上限时触发拥挤死亡率惩罚（最高 3×）。",
            ),
        )

        self.banner("pop_head", "六阶级独立人口（点击任一阶层查看五层消费与就业明细）", 28, 212)
        xs = (148, 250, 352, 454)
        self.headers(("人口(k)", "温饱%", "年变化", "财富"), xs, 240, 92, prefix="pop")
        ckeys = tuple(c for c, _ in MT_CLASSES)
        for i, (ckey, clabel) in enumerate(MT_CLASSES):
            y = 260 + i * 25
            cond = selection_when("pop", ckey, ckeys)
            extra_lt = (readout("衍生学者 LT 人口", "NE_mt_pop_lt", "k"), readout("学者工资", "NE_mt_wage_lt")) if ckey == "re" else ()
            ctip = hover(
                clabel,
                readout("人口", f"NE_mt_pop_{ckey}", "k"),
                readout("生存满足 FillLifeC", f"NE_mt_lifec_{ckey}", "%"),
                readout("年收入", f"NE_mt_inc_{ckey}"),
                readout("年化消费支出", f"NE_mt_spent_{ckey}"),
                *extra_lt,
            )
            self.button(
                f"pop_{ckey}_pick",
                clabel,
                "btn106",
                32,
                y,
                select_effect("pop", ckey, ckeys),
                selected=cond,
                tip=ctip,
            )
            vals = (
                value(f"NE_mt_pop_{ckey}", "k"),
                value(f"NE_mt_lifec_{ckey}", "%"),
                value(f"NE_mt_dpop_{ckey}", "k"),
                value(f"NE_mt_w_{ckey}"),
            )
            for j, (x, txt) in enumerate(zip(xs, vals, strict=True)):
                self.slot(f"pop_{ckey}_c{j}", txt, x, y, "slot92", tip=ctip)

            self.banner(f"pop_{ckey}_det", f"{clabel}明细 · 五层消费满足与劳动力市场", 28, 414, condition=cond)
            row1 = (
                ("food", "食品", value(f"NE_mt_food_{ckey}", "%"), hover("食品满足率", "谷物/牲畜/鱼类替代组满足率。", readout("知识满足", f"NE_mt_know_{ckey}", "%"))),
                ("life", "生存", value(f"NE_mt_lifec_{ckey}", "%"), hover("基本生存满足 FillLifeC", "决定年出生率与死亡率的核心指标。", readout("知识满足", f"NE_mt_know_{ckey}", "%"))),
                ("comf", "舒适", value(f"NE_mt_comf_{ckey}", "%"), hover("舒适层满足率", "布革、饮品、燃料、木料等舒适商品满足率。")),
                ("lux",  "奢侈", value(f"NE_mt_lux_{ckey}", "%"),  hover("奢侈层满足率", "丝绸、瓷器、宝石、香料等奢侈商品满足率。")),
            )
            for j, (rk, rlbl, rval, rtip) in enumerate(row1):
                rx = 32 + j * 130
                self.text(f"pop_{ckey}_{rk}_l", rlbl, rx, 448, 44, height=20, font="Main_14", condition=cond)
                self.slot(f"pop_{ckey}_{rk}_v", rval, rx + 44, 447, "slot78", center=True, condition=cond, tip=rtip)

            row2 = (
                ("wage", "工资", value(f"NE_mt_wage_{ckey}"), hover("均衡工资", "非对称工资公式：劳动力过剩按 r² 下行，上限 5×。")),
                ("emp",  "就业", value(f"NE_mt_emp_{ckey}", "%"), hover("就业率 Prod_Fill", "本阶层劳动力供给与岗位需求匹配后的实开工率。")),
                ("bd",   "生死", f"{value(f'NE_mt_br_{ckey}')}/{value(f'NE_mt_dr_{ckey}')}", hover("年出生 / 年死亡率（%）", readout("年出生率", f"NE_mt_br_{ckey}", "%"), readout("年死亡率", f"NE_mt_dr_{ckey}", "%"))),
                ("mig",  "迁移", value(f"NE_mt_mig_{ckey}", "k"), hover("本年逆工资净迁移", "仅农民/游牧/市民参与跨省逆工资迁移，精英不迁移。")),
            )
            for j, (rk, rlbl, rval, rtip) in enumerate(row2):
                rx = 32 + j * 130
                self.text(f"pop_{ckey}_{rk}_l", rlbl, rx, 477, 44, height=20, font="Main_14", condition=cond)
                self.slot(
                    f"pop_{ckey}_{rk}_v",
                    rval,
                    rx + 44,
                    476,
                    "slot78",
                    center=True,
                    font="Main_14" if rk == "bd" else "vic_18",
                    condition=cond,
                    tip=rtip,
                )
            cap = (
                f"知识满足 {value(f'NE_mt_know_{ckey}', '%')}  ｜  年收入 {value(f'NE_mt_inc_{ckey}')}  ｜  年支出 {value(f'NE_mt_spent_{ckey}')}"
                + (f"  ｜  学者LT {value('NE_mt_pop_lt', 'k')}" if ckey == "re" else "")
            )
            self.text(f"pop_{ckey}_cap", cap, 32, 502, 512, height=18, align="centre", font="Main_14", condition=cond)

        self.footer("人口 · 六阶级独立人口、五层消费满足与劳动力市场")

    # -------------------------------------------------------- Page 3: Industry (产业)
    def industry(self):
        self.begin("ind")
        self.metric(
            "ind_jobs",
            "本省岗位规模",
            value("NE_ec_jobs"),
            32,
            note="农+工+军 · 锚定发展度",
            tip=hover("本省总岗位规模", readout("农村岗位", "NE_mt_job_sz_0"), readout("城市岗位", "NE_mt_job_sz_1"), readout("驻军岗位", "NE_mt_job_sz_2")),
        )
        self.metric(
            "ind_emp",
            "综合开工率",
            value("NE_ec_dsp_emp", "%"),
            205,
            note="劳动力 × 50/50 投入缓冲",
            tip=hover("综合开工率", "全部行业槽与驻军岗位按规模加权的实际开工比例。"),
        )
        self.metric(
            "ind_rev",
            "本年总产值",
            value("NE_mt_ind_rev"),
            378,
            note=f"7 大产业｜矿储 {value('NE_mt_mine_pct', '%')}",
            tip=hover("年度总产值（MT 币）", "16 个行业槽年度产值之和（含金矿 85% 铸币）。", readout("矿藏剩余比例", "NE_mt_mine_pct", "%")),
        )

        self.banner("ind_left_h", "七大产业 · 规模与年产值", 28, 214, "banner_left")
        cat_keys = tuple(c for c, _, _ in PROP_CATS)
        for i, (ckey, clabel, _) in enumerate(PROP_CATS):
            y = 247 + i * 27
            cond = selection_when("ind", ckey, cat_keys)
            ctip = hover(
                f"{clabel}产业",
                readout("总规模", f"NE_mt_cat_sz_{ckey}"),
                readout("实开工率", f"NE_mt_cat_open_{ckey}", "%"),
                readout("年产值", f"NE_mt_cat_rev_{ckey}"),
                readout("年净利润", f"NE_mt_cat_prof_{ckey}"),
                readout("平均熟练度 Soph", f"NE_mt_cat_soph_{ckey}"),
            )
            self.button(
                f"ind_{ckey}_pick",
                clabel,
                "btn74",
                30,
                y,
                select_effect("ind", ckey, cat_keys),
                selected=cond,
                tip=ctip,
            )
            self.slot(f"ind_{ckey}_sz", value(f"NE_mt_cat_sz_{ckey}"), 108, y, "slot68", tip=ctip)
            self.slot(f"ind_{ckey}_rev", value(f"NE_mt_cat_rev_{ckey}"), 180, y, "slot74", tip=ctip)

            self.banner(f"ind_{ckey}_rh", f"{clabel}明细 · 42 特化槽位", 266, 214, "banner_right", condition=cond)
            det = (
                ("open", "实开工率", value(f"NE_mt_cat_open_{ckey}", "%")),
                ("soph", "熟练度",   value(f"NE_mt_cat_soph_{ckey}")),
                ("prof", "年净利润", value(f"NE_mt_cat_prof_{ckey}")),
                ("mgn",  "利润率",   value(f"NE_mt_cat_mgn_{ckey}", "%")),
            )
            for j, (dk, dlbl, dval) in enumerate(det):
                col, row = j % 2, j // 2
                dx = 270 + col * 140
                dy = 248 + row * 28
                self.text(f"ind_{ckey}_{dk}_l", dlbl, dx, dy + 1, 62, height=20, font="Main_14", condition=cond)
                self.slot(f"ind_{ckey}_{dk}_v", dval, dx + 64, dy, "slot70", center=True, condition=cond, tip=ctip)

            self.text(
                f"ind_{ckey}_sl_lbl",
                f"主力特化槽位（投入满足 {value(f'NE_mt_cat_infill_{ckey}', '%')}）：",
                270,
                308,
                276,
                height=18,
                font="Main_14",
                condition=cond,
            )
            slots_txt = (
                f"① [This.NE_mt_cat_s1_{ckey}] ({value(f'NE_mt_cat_s1sz_{ckey}')})\n"
                f"② [This.NE_mt_cat_s2_{ckey}] ({value(f'NE_mt_cat_s2sz_{ckey}')})"
            )
            self.slot(
                f"ind_{ckey}_sl_val",
                slots_txt,
                270,
                328,
                "slot276",
                center=True,
                font="Main_14",
                condition=cond,
                tip=hover(f"{clabel}主力活跃槽位", "自动按本省该产业规模排序列出前 2 位特化行业。"),
            )

        self.banner("ind_fac_h", "本省年度要素分配", 266, 372, "banner_right")
        factors = (
            ("wage",  "劳动工资", "NE_mt_fac_wage",  "NE_mt_fac_wage_p",  "支付给各阶层劳动力的年度工资总额。"),
            ("div",   "产权分红", "NE_mt_fac_div",   "NE_mt_fac_div_p",   "扣除工资/维护/税负后按 7 方产权分配的净利润。"),
            ("maint", "原料维护", "NE_mt_fac_maint", "NE_mt_fac_maint_p", "行业原料投入与产权年度实物维护支出。"),
            ("tax",   "实收税额", "NE_mt_fac_tax",   "NE_mt_fac_tax_p",   "本省年度净入国库税额（已扣行政损耗与阶层截留）。"),
        )
        for i, (fk, flbl, fval, fpct, fdesc) in enumerate(factors):
            y = 405 + i * 26
            ftip = hover(flbl, fdesc, readout("年度金额", fval), readout("占产值比", fpct, "%"))
            self.text(f"ind_fac_{fk}_l", flbl, 274, y + 1, 84, height=20, font="Main_14", tip=ftip)
            self.slot(f"ind_fac_{fk}_v", f"{value(fval)} ({value(fpct, '%')})", 364, y, "slot180", tip=ftip)

        self.text(
            "ind_note",
            "盈利自动触发 7 方分红与 PM×TP⁴ 扩张；亏损自动萎缩，零人工干预。",
            30,
            446,
            224,
            height=58,
            font="Main_14",
        )
        self.footer("产业 · 42 特化行业 16 槽位聚合、开工率与要素分配")

    # -------------------------------------------------------- Page 4: Property & Infra (产权)
    def property_infra(self):
        self.begin("prp")
        self.metric("prp_tot", "总产权规模", value("NE_mt_prp_tot"), 32, note="7 大产业类别合计")
        self.metric(
            "prp_fund",
            "基建维持基金",
            value("NE_mt_infra_fund"),
            205,
            note="阶级注入 + 国库投入",
            tip=hover("本省基建现金账户", "支付官道/港埠/市政/水利/行政的年度物资维护与新建扩容。"),
        )
        self.metric(
            "prp_gran",
            "省粮仓储备",
            value("NE_mt_granary_m", " 月"),
            378,
            note="farm_reserve 平滑周转",
            tip=hover("农村粮仓储备", "按本省月均基础口粮折算的可平抑月数。"),
        )

        cat_keys = tuple(c for c, _, _ in PROP_CATS)
        for i, (ckey, _, short_lbl) in enumerate(PROP_CATS):
            x = 32 + i * 74
            cond = selection_when("prp", ckey, cat_keys)
            self.banner(
                f"prp_{ckey}_h",
                f"{short_lbl}产权份额（维护 {value(f'NE_mt_pmaint_{ckey}', '%')} · 扩张意愿 {value(f'NE_mt_pdes_{ckey}', '%')}）",
                28,
                212,
                condition=cond,
            )
            self.button(
                f"prp_{ckey}_pick",
                short_lbl,
                "btn70",
                x,
                244,
                select_effect("prp", ckey, cat_keys),
                selected=cond,
                tip=hover(
                    f"{short_lbl}产权",
                    readout("规模", f"NE_mt_cat_sz_{ckey}"),
                    readout("维护满足", f"NE_mt_pmaint_{ckey}", "%"),
                    readout("年度扩张意愿", f"NE_mt_pdes_{ckey}", "%"),
                ),
            )
            for j, (okey, olabel) in enumerate(PROP_OWNERS):
                ox = 32 + j * 74
                stip = hover(
                    f"{short_lbl} · {olabel}",
                    readout("产权份额", f"NE_mt_sh_{ckey}_{okey}", "%"),
                    "按份额分摊维护成本与产业净利润分红（年稀释 2%）。",
                )
                self.slot(f"prp_{ckey}_{okey}_v", value(f"NE_mt_sh_{ckey}_{okey}", "%"), ox, 287, "slot70", center=True, condition=cond, tip=stip)

        for j, (okey, olabel) in enumerate(PROP_OWNERS):
            ox = 32 + j * 74
            self.text(f"prp_own_{okey}_cap", olabel, ox, 269, 70, height=16, align="centre", font="Main_14")

        self.banner("prp_inf_h", "六类连续基建（规模 · 年衰减 · 物资满足 · 资金满足）", 28, 319)
        xs = (176, 270, 364, 458)
        self.headers(("规模", "年衰减", "物资%", "资金%"), xs, 347, 86, prefix="prp_inf")
        for i, (ikey, ilabel) in enumerate(INFRA_LIST):
            y = 367 + i * 25
            itip = hover(
                ilabel,
                readout("连续规模", f"NE_mt_inf_sz_{ikey}"),
                readout("年衰减量", f"NE_mt_inf_dec_{ikey}"),
                readout("物资维护满足", f"NE_mt_inf_gf_{ikey}", "%"),
                readout("资金维护满足", f"NE_mt_inf_ff_{ikey}", "%"),
            )
            self.text(f"prp_inf_{ikey}_l", ilabel, 36, y + 1, 136, height=20, font="Main_14", tip=itip)
            self.slot(f"prp_inf_{ikey}_sz", value(f"NE_mt_inf_sz_{ikey}"), xs[0], y, "slot86", tip=itip)
            self.slot(f"prp_inf_{ikey}_dec", value(f"NE_mt_inf_dec_{ikey}"), xs[1], y, "slot86", tip=itip)
            self.slot(f"prp_inf_{ikey}_gf", value(f"NE_mt_inf_gf_{ikey}", "%"), xs[2], y, "slot86", tip=itip)
            self.slot(f"prp_inf_{ikey}_ff", value(f"NE_mt_inf_ff_{ikey}", "%"), xs[3], y, "slot86", tip=itip)

        self.footer("产权 · 7×7 产权份额矩阵、6 类连续基建与省粮仓")

    # -------------------------------------------------------- Page 5: Market (市场 · 38 商品 × 16 替代组)
    def market(self):
        self.begin("mkt")
        self.metric(
            "mkt_val",
            "扇区库存市值",
            value("NE_mt_mkt_val"),
            32,
            note="37 种实货直接入市",
            tip=hover("本贸易扇区库存总市值", "37 种直接入市物理商品的当前库存 × 实时市场价之和。"),
        )
        self.metric(
            "mkt_food",
            "食品组满足率",
            value("NE_mt_mkt_food_fill", "%"),
            205,
            note="低价优先替代瀑布",
            tip=hover("食品替代组满足率", "谷物、牲畜、鱼类按单位效用价低价优先出清后的综合满足率。"),
        )

        group_modes = ("life8", "ind8")
        self.text("mkt_mode_lbl", "16 替代组切换（全 38 商品）", 378, 134, 166, height=18, align="centre", font="Main_14")
        self.button(
            "mkt_mode_life8",
            "民生 8 组",
            "btn81",
            378,
            157,
            select_effect("mktgrp", "life8", group_modes),
            selected=selection_when("mktgrp", "life8", group_modes),
            tip="查看民生 8 替代组（粮食/食盐/纤维/燃料/布革/饮品/木料/知识）",
        )
        self.button(
            "mkt_mode_ind8",
            "工奢 8 组",
            "btn81",
            463,
            157,
            select_effect("mktgrp", "ind8", group_modes),
            selected=selection_when("mktgrp", "ind8", group_modes),
            tip="查看工业与奢侈 8 替代组（金属/纸玻/海事/工品/奢工/异奢/军备/奴隶）",
        )
        self.text("mkt_mode_note", "8% 窄带防抖 · 低价优先", 378, 187, 166, height=16, align="centre", font="Main_14")

        xs = (156, 254, 352, 450)
        self.text("mkt_grp_col", "替代组", 34, 215, 110, height=18, font="Main_14")
        self.headers(("扇区库存", "加权均价", "满足%", "年净贸"), xs, 215, 92, prefix="mkt")

        for mode_key, rows in (("life8", SUB_GROUPS_LIFE8), ("ind8", SUB_GROUPS_IND8)):
            mode_cond = selection_when("mktgrp", mode_key, group_modes)
            row_keys = tuple(r[1] for r in rows)
            for i, (sg_idx, rkey, rlabel, ico_frame, top3, all_members) in enumerate(rows):
                y = 238 + i * 25
                row_sel = selection_when(f"mkt_{mode_key}", rkey, row_keys)
                det_cond = f"{mode_cond} {row_sel}"
                member_lines = tuple(
                    f"{GOOD_NAMES[gid]}：价 {value(f'NE_mt_gp_{gid}')} ｜ 库存 {value(f'NE_mt_gs_{gid}')}"
                    for gid in all_members
                )
                rtip = hover(
                    f"{rlabel}替代组（同组低价优先）",
                    readout("组总库存", f"NE_mt_sg_stk_{sg_idx}"),
                    readout("组加权均价", f"NE_mt_sg_px_{sg_idx}"),
                    readout("供给满足率", f"NE_mt_sg_fill_{sg_idx}", "%"),
                    readout("年净贸易（+出/-进）", f"NE_mt_sg_net_{sg_idx}"),
                    *member_lines,
                )
                self.icon(f"mkt_{rkey}_ico", "goods", 32, y, condition=mode_cond, frame=ico_frame)
                self.button(
                    f"mkt_{rkey}_pick",
                    rlabel,
                    "btn90",
                    58,
                    y,
                    select_effect(f"mkt_{mode_key}", rkey, row_keys),
                    selected=row_sel,
                    condition=mode_cond,
                    tip=rtip,
                )
                self.slot(f"mkt_{rkey}_stk", value(f"NE_mt_sg_stk_{sg_idx}"), xs[0], y, "slot92", condition=mode_cond, tip=rtip)
                self.slot(f"mkt_{rkey}_px", value(f"NE_mt_sg_px_{sg_idx}"), xs[1], y, "slot92", condition=mode_cond, tip=rtip)
                self.slot(f"mkt_{rkey}_fill", value(f"NE_mt_sg_fill_{sg_idx}", "%"), xs[2], y, "slot92", condition=mode_cond, tip=rtip)
                self.slot(f"mkt_{rkey}_net", value(f"NE_mt_sg_net_{sg_idx}"), xs[3], y, "slot92", condition=mode_cond, tip=rtip)

                self.banner(
                    f"mkt_{rkey}_det_h",
                    f"{rlabel}组内直接入市商品 · 实时单价 / 效用价 / 替代占比",
                    28,
                    444,
                    condition=det_cond,
                )
                for slot_i in range(3):
                    mx = 32 + slot_i * 174
                    if slot_i < len(top3):
                        gid = top3[slot_i]
                        gname = GOOD_NAMES[gid]
                        u_key = f"NE_mt_sg_m{slot_i + 1}u_{sg_idx}"
                        s_key = f"NE_mt_sg_m{slot_i + 1}s_{sg_idx}"
                        mtip = hover(
                            f"{gname}（直接入市商品）",
                            readout("实时市场单价", f"NE_mt_gp_{gid}"),
                            readout("本组单位效用价", u_key),
                            readout("低价优先成交占比", s_key, "%"),
                            readout("扇区实时库存", f"NE_mt_gs_{gid}"),
                            *(member_lines if len(all_members) > 3 else ()),
                        )
                        self.text(
                            f"mkt_{rkey}_m{slot_i}_c",
                            f"{gname}（占比 {value(s_key, '%')}）",
                            mx,
                            473,
                            164,
                            height=17,
                            align="centre",
                            font="Main_14",
                            condition=det_cond,
                        )
                        self.slot(
                            f"mkt_{rkey}_m{slot_i}_v",
                            f"价 {value(f'NE_mt_gp_{gid}')}｜效 {value(u_key)}",
                            mx,
                            492,
                            "slot164",
                            center=True,
                            font="Main_14",
                            condition=det_cond,
                            tip=mtip,
                        )
                    else:
                        self.text(
                            f"mkt_{rkey}_m{slot_i}_c",
                            "—",
                            mx,
                            473,
                            164,
                            height=17,
                            align="centre",
                            font="Main_14",
                            condition=det_cond,
                        )
                        self.slot(
                            f"mkt_{rkey}_m{slot_i}_v",
                            "—",
                            mx,
                            492,
                            "slot164",
                            center=True,
                            font="Main_14",
                            condition=det_cond,
                        )

        self.footer("市场 · 38 直接入市商品 × 16 替代组低价优先替代实况")

    # -------------------------------------------------------- Page 6: Trade & Fiscal (贸财)
    def trade_fiscal(self):
        self.begin("trd")
        self.metric(
            "trd_cash",
            "商民现金池",
            value("NE_mt_mer_cash"),
            32,
            note="扇区周转本金",
            tip=hover("扇区商民周转现金", "严格计入全球复式货币守恒总账，零无中生有。"),
        )
        self.metric(
            "trd_prof",
            "扇区贸易年利",
            value("NE_mt_mer_prof"),
            205,
            note="价差 50/50 + 2% 佣金",
            tip=hover("扇区贸易年利润", "100% 源自跨区真实价差 50/50 分成与 2% 中转佣金（已取消 MT 83% 魔术钱）。"),
        )
        self.metric(
            "trd_tax",
            "本省净入国库",
            value("NE_mt_net_tax"),
            378,
            note=f"EU4 税 +{value('NE_ec_imp_tax')}",
            tip=hover("本省年度实收税额（MT 币）", "已扣行政损耗与阶层截留，并按比例映射为 8 位 EU4 税基修正。"),
        )

        self.banner("trd_net_h", "扇区贸易网络（TN_ScoreSector · 跨区套利 · 运距锁）", 28, 214)
        trows = (
            ("score", "通商评分", value("NE_mt_trd_score"), "cot",  "商埠 / 跳数", f"Lv.{value('NE_mt_trd_cot')} · {value('NE_mt_trd_hops')}跳"),
            ("tval",  "年贸易流转", value("NE_mt_trd_val"), "comm", "中转佣金", value("NE_mt_trd_comm")),
            ("tar",   "跨国关税", value("NE_mt_trd_tar"),   "lock", "粮食运距锁", "[This.NE_mt_food_lock_text]"),
        )
        for i, (lk, llbl, lval, rk, rlbl, rval) in enumerate(trows):
            y = 249 + i * 30
            self.text(f"trd_{lk}_l", llbl, 36, y + 1, 86, height=20, font="Main_14")
            self.slot(f"trd_{lk}_v", lval, 124, y, "slot146")
            self.text(f"trd_{rk}_l", rlbl, 286, y + 1, 86, height=20, font="Main_14")
            self.slot(f"trd_{rk}_v", rval, 374, y, "slot170", center=True, font="Main_14" if rk in ("cot", "lock") else "vic_18")

        self.banner("trd_fis_h", "省政与国家影子财政 · 四方内生权力", 28, 346)
        frows = (
            ("ctr", "本国影子国库", value("NE_mt_c_treasury"), "teff", "TaxAI 税负度", value("NE_mt_c_tax_eff", "%")),
            ("eu4", "EU4 实效回写", f"税 {value('NE_ec_imp_tax')} / 贸 {value('NE_ec_imp_trade')}", "aud", "守恒总账状态", "[This.NE_mt_audit_ok_text]"),
        )
        for i, (lk, llbl, lval, rk, rlbl, rval) in enumerate(frows):
            y = 381 + i * 30
            self.text(f"trd_{lk}_l", llbl, 36, y + 1, 96, height=20, font="Main_14")
            self.slot(f"trd_{lk}_v", lval, 134, y, "slot136", center=True, font="Main_14" if lk == "eu4" else "vic_18")
            self.text(f"trd_{rk}_l", rlbl, 286, y + 1, 96, height=20, font="Main_14")
            self.slot(f"trd_{rk}_v", rval, 384, y, "slot160h22", center=True, font="Main_14" if rk == "aud" else "vic_18")

        self.text("trd_pow_h", "本省四方内生权力（由人口 × 财富 × 产权自动导出）：", 36, 448, 420, height=18, font="Main_14")
        powers = (
            ("bu", "国权 BU", "NE_mt_pow_bu"),
            ("no", "贵族 NO", "NE_mt_pow_no"),
            ("bg", "商民 BG", "NE_mt_pow_bg"),
            ("cl", "教士 CL", "NE_mt_pow_cl"),
        )
        for i, (pk, plbl, pvar) in enumerate(powers):
            px = 32 + i * 130
            self.text(f"trd_pow_{pk}_c", plbl, px, 471, 122, height=17, align="centre", font="Main_14")
            self.slot(f"trd_pow_{pk}_v", value(pvar, "%"), px, 490, "slot122", center=True)

        self.footer("贸财 · 扇区通商网络、影子国库与四方内生权力")

    def footer(self, text):
        self.text(f"{self.page}_footer", text, 31, 553, 405, height=20, font="Main_14")

    def gui(self):
        nested = []
        for page, children in self.pages.items():
            nested.extend((
                f'\twindowType = {{ name = "NE_ec_page_{page}" position = {{ x = 0 y = 0 }}'
                f' size = {{ x = {W} y = {H} }} orientation = "UPPER_LEFT"'
                ' backGround = "" moveable = 0 fullScreen = no scripted = yes',
                *("\t" + child for child in children),
                "\t}",
            ))
        return "\n".join((
            "windowType = {",
            '\tname = "NE_ec_panel"',
            "\tscripted = yes",
            '\tbackGround = ""',
            "\tposition = { x = 460 y = -20 }",
            f"\tsize = {{ x = {W} y = {H} }}",
            "\tmoveable = 0",
            "\tfullScreen = no",
            self.layout[0],
            *nested,
            *self.layout[1:],
            "}",
        ))

    def localisation(self):
        rows = ["\ufeffl_english:"]
        for key, text in self.loc.items():
            if '"' in text:
                raise ValueError(f"Unexpected quote in {key}")
            rows.append(f' {key}:0 "{text.replace(chr(10), chr(92) + "n")}"')
        return "\n".join(rows) + "\n"


def author(domains):
    ledger = Ledger()
    ledger.shell(domains)
    ledger.overview()
    ledger.population()
    ledger.industry()
    ledger.property_infra()
    ledger.market()
    ledger.trade_fiscal()
    return ledger


def build_custom_loc():
    """Generate `customizable_localization/TAU_mt_ui_loc.txt` & `localisation/TAU_mt_ui_l_english.yml`."""
    blocks = [
        "# ============================================================================",
        "#  MT v3.0 融合总览面板动态文本映射（由 tools/build_economy_ui.py 生成）",
        "#  注意：EU4 check_variable 语义为 >=，故一律按枚举值从高到低排列。",
        "# ============================================================================",
        "",
    ]
    loc = {
        "NE_mt_ind_name_none": "无",
        "NE_mt_geo_coal_yes": " · 潜煤区",
        "NE_mt_geo_coal_no": "",
        "NE_mt_food_lock_on": "§R饥荒禁出§!",
        "NE_mt_food_lock_off": "§G畅通（<5运距）§!",
        "NE_mt_audit_ok_yes": "§G守恒 <1e-8§!",
        "NE_mt_audit_ok_no": "§Y检核中§!",
    }
    for idx, label in enumerate(INDUSTRY_NAMES):
        loc[f"NE_mt_ind_name_{idx}"] = label
    for idx, label in enumerate(TERRAIN_NAMES):
        loc[f"NE_mt_geo_terr_{idx}"] = label
    for idx, label in enumerate(CLIMATE_NAMES):
        loc[f"NE_mt_geo_clim_{idx}"] = label
    for idx, label in enumerate(PORT_NAMES):
        loc[f"NE_mt_geo_port_{idx}"] = label
    for idx, label in enumerate(SOL_TIER_NAMES, start=1):
        loc[f"NE_mt_sol_tier_{idx}"] = label

    def add_enum(name, var_name, count, key_prefix, default_key=None, start=0):
        lines = [f"defined_text = {{", f"    name = {name}", "    random = no"]
        for v in range(start + count - 1, start - 1, -1):
            lines.append(
                f"    text = {{ localisation_key = {key_prefix}{v} "
                f"trigger = {{ check_variable = {{ which = {var_name} value = {v} }} }} }}"
            )
        if default_key:
            lines.append(f"    text = {{ localisation_key = {default_key} }}")
        lines.append("}")
        blocks.append("\n".join(lines) + "\n")

    add_enum("NE_mt_geo_terr_text", "NE_mt_geo_terr", len(TERRAIN_NAMES), "NE_mt_geo_terr_", "NE_mt_geo_terr_1")
    add_enum("NE_mt_geo_clim_text", "NE_mt_geo_clim", len(CLIMATE_NAMES), "NE_mt_geo_clim_", "NE_mt_geo_clim_0")
    add_enum("NE_mt_geo_port_text", "NE_mt_geo_port", len(PORT_NAMES), "NE_mt_geo_port_", "NE_mt_geo_port_0")
    add_enum("NE_mt_sol_tier_text", "NE_ec_sol_tier", len(SOL_TIER_NAMES), "NE_mt_sol_tier_", "NE_mt_sol_tier_3", start=1)

    blocks.append(
        "defined_text = {\n"
        "    name = NE_mt_geo_coal_text\n"
        "    random = no\n"
        "    text = { localisation_key = NE_mt_geo_coal_yes trigger = { check_variable = { which = NE_mt_geo_coal value = 1 } } }\n"
        "    text = { localisation_key = NE_mt_geo_coal_no }\n"
        "}\n"
    )
    blocks.append(
        "defined_text = {\n"
        "    name = NE_mt_food_lock_text\n"
        "    random = no\n"
        "    text = { localisation_key = NE_mt_food_lock_on trigger = { check_variable = { which = NE_mt_food_lock value = 1 } } }\n"
        "    text = { localisation_key = NE_mt_food_lock_off }\n"
        "}\n"
    )
    blocks.append(
        "defined_text = {\n"
        "    name = NE_mt_audit_ok_text\n"
        "    random = no\n"
        "    text = { localisation_key = NE_mt_audit_ok_yes trigger = { check_variable = { which = NE_mt_audit_ok value = 1 } } }\n"
        "    text = { localisation_key = NE_mt_audit_ok_no }\n"
        "}\n"
    )

    for ckey, _, _ in PROP_CATS:
        for slot_n in (1, 2):
            add_enum(
                f"NE_mt_cat_s{slot_n}_{ckey}",
                f"NE_mt_cat_s{slot_n}k_{ckey}",
                len(INDUSTRY_NAMES),
                "NE_mt_ind_name_",
                "NE_mt_ind_name_none",
            )

    loc_rows = ["\ufeffl_english:", " # 由 tools/build_economy_ui.py 生成 —— 不要手改", ""]
    for k, v in loc.items():
        loc_rows.append(f' {k}:0 "{v}"')
    return "\n".join(blocks), "\n".join(loc_rows) + "\n"


def _remove_named_block(text, block_kind, target_name):
    """Remove a balanced `{ ... }` block of `block_kind` whose `name = "<target_name>"` matches."""
    needle = f'name = "{target_name}"'
    if needle not in text:
        return text
    pos = text.index(needle)
    start = text.rindex(f"{block_kind} = {{", 0, pos)
    line_start = text.rfind("\n", 0, start)
    line_start = 0 if line_start == -1 else line_start + 1
    brace = text.index("{", start)
    depth = 0
    for token in re.finditer(r'"[^"]*"|#[^\r\n]*|[{}]', text[brace:]):
        if token[0] == "{":
            depth += 1
        elif token[0] == "}":
            depth -= 1
            if not depth:
                end = brace + token.end()
                while end < len(text) and text[end] in "\r\n":
                    end += 1
                return text[:line_start] + text[end:]
    raise ValueError(f"Unclosed {block_kind} block for {target_name}")


def replace_panel(text, new_panel):
    name = '\tname = "NE_ec_panel"'
    if text.count(name) != 1:
        raise ValueError("Expected one economy panel in provinceview.gui")
    start = text.rfind("windowType = {", 0, text.index(name))
    brace = text.index("{", start)
    depth = 0
    for token in re.finditer(r'"[^"]*"|#[^\r\n]*|[{}]', text[brace:]):
        if token[0] == "{":
            depth += 1
        elif token[0] == "}":
            depth -= 1
            if not depth:
                eol = "\r\n" if "\r\n" in text else "\n"
                return text[:start] + new_panel.replace("\n", eol) + text[brace + token.end():]
    raise ValueError("Missing economy panel closing brace")


def retire_legacy_govern_in_gui(source):
    """Retire the middle-blocking NE_govern_panel & duplicate switch; unify entry at y=192."""
    updated = _remove_named_block(source, "windowType", "NE_govern_panel")
    updated = _remove_named_block(updated, "guiButtonType", "NE_province_view_switch")
    # Reposition the single unified entry button cleanly to y=192 (top vanilla tab slot)
    updated = re.sub(
        r'(name\s*=\s*"NE_province_prod_button"\s*position\s*=\s*\{\s*x\s*=\s*478\s*y\s*=\s*)240(\s*\})',
        r"\g<1>192\g<2>",
        updated,
        count=1,
    )
    return updated


def write_ui(ledger):
    path = ROOT / "interface/provinceview.gui"
    source = path.read_bytes().decode("utf-8")
    source = retire_legacy_govern_in_gui(source)
    path.write_bytes(replace_panel(source, ledger.gui()).encode("utf-8"))
    (ROOT / "common/custom_gui/NE_ec_ui.txt").write_text("\n\n".join(ledger.custom) + "\n", encoding="utf-8", newline="\n")
    (ROOT / "localisation/NE_ec_l_english.yml").write_text(ledger.localisation(), encoding="utf-8", newline="\n")

    cloc_txt, cloc_yml = build_custom_loc()
    (ROOT / "customizable_localization/TAU_mt_ui_loc.txt").write_text(cloc_txt, encoding="utf-8", newline="\n")
    (ROOT / "localisation/TAU_mt_ui_l_english.yml").write_text(cloc_yml, encoding="utf-8", newline="\n")

    # Retire legacy NE_govern custom_gui & loc cleanly (all data merged into Overview tab)
    (ROOT / "common/custom_gui/NE_govern.txt").write_text(
        "# ============================================================================\n"
        "#  原省份界面统治页（NE_govern_panel）已融合入统一 6 页省政经济总览「总览」页。\n"
        "#  本文件由 tools/build_economy_ui.py 自动清空以防悬挂引用。\n"
        "# ============================================================================\n",
        encoding="utf-8",
        newline="\n",
    )
    (ROOT / "localisation/NE_govern_l_english.yml").write_text(
        "\ufeffl_english:\n"
        " # 原统治页已融合入 NE_ec_panel「总览」页（见 NE_ec_l_english.yml）\n",
        encoding="utf-8",
        newline="\n",
    )


def sync_entry(domains):
    path = ROOT / "common/custom_gui/NE_province_ui.txt"
    raw = path.read_bytes()
    text = raw.decode("utf-8")
    groups = " ".join(f"province_group = {group}" for _, group in domains)
    new = f"""custom_button = {{
    name = NE_province_prod_button
    potential = {{ is_city = yes }}
    trigger = {{ }}
    effect = {{
        hidden_effect = {{
            if = {{
                limit = {{ FROM = {{ has_country_flag = {OPEN_FLAG} }} }}
                FROM = {{ clr_country_flag = {OPEN_FLAG} }}
                owner = {{ remove_country_modifier = NE_panel_open }}
            }}
            else = {{
                FROM = {{ set_country_flag = {OPEN_FLAG} }}
                owner = {{ add_country_modifier = {{ name = NE_panel_open duration = 1095 }} }}
                if = {{
                    limit = {{ {NATIVE} }}
                    set_province_flag = NE_ec_inited
                    TAU_bridge_ui = yes
                }}
                else_if = {{
                    limit = {{ OR = {{ {groups} }} }}
                    NE_ec_bootstrap = yes
                }}
            }}
        }}
    }}
    tooltip = NE_province_prod_button_tt
    frame = {{ number = 1 trigger = {{ FROM = {{ has_country_flag = {OPEN_FLAG} }} }} }}
}}"""
    if "\r\n" in text:
        new = new.replace("\n", "\r\n")
    updated, count = re.subn(
        r"(?ms)^custom_button = \{\r?\n    name = NE_province_prod_button\r?\n.*?^\}",
        lambda _: new,
        text,
    )
    if count != 1:
        raise ValueError("Expected one province entry button")
    updated = strip_orphan_pgn(updated)
    path.write_bytes(updated.encode("utf-8"))


def strip_orphan_pgn(text):
    """Drop the retired NE_pgn_* scripted widgets (zero references in interface/)."""
    out, index, removed = [], 0, 0
    for match in re.finditer(r"(?ms)^custom_\w+ = \{\r?\n    name = NE_pgn_\w+\r?\n.*?^\}", text):
        out.append(text[index:match.start()])
        index = match.end()
        removed += 1
    out.append(text[index:])
    if not removed:
        return text
    return "".join(out).rstrip("\r\n") + "\n"


if __name__ == "__main__":
    from build_p1a import DOMAINS, domain_group

    domains = [(anchor, domain_group(anchor)) for anchor, _ in DOMAINS]
    write_ui(author(domains))
    sync_entry(domains)
    print("Regenerated unified 6-page ledger, custom_loc, and single entry button.")
