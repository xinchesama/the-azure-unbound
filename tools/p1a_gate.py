#!/usr/bin/env python3
"""P1a 四门验收闸门：一条命令跑完静态、账本、贸易、日志，面板门需人确认。

用法（在生产 submod 根目录）：
    python tools/p1a_gate.py --base old_autosave.eu4 --current autosave.eu4 \
        --log ../../logs/error.log --panel-ok

四门定义见 ADR-0040 与 README；本脚本只做判定，不修改任何文件、不启动游戏。
"""
from pathlib import Path
import argparse
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import inspect_p1a_strict as strict  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
PY = sys.executable


def run_tool(script: str) -> tuple[bool, str]:
    result = subprocess.run([PY, str(ROOT / "tools" / script)], capture_output=True, text=True)
    tail = (result.stdout or result.stderr).strip().splitlines()
    return result.returncode == 0, tail[-1] if tail else ""


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", type=Path, help="基线存档（跨年起点）")
    parser.add_argument("--current", type=Path, help="当前存档（跨年终点）")
    parser.add_argument("--log", type=Path, help="error.log 路径")
    parser.add_argument("--panel-ok", action="store_true", help="人工确认过：注册表省份可开关、三页签可切、值与存档一致")
    parser.add_argument("--tol", type=float, default=1e-3)
    args = parser.parse_args()

    gates = []

    static_ok, static_tail = run_tool("verify_p1a.py")
    gates.append(("A 静态门", static_ok, static_tail or "verify_p1a.py 无输出"))

    panel_ok = args.panel_ok
    if panel_ok:
        panel_detail = "人工确认"
    elif args.current:
        panel_detail = f"未确认：先跑 python tools/panel_check.py \"{args.current}\" 照单核对，再加 --panel-ok"
    else:
        panel_detail = "未确认：需人看注册表省份开关与三页签后加 --panel-ok"
    gates.append(("B 面板门", panel_ok, panel_detail))

    if args.base and args.current and args.base.exists() and args.current.exists():
        report = strict.build_report(strict.load(args.current), strict.load(args.base), args.tol)
        ledger_ok = not report["failures"]
        ledger_detail = "三本账与硬约束全部在容差内" if ledger_ok else f"{len(report['failures'])} 项不合，见 inspect_p1a_strict 输出"
        gates.append(("C 账本门", ledger_ok, ledger_detail))

        exports = {a: sum(report["markets"][str(a)]["cum_export"].values()) for a in strict.ANCHORS}
        trade_ok = all(v > 0.001 for v in exports.values())
        trade_detail = "各域累计出口 " + "、".join(f"{a}={v:.3f}" for a, v in exports.items())
        if not trade_ok:
            trade_detail += "（至少一域没有出口；若窗口不足十年，见 ADR-0040 的贸易门口径）"
        gates.append(("D 贸易门", trade_ok, trade_detail))
    else:
        gates.append(("C 账本门", False, "缺少 --base/--current 或文件不存在"))
        gates.append(("D 贸易门", False, "缺少 --base/--current 或文件不存在"))

    if args.log and args.log.exists():
        text = args.log.read_text(encoding="utf-8", errors="replace")
        bad = [line for line in text.splitlines() if "NE_ec_" in line]
        gui_bad = [line for line in text.splitlines() if "Failed to create gui object" in line or "GFX_NE_pgn_panel_bg" in line]
        log_ok = not bad and not gui_bad
        log_detail = "无 NE_ec_ 与面板资源错误" if log_ok else f"NE_ec_ 错误 {len(bad)} 行、面板资源错误 {len(gui_bad)} 行（日志必须与 --current 同一局生成，否则是旧日志）"
        gates.append(("E 日志门", log_ok, log_detail))
    else:
        gates.append(("E 日志门", False, "缺少 --log 或文件不存在"))

    print("P1a 四门验收")
    print("-" * 72)
    for name, ok, detail in gates:
        print(f"{'PASS' if ok else 'FAIL'}  {name}  {detail}")
    print("-" * 72)
    passed = sum(1 for _, ok, _ in gates if ok)
    print(f"通过 {passed}/{len(gates)} 门")
    if passed == len(gates):
        print("四门同版通过：可以更新 ADR-0040/README 并进入 P1b。")
        return 0
    print("未全部通过：P1a 仍处待验证状态，不得标记完成。")
    return 1


if __name__ == "__main__":
    sys.exit(main())
