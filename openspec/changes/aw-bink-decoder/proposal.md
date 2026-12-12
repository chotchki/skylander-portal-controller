# Phase AW - A Bink decoder of our own: Bink 1, Bink 2 and Bink Audio, written spec-first

## Why

chotchki, 2026-12-10: "To help with my skylanders portal controller application I will eventually need to support playback / conversion of bink and bink2 video formats. Any chance you could take that on today?" The backlog has carried this since 2026-11-16 as "A Bink decoder of our own, in place of ffmpeg and the transcode", waiting on the first Bink 2 game or the HTPC bring-up. He moved it up.

**Nothing we could ship decodes most of what the discs hold.** Counted off every file's header that day (495 files found by their first bytes, nothing decoded, [`docs/native/bink/README.md`](../../../docs/native/bink/README.md)):

| | Files | Frames | Where |
|---|---|---|---|
| Bink 1, revision `i` | 133 | 138,936 | Spyro's Adventure, Giants, six strays |
| Bink 2, revision `g` | 72 | 93,269 | Swap Force |
| Bink 2, revision `i` | 272 | 317,720 | all of Trap Team, SuperChargers and Imaginators |
| Bink 2, revision `f` | 18 | 19,916 | Swap Force and one SuperChargers file |

- Stock FFmpeg (9.0.2, probed 2026-12-10) lists `binkvideo` and no Bink 2 decoder, as the design doc's earlier probe found.
- The open Bink 2 decoders that exist can't be shipped from here or don't cover the discs: librempeg's is GPL-3-or-later, NihAV's AGPL-3 and without the loop filter, binko carries no licence, codingkoala's (Apache-2.0) has never met a real file by its own README, and ByroRedux's (MIT, bit-exact against RAD's DLL by its authors' numbers) decodes revisions `g` and `j` only. Nobody permissive decodes revision `i`, which is 75% of the Bink 2 files and the whole of Trap Team, the next game up the engine ladder.

The backlog line left three things open, and all three are settled now:

- **The licence.** chotchki's call, 2026-12-10: spec-first, our own code. One party reads the public sources and writes the format in our own words, another writes the decoder from those pages alone.
- **Whether any open Bink 2 decoder exists.** They do (above), and two of them become references run as black boxes.
- **The decode's cost.** Stock FFmpeg decodes Eruptor's 720p intro at 1.1 ms a frame on one thread (M3 Max, load 6 to 8), against openh264's 2.0 to 2.4 ms on the transcoded copy, so a decoder twice as slow as FFmpeg's still costs no more than today's.

## What Changes

- **A new pure crate, `guac-bink`**: the container of both families, Bink Audio's DCT variant, Bink 1 video and Bink 2 video. No I/O on its shipping features and no dependencies; the library forbids `unsafe`, and two test crates carry a counting allocator.
- **The format in our own words** under [`docs/native/bink/`](../../../docs/native/bink/README.md): one page a layer, each rule tagged with its source, the codec's tables as plain numbers a test checks the decoder's arrays against, and the provenance rules with their disclosures.
- **Every frame checked against a reference.** `#[ignore]`d disc tests decode every Bink file on all six discs and compare each plane and each sample with a reference decoder run as a black box: stock FFmpeg for Bink 1 and all sound, a librempeg build outside the tree for Bink 2, RAD's own converter under Wine as the judge where they disagree.
- **Conversion.** `guac-extract bink info` and `guac-extract bink convert` turn any movie on the discs into Y4M and WAV, which any player or encoder reads.
- **Movies built in code.** A small writer for each layer's syntax, so tests (and later the player's tests and the e2e) stand on synthetic Bink streams and no game byte enters the repo.
- **Out: guacamole's player.** The intros keep playing from the transcoded MP4s. Taking frames straight from `guac-bink`, with ffmpeg, the transcode and openh264 leaving, stays in the backlog, rewritten to stand on AW. It touches guacamole, guac-server, two specs and the phone e2e while three AS lanes are in guacamole, and AW's worth doesn't wait on it.
- **Out, refused by name:** alpha planes, RDFT audio, Bink 1 revisions other than `i`, Bink 2 revisions other than `f`, `g` and `i`, the `SMUS` wrapper. No disc has one, so nothing could test them. No encoder past what the tests need.

## Capabilities

### New Capabilities

- `guacamole/bink-decoding`: what a Bink movie from the user's own disc decodes to (pictures, sound and their shared clock), how one is converted, and what is refused.

### Modified Capabilities

None. `guacamole/disc-extraction`'s "A missing video converter is named" and `guacamole/character-intros` stay as they are until the player takes its frames from this decoder.

## Impact

- **Track and reach:** Guacamole. No release reach: no binary a `v*` tag ships changes what it does. `guac-extract`'s new verbs are a dev tool's.
- **Discs read:** all six, read in place by the `#[ignore]`d tests and never written: `BLUS30779` (Spyro's Adventure), `BLUS30968` (Giants), `BLUS31076` (Swap Force), `BLUS31442` (Trap Team), `BLUS31545` (SuperChargers), `BLUS31600` (Imaginators).
- **guac-extract's output:** unchanged. No layout or IR version moves.
- **Kid-visible milestone:** none on its own. It is what every later game's intros and cutscenes stand on, and what lets Giants drop the "install ffmpeg" step once the player follows.
- **Owning docs:** [`docs/native/guacamole-design.md`](../../../docs/native/guacamole-design.md) owns the track (the six games' table, the Bink 2 note under it, The extractor, Playing video in Bevy); the new `docs/native/bink/` owns the format; [`guacamole-crate-map.md`](../../../docs/native/guacamole-crate-map.md) and [`guacamole-dev-env.md`](../../../docs/native/guacamole-dev-env.md) gain the crate and the reference keys; [`CLAUDE.md`](../../../CLAUDE.md) gains the crate's line.
- **New:** `crates/guac-bink`, a member of the workspace; a `fuzz/` target a decoder; four dev keys, all for the `#[ignore]`d tests: the Bink 2 reference binary, RAD's frame wrapper, the folder RAD's frames land in and the conversion test's output folder ([`guacamole-dev-env.md`](../../../docs/native/guacamole-dev-env.md)).
- **Outside the tree:** the reference binaries, RAD's tools, a Wine prefix used for nothing else and everything they decode, under the research folder's `bink-ref/`.
- **The Mac:** lanes work on a crate with no dependencies, so its builds are seconds; their gate is that crate's and guac-extract's, which depends on it (design decision 12). One full gate runs at the end, when the branch meets 2.0.
