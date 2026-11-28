#!/usr/bin/env python3
"""Inspect P1a state directly from an EU4 save; never launches or modifies the game."""
from pathlib import Path
import argparse
import re
import zipfile

PROVINCES = (1816, 2138, 2141, 2144)
GROUPS = ("food", "daily", "tool", "clothleather", "drink", "utensil", "treasure", "spice")


def block_at(text, start):
    brace = text.index("{", start)
    depth = 0
    for i in range(brace, len(text)):
        if text[i] == "{":
            depth += 1
        elif text[i] == "}":
            depth -= 1
            if depth == 0:
                return text[brace:i + 1]
    raise ValueError("Unclosed save block")


def province_state(text, pid):
    match = re.search(rf"(?m)^\s*-{pid}=\{{", text)
    if not match:
        return {}, set()
    block = block_at(text, match.start())
    variables_match = re.search(r"(?m)^\s*variables=\{", block)
    variables = block_at(block, variables_match.start()) if variables_match else ""
    values = {k: float(v) for k, v in re.findall(r"(?m)^\s*(NE_ec_[A-Za-z0-9_]+)=(-?[0-9.]+)\s*$", variables)}
    flags = set(re.findall(r"(?m)^\s*(NE_ec_[A-Za-z0-9_]+)=[0-9.]+\s*$", block))
    return values, flags


def main():
    default_dir = Path.home() / "Documents/Paradox Interactive/Europa Universalis IV/save games"
    parser = argparse.ArgumentParser()
    parser.add_argument("save", nargs="?", type=Path, default=default_dir / "autosave.eu4")
    parser.add_argument("--require-v2", action="store_true", help="Require the repaired ledger migration flags")
    args = parser.parse_args()
    with zipfile.ZipFile(args.save) as archive:
        text = archive.read("gamestate").decode("utf-8", errors="replace")
    dates = re.findall(r"\bdate=\"?([0-9]{4}\.[0-9]{1,2}\.[0-9]{1,2})", text)
    pulses = [float(v) for v in re.findall(r"\bNE_ec_pulse_count=([0-9.]+)", text)]
    print(f"存档：{args.save.name}；日期：{dates[0] if dates else '未知'}；NE_ec_pulse_count：{max(pulses) if pulses else '未记录'}")
    healthy = True
    for pid in PROVINCES:
        values, flags = province_state(text, pid)
        wealth = sum(values.get(f"NE_ec_w_{cls}", 0) for cls in ("lower", "middle", "upper"))
        stocks = sum(values.get(f"NE_ec_stock_{g}", 0) for g in GROUPS)
        production = sum(values.get(f"NE_ec_prod_{g}", 0) for g in GROUPS)
        imports = sum(values.get(f"NE_ec_import_{g}", 0) for g in GROUPS)
        exports = sum(values.get(f"NE_ec_export_{g}", 0) for g in GROUPS)
        prices = {g: values.get(f"NE_ec_price_{g}", 0) for g in GROUPS}
        spice = values.get("NE_ec_demand_lower_spice", 0)
        init_flag = "NE_ec_v2_inited" if args.require_v2 else "NE_ec_inited"
        checks = {
            "初始化": init_flag in flags,
            "生产非零": production > 0,
            "财富非负": wealth >= 0,
            "价格有效": all(0.25 <= p <= 1.75 for p in prices.values()),
            "香料需求正常": spice < 1,
        }
        healthy &= all(checks.values())
        print(f"{pid}: 财富={wealth:.3f} 库存={stocks:.3f} 生产={production:.3f} 收入={values.get('NE_ec_revenue', 0):.3f} "
              f"进口={imports:.3f} 出口={exports:.3f} SoL={values.get('NE_ec_sol_lower', 0):.3f} "
              f"粮价={prices['food']:.3f} 器用价={prices['utensil']:.3f} 香料需求={spice:.3f}；{checks}")
    print("结论：经济闭环状态正常" if healthy else "结论：仅证明脚本写入，当前闭环状态未通过验收")
    raise SystemExit(0 if healthy else 1)


if __name__ == "__main__":
    main()
