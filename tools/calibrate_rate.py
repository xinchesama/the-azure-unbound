#!/usr/bin/env python3
"""按**游戏存档里的实际人口**标定产量系数，产出 `tools/rate_calibration.json`。

为什么需要它（ADR-0080）：生成期的 `RATE` 是从 `p1a_registry.json` 的人口快照算的，
而游戏里的需求按**运行期人口**算。两边一旦不同步，产量就会系统性偏高或偏低——
实测东亚 591 省粮食产量比它自己的顶端需求高 **18.5%**，直接把 13/16 个域的粮仓顶到容量、
粮价贴 0.5，而同一批域在其余七组上普遍短缺。

口径（与 build_p1a.py 里的 RATE 完全同式）：

    rate[组] = Σ 全世界顶端需求 ÷ Σ 全世界生产人口
    顶端需求 = Σ 域 Σ 阶层 域人口 × NEEDS[阶层][组] ÷ 1000 × TIER_TOP[阶层][组]
    生产人口（粮）   = Σ 全省 就业人口 + Σ 粮省 (中层 + 上层)
    生产人口（非粮） = Σ 该物产省 (中层 + 上层)          ← 不支持岗位上限（ADR-0064 §3）

用法：
    python tools/calibrate_rate.py "<存档.eu4>" [--out tools/rate_calibration.json]
"""
import json
import re
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import econ_params as E  # noqa: E402

GROUPS = list(E.GROUPS)
POPS = list(E.POPS)


def load(path):
    with zipfile.ZipFile(path) as z:
        s = z.read("gamestate").decode("utf-8", "replace")
    heads = [(m.start(), int(m.group(1))) for m in re.finditer(r"(?m)^-(\d+)=\{", s)]
    return {pid: s[pos:(heads[k + 1][0] if k + 1 < len(heads) else len(s))]
            for k, (pos, pid) in enumerate(heads)}


def g(blk, name, default=0.0):
    m = re.search(re.escape(name) + r"=(-?[\d.]+)", blk)
    return float(m.group(1)) if m else default


def main():
    save = sys.argv[1]
    out = ROOT / "tools" / "rate_calibration.json"
    if "--out" in sys.argv:
        out = Path(sys.argv[sys.argv.index("--out") + 1])

    reg = json.loads((ROOT / "tools" / "p1a_registry.json").read_text(encoding="utf-8"))
    blocks = load(save)

    top = {x: 0.0 for x in GROUPS}
    prodpop = {x: 0.0 for x in GROUPS}
    for d in reg["domains"]:
        anchor = str(d["anchor"])
        blk = blocks.get(d["anchor"], "")
        for i, x in enumerate(GROUPS):
            for c in POPS:
                top[x] += g(blk, f"NE_ec_mpop_{c}") * E.NEEDS[c][i] / 1000 * E.TOP[c][i]
        for p in d["members"]:
            pid = int(p)
            pb = blocks.get(pid, "")
            goods = d["goods"].get(str(pid), "unknown")
            lower = g(pb, "NE_ec_employed") or g(pb, "pop_tax")
            midup = g(pb, "pop_production") + g(pb, "pop_manpower")
            prodpop["food"] += lower
            if goods == "food":
                prodpop["food"] += midup
            elif goods in prodpop:
                prodpop[goods] += midup

    rate = {}
    try:
        import build_p1a as B
        base_map = B.RATE_BY_GROUP
    except Exception:
        base_map = {}
    for x in GROUPS:
        rate[x] = round(top[x] / prodpop[x], 8) if prodpop[x] > 1e-9 else 0.0
        base = base_map.get(x, 0.0)
        ratio = (rate[x] / base) if base else float("nan")
        print(f"{x:<13} 顶端需求 {top[x]:9.1f}  生产人口 {prodpop[x]:9.1f}  "
              f"rate {rate[x]:.6f}  生成期 {base:.6f}  比值 {ratio:.3f}")
    out.write_text(json.dumps({"save": Path(save).name, "rate": rate}, ensure_ascii=False, indent=2),
                   encoding="utf-8")
    print(f"\n已写出 {out}")


if __name__ == "__main__":
    main()
