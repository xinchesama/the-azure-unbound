#!/usr/bin/env python3
"""P1b 政策档位离线扫描：证明运费/关税确实改变成交量与关税累计。

不启动游戏。三种档位与 README「P1b 控制草案」一致：
    自由贸易  运费 0.03  关税 0.02
    均衡      运费 0.05  关税 0.05
    保护      运费 0.08  关税 0.12
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import economic_prototype as proto  # noqa: E402
import build_p1a as build  # noqa: E402

# 档位取值直接从生成器常量读，避免「扫描用一套、游戏用另一套」的漂移
POLICIES = (
    ("自由贸易", *build.POLICIES["free"]),
    ("均衡", *build.POLICIES["balanced"]),
    ("保护", *build.POLICIES["protect"]),
)


def main() -> int:
    rows = []
    for name, freight, tariff in POLICIES:
        markets, _history, totals = proto.run(10, freight, tariff)
        volume = sum(totals["export"].values())
        rows.append(
            {
                "policy": name,
                "freight": freight,
                "tariff": tariff,
                "volume": volume,
                "tariff_paid": totals["tariff"],
                "wealth": sum(m.wealth_total() for m in markets),
            }
        )

    print("政策      运费  关税 | 十年出口量  关税累计  期末总财富")
    for r in rows:
        print(
            f"{r['policy']:<8} {r['freight']:>5.2f} {r['tariff']:>5.2f} |"
            f" {r['volume']:>10.4f} {r['tariff_paid']:>9.4f} {r['wealth']:>10.4f}"
        )

    volumes = [r["volume"] for r in rows]
    fails = []
    if not (volumes[0] >= volumes[1] >= volumes[2]):
        fails.append(f"贸易量未随运费/关税单调下降：{volumes}")
    if not (rows[0]["tariff_paid"] <= rows[1]["tariff_paid"] <= rows[2]["tariff_paid"]):
        fails.append(f"关税累计未随税率上升：{[r['tariff_paid'] for r in rows]}")
    if any(v < 0 for v in volumes):
        fails.append("出现负成交量")

    print("\n== 结论 ==")
    if fails:
        for item in fails:
            print("  FAIL " + item)
        return 1
    print("三档政策均改变真实成交量与关税累计，方向符合「运费/关税越高、成交越少」。")
    print("说明：这是离线口径的证据，P1b 仍需游戏内实测四门不回归。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
