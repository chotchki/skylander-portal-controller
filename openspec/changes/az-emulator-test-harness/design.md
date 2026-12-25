# Design

## Context

See [proposal.md](proposal.md) for why.

- AZ starts when AY.3 has landed: the series applies on top of P1 to P8 on the new pin.
- Six of the eight product patches and all of 2.0's dev patches touch the portal device's source file. `cellPad.cpp` and `RSXThread.cpp` are touched by the dev patches alone.
- 2.0's harness reuses the product's driver, wire parsers and process handling, and has a codec and client of its own for the dev verbs.
- Its generic modules lean on four things outside themselves: a pad-script type and the FLIP metric from 2.0's comparison crate, a refuse-output-inside-a-checkout check from a capture tool, `LaunchSpec` in the product's control crate, and 2.0's version of the Mac build script.
- Giants is assumed in three places: the games list template, the home (one dump, its executable required) and the test helper that walks the opening.
- The emulator isn't deterministic. On 2.0 a still scene agreed with itself exactly and a moving one drifted within about 60 frames.
- A pin bump invalidates savestates (the last one did), so nothing saved on the old build carries over.
- The harness is Unix code throughout. The product also runs on Windows.

## Goals / Non-Goals

**Goals:**
- A test can boot the game in a home of its own, hold it at a frame, press buttons on exact frames, place a figure through the product's own verbs and take a screenshot, with chotchki's real emulator data untouched and checked.
- Each patch has a fake that pins its wire behaviour in `cargo test`.
- No source file in the tree names an address in the game's executable or a structure of the game's memory.

**Non-Goals:**
- Windows.
- Comparing the emulator with anything but itself.
- Readers of the game's memory in the tree. The harness offers the mechanisms (a paused read, the recorder if it comes); what a research question reads lives with that research, outside the repo.
- Putting the live tests in the lane gate. They need the Mac's screen and one emulator at a time.

## Decisions

1. **Carry or rewrite is decided per patch by a measurement.** AZ.1 applies 2.0's O3, O4 and O5 to AY's pin with the P-series and records which hunks fail. A patch that applies with small rework is carried with its history cited; one that doesn't is rewritten against the same verb list, and its fake (which pins the wire, not the C++) carries over either way. chotchki expects a full redo; the fakes are what makes that affordable.

2. **Naming.** The series is `rpcs3-patches/harness/` (H1, H2, H3), the gate variable `SKYLANDER_HARNESS`, the crate `tools/emu-harness`, the home's marker file `.emu-harness-home`, the keys `HARNESS_EXE`, `HARNESS_HOME`, `HARNESS_SAVESTATE`, `HARNESS_FIGURE` and `HARNESS_OUT_DIR` in [`.env.dev`](../../../.env.dev). The gate variable is compiled into the C++, so the rename is part of H1. Alternative: keep 2.0's names so its homes and builds keep working. Rejected: the new pin invalidates those builds and savestates anyway.

3. **The product's control crate stays free of the dev verbs.** Their codec and client live in the harness, so the crate that ships never names a verb a shipped emulator refuses.

4. **Any dump, not one serial.** The home takes whichever dump it is pointed at and reads the title id from its PARAM.SFO, and the games list is written from that. The Giants-shaped test helper is replaced by pad scripts kept beside each live test.

5. **The real-folder check moves inside the launch.** On 2.0 each caller had to wrap its run in the before-and-after check and one new caller could forget. Here `boot` takes the listing before it spawns and the session's end compares it, so no run can skip it. It compares each entry's path, size and mtime; content hashing is a flag, since those two folders hold tens of GiB.

6. **PINE is closed by construction.** One session type owns the PINE connection and the control socket, and its savestate and shutdown calls drop PINE first. On 2.0 this was a convention every caller followed by hand, and an open connection blocks both.

7. **Pictures are compared with a threshold on still scenes.** FLIP with a per-test bound, references under the research folder. Exact equality is asked only of a paused frame against itself.

8. **`LaunchSpec` comes alone.** The control crate takes that type and its Unix launch, with its test. The rest of 2.0's changes to that crate serve the engine and stay.

9. **The harness sits outside `default-members`.** It brings a C++ build (the FLIP metric) and nothing the product links, so `cargo build` and `cargo run` at the root don't pay for it. `cargo test --workspace` still runs its fakes.

## Risks / Trade-offs

- [Upstream rewrote the pad or RSX code the patches hook] → AZ.1 measures before any box commits to carry or rewrite.
- [A moving scene never matches its reference] → decision 7, and the first product test (AZ.9) uses the portal screen, which holds still.
- [The emulator hangs when started soon after another exits (a CoreMIDI wait on the Mac, about 30 s on 2.0)] → ~~the launch waits and says so;~~ one emulator at a time. Struck 2026-12-23 (AZ.110): on this pin 8 boots straight after another's exit opened their sockets in 3.2 to 3.4 s, so no wait is built.
- [SAVESTATE can be refused after its `OK`] → the control step tails the emulator's log and retries, as 2.0's did. At a pause it goes a flip on first: the same pause is refused every time (AZ.110).
- [The GDB stub pauses the emulator when anything connects] → ports are probed by binding and never by connecting; the stub sits on a port of its own.
- [A screenshot or savestate lands in the tree] → every output path goes through the refuse-inside-a-checkout check, and the game-magic guard from AX stands behind it.
- [The recorder invites game-memory readers into the repo] → the non-goal above; a box that needs one gets split and the reader stays in the research folder.
