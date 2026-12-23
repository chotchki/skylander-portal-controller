# Design

## Context

See [proposal.md](proposal.md) for why.

- main is a strict ancestor of 2.0 and both are pushed (`bcc1bce0`, `dcc55d4b`). The RPCS3 pin is the same on both (`accfecd2d`).
- 2.0's ignore file ignores `.claude/` whole, main's doesn't mention it. `openspec init` on main writes its skills to `.claude/skills/` and `.agents/skills/`.
- The ACR122 removal is one code commit on 2.0, `622a792b`, made six commits after the split. A trial merge against main (`git merge-tree`, no tree touched) conflicts in three files only: [CLAUDE.md](../../../CLAUDE.md) and two `openspec/` files that don't exist on main.
- The extractor's three crates are one unit on 2.0: one error enum, one `extract()` driver, one manifest and one CLI serve every part, and the fixture builders of the parsers we want call the builders of parsers we don't.
- The roster and the portraits are read from the Giants disc and nothing else. It defines 123 figures (54 the server labelled Spyro's Adventure, 69 Giants). No reader exists for the other five discs: Trap Team is a later archive and object version, Swap Force, SuperChargers and Imaginators are big-endian archives, and Spyro's Adventure on PS3 shares no format with Giants (2.0's design doc, The six games).
- The known-dump table holds one hash, the Mac's Giants dump.

## Goals / Non-Goals

**Goals:**
- Every commit on main says which 2.0 commit or path its content came from.
- The two new crates build, lint and test inside `cargo test --workspace` with no dependency on anything left on 2.0.
- The lane framework is in git before anything about it is changed.

**Non-Goals:**
- Wiring the disc reader into the server or the phone. That changes what the phone shows, has the five-disc gap to answer, and is its own change (the [backlog](../../backlog.md)'s second line).
- Readers for the other five discs.
- Moving, renaming or trimming `~/workspace/guacamole-research/` or the lane worktrees.
- Anything under `rpcs3-patches/` or `vendor/rpcs3` (AY and AZ).

## Decisions

1. **Nothing merges from 2.0; named files come across.** The ACR122 removal is a cherry-pick because it is one commit that applies. Everything else is copied by path (`git show 2.0:<path>`) and then cut. Alternative: merge 2.0 and delete what isn't wanted. Rejected: 3,238 commits of engine history would become main's history, and the deletion would be the largest diff the repo has seen.

2. **The crates are renamed: `crates/disc-formats` and `crates/disc-reader`**, packages `skylander-disc-formats` and `skylander-disc-reader` like the product's others, with `guac-ir`'s two surviving modules (dump identity, roster) folded into the reader. Each crate's docs carry a table from its modules to the 2.0 paths they came from, since the research folder and 2.0's docs cite the old names. Alternative: keep `guac-formats`, `guac-ir`, `guac-extract`. Rejected: three crates for 12,000 lines, under the name of the project that stopped (chotchki, 2026-12-22: "I'm good with renaming, keeps the 1.x vs 2.x cleaner").

3. **The extractor code is cut down, not copied whole.** What is entangled and how it is cut:
   - the reader's error enum keeps the dump, cache-root and roster variants and loses the ones that name the video codec and ffmpeg;
   - the driver becomes one function that writes the roster and the portraits and marks the cache complete (2.0's whole-game `stages::run` was the only caller of `mark_complete`, so the new one has to);
   - the manifest loses its level and transcode fields;
   - `IrFormat` moves out of the intros module, the `Attr` struct out of the geometry layout file;
   - the CLI keeps `identify` and `roster`;
   - fixture builders lose the fields and seeds that call left-behind builders, and the registry and layout tests are trimmed to the layouts that came.

4. **Versions restart and the cache gets a new key.** `LAYOUT_VERSION` and `IR_VERSION` start again at 1 and the dev cache root is read from `DISC_CACHE_DIR`, not `GUAC_EXTRACT_DIR`. A version mismatch deletes and rebuilds a dump's cache folder, and 2.0's extract under `GUAC_EXTRACT_DIR` is research that has to survive. The refusal of a cache root inside any git working tree comes across unchanged.

5. **The known-dump table comes across as it is**, one hash. Whether an unknown hash with the right title id and version should be accepted is an installation question (the HTPC's dump may hash differently) and the figure-library change answers it.

6. **The guard keeps its bare-MP3 detection**, so the MPEG frame parser (about 600 lines) comes with it. The guard walks the index and every unpushed commit on every local branch, and this clone still holds local 2.0-era lane branches.

7. **`sha2` 0.11 stays in the reader** beside the workspace's 0.10. The manifest hash reads every file under a dump's `USRDIR` and 2.0 picked 0.11 for its speed there.

8. **The lane framework lands twice.** First verbatim under `tools/lanes/` (the current scripts and prompts, without the `.bak` and `.before-*` snapshots), then generalised. Why two commits: the scripts were tuned over five weeks and nothing recorded them, so the first commit is the record and the second is a reviewable diff against it.

9. **Lane agent definitions are tracked.** A `lane` and a `lane-reviewer` definition are committed under `.claude/agents/`, and the ignore file takes 2.0's `.claude/` rules with that folder excepted, plus `.agents/`. `agent.sh` runs `claude --agent` from the main checkout, so the definitions have to be where it looks.

10. **One env file names every path.** `tools/lanes/lanes.env` holds the main checkout, the lanes root, the research root and the working branch (`main`). The defaults keep `~/workspace/guac-lanes/` and `~/workspace/guacamole-research/`: five worktrees and every earlier lane's notes are already there, and a new name would buy nothing.

11. **The gate has the steps main can run unattended:** `lint` (fmt for the workspace and the phone, clippy, `openspec validate`), `ws` (`cargo test --workspace` through the RAM-disk wrapper), `e2e` (the phone suite). 2.0's disc, motion, script and gpu steps go. Tests that drive a real RPCS3 stay out of the gate: they need the hardware and, until AZ, a HOME of their own.

12. **Headless runs keep 2.0's permission mode.** `agent.sh` runs lanes with permissions bypassed, which chotchki allowed "for these runs only" on 2026-11-13. It is carried as it is and written down in the lanes doc, with the rules that bound it (a lane works only in its worktree, never pushes, never touches `vendor/rpcs3` or [`.env.dev`](../../../.env.dev)).

## Risks / Trade-offs

- [The subset doesn't compile until the cuts are complete] → AX.6 lands the parsers with their trimmed fixtures before AX.7 lands the reader, and each box's verify is the crate's own `cargo test`.
- [The code uses recent std calls (`as_chunks`, `is_multiple_of`)] → AX.6 checks the toolchain main's CI resolves `stable` to before anything else and records it.
- [The guard walks every local branch's unpushed history] → three lane branches went to origin as a record on 2026-12-22 (`as-210-way7`, `as-kids-faults`, `as-bomb-faults`); ten more 2.0-era branches in this clone still hold unpushed commits. AX.8 measures the guard's run time on this clone, and if it dominates the pre-push hook those ten get pushed too or the walk gets a branch filter, chotchki's call. (Settled 2026-12-22: "you can push the rest of the local branches". All thirteen are on origin, no local branch holds a commit origin lacks, so the walk is whatever the working branch has unpushed.)
- [Renamed crates make 2.0's docs harder to follow from main] → the module-to-path tables of decision 2.
- [A generalised framework that has never run on main] → AX.5 drives one docs-only box end to end before the phase exits.
- [The research folder and the lane scripts exist only on this Mac] → the scripts are in git after AX.3; the research folder is a backlog line, not this change's.

## Open Questions

- None that changes a box. The one deferred call (push the ten remaining 2.0-era branches or filter the guard's walk) is chotchki's of 2026-12-22, under the guard's risk above: pushed.

## Found while applying

- **The product's e2e opened a fullscreen, focused launcher for every test** (AX.13, split from AX.2). Nothing on main had the hidden mode 2.0's engine tests grew, so the suite could not run while the Mac was in use. The fix is a mode the server takes only in `test-hooks` builds (`SKYLANDER_TEST_HIDDEN=1`), set by the harness; decision 11's `e2e` step stands on it.
- **Decision 11's RAM-disk wrapper is slower on main today** (AX.4, held): warm, the plain workspace test took 7.7 to 7.9 s and the wrapped one 10.9 to 11.9 s, because nothing on main yet writes enough temp files to pay for the attach and detach. AX.7's lane measured it again with the reader's tests in: 17.8 to 19.6 s plain against 19.9 to 32.7 s wrapped, about 11 s of that detaching the disk. The wrapper stays out, the hook's and the gate's test step run plain, and AX.4 closes on the numbers.
- **The gate leaves three e2e tests out by name.** They fail on main before and after the ACR122 removal (the backlog names them); with them in, no lane's gate could pass and every landing would be held. AX.14 fixed all three and the skips are gone; a green run of the whole suite is AX.71.
- **A lane's landing notes get their own file** (`FOR_CHOTCHKI-main.md`, `LANES_NOTES` in the env file), apart from 2.0's playtest notes that decision 10's research root also holds.
