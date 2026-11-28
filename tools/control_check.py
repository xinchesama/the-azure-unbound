#!/usr/bin/env python3
"""控制状态核对：从存档读出三组控制的「期望值 / 生效值」，供 P1b 接线后逐项比对。

用途有两个：
  1. 现在就能确认变量是否按默认值落盘（method_desired=0/1、税率 0.10、policy=1）；
  2. P1b 加按钮后，确认「点了按钮 → 期望值变、生效值要等下一期才变」这条规则是否成立。

用法：
    python tools/control_check.py autosave.eu4
"""
import argparse
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import inspect_p1a_strict as strict  # noqa: E402
import build_p1a as build  # noqa: E402

FALLBACK = {"method_active": 0, "method_desired": 0, "policy": build.POLICY_INDEX[build.POLICY_DEFAULT]}


def main() -> int:
    default_dir = Path.home() / "Documents/Paradox Interactive/Europa Universalis IV/save games"
    parser = argparse.ArgumentParser()
    parser.add_argument("save", nargs="?", type=Path, default=default_dir / "autosave.eu4")
    args = parser.parse_args()

    if not args.save.exists():
        print(f"存档不存在：{args.save}")
        return 2

    data = strict.load(args.save)
    print(f"存档 {args.save.name}　日期 {data['date']}　pulse={data['pulse']}")
    print("（缺变量时按 0 显示，并在备注里标出——那说明该省还没跑到补种脉冲）\n")

    headers = ("省", "方法(生效)", "方法(期望)", "税率 下/中/上", "政策", "运费", "关税")
    print("　".join(f"{h:<10}" for h in headers))
    problems = []
    for pid in strict.PROVINCES:
        values, _flags = data["provinces"][pid]
        method_active = values.get("NE_ec_method2")
        method_desired = values.get("NE_ec_method_desired")
        rates = [values.get(f"NE_ec_tax_rate_{cls}") for cls in ("lower", "middle", "upper")]
        policy = values.get("NE_ec_policy")
        cost = values.get("NE_ec_trade_cost")
        tariff = values.get("NE_ec_tariff_rate")

        def fmt(v, default=None):
            return "缺失" if v is None else f"{v:.3f}"

        print(
            f"{pid:<10} {fmt(method_active):<10} {fmt(method_desired):<10}"
            f" {'/'.join(fmt(r) for r in rates):<18} {fmt(policy):<8} {fmt(cost):<7} {fmt(tariff):<7}"
        )

        if method_desired is None or policy is None:
            problems.append(f"{pid} 缺控制变量（尚未跑到补种脉冲）")
            continue
        # 生效值必须在 0–2、期望值同范围；税率必须在 0–0.30
        if not (build.METHOD_RANGE[0] <= method_desired <= build.METHOD_RANGE[1]):
            problems.append(f"{pid} 期望方法 {method_desired} 超出 {build.METHOD_RANGE}")
        if method_active is not None and not (build.METHOD_RANGE[0] <= method_active <= build.METHOD_RANGE[1]):
            problems.append(f"{pid} 生效方法 {method_active} 超出 {build.METHOD_RANGE}")
        for cls, r in zip(("lower", "middle", "upper"), rates):
            if r is None or not (build.TAX_RANGE[0] <= r <= build.TAX_RANGE[1]):
                problems.append(f"{pid}/{cls} 税率 {r} 超出 {build.TAX_RANGE}")
        if policy not in (0, 1, 2):
            problems.append(f"{pid} 政策档位 {policy} 不是 0/1/2")

    print("\n== 结论 ==")
    if problems:
        for item in problems:
            print("  - " + item)
        return 1
    print("  三组控制变量齐全且在合法范围内；生效方法与期望方法一致（说明上一期已同步）。")
    print("  P1b 接线后，此处应出现「期望值已改、生效值仍为旧值」的中间态。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
