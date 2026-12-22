#!/usr/bin/env python3
"""Assemble a review prompt for a review the session starts by hand (a lane held by HOLD or NOGATE).

Usage: mk_review.py <lane slug> <worktree> <tip8> <brief file> "<worktree state>" "<gate sentence>" [review slug]
Reads LANES_RESEARCH (lanes.env's default when unset). Writes <research>/<review slug>/review-prompt.txt.
"""
import glob, os, sys

slug, worktree, tip, brief, state, gate = sys.argv[1:7]
rslug = sys.argv[7] if len(sys.argv) > 7 else slug + "-review"
here = os.path.dirname(os.path.abspath(__file__))
R = os.environ.get("LANES_RESEARCH") or os.path.expanduser("~/workspace/guacamole-research")
head = open(f"{here}/review-narrow.txt").read().rstrip("\n")
reports = sorted(glob.glob(f"{R}/{slug}/headless/*/REPORT.md"))
assert reports, "no lane report"
out = (
    head
    + "\n\n"
    + f"WORKTREE: {worktree}, branch {slug}, tip {tip}. {state} Your slug: {rslug}. The lane's slug: {slug}. "
    + f"Make your env.sh from {R}/{slug}/env.sh, its own-folder paths pointed at yours. "
    + "Another lane may be running a gate or a lane beside you: keep to CARGO_BUILD_JOBS=4 under nice, one suite at a time, and hold while the 1-minute load is over 32.\n\n"
    + f"THE GATE: {gate}\n\n"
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
