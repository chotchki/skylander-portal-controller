# Design

## Context

Five things shape the approach (the motivation and the counts are in [`proposal.md`](proposal.md)):

- **Today's path.** `guac-extract` runs ffmpeg once a movie (Bink 1 in, H.264 and MP3 out), and guacamole's player decodes the copy with openh264. `guac_formats::bink` reads a Bink 1 header and nothing past it. The player's own seam is a thread that sends frames down a channel, so a different source of frames drops in later without touching the clock, the overlay or the skip rules.
- **The licences.** FFmpeg's Bink 1 and Bink Audio decoders are LGPL-2.1-or-later. The complete Bink 2 decoders are GPL-3-or-later (librempeg) and AGPL-3 (NihAV), neither of which this GPL-2.0-only repo can take code from. The MIT one (ByroRedux) covers revisions `g` and `j`.
- **What the discs need** is narrow: one Bink 1 revision, three Bink 2 revisions, DCT audio only, no alpha ([`docs/native/bink/README.md`](../../../docs/native/bink/README.md)).
- **The Mac is busy.** Three AS lanes hold guacamole and the lane worktrees, and the load cap binds.
- **No game bytes in the repo.** A decoder's natural test data is a movie, and no Bink encoder exists to make one.

## Goals / Non-Goals

**Goals:**

