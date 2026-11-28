"""Prepare size-specific vanilla EU4 UI textures for the unified 6-page ledger."""
import argparse
import os
from pathlib import Path

from PIL import Image, ImageEnhance

from build_economy_ui import ASSETS, BUTTON_ASSETS, ROOT

_ASSETS_DIR = Path(os.environ.get("CW_ASSETS_DIR", str(ROOT.parent / "地图与资产")))
ART = (_ASSETS_DIR if _ASSETS_DIR.is_dir() else ROOT) / "gfx/interface/cw_economy"
RESAMPLE = Image.Resampling.LANCZOS


def read(vanilla, stem):
    for suffix in (".dds", ".tga"):
        path = vanilla / "gfx/interface" / (stem + suffix)
        if path.is_file():
            with Image.open(path) as original:
                return original.convert("RGBA")
    raise FileNotFoundError(f"Missing original interface asset: {stem}")


def resize_parts(image, width, height, left, right, top, bottom):
    """Nine-slice scale keeping EU4 vanilla borders crisp while scaling centers."""
    left = min(left, width // 2)
    right = min(right, width - left)
    top = min(top, height // 2)
    bottom = min(bottom, height - top)
    dst = Image.new("RGBA", (width, height))
    sx = (0, left, image.width - right, image.width)
    sy = (0, top, image.height - bottom, image.height)
    dx = (0, left, width - right, width)
    dy = (0, top, height - bottom, height)
    for x in range(3):
        for y in range(3):
            dw, dh = dx[x + 1] - dx[x], dy[y + 1] - dy[y]
            if dw <= 0 or dh <= 0:
                continue
            part = image.crop((sx[x], sy[y], sx[x + 1], sy[y + 1]))
            part = part.resize((dw, dh), RESAMPLE)
            dst.paste(part, (dx[x], dy[y]))
    return dst


def atlas(frames):
    width, height = frames[0].size
    image = Image.new("RGBA", (len(frames) * width, height))
    for i, frame in enumerate(frames):
        image.paste(frame, (i * width, 0))
    return image


def brightness(image, factor):
    result = ImageEnhance.Brightness(image.convert("RGB")).enhance(factor)
    result.putalpha(image.getchannel("A"))
    return result


def build(vanilla):
    ART.mkdir(parents=True, exist_ok=True)
    sprites = {"frame": ("gfx/interface/country_mission_view_bg.dds", 1)}
    definitions = ["spriteTypes = {"]

    def save(key, image, frames=1):
        width, height = ASSETS[key]
        if image.size != (width * frames, height):
            raise ValueError(f"Bad asset dimensions: {key} {image.size}")
        image.save(ART / f"{key}.dds")
        sprites[key] = (f"gfx/interface/cw_economy/{key}.dds", frames)

    close = read(vanilla, "closebutton")
    save("close", close.resize(ASSETS["close"], RESAMPLE))

    button = read(vanilla, "button_type_9")
    for key in BUTTON_ASSETS:
        width, height = ASSETS[key]
        frame = resize_parts(button, width, height, 15, 15, 7, 7)
        save(key, atlas([brightness(frame, 0.90), brightness(frame, 1.38)]), 2)

    ribbon = read(vanilla, "province_history_entry_banner")
    ribbon = ribbon.crop(ribbon.getbbox())
    for key in ("banner", "banner_left", "banner_right"):
        width, height = ASSETS[key]
        save(key, resize_parts(ribbon, width, height, 27, 29, 6, 6))

    well = read(vanilla, "ledger_filter_bg")
    for key in ASSETS:
        if key.startswith("slot"):
            save(key, resize_parts(well, *ASSETS[key], 8, 8, 7, 7))

    raw_goods = read(vanilla, "resources_small")
    step = raw_goods.width // 32
    goods = [
        raw_goods.crop((step * i, 0, step * (i + 1), raw_goods.height)).resize(ASSETS["goods"], RESAMPLE)
        for i in range(32)
    ]
    save("goods", atlas(goods), 32)

    # Remove stale legacy DDS files not in ASSETS so assets repo stays clean
    keep = {f"{k}.dds" for k in sprites if k != "frame"}
    for existing in ART.glob("*.dds"):
        if existing.name not in keep:
            existing.unlink()

    assert set(sprites) == set(ASSETS)
    for key, (path, frames) in sprites.items():
        fx = ' effectFile = "gfx/FX/buttonstate.lua"' if key == "close" else ""
        definitions.append(
            f'\tspriteType = {{ name = "GFX_CWUI_{key}" texturefile = "{path}" '
            f'noOfFrames = {frames} loadType = "INGAME" transparencecheck = yes{fx} }}'
        )
    definitions.append("}")
    (ROOT / "interface/CW_economy.gfx").write_text("\n".join(definitions) + "\n", encoding="utf-8", newline="\n")
    print(f"Generated {len(sprites)} vanilla-art sprites in {ART}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("vanilla", type=Path, help="Installed EU4 root")
    build(parser.parse_args().vanilla)
