# Proposal

## Why

AZ adds dev-only ways to hold the emulator still, look at its screen and feed it input while the game's own code runs in it. None of it ships and none of it knows the game.

chotchki, 2026-12-22: "finally if we can bring the debug capture harness with us, that was super helpful for testing (I have a feeling we'll need to completely redo this)". The product's live tests can check that a verb answers. They can't check what the game did with it: that a figure placed over the socket shows up on the portal screen, or that a texture setting changed the picture. Figures without dumps and the texture measurement both need that, and the first of them also needs every creatable figure tried one at a time without a hand on a controller.

2.0 has the pieces. Four dev-only emulator patches add pause, screenshot, savestate, frame capture, frame-locked pads and a per-frame memory recorder, and a harness of about 36,000 source lines drives them. About 6,400 of those lines are generic emulator control. The rest read Giants' internals for the native engine's comparisons and stay behind.

## What Changes

- **A dev-only patch series on AY's pin**, `rpcs3-patches/harness/`, applied on top of P1 to P8 and built outside the repo:
  - H1, capture and control: `PAUSE_AT`, `RESUME`, `SCREENSHOT`, `SAVESTATE`, `RSXCAP` (2.0's O3, 195 lines into the portal device and the RSX thread).
  - H2, frame-locked input on pads 0 and 1 with readback: `PAD`, `PAD_CLEAR`, `PAD_STATE` (2.0's O4, 378 lines, most of it in `cellPad.cpp`).
  - H3, no dialogs under the gate: a fatal error goes to stderr and the log and the process exits (AZ.61). The number was to be a per-frame recorder of named guest-memory ranges (2.0's O5), which AZ.1 left out (AZ.4).
  - Every verb answers P1's `ERR unknown_cmd` unless `SKYLANDER_HARNESS=1` is in the emulator's environment. Release CI globs the top-level `0*.patch` only, so the series can't reach a shipped build.
- **`LaunchSpec` in `crates/rpcs3-control`**: a launch with its own HOME, environment and arguments. 2.0 added it for the harness and main lacks it.
- **`tools/emu-harness`** (lib and CLI): the isolated home and its refusals, the launch and its preflight, the before-and-after check of the real RPCS3 folders, the verb codec and client, pad scripts, the PINE memory client, screenshot and savestate collection, an image-difference metric (FLIP), and a scripted session runner (cold boot, menus by pad script, figures over the product's own LOAD, screenshots at named frames).
- **Tests on both sides of the wire**, as the product's patches have: fakes of each verb family that run in `cargo test`, and `#[ignore]`d live tests that drive the real build on the Mac.
- **One product test that uses it**: a figure placed through the product's IPC shows on the game's portal screen, judged by a screenshot against a reference kept outside the tree.

Stays on 2.0: O6 (the pointer-chain follower, 468 lines used only by the engine work), O1 and O2 (upstream fixes AY's pin already holds), every reader of Giants' own memory (actors, chains, fights, the hero, levels, the scheduler, the script cells, the RNG, save slots), the route walker, the divergence and calibration runs, and the comparison maths other than FLIP.

## Capabilities

### New Capabilities

None. `skip_specs: true`.

### Modified Capabilities

None. Dev tooling; nothing a user can reach changes.

## Impact

- **Code:** `rpcs3-patches/harness/` (new, with apply and build scripts of its own), [`crates/rpcs3-control/src/lib.rs`](../../../crates/rpcs3-control/src/lib.rs) and [`process_unix.rs`](../../../crates/rpcs3-control/src/process_unix.rs) (`LaunchSpec`), `tools/emu-harness/` (new workspace member, outside `default-members`), [`.ci-local/build-mac.sh`](../../../.ci-local/build-mac.sh) (a checkout argument and a job count, as on 2.0).
- **Dependencies:** `nv-flip` 0.1 (vendored C++, built with `cc`), `image`, `ron` 0.12, `sha2`, `tempfile` (dev).
- **Owning docs:** a new harness doc under `docs/dev/` owns the harness. [`rpcs3-patches/README.md`](../../../rpcs3-patches/README.md) gains the series' section and [CLAUDE.md](../../../CLAUDE.md) Testing gains two lines. It overlaps two tools already on main, [`tools/playthrough`](../../../tools/playthrough) (drives the game for the demo reel) and [`tools/rpcs3-ipc`](../../../tools/rpcs3-ipc) (Python scripts for the socket): AZ.9 says which of their jobs move to the harness.
- **The disc:** boots chotchki's own dump (`BLUS30968` first), read-only, in a HOME of its own. Screenshots, frame captures and savestates are game data, so they go under the research folder and the harness refuses an output path inside a git checkout.
- **Release reach:** none. Mac only for now; Windows is a backlog line.
