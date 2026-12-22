# Lanes

A lane is one OpenSpec box done by a headless Claude Code run in its own git worktree, gated by a script, reviewed by a second run when the risk asks for it and landed on `main` by a third. The session that starts it spends tokens on a prompt and on reading three reports, not on watching a build. The scripts are dumb on purpose: everything that can be a shell script IS one, so no model sits on a `cargo test`.

The framework ran five weeks of work on the 2.0 branch before it was ever in git. [`tools/lanes/`](../../tools/lanes/) holds it now: `31e497fb` is the scripts exactly as they ran, the commit after is the same scripts pointed at this product.

## The pieces

| File | What it does |
|---|---|
| [`lanes.env`](../../tools/lanes/lanes.env) | Every path and name the scripts use. Sourced, never run. |
| [`agent.sh`](../../tools/lanes/agent.sh) | One headless run: `claude -p` with a model, an effort and (usually) an agent definition, its prompt on stdin. Writes the prompt, the result, the report and a cost line into the lane's folder. |
| [`drive.sh`](../../tools/lanes/drive.sh) | One lane end to end: the lane's run, the gate, a review, the gate again if the review moved the tip, the orchestrator's run. Ends in `LANDED`, `HELD` or `FAILED`. |
| [`gate.sh`](../../tools/lanes/gate.sh) | The checks, as steps: `lint`, `ws`, `e2e`. One summary line a step, then `PASS` or `FAIL`. |
| [`land.sh`](../../tools/lanes/land.sh) | Fast-forwards the working branch in the main checkout, pushes it through the pre-push hook with SSH keepalives, checks the remote. A push that doesn't arrive puts the branch back and prints the hook's failing step. Builds nothing. |
| [`standing.txt`](../../tools/lanes/standing.txt) | The rules every lane and review reads first. Each dated line is something that went wrong once. |
| [`orchestrate.txt`](../../tools/lanes/orchestrate.txt), [`review-narrow.txt`](../../tools/lanes/review-narrow.txt), [`review-full.txt`](../../tools/lanes/review-full.txt) | The prompts the driver puts in front of the reports. |
| [`env-yield.sh`](../../tools/lanes/env-yield.sh), [`yield/cargo`](../../tools/lanes/yield/cargo), [`gate-yield.sh`](../../tools/lanes/gate-yield.sh) | Make builds and gates wait while someone is playing on the Mac. |
| [`mk_review.py`](../../tools/lanes/mk_review.py) | Assembles a review prompt for a review the session starts by hand. |
| [`sweep-objects.sh`](../../tools/lanes/sweep-objects.sh) | Deletes day-old debug objects from a build tree (they pile up by the hundred GiB). The landing script calls it. |
| [`lane.md`](../../.claude/agents/lane.md), [`lane-reviewer.md`](../../.claude/agents/lane-reviewer.md) | The two agent definitions, tracked under `.claude/agents/` because a headless run is started with `claude --agent` from the main checkout. |

## The env file

The env file sets seven things, each overridable from the environment before a script starts:

- `LANES_MAIN`: the main checkout, by default the checkout the scripts are run from.
- `LANES_ROOT`: where the lane worktrees live (`~/workspace/guac-lanes/`, with `lane-a`, `lane-b` and `lane-c` in it) and the push logs.
- `LANES_RESEARCH`: where each lane's own folder goes (`~/workspace/guacamole-research/<slug>/`). Both folder names are 2.0's, kept because the worktrees and every earlier lane's notes are already there.
- `LANES_NOTES`: the file the orchestrator writes a `Landed` or `Held` paragraph into, newest first (`FOR_CHOTCHKI-main.md` in the research folder).
- `LANES_BRANCH` and `LANES_REMOTE`: what a lane starts from and lands on (`main`, `origin`).
- `LANES_PLAY_PATTERN`: a process matching it means someone is playing (an installed copy of the controller or the emulator inside it).

## Launching one

1. Pick a worktree nobody is in and branch it from the working branch: `git -C ~/workspace/guac-lanes/lane-a checkout -b <slug> main`.
2. Write the lane's prompt to `~/workspace/guacamole-research/<slug>/prompt.txt`. It names the worktree, the branch and its base, the lane's own folder, the box (by id, in its task list), the lane's id block for boxes it has to split, anything lane-specific and the commit trailer. It starts by telling the lane to read the standing rules.
3. Run it in the background, from the main checkout:

```
tools/lanes/drive.sh <slug> ~/workspace/guac-lanes/lane-a sonnet medium narrow \
  ~/workspace/guacamole-research/<slug>/prompt.txt
```

The arguments after the worktree are the lane's model and effort, the review (`none`, `narrow` or `full`), the prompt and (optionally, quoted) the gate steps. A lane that commits only docs and boxes takes `"lint"`.

4. Read `~/workspace/guacamole-research/<slug>/DRIVE.txt`. Its last line is the verdict. The reports are under `<slug>/headless/` and `<slug>-review/headless/`, one folder a run.

At most two compile lanes run at once on the Mac, at `CARGO_BUILD_JOBS=4` under `nice`. The gate holds itself while the 1-minute load is over 32 or under 40 GiB is free.

## The three switches

All three are files in the lane's folder, checked at the moment they matter:

