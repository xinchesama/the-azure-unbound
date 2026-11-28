"""Verify the packaged 6-page unified UI against authoring source, vanilla art, and Rust MT projector."""
import argparse
import os
from pathlib import Path
import re
import struct

from build_economy_ui import ASSETS, ROOT, TABS, build_custom_loc, replace_panel
from build_p1a import make_ledger

ASSETS_DIR = Path(os.environ.get("CW_ASSETS_DIR", str(ROOT.parent / "地图与资产")))
NATIVE_DIR = Path(os.environ.get("CW_NATIVE_DIR", str(ROOT.parent / "原生模拟引擎")))
SCRIPT = "common/custom_gui"
ENTRY = re.compile(rb"(?ms)^custom_button = \{\r?\n    name = NE_province_prod_button\r?\n.*?^\}")

# External tooltips defined in NE_proximity / NE_carrying_capacity
EXTERNAL_TIPS = {
    "local_proximity_tooltip",
    "local_alt_change_tooltip",
    "local_dev_capacity_tooltip",
    "local_diff_tooltip",
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def resolve_texture(texture, vanilla):
    for base in (ROOT, ASSETS_DIR, vanilla):
        p = base / texture
        if p.is_file():
            return p
    raise FileNotFoundError(f"Missing texture asset: {texture}")


def verify_assets(vanilla):
    gfx = (ROOT / "interface/CW_economy.gfx").read_text(encoding="utf-8")
    sprites = re.findall(r'name = "GFX_CWUI_(\w+)" texturefile = "([^"]+)" noOfFrames = (\d+)', gfx)
    require({name for name, _, _ in sprites} == set(ASSETS), "Sprite table differs from the layout")
    for name, texture, n in sprites:
        p = resolve_texture(texture, vanilla)
        raw = p.read_bytes()
        width, height = ASSETS[name]
        require(
            raw.startswith(b"DDS ") and struct.unpack_from("<II", raw, 12) == (height, width * int(n)),
            f"Wrong asset pixel or atlas size for {name}",
        )
    print(f"{len(sprites)} sprite definitions and atlas sizes passed")


def extract_rust_emitted_keys(rust_ui_path: Path) -> set[str]:
    """Parse all compile-time keys emitted by `mt_econ/ui_project.rs`."""
    src = rust_ui_path.read_text(encoding="utf-8")
    keys = set(re.findall(r'emit\(out,\s*"([^"]+)"', src))
    for i in range(3):
        for p in ("NE_mt_dev_cur_", "NE_mt_dev_exp_", "NE_mt_job_sz_", "NE_mt_job_fill_"):
            keys.add(f"{p}{i}")
    for c in ("sf", "nm", "re", "bg", "no", "cl"):
        for p in (
            "NE_mt_pop_", "NE_mt_lifec_", "NE_mt_dpop_", "NE_mt_w_", "NE_mt_food_",
            "NE_mt_comf_", "NE_mt_lux_", "NE_mt_know_", "NE_mt_wage_", "NE_mt_emp_",
            "NE_mt_br_", "NE_mt_dr_", "NE_mt_mig_", "NE_mt_inc_", "NE_mt_spent_",
        ):
            keys.add(f"{p}{c}")
    for cat in ("agr", "for", "ext", "fish", "ind", "comm", "acad"):
        for p in (
            "NE_mt_cat_sz_", "NE_mt_cat_open_", "NE_mt_cat_rev_", "NE_mt_cat_soph_",
            "NE_mt_cat_prof_", "NE_mt_cat_mgn_", "NE_mt_cat_infill_", "NE_mt_cat_s1k_",
            "NE_mt_cat_s1sz_", "NE_mt_cat_s2k_", "NE_mt_cat_s2sz_", "NE_mt_pmaint_",
            "NE_mt_pdes_",
        ):
            keys.add(f"{p}{cat}")
        for own in ("sf", "nm", "re", "bg", "no", "cl", "bu"):
            keys.add(f"NE_mt_sh_{cat}_{own}")
    for inf in ("path", "harb", "amen", "irri", "capi", "garr"):
        for p in ("NE_mt_inf_sz_", "NE_mt_inf_dec_", "NE_mt_inf_gf_", "NE_mt_inf_ff_"):
            keys.add(f"{p}{inf}")
    for g in range(16):
        for p in (
            "NE_mt_sg_stk_", "NE_mt_sg_px_", "NE_mt_sg_fill_", "NE_mt_sg_net_",
            "NE_mt_sg_m1u_", "NE_mt_sg_m1s_", "NE_mt_sg_m2u_", "NE_mt_sg_m2s_",
            "NE_mt_sg_m3u_", "NE_mt_sg_m3s_",
        ):
            keys.add(f"{p}{g}")
    for gid in range(37):
        keys.add(f"NE_mt_gp_{gid}")
        keys.add(f"NE_mt_gs_{gid}")
    return keys


def load_country_tags(vanilla: Path) -> set[str]:
    tags = set()
    for base in (vanilla / "common/country_tags", ROOT / "common/country_tags"):
        if base.is_dir():
            for f in base.glob("*.txt"):
                for m in re.finditer(r"^([A-Z0-9]{3})\s*=", f.read_text(encoding="utf-8", errors="ignore"), re.M):
                    tags.add(m.group(1))
    return tags


def verify_readouts(ledger, vanilla: Path):
    loc = (ROOT / "localisation/NE_ec_l_english.yml").read_text(encoding="utf-8")
    custom = (ROOT / SCRIPT / "NE_ec_ui.txt").read_text(encoding="utf-8")
    gui = (ROOT / "interface/provinceview.gui").read_text(encoding="utf-8")
    cloc_txt, cloc_yml = build_custom_loc()
    require(loc == ledger.localisation(), "Localisation differs from regenerated source")
    require(custom == "\n\n".join(ledger.custom) + "\n", "Custom GUI differs from regenerated source")
    require(ledger.gui() in gui, "Provinceview differs from regenerated panel")
    require('name = "NE_govern_panel"' not in gui, "Legacy NE_govern_panel should be retired from provinceview.gui")
    require('name = "NE_province_view_switch"' not in gui, "Duplicate NE_province_view_switch should be retired")
    require(
        (ROOT / "customizable_localization/TAU_mt_ui_loc.txt").read_text(encoding="utf-8") == cloc_txt,
        "TAU_mt_ui_loc.txt differs from regenerated source",
    )
    require(
        (ROOT / "localisation/TAU_mt_ui_l_english.yml").read_text(encoding="utf-8") == cloc_yml,
        "TAU_mt_ui_l_english.yml differs from regenerated source",
    )
    require(set(ledger.pages) == {tab for tab, _ in TABS}, "Missing page")
    names = re.findall(r'\bname = "([^"]+)"', ledger.gui())
    require(len(names) == len(set(names)), "Duplicate names within the new panel")
    for name in ("NE_ec_close", "NE_ec_calc", *(f"NE_ec_tab_{tab}" for tab, _ in TABS)):
        require(name in names, f"Missing shared control: {name}")
    tooltips = set(re.findall(r"tooltip = (\w+)", custom))
    missing_tt = tooltips - (set(ledger.loc) | EXTERNAL_TIPS)
    require(not missing_tt, f"Unlocalised tooltips: {sorted(missing_tt)}")
    for block in ledger.custom:
        if not block.startswith("custom_button"):
            continue
        if "name = NE_ec_calc " not in block:
            require(
                not re.search(r"(?:set|change|subtract|multiply)_variable|NE_ec_display_", block),
                f"View button writes an economic value: {block[:90]}",
            )
    # Guard against EU4 ck2text.cpp country-tag prefix collisions (e.g. `TAU_` == Taungu!)
    tags = load_country_tags(vanilla)
    ui_tokens = set(re.findall(r"\[This\.([A-Za-z0-9_]+)(?:\.GetValue)?\]", loc))
    tag_clashes = sorted(t for t in ui_tokens if len(t) >= 3 and t[:3].upper() in tags and (len(t) == 3 or t[3] == "_"))
    require(not tag_clashes, f"UI tokens collide with EU4 country tags (ck2text.cpp bug): {tag_clashes[:10]}")

    # Cross-repo contract: EVERY [This.<var>.GetValue] in UI loc MUST be emitted by Rust MtEcon!
    rust_ui = NATIVE_DIR / "crates/tau_core/src/mt_econ/ui_project.rs"
    if rust_ui.is_file():
        ui_vars = set(re.findall(r"\[This\.([A-Za-z0-9_]+)\.GetValue\]", loc))
        cloc_vars = set(re.findall(r"which = ([A-Za-z0-9_]+)", cloc_txt))
        needed = ui_vars | cloc_vars
        emitted = extract_rust_emitted_keys(rust_ui)
        missing = sorted(needed - emitted)
        require(not missing, f"UI references variables NOT emitted by Rust mt_econ/ui_project.rs: {missing[:20]}")
        print(
            f"6 pages, {len(names)} unique GUI elements, 0 country-tag collisions, "
            f"100% UI<->Rust contract passed ({len(needed)}/{len(needed)} variables emitted, 0 missing)"
        )
    else:
        print(f"6 pages, {len(names)} unique GUI elements, 0 country-tag collisions, all generated text and tooltips passed")


def verify_source(source):
    runtime = ("common", "customizable_localization", "interface", "localisation", "map")
    replacements = {
        "common/custom_gui/NE_ec_ui.txt",
        "common/custom_gui/NE_govern.txt",
        "common/custom_gui/NE_province_ui.txt",
        "customizable_localization/TAU_mt_ui_loc.txt",
        "interface/provinceview.gui",
        "localisation/NE_ec_l_english.yml",
        "localisation/NE_govern_l_english.yml",
        "localisation/TAU_mt_ui_l_english.yml",
    }
    unchanged = 0
    for folder in runtime:
        base = ASSETS_DIR if folder == "map" and (ASSETS_DIR / "map").is_dir() else ROOT
        for file in (source / folder).rglob("*"):
            if not file.is_file():
                continue
            key = file.relative_to(source).as_posix()
            if key not in replacements:
                require((base / key).read_bytes() == file.read_bytes(), f"Changed copied game data: {key}")
                unchanged += 1
    require(unchanged > 0, "No runtime files in baseline")
    print(f"{unchanged} copied runtime files byte-identical")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--vanilla", required=True, type=Path)
    parser.add_argument("--source", type=Path, help="Original production submod to compare")
    args = parser.parse_args()
    verify_assets(args.vanilla)
    verify_readouts(make_ledger(), args.vanilla)
    if args.source:
        verify_source(args.source)
