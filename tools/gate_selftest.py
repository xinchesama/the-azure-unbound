#!/usr/bin/env python3
"""四门判定自检：用离线十年的逐年数据验证「贸易门」的判定逻辑本身是否正确。

为什么需要它：贸易门用的是**累计出口**而不是「当年出口」。如果哪一年价格趋同、没有成交，
累积量不变但仍是正数，门应当继续保持 PASS；若误用当年量，就会在第六年突然 FAIL，
把已经成立的结论推翻。这个脚本就是证明「不会误翻」。
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import economic_prototype as proto  # noqa: E402

THRESHOLD = 0.001


def main() -> int:
    _markets, history, _totals = proto.run(10)

    print("年度 | 顺天累计出口 开封累计出口 | 贸易门 | 当年出口(顺天/开封)")
    failures = []
    prev = (0.0, 0.0)
    first_pass = None
    for row in history:
        bj = row["cum_export_beijing"]
        kf = row["cum_export_kaifeng"]
        ok = bj > THRESHOLD and kf > THRESHOLD
        if ok and first_pass is None:
            first_pass = row["year"]
        # 判定逻辑自检：累计量必须单调不减；一旦通过，后续不得回退为 FAIL
        if bj + 1e-9 < prev[0] or kf + 1e-9 < prev[1]:
            failures.append(f"第 {row['year']} 年累计出口倒退")
        if first_pass is not None and not ok:
            failures.append(f"第 {row['year']} 年贸易门从 PASS 翻回 FAIL（误用当年量会导致这种结果）")
        prev = (bj, kf)
        print(
            f"{row['year']:>4} | {bj:12.3f} {kf:12.3f} | {'PASS' if ok else 'FAIL':<6} |"
            f" {row['utensil_export_beijing']:.3f} / {row['food_export_kaifeng']:.3f}"
        )

    print("\n== 结论 ==")
    if first_pass is None:
        failures.append("十年内两域从未同时有出口，贸易门无法通过")
    if failures:
        for item in failures:
            print("  FAIL " + item)
        return 1
    print(f"第 {first_pass} 年起两域均有累计出口，且此后保持 PASS——说明贸易门按累计口径判定，不会误翻。")
    print("注意：这只证明判定逻辑正确，不证明游戏内真的发生了贸易；后者仍需实测存档。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