- `HOLD`: the driver stops after the first gate. The session reviews and lands by hand. For a lane that changes behaviour other parts of the product share.
- `NOGATE`: the driver stops before the first gate. The session reviews first and gates the review's tip itself.
- `YIELD`: every `cargo` the lane starts waits while the file is there (the lane's env file ends by sourcing the yield script, which puts a waiting `cargo` first on its PATH).

The yield shim also waits by itself while `LANES_PLAY_PATTERN` matches a running process, and the gate's own yield script (given the gate's pid and folder) does the same for a gate that is already running: it stops the gate's shell between steps and lets it go on a minute after play ends.

## The gate

- `lint`: `cargo fmt` for the workspace and the phone, clippy for the workspace, clippy again for the server and the e2e crate with `test-hooks` on, `openspec validate --all --strict`.
- `ws`: `cargo test --workspace`.
- `e2e`: the phone built at `BUILD_TOKEN=e2e-test`, then the product's mock suites one test at a time. The `ios_` suites (a Simulator) and the `live_` suites (a real RPCS3 on the HTPC) are left out by name.

Every launcher the e2e starts is hidden (`SKYLANDER_TEST_HIDDEN=1`, see the [e2e README](../../crates/e2e-tests/README.md)), so a gate can run while the Mac is in use. The tour suite rewrites the tracked screenshots under `docs/assets/screens/`; the gate puts them back.

## The permission mode, and what bounds it

Every lane runs with permissions bypassed. chotchki allowed that on 2026-11-13 "for these runs only": an unattended run that stops to ask has nobody to answer it. What bounds it is written into the prompts and checked by the review and the orchestrator, not enforced by the tool:

- a lane works only in the worktree it is given and writes research output only under its own folder;
- it never pushes, never merges into the working branch and never touches `vendor/rpcs3` or the main checkout's env file;
- only the landing script pushes, only the working branch and never with `--no-verify`; nothing in the framework creates a tag;
- no input ever goes to the desktop and no launcher starts unhidden;
- the invariant in [`openspec/config.yaml`](../../openspec/config.yaml) binds every box: the orchestrator holds a lane whose reports rebuild a piece of a game natively.

Use it for nothing else. An interactive session keeps its normal permission mode.

## Reading a cost line

Each run's folder has a `cost.txt`, and `DRIVE.txt` repeats its first line:

```
cost $4.12 turns 61 wall 1310 s api 742 s error=False subtype=success cli_exit=0 session 0b1c…
claude-sonnet-5-6: in 412 out 18230 cache-read 2210400 cache-write 96100 $4.12
```

The first line is the run: what it cost, how many turns it took, wall time against time spent waiting on the API (the gap is builds and tests) and whether it ended clean. The second is tokens by model. A lane that reads its box, builds, tests and reports usually spends most of its tokens as cache reads; a cost several times its neighbours' means it re-read something large or looped on a failure, and its report says which. (The numbers above show the format; they are not a measurement.)

## A dry run

To try the framework without touching `main` or GitHub, point it at a scratch branch, a scratch remote and a stand-in main checkout:

```
git branch lanes-dryrun main
git init --bare ~/workspace/guac-lanes/dryrun-remote.git
git push --no-verify ~/workspace/guac-lanes/dryrun-remote.git lanes-dryrun
git worktree add ~/workspace/guac-lanes/dryrun-main lanes-dryrun
(cd ~/workspace/guac-lanes/dryrun-main/phone && trunk build)   # the hook's cargo check embeds the phone bundle
git -C ~/workspace/guac-lanes/lane-a checkout -b <slug> lanes-dryrun

LANES_BRANCH=lanes-dryrun LANES_REMOTE=~/workspace/guac-lanes/dryrun-remote.git \
LANES_NOTES=~/workspace/guacamole-research/<slug>/NOTES-dryrun.md \
  ~/workspace/guac-lanes/dryrun-main/tools/lanes/drive.sh <slug> ~/workspace/guac-lanes/lane-a \
  sonnet medium narrow ~/workspace/guacamole-research/<slug>/prompt.txt "lint"
```

Run from the stand-in's copy of the scripts, `LANES_MAIN` resolves to the stand-in, so the fast-forward and the hook's build happen there and the real checkout is never touched. The run ends with `LANDED lanes-dryrun at <tip>` in `DRIVE.txt` and the tip on the scratch remote. Afterwards merge `lanes-dryrun` into `main` if the box was real work, then remove the worktree, the bare repo and the branch.

The first one ran on 2026-12-22 with AX.10 (the [research index](../research/giants-from-2.0.md)) as its box and landed in 12 minutes of wall time:

```
lane (sonnet medium)   cost $1.48 turns 43 wall 206 s api 181 s
gate-1 (lint)          PASS, 48 s
review (opus, narrow)  cost $2.31 turns 37 wall 224 s api 113 s
gate-2 (lint)          PASS
orchestrator (fable)   cost $1.33 turns 13 wall 242 s api  66 s
```

It found two faults, both fixed since. The stand-in had no phone bundle, hence the `trunk build` line above. And a push the hook refused left the branch fast-forwarded with no way to retry: [`land.sh`](../../tools/lanes/land.sh) now puts the branch back itself, and the orchestrator's prompt tells it to change nothing in the main checkout beyond running that script.
