#!/usr/bin/env python3
"""Assemble a review prompt. Usage: mk_review.py <lane slug> <a|b> <tip8> <port> <brief file> "<worktree state>" "<gate sentence>" [review slug]"""
import glob, os, sys

slug, lane, tip, port, brief, state, gate = sys.argv[1:8]
rslug = sys.argv[8] if len(sys.argv) > 8 else slug + "-review"
other = "b" if lane == "a" else "a"
home = os.path.expanduser("~")
R = f"{home}/workspace/guacamole-research"
head = open(f"{home}/workspace/guac-lanes/bin/review-narrow.txt").read().rstrip("\n")
reports = sorted(glob.glob(f"{R}/{slug}/headless/*/REPORT.md"))
assert reports, "no lane report"
out = (
    head
    + "\n\n"
    + f"WORKTREE: {home}/workspace/guac-lanes/lane-{lane}, branch {slug}, tip {tip}. {state} Your slug: {rslug}. The lane's slug: {slug}. "
    + f"Make your env.sh from ~/workspace/guacamole-research/{slug}/env.sh, its own-folder paths pointed at yours; BIND_PORT {port}. "
    + f"Lane-{other} may be running a gate or a lane beside you: keep to CARGO_BUILD_JOBS=4 under nice, one suite at a time, and hold while the 1-minute load is over 32.\n\n"
    + f"THE GATE: {gate}\n\n"
    + "THE DESKTOP: standing.txt's rule of 2026-11-15 binds you: never send input to the desktop (no System Events, osascript, keystrokes, clicks, raising or focusing a window, `open -a`). "
    + "chotchki, 2026-11-21: test windows took his keyboard and mouse while he used the Mac. Every guacamole you start carries GUAC_TEST_POSTED_PADS_ONLY=1 on the line that starts it; a test-hooks build that holds AS.740 (as-test-isolation, 8e61d33d) then opens hidden, unfocused and deaf to the desk. A build WITHOUT AS.740 comes to the front over whoever is using the Mac: never start one. For a base-against-tip pair, build the base the brief names, in your own worktree's target dir; it must hold AS.740 (every commit that has 8e61d33d as an ancestor does), and never a build-* folder's binary. "
    + "Read focus only with `lsappinfo front`; if a run of yours becomes the frontmost app, stop it and say so. Offscreen shots by GUAC_SHOT_DIR, driven by the test hooks and posted pads alone.\n\n"
    + open(brief).read().rstrip("\n")
    + "\n\nTHE LANE'S PROMPT:\n\n"
    + open(f"{R}/{slug}/prompt.txt").read().rstrip("\n")
    + "\n\nTHE LANE'S REPORT:\n\n"
    + open(reports[-1]).read().rstrip("\n")
    + "\n"
)
os.makedirs(f"{R}/{rslug}", exist_ok=True)
p = f"{R}/{rslug}/review-prompt.txt"
open(p, "w").write(out)
print(p, len(out))
