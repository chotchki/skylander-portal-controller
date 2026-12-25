# Lanes

A lane is one OpenSpec box done by a headless Claude Code run in its own git worktree, gated by a script, reviewed by a second run when the risk asks for it and landed on `main` by a third. The session that starts it spends tokens on a prompt and on reading three reports, not on watching a build. The scripts are dumb on purpose: everything that can be a shell script IS one, so no model sits on a `cargo test`.

The framework ran five weeks of work on the 2.0 branch before it was ever in git. [`tools/lanes/`](../../tools/lanes/) holds it now: `31e497fb` is the scripts exactly as they ran, the commit after is the same scripts pointed at this product.

## The pieces

| File | What it does |
|---|---|
| [`lanes.env`](../../tools/lanes/lanes.env) | Every path and name the scripts use. Sourced, never run. |
| [`agent.sh`](../../tools/lanes/agent.sh) | One headless run: `claude -p` with a model, an effort and (usually) an agent definition, its prompt on stdin. Writes the prompt, the result, the report and a cost line into the lane's folder. |
| [`drive.sh`](../../tools/lanes/drive.sh) | One lane end to end: the lane's run, the gate, a review, the gate again if the review moved the tip, the orchestrator's run. Ends in `LANDED`, `HELD` or `FAILED`. |
| [`gate.sh`](../../tools/lanes/gate.sh) | The checks, as steps: `lint`, `ws`, `e2e`. One summary line a step (plus two a [hold](#the-three-switches), and the extra lines of [a step that slept](#a-step-that-slept)), then `PASS` or `FAIL`. |
| [`win-clippy.sh`](../../tools/lanes/win-clippy.sh), [`win-fakecc`](../../tools/lanes/win-fakecc) | Clippy for the Windows build, from the Mac. The gate's `lint` runs it for the three feature sets; a lane can run it in its own worktree. A type-check, never a run: [the Windows check](#the-windows-check). |
| [`land.sh`](../../tools/lanes/land.sh) | Fast-forwards the working branch in the main checkout, pushes it through the pre-push hook with SSH keepalives, checks the remote. A push that doesn't arrive puts the branch back and prints the hook's failing step. Builds nothing. |
| [`standing.txt`](../../tools/lanes/standing.txt) | The rules every lane and review reads first. Each dated line is something that went wrong once. |
| [`orchestrate.txt`](../../tools/lanes/orchestrate.txt), [`review-narrow.txt`](../../tools/lanes/review-narrow.txt), [`review-full.txt`](../../tools/lanes/review-full.txt) | The prompts the driver puts in front of the reports. |
| [`env-yield.sh`](../../tools/lanes/env-yield.sh), [`yield/cargo`](../../tools/lanes/yield/cargo) | Make a lane's builds wait while someone is playing on the Mac. The gate holds itself between its steps for the same reason. |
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

## What has to be there

- The `claude` CLI, logged in, with the `sonnet`, `opus` and `fable` models (the lane, the review and the orchestrator).
- The toolchain the hook needs: `cargo` with rustfmt and clippy, the `wasm32-unknown-unknown` target and `trunk` for the phone, `openspec`, `python3`, `zsh`. The e2e step adds Chrome, a matching chromedriver and a figure pack (the [e2e README](../../crates/e2e-tests/README.md) has all three). The lint step's Windows lines want a rustup home of their own and are skipped, visibly, without it ([the Windows check](#the-windows-check)).
- The hook switched on in the main checkout: `git config core.hooksPath .githooks`. Landing means pushing through it.
- A lane worktree. The Mac has three (`lane-a`, `lane-b`, `lane-c` under `~/workspace/guac-lanes/`); a new one is `git worktree add --detach ~/workspace/guac-lanes/lane-d main` (detached, since `main` is already checked out in the main checkout; launching puts a branch on it). A worktree is free when `git -C <it> status --short` is empty, no driver listed by `pgrep -fl lanes/drive` names it and the last lane there has landed or been dealt with (one stopped by `HOLD`, `NOGATE` or `HELD` keeps its worktree until someone has reviewed it). The gate builds the phone bundle in a worktree that has none, since the server embeds it and nothing compiles without one.

## Launching one

1. Pick a free worktree and branch it from the working branch: `git -C ~/workspace/guac-lanes/lane-a checkout -b <slug> main`. `main` in the main checkout and on the remote have to agree by the time the lane lands (the landing script refuses otherwise), so push what is unpushed first.
2. Write the lane's prompt to `~/workspace/guacamole-research/<slug>/prompt.txt`, on this skeleton:

```
You are a lane on the Skylander Portal Controller. Read tools/lanes/standing.txt in the main
checkout (<its path>) first: its rules bind you.

WORKTREE: <path>, branch <slug>, from main at <short hash>. Work only there.
YOUR FOLDER: <research root>/<slug> (scripts, logs and notes go here, by absolute path).
YOUR BOX: <id> in openspec/changes/<change>/tasks.md, exactly as it reads. Read that change's
proposal.md and design.md first, and openspec/config.yaml.
YOUR ID BLOCK: <ten ids no other lane has, e.g. AX.30 to AX.39>, for a box you have to split or file.
NO ENV FILE to start from: make the env.sh the standing rules describe before the first cargo.

WHAT THE BOX IS FOR. <why, in a paragraph a newcomer follows>

HOW TO DO IT. <what comes from where, what stays out, what to measure, the Verify restated,
the mutations to aim, the docs to touch>

COMMITS end with exactly:
Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>
```

The trailer names the model that did the work (the review's prompt carries its own). The lane writes its own env file from the standing rules' recipe; a prompt names one to copy only when an earlier lane left a good one. The id block starts past the highest id the change's `tasks.md` or any block still out holds (the rule is in [`openspec/config.yaml`](../../openspec/config.yaml)); the blocks handed out so far are in the earlier prompts: `grep -h 'YOUR ID BLOCK' ~/workspace/guacamole-research/*/prompt.txt`.

3. Start it detached, from anywhere (the script's own path decides which checkout is main), and leave it:

```
nohup <main checkout>/tools/lanes/drive.sh <slug> ~/workspace/guac-lanes/lane-a sonnet medium narrow \
  ~/workspace/guacamole-research/<slug>/prompt.txt "lint ws" > ~/workspace/guacamole-research/<slug>/drive.out 2>&1 &
```

The arguments after the worktree are the lane's model and effort (any the CLI takes; `sonnet medium` is the default choice), the review (`none`, `narrow` or `full`), the prompt and, quoted, the gate steps (all three when left out). A lane that commits only docs and boxes takes `"lint"`; one that touches no server, phone or e2e code takes `"lint ws"`. The review always runs on `opus`, at medium effort for `narrow` and high for `full`, and the orchestrator on `fable` at medium.

4. Read `~/workspace/guacamole-research/<slug>/DRIVE.txt`. Its last line is the verdict: `LANDED`, `HELD` (the lane left its worktree dirty, a switch file asked for a stop, or the orchestrator found a reason not to land) or `FAILED` (a run didn't end clean). The reports are under `<slug>/headless/` and `<slug>-review/headless/`, one folder a run.

Two lanes in one crate collide at the landing. The second to land needs `main` merged into it: the orchestrator does that itself when only a task list conflicts, and ends `HELD` when code does (2026-12-22, two lanes in the harness crate: five files). What clears a hold like that is a second driver on the same worktree and branch, with a prompt that says to merge `main`, keep both sides whole and prove the seams by mutation, and a narrow review. Starting the second lane after the first has landed costs less.

At most two compile lanes run at once on the Mac, at `CARGO_BUILD_JOBS=4` under `nice`. The gate holds itself while the 1-minute load is over 32 or under 40 GiB is free.

## The three switches

All three are files in the lane's folder, checked at the moment they matter:

- `HOLD`: the driver stops after the first gate. The session reviews and lands by hand. For a lane that changes behaviour other parts of the product share.
- `NOGATE`: the driver stops before the first gate. The session reviews first and gates the review's tip itself.
- `YIELD`: every `cargo` the lane starts waits while the file is there (the lane's env file ends by sourcing the yield script, which puts a waiting `cargo` first on its PATH), and the gate starts no next step. A review's builds read the file in the review's own folder (`<slug>-review/`), not the lane's.

Both waits also happen by themselves while `LANES_PLAY_PATTERN` matches a running process. A step or a build already running ends first: nothing is stopped mid-compile.

The gate also waits while the Mac is on battery (`pmset -g batt`). Locked and on battery it idle-sleeps after a minute, a suite then runs in bursts between sleeps and fails on its own timeouts: on 2026-12-24 that held two finished branches overnight, one after 29 of 53 e2e tests with none failed. `LANES_ON_BATTERY=1` runs a gate anyway. A lane's own builds and a landing's hook do NOT wait for power; a landing whose push dies puts the branch back, and the lane is held.

A hold is two lines in the gate's summary, however long it lasts: `hold <step>: <reasons> <time>` as it starts and `hold <step>: over after <n>s, saw: <reasons> <time>` as it ends, naming each kind of reason it met (a load or disk reason with the first reading it gave). A line with no `over` after it is a gate still holding, or one that was stopped there.

By hand, after a `HOLD` or a `NOGATE`, the same three scripts the driver calls: the gate as `gate.sh <worktree> <lane's folder>/gate-<n> [steps]` (the steps as separate words here, unquoted: only the driver takes them as one quoted argument), a review prompt from the review script (its usage line lists six arguments and an optional seventh; `LANES_REVIEW=full` in its environment puts the full review's prompt in front, the narrow one otherwise) fed to `agent.sh <slug>-review lane-reviewer opus <effort> <prompt file>`, and the landing as `land.sh <tip> <worktree>` from the main checkout.

### A step that slept

The battery hold only looks before a step, and a lid closes whenever it likes. So when a step FAILS the gate reads `pmset -g log` for an `Entering Sleep state` line (domain `Sleep`) stamped inside that step, and if there is one runs the step ONCE more, after the same holds. `Entering DarkWake state` is a lid closing while the Mac still runs and doesn't count. Every step is treated alike (`lint`'s, `ws`'s and the e2e: each can run twice; the e2e's `trunk build` of the phone isn't one and runs once). The summary then reads:

```
e2e first run: rc=101 6836s load[ ... ] passed=48 failed=5
e2e SLEPT INSIDE that run (the Mac entered sleep <date> <time>): running it ONCE more, and only the second run counts
e2e rc=0 <n>s load[ ... ] passed=53 failed=0 (second run)
```

Only the `<step> rc=` line decides `PASS` or `FAIL`. A second failure is a failure, and its line says so if that run slept too. The first run's log stays beside the second's as `<step>.slept.log`. The e2e lock is held across both runs and the screenshots are put back once, after the last. Reading the log takes about 10 s on this Mac, which is why only a failure asks.

## The session's own commits

The main checkout stays usable while lanes run, with these cautions:

- A landing is a fast-forward there. A file left modified in the main checkout that a landing lane also changed stops the landing, so commit it or put it back first.
- An unpushed commit stops a landing too (step 1 above), so the session pushes its own commit at once. A lane that lands afterwards merges it in.
- A push runs the hook's tests, and that load can fail a gate's e2e step running beside it. Read each lane's `DRIVE.txt` first and push between gates.

To keep a lane from landing during that push, put `YIELD` in its folder (its second gate then waits) and take it out after. A lane whose review changed nothing has no second gate to hold: read its `DRIVE.txt` first.

A gated emulator build is the one thing a landing can destroy. A push that changes a path [`rpcs3-patched.yml`](../../.github/workflows/rpcs3-patched.yml) watches (`rpcs3-patches/`, the `vendor/rpcs3` pin, the workflow itself) starts that workflow, and its new run cancels the build in flight. [`land.sh`](../../tools/lanes/land.sh) asks GitHub first: a landing that changes one of those paths waits while a dispatched run of that workflow is unfinished, and any other landing goes ahead. The session's own push has no such guard, so it looks before it pushes one of those paths.

## The gate

- `lint`: `cargo fmt` for the workspace and the phone, clippy for the workspace, clippy again for the server and the e2e crate with `test-hooks` on, `cargo check` and clippy on the release feature set ([why](ci.md#the-release-feature-set)), those three clippy lines again for Windows ([the Windows check](#the-windows-check)), `openspec validate --all --strict`.
- `ws`: `cargo test --workspace`, then `cargo test` in `phone/` (the phone crate is outside the workspace; its unit tests build for the host).
- `e2e`: the phone built at `BUILD_TOKEN=e2e-test`, then the product's mock suites one test at a time. The `ios_` suites (a Simulator) and the `live_` suites (a real RPCS3 on the HTPC) are left out by name. One gate's e2e runs at a time: the step takes a lock (`e2e.lock` under the lanes root, by `shlock`, which takes over a dead holder's once the file is a few seconds old) and then waits out any suite a lane is running by hand, which holds no lock.

Every launcher the e2e starts is hidden (`SKYLANDER_TEST_HIDDEN=1`, see the [e2e README](../../crates/e2e-tests/README.md)), so a gate can run while the Mac is in use. The tour suite rewrites the tracked screenshots under `docs/assets/screens/`; the gate puts them back.

## The Windows check

The gate lints the Windows build from the Mac. It is a type-check, NOT a run: no Windows test executes here, and CI's Windows job stays the only place one does.

It exists because two landings on 2026-12-23 passed every Mac gate and failed that job. `9adcc364` failed on one clippy line only Windows compiles (a block whose single statement sat under `#[cfg(unix)]`, which Windows reads as a bare `?`). On that commit the gate's Mac lines all pass and its three `win-clippy-*` lines fail, on the same line CI named; on the commit that mended it they pass. The other failure, two tests that needed `HOME`, is a run and this check can't see it.

How it works, in [`win-clippy.sh`](../../tools/lanes/win-clippy.sh): `cargo clippy --target x86_64-pc-windows-msvc -- -D warnings` under a rustup home of its own, so the Rust install the Mac uses for everything else never gains a target. No C is compiled. A build script that asks for a Windows compiler, archiver or linker gets [`win-fakecc`](../../tools/lanes/win-fakecc), which writes an empty file where the output was asked for; clippy never links, so that is enough for this workspace. A dependency whose build script RUNS what it compiled would break it.

The rustup home is `LANES_WIN_RUSTUP` in [`lanes.env`](../../tools/lanes/lanes.env) (`~/workspace/guac-lanes/rustup-win`, about 600 MB). Made once, and again whenever the Mac's `rustc` version moves (the script looks for the toolchain of the version `rustc -vV` prints):

```sh
RUSTUP_HOME=~/workspace/guac-lanes/rustup-win rustup toolchain install "$(rustc -vV | awk '/^release:/{print $2}')" \
  --profile minimal --component clippy --target x86_64-pc-windows-msvc --no-self-update
```

Without it the gate writes `win-clippy SKIPPED` and the reason into its summary and goes on, so read the summary before trusting a `PASS` for Windows. The first run in a worktree builds the Windows side of every dependency (a few minutes at four jobs); after that each line takes seconds.

By hand, from any worktree: `<main checkout>/tools/lanes/win-clippy.sh --workspace --all-targets`. The pre-push hook does not run it.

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
git push --no-verify ~/workspace/guac-lanes/dryrun-remote.git lanes-dryrun   # your own setup push to a scratch repo, not a landing
git worktree add ~/workspace/guac-lanes/dryrun-main lanes-dryrun
(cd ~/workspace/guac-lanes/dryrun-main/phone && trunk build)   # the hook's cargo check embeds the phone bundle
git -C ~/workspace/guac-lanes/lane-a checkout -b <slug> lanes-dryrun   # lane-a stands for any FREE worktree: check it first
# write ~/workspace/guacamole-research/<slug>/prompt.txt on the skeleton above (a small docs box does)

LANES_BRANCH=lanes-dryrun LANES_REMOTE=~/workspace/guac-lanes/dryrun-remote.git \
LANES_NOTES=~/workspace/guacamole-research/<slug>/NOTES-dryrun.md \
  nohup ~/workspace/guac-lanes/dryrun-main/tools/lanes/drive.sh <slug> ~/workspace/guac-lanes/lane-a \
  sonnet medium narrow ~/workspace/guacamole-research/<slug>/prompt.txt "lint" \
  > ~/workspace/guacamole-research/<slug>/drive.out 2>&1 &
```

The lane's prompt names `lanes-dryrun` (not `main`) as the branch it starts from, and the stand-in as the main checkout whose standing rules it reads. Run from the stand-in's copy of the scripts, `LANES_MAIN` resolves to the stand-in, so the fast-forward and the hook's build happen there and the real checkout is never touched. The run ends with `LANDED lanes-dryrun at <tip>` in `DRIVE.txt` and the tip on the scratch remote. Afterwards merge `lanes-dryrun` into `main` and push it if the box was real work, then remove the `dryrun-main` worktree, the bare repo and the branch.

The first one ran on 2026-12-22 with AX.10 (the [research index](../research/giants-from-2.0.md)) as its box and landed in 12 minutes of wall time:

```
lane (sonnet medium)   cost $1.48 turns 43 wall 206 s api 181 s
gate-1 (lint)          PASS, 48 s
review (opus, narrow)  cost $2.31 turns 37 wall 224 s api 113 s
gate-2 (lint)          PASS
orchestrator (fable)   cost $1.33 turns 13 wall 242 s api  66 s
```

It found two faults, both fixed since. The stand-in had no phone bundle, hence the `trunk build` line above. And a push the hook refused left the branch fast-forwarded with no way to retry: [`land.sh`](../../tools/lanes/land.sh) now puts the branch back itself, and the orchestrator's prompt tells it to change nothing in the main checkout beyond running that script.
