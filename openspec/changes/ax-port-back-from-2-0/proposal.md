# Proposal

## Why

AX builds nothing that plays. It moves planning, a dead-code removal, dev tooling and a read-only disc reader onto main, and the game keeps running only as its own code inside RPCS3.

The native engine on the 2.0 branch stopped on 2026-12-19 and the work continues on the 1.x line (chotchki, 2026-12-22: "so everything I did for the native port was kept on a separate branch, so fixing this should be a switch back to the main branch"). main is the product exactly as v1.10.0 shipped it (`bcc1bce0`, zero commits of its own since the split) and 2.0 is 3,238 commits ahead of it. Almost all of that is the engine and stays behind. Four things in it serve the product and exist nowhere on main, two of them in no git history at all:

- OpenSpec itself. main still plans in [PLAN.md](../../../PLAN.md) with the plan bridge.
- The ACR122 removal (2.0's change AD), a product fix that landed on the wrong side of the split.
- The lane framework that ran 2.0's unattended work (chotchki: "I would also like to save the orchestration framework that setup the lanes, it was incredibly token efficent"). It is a few dozen scripts and prompts under `~/workspace/guac-lanes/bin/` and two agent definitions under an ignored `.claude/agents/`. None of it was ever committed, on any branch.
- The part of the extractor that reads a disc dump's identity, figure roster, figure portraits and textures, which the 1.x priorities stand on ("remove the figure dumping usage", "add support for the better on disc textures"), and the game-magic guard that keeps disc bytes out of git.

## What Changes

- **A fresh OpenSpec on main.** [`config.yaml`](../../config.yaml) (the 1.x track, the invariant, the no-game-bytes rule, ids shared with 2.0 so AX follows AW), the [backlog](../../backlog.md), and three changes: AX (this one), AY (the RPCS3 pin bump) and AZ (the emulator test harness). The old plan file retires into [PLAN_ARCHIVE.md](../../../PLAN_ARCHIVE.md) with its open boxes disposed the way 2.0's `bca81d27` already decided.
- **The ACR122 reader leaves the product.** 2.0's `622a792b` cherry-picked: `crates/nfc-reader`, the server's `nfc-import` feature, the `scan:` figure id form, the phone's SCAN NEW card and scan overlay, and the wizard's "No NFC reader detected" line all go (57 files, 2,958 lines out, 103 in). No release ever compiled the scanner; what shipped was the card and the wizard line, neither of which could work.
- **The lane framework goes under version control**, first exactly as it ran on 2.0 (one commit, so the original is in history), then generalised for the product: paths and the working branch from one env file, agents renamed `lane` and `lane-reviewer`, the gate cut down to the steps main has (lint, workspace tests, the phone e2e), the standing rules rewritten around the invariant. 2.0's RAM-disk wrapper for the hook's test step comes with it because the gate's test step runs through it.
- **Two new crates, linked by nothing in the product yet.** `crates/disc-formats` (pure parsers over byte slices: PARAM.SFO, the IGA archive, IGZ, the layouts the roster and a texture need, the texture decoder) and `crates/disc-reader` (dump identity and the known-dump table, the roster, portraits to PNG, the cache-root safety checks, a two-verb dev CLI). Roughly 12,000 lines of source out of the extractor's 109,000, about 21,000 with fixtures and tests.
- **The game-magic guard** (`no_game_bytes.rs`) joins `cargo test --workspace`, so the pre-push hook fails when a file in the index or in unpushed history starts with a game magic.
- **A research index** under `docs/research/`: where the written-down knowledge of how Giants works lives (2.0's `docs/native/`, 2.0's specs, `~/workspace/guacamole-research/`) and how to read it from main. An index, not a copy.

Stays on 2.0, by name: `crates/guacamole`, `guac-server` and the server split, `guac-motion`, `guac-script`, `guac-sound`, `guac-drive`, `guac-interface`, `guac-bink` (chotchki: "I don't think I'll need the video codec since the game disc already has its own implementation"), `guac-oracle`'s comparisons, and from the extractor every level, model, collision, script, sound, particle, cinematic and progression reader.

## Capabilities

### New Capabilities

None. `skip_specs: true`.

### Modified Capabilities

None. `openspec/specs/` starts empty, the disc reader arrives unused (the change that makes the phone's figure library read it writes the first requirements), and the ACR122 removal carries the call 2.0's AD made (no spec).

## Impact

- **Code:** the workspace [`Cargo.toml`](../../../Cargo.toml) (two members in, `crates/nfc-reader` out), `crates/core`, `crates/indexer`, `crates/server`, `phone/`, `crates/e2e-tests`, `tools/playthrough` (all from the ACR122 removal), `crates/disc-formats/` and `crates/disc-reader/` (new), `tools/lanes/` (new), `.claude/agents/` (two tracked files), `.githooks/`, `.gitignore`, the old plan file (deleted) and its archive.
- **Dependencies:** `lzma-rust2` 0.23, `png` 0.18, `ron` 0.12, `postcard` 1, `sha2` 0.11 beside the workspace's 0.10, `chrono`; dev: `proptest`, `flate2`, `zstd`. `pcsc` and `pcsc-sys` leave the lock file.
- **Owning docs:** [CLAUDE.md](../../../CLAUDE.md) (the header's plan line, Architecture, Data & paths, Git workflow) and a new lanes doc under `docs/dev/`, which owns the lane framework. The research index is new and owns nothing but pointers.
- **The disc:** only `BLUS30968` 01.00, and only from `#[ignore]`d tests and the dev CLI. It keeps a roster file and 123 portrait PNGs in a cache root named by a key in [`.env.dev`](../../../.env.dev), outside every git tree (the reader refuses a root inside one). Nothing read from a disc enters the repo.
- **Release reach:** the ACR122 removal reaches users in the next `v*` tag, whichever change cuts it (the dmg and tarball to Macs, the MSI and zip to Windows). Everything else here is planning, tooling or unlinked code and ships to nobody.