- Decode every Bink file on the six discs, with each frame and each sample checked against a reference.
- Code that is ours: written from pages in our own words, with the provenance of every rule on the page.
- A crate small and plain enough that a hostile file can only produce an error: the library forbids `unsafe` (two test crates, [`tests/colour_alloc.rs`](../../../crates/guac-bink/tests/colour_alloc.rs) and [`tests/properties.rs`](../../../crates/guac-bink/tests/properties.rs), carry a counting allocator, as does the fuzz package's [`common/heap.rs`](../../../crates/guac-bink/fuzz/common/heap.rs)), no dependencies, memory bounded by the declared picture.
- Tests that need no disc for every syntax element, and disc tests for the whole corpus.

**Non-Goals:**

- Guacamole's player, the transcode's removal and anything a kid sees (the backlog line, after AW).
- Speed past real time. No explicit SIMD (measured and declined for now, decision 9: the crate's vectors are what LLVM makes of plain safe Rust) and no threads inside the crate: a caller may decode Bink 2 slices in parallel later.
- A Bink encoder. The test writer emits the few shapes the tests need and makes no attempt at compression.
- Formats no disc carries (the proposal's refused list).

## Decisions

### 1. Two parties and a wall between them

The spec's authors read the sources on the allowed list in the bink README and write `docs/native/bink/*.md` and `tables/*.tables`. The decoder's authors read those pages and run reference binaries as black boxes; they never open a decoder's source, forbidden or allowed. A question the pages don't answer goes back through the orchestrating session to the page's author, who fixes the PAGE: the answer is never passed sideways as a hint, so the page stays the whole of what the decoder knows.

- *Why not port FFmpeg's LGPL code:* a translation would start bit-exact on Bink 1, but the result is copyleft for good and it does nothing for Bink 2, where the LGPL material is an unmerged patch of unknown completeness.
- *Why not adopt the MIT crates:* `mercs2_bink` and ByroRedux's `bink2` cover Bink 1 and revision `g`, with `unsafe` AVX2 kernels and no fuzzing, and leave revisions `i` and `f` to write anyway on someone else's structure.
- *What it is not:* a legal clean room. The README says so and why.

### 2. A crate of its own, not a module of guac-formats

The backlog line said `guac-formats`. A decoder carries what none of its parsers do: per-frame state, transforms, a test writer and a speed profile of its own. In `guac-bink` it builds in seconds with nothing else, lanes gate on it alone, and if the provenance is ever judged not enough, one crate is everything that has to be rewritten. `guac_formats::bink` stays as it is until the player change replaces its one caller: it is AS.8's Bink 1 header reader (frames, size, rate, each track's rate, flags and id), which the transcode picks a movie's English voice track with (`transcode::english_voice`), and it goes with the transcode. The bink verbs read headers through `guac-bink` alone.

### 3. Pure and pull-shaped

- The container reader takes a prefix of the file and answers with a parsed header or with how many bytes it still needs, then gives each frame's byte range. The caller reads the file, so an 80 MB cinematic streams and the crate does no I/O.
- A frame's bytes split into one audio packet a track and the video packet.
- A video decoder holds its reference frame and takes one packet and its keyframe bit; the answer borrows the decoded frame as three planes with their strides and the picture's own width and height.
- An audio decoder takes one packet and appends samples.
- One error type, written by hand, naming the layer, the field and the offset.

### 4. Bounded on any input

- Limits come before allocation: frames up to 1,000,000 and tracks up to 256 (the container's own bounds), width and height up to 4096.
- Every allocation is sized by the declared picture or the track's declared packet size, never by a count read from a packet.
- Every loop over a packet ends at the packet's end.
- A property test per layer feeds random, truncated and mutated synthetic streams and asserts no panic and no allocation past the bound. A cargo-fuzz target a layer goes in `fuzz/`; its run waits for a quiet Mac, since no fuzzer runs beside a build.

### 5. Three rungs of checking

1. **Unit tests on synthetic streams**, one syntax element at a time, with the expected planes or samples worked out by hand. Each must fail with its code mutated.
2. **Disc tests**, `#[ignore]`d: walk every Bink file under the dumps folder and compare each decode with the reference's output streamed over a pipe. Nothing decoded is written anywhere. A mismatch reports the file, frame, plane, position and both values, with the block it falls in, since that is what a lane fixes from.
3. **The judge.** RAD's own converter under Wine, on runs of frames sampled from each revision, where the reference and ours disagree or where the reference's own exactness is the question.

What "matches" means, by layer, as AW.2 measured the references (2026-12-10):

- **Bink 1:** equal bytes with stock FFmpeg, which RAD agrees with to its colour-conversion floor.
- **Sound:** audio.md's pass ([What was checked](../../../docs/native/bink/audio.md#what-was-checked)), all three clauses against stock FFmpeg: (1) equal sample counts; (2) floats within 2e-5·max(1, peak), but 1e-4·max(1, peak) at a channel's samples 0 to 3 of a track's first block and of the first block after a reset, where FFmpeg's own rounding peaks (AW.60); (3) every value within 1 of FFmpeg's as 16-bit, each side by section 7's rule. Clause 3 binds at the head, where 1e-4 is 3.3 steps. FFmpeg's own 16-bit output is no reference: it floors stereo. The harness's verdict (`SoundDiff::is_equal`) asks all three with the float bounds unscaled, stricter on the discs' louder tracks.
- **Bink 2 revisions `g` and `i`:** RAD is the measure, by equality. RAD's converter writes RGB alone, so the comparison is in RGB: AW.55 fitted RAD's conversion exactly (a 9/3/3/1 chroma upsample kept at 1/16, per-term rounding to 1/8 step and a 2 by 2 ordered dither: [colour.md](../../../docs/native/bink/colour.md)), so our planes go through that arithmetic and must EQUAL RAD's frame, pixel for pixel. librempeg is a second check and NOT a measure on its own, which AW.2's sampled runs under a floor of 2 had hidden (it first read as exact for `g` and for `i` at 1280 by 720): as it is, it leaves RAD on 71 of the 72 `g` files and on 153 of the 154 `i` files at 1024 by 576, through three faults [video2.md](../../../docs/native/bink/video2.md) names (V8, V14, V18). With the two that can be reproduced behind test-only switches, equal bytes with it on 343 of the 344 files (AW.12, AW.92).
- **Bink 2 revision `f`:** RAD alone is the measure, by equality, as for `g` and `i`: the decoder equals RAD on 19,916 of 19,916 frames of the 18 files (AW.186). librempeg is NO measure of `f`, keyframes included: as it is, it equals the page's arithmetic on 133 of the 149 keyframes and parts by one level on the other 16 through two faults [video2f.md](../../../docs/native/bink/video2f.md) section 11 names (the patch's dequantiser order and three fused multiply-adds a transform pass); with both reproduced behind test-only switches it's 149 of 149 byte for byte (AW.187, AW.189).

The delta spec carries these and the apply phase replaces each with what was measured.

### 6. References live outside the tree

Stock FFmpeg comes from the existing `GUAC_FFMPEG` key. The Bink 2 reference is a minimal librempeg build under the research folder's `bink-ref/`, named by a new key, `GUAC_BINK2_REF` (the binary is AGPL-3, a tool like the RPCS3 oracle and never read). RAD's Video Tools sit beside it with a CrossOver bottle of their own, run with the null graphics driver so nothing reaches the desktop. None is linked, vendored or needed by anything but the `#[ignore]`d tests. The disc tests find the dumps through the existing `GUAC_DUMP_DIRS`.

### 7. Tables

`docs/native/bink/tables/*.tables` holds every table as plain numbers, lifted from the sources by script. The crate's arrays are generated from those files, and a unit test parses each file with `include_str!` and asserts the arrays equal it, so a retyped digit can't survive.

### 8. Movies built in code

A `test-fixtures` feature exposes a bit writer and a small writer a layer: a container with a real index, silent and tonal DCT audio packets, a Bink 1 keyframe of filled and raw blocks with an inter frame of skips and motion, a Bink 2 intra frame. That is what the unit tests stand on, and what the player's tests and the e2e will need in place of their openh264 clip. Nothing with a Bink magic is ever committed, so the game-magic guard has nothing to find.

### 9. Speed

`guac-bink` gets `opt-level = 3` in the dev profile, as dependencies have, since the workspace's own crates sit at 1 and a decoder there would not keep up in a dev run. Disc tests run under `--profile disc`. AW measures milliseconds a frame for each family and size on one thread, with the load beside each number, beside the reference decoders' own and a frame's 33.4 ms (AW.20's table). If a family misses real time on one thread, the fix is a box of its own, not `unsafe`.

The SIMD question (AW.170, measured 2026-12-11 and 12 on the M3 Max and on x86-64 under Rosetta 2; every number and log under the research folder's `aw-bink/perf/`, `aw-bink/perf-lane/` and `aw-bink/fix-perf/`):

- **LLVM vectorised little of the decoder as first written.** 3.5% of Bink 1's samples sat on a NEON instruction, 5.5 to 6.6% of Bink 2's, 1.9% of sound's. Width wasn't the blocker: bounds checks inside pixel loops; short-circuit exits; rows that might overlap; 32-bit arithmetic the Windows baseline (SSE2) has no min, max or multiply for; a `memcpy` call on every bit read.
- **Safe rewrites fixed most of it** (AW.260 to AW.264 and AW.270), each to the same bits on aarch64 and x86-64 with the code it replaced kept as its test's oracle, held to it under the profile whose vector code ships as well as the gate's (AW.271), no `unsafe`, no dependency: the bit reader's fixed 8-byte read; chroma in 16-bit rows; the residual add, luma, offered DC and the motion windows by resliced or borrowed rows; the transform's range guard as a min/max fold; the frame edges' horizontal segments in 16-bit lanes with their rows read before they're written (the vertical ones stay 32-bit, where aarch64 and `x86-64-v3` take a row's four taps at once and 16 bits measured slower); Bink 1's dequantiser by natural position; revision `f`'s smoother lane-wise and its PUT and ADD a row read before it's stored, both in the page's order. On one thread, the shipping crate against the decoder before them, that is Bink 1 at 0.76 of its frame time under `disc`, `g`/`i` 0.64 to 0.68, `f` 0.67 to 0.68, sound 0.96 (`release` 0.76, 0.60 to 0.66, 0.62 to 0.65 and 0.96), 16% of a 1280 by 720 Bink 2 frame's samples on NEON where 6% were, and every family's mean under 1.9 ms a frame under `disc` at its largest size (1280 by 720; `f`'s 1280 by 704), under 2 under `release` and under 3 in dev, against a frame's 33.4.
- **Explicit SIMD is declined for now.** `std::simd` is nightly-only (1.99 to 1.100, all on LLVM 23, so a toolchain bump buys nothing either) and `std::arch` needs `unsafe` at every kernel entry and a body a target. `fearless_simd` 1.3 was measured as chotchki's single code path ("The htpc has a 5800x3d cpu, im open to fearless simd"; "with fearless's macros we should have a single code path", 2026-12-11): one generic body, exact against the scalar code at every level it can force (2,000,000 adversarial cases an arm, 410,629 corpus frames), `#![forbid(unsafe_code)]` kept through `dispatch!`, one MIT-licensed dependency. Measured on AW.261's five rewrites alone (the measuring half's build at `0e695892`, before AW.260's bit reader and AW.262's borrowed motion windows, which changed the luma path it plugs into; not re-measured on the head, where the frame is shorter), it bought 3.6 to 5.5% of a Bink 2 frame (luma's six-tap; the transform 1.05x), under anything a player or the extractor would notice, against two hazards its docs don't flag: a shift count past the lane width can answer differently by level (`wrapping_shr` masks the count, so Fallback, the oracle, is unlike every hardware level at 16, 17 and 200, and NEON unlike the x86 levels at 200), and a generic function or closure the inliner leaves out of line loses its level's target features (10 to 17 times slower at SSE4.2 and AVX2 under Rosetta, at the HTPC's own level, never on the Mac). The prototype stays in the research folder (`aw-bink/perf/challenge/patches/motion_fs.rs`).
- **Reopened at the Windows/HTPC bring-up** by a measurement on the Ryzen 7 5800X3D (the crate's speed tests and the probe at SSE2, SSE4.2 and AVX2), where `target-cpu=x86-64-v3` for the Windows target is chotchki's call too: Rosetta hides AVX2 and its timings say nothing of a Zen 3. Two kernels to time there at v3 in particular: revision `f`'s PUT and ADD, whose saturating float-to-int AW.264 turned from `cmov` into 304 conditional branches over 1,463 unrolled instructions (the Windows features stay branch-free), and the frame edges. AW.272 carries the list to the bring-up line. This stands as the session's recommendation unless chotchki says otherwise.
- Sound's transform constants come from IEEE arithmetic, not a libm (AW.172), so every output is the same bits on aarch64 and x86-64.

### 10. Colour matrix and range

The decoder's output is planes. Today's picture is those planes read as limited-range BT.601, because that is what openh264's conversion does. RAD's converter says what RAD means (AW.2): BT.601, FULL range when header video flag `0x10` is set and limited range without it, chroma bilinear and centred between luma samples. Every Bink 1 file is unflagged, so Giants' picture today is right, and every `KB2g` and `KB2i` file is flagged, so reading a later game's movie as limited range would wash it out. The crate's RGBA conversion follows the flag, with plain BT.601 arithmetic. RAD's converter also dithers and rounds each term its own way (colour.md); that exact arithmetic is the judge's ruler in the test harness and not what a player should draw with.

### 11. Conversion

`guac-extract bink info <file>` prints the header. `guac-extract bink convert <file> --video <y4m> --audio <wav> [--track <id>]` writes Y4M with the rate as its exact fraction and 4:2:0 planes, and 16-bit WAV. `convert` refuses an output path inside a git working tree, the same rule the extract root has, and one inside a disc dump (the dumps are read in place and never written); `info` writes nothing. A dump is found by its `PS3_GAME/PARAM.SFO`, which leaves the folder HOLDING the dumps writable: on chotchki's Mac that is `game_discs/` itself, Spyro's Adventure's title folder (its dump a level down) and the figure pack's folder beside them, all read-only. So (the session's call, 2026-12-11, AW.155) for a movie read from a dump D, an output anywhere under the folder holding D is refused too, as `GUAC-E-OUTPUT-IN-DUMPS-FOLDER`, a code of its own since its fix differs: the message names the folder and says an output goes outside it. D is the OUTERMOST dump on the movie's physical path, since a marker nested inside a dump would put the folder inside the dump and leave the outer dump's folder writable (the second review, AW.160). That folder is D's parent, widened once to the parent's own parent when the grandparent holds another dump beside the parent (a child that is a dump or has one as a direct child: Spyro's Adventure's shape). The only listing added is of that grandparent and one level under each of its children, links not followed. A filesystem root (a mount point included), the home folder or a folder holding it is never a folder of dumps, in any spelling: when D's parent is one there is no folder rule, decided before anything is listed, the dump's marker still guarding the dump, and the widening never lists or takes one. Home is matched by device and inode as well as by text, since macOS's `realpath` keeps the Data volume's firmlink spelling (`/System/Volumes/Data/...`) and a home or an input spelled that way passed a text check, so home's children were listed (AW.160); a type (`root::Allowed`, made only by its `new` after the check, which its private submodule makes the compiler enforce since AW.215) is the only thing the listing takes, so no order of calls lists an off-limits folder. A movie in no dump adds no rule. Known limits, said and not fixed (AW.215): a folder of dumps the movie is NOT read from is guarded only inside each dump; only the folder holding the dumps is fenced, not the folder around it, so on chotchki's Mac an output in `rpcs3/dev_hdd0/`, beside `game_discs/`, is written (the rule as decided); and home is the folder `HOME` names, trusted, so with `HOME` set to a missing or wrong path the real home is no longer kept out (a dump directly in it makes it the folder of dumps, and for a dump in a child of it home's children and one level under each are listed, home becoming the folder when another dump turns up). Knowing the real home without `HOME` takes the user database (`getpwuid`), which std doesn't expose, so the fix costs a dependency or `unsafe` and isn't made. Each check reads the path the kernel will write, a link and a `..` after one resolved, since a check on the path folded by text passed a `..` after a link into a checkout (the AW.16 review, 2026-12-11), and the input's dump is read off the input's physical path the same way. The two outputs are renamed into place together or not at all.

### 12. Lanes and their gate

Lanes work in worktrees of their own under the lanes folder (branched from `aw-bink`) and touch `crates/guac-bink`, the bink docs and this change. The one place a lane leaves the crate is guac-extract's bink verbs (decision 11: [`crates/guac-extract/src/bink.rs`](../../../crates/guac-extract/src/bink.rs) and its tests, the dump and home rules in [`root.rs`](../../../crates/guac-extract/src/root.rs), [`tests/bink_cli.rs`](../../../crates/guac-extract/tests/bink_cli.rs), [`tests/bink_convert_discs.rs`](../../../crates/guac-extract/tests/bink_convert_discs.rs)). Every lane's gate is the two crates' own, since guac-extract depends on guac-bink and a decoder change can break the verbs (restated at AW.215 to what the lanes and merges 1 to 3 ran, plus AW.220's second line; no earlier restatement was lost, since there was none):

- `cargo fmt --all --check`;
- `cargo clippy -p guac-bink -p guac-extract -- -D warnings`: no `--all-targets`, so both crates build on their shipping features. Every other line builds test targets, whose dev-dependencies turn on guac-bink's `test-fixtures` and `harness` for the libraries too (resolver 2), so a test-only switch named in shipping code passes all of them (AW.220);
- `cargo clippy -p guac-bink --all-targets --all-features -- -D warnings` and `cargo test -p guac-bink --all-features` (`test-fixtures` and `harness` carry tests and the `bink_cmp` example);
- `cargo clippy -p guac-extract --all-targets -- -D warnings` and `cargo test -p guac-extract`;
- `openspec validate --all --strict`;
- the disc tests the box names (decision 9's profile).

Never `--workspace` in a lane. The full pre-push gate runs once, on `aw-bink` merged with 2.0, before it lands. Lanes take new task ids from AW.40 up, in blocks the session hands out.

## Risks / Trade-offs

- [The Bink 2 reference is not exact against RAD's decoder everywhere: measured, AW.2] → RAD is the measure for `KB2i` at 1024 by 576 and for revision `f` (decision 5), and those requirements are stated against RAD's frames. A drifting reference still helps: its first difference from ours on such a file is where to look, with RAD saying which of the two is right.
- [No allowed source may hold the whole Bink 2 loop filter for revision `i`] → ByroRedux's MIT crate has it for `g` and `j`; what `i` changes is found by experiment against the reference, one flag at a time. A gap that survives is a split box naming the frames it costs.
- [Revision `f`'s float transform may not reproduce to within 1] → measured, it reproduces EXACTLY: written from video2f.md's float32 order (each operation rounded on its own, RAD's premultiplied dequantiser, 7.1's last step at RAD's own half), the decoder equals RAD on all 19,916 frames of the 18 files, 0 differing pixels (AW.186). The float arithmetic that parts is the open reference's, one level on 16 of the 149 keyframes (decision 5), and its requirement says so (AW.234).
- [A page can be wrong or thin] → each author runs a throwaway prototype from their own page outside the tree before handing it over, and the question loop of decision 1 repairs the rest.
- [Models have seen FFmpeg] → disclosed in the README; the process controls what is read, not what is remembered.
- [RAD's converter writes RGB alone, so RAD can't confirm a plane byte for byte] → equality in RGB through RAD's exact arithmetic (AW.55, done) is the test. Many planes map to one RGB frame, so it implies equal planes and does not prove them; no single-level plane error tried so far has hidden under it.
- [Three other lanes share the Mac] → pure-crate builds, `nice`, four jobs, the whole-corpus disc runs held while the load is over 32.
- [Change id AW is taken on a branch, where another session can't see it] → `aw-bink` merges with 2.0 early for its planning commit's sake if another change is proposed first.

## Open Questions

- Whether Bink 2's slices decode independently enough for a caller to run them in parallel. Nothing in AW depends on it.
- What the extra header word of revision `i` means (`0x02040c00` on 218 files, `0x02040300` on 54: Trap Team's 53 and Imaginators' `bumper_tfb.bk2`). The decoder ignores it and equals RAD with either value, so nothing waits on the answer.
- When the fuzz runs go. The session starts them once no lane is building and the 1-minute load is under 8, and AW's exit names them.
