# Bink, as guacamole reads it

The discs' movies are RAD Game Tools' Bink: Bink 1 on Spyro's Adventure and Giants, Bink 2 on the four
later games. `crates/guac-bink` decodes them itself (openspec AW). Guacamole's player still plays
ffmpeg's converted copies until it takes its frames from this crate (the backlog's line), and only then
does the ffmpeg install go. These pages are the format written in our own words, and
[where it comes from](#where-the-format-comes-from-provenance) says who read what.

| Page | Covers | Tables |
|---|---|---|
| [container.md](container.md) | the file: header, audio track tables, frame index, how a frame splits into audio and video packets (both families) | none |
| [audio.md](audio.md) | Bink Audio, the DCT variant | [tables/audio.tables](tables/audio.tables) |
| [video1.md](video1.md) | Bink 1 video, revision `i` | [tables/video1.tables](tables/video1.tables) |
| [video2.md](video2.md) | Bink 2 video, the integer bitstream of revisions `g` and `i` | [tables/video2.tables](tables/video2.tables) |
| [video2f.md](video2f.md) | Bink 2 video, the float bitstream of revision `f` (every rule settled; the decoder written from it equals RAD on every frame of all 18 files, 19,916 of 19,916: openspec AW.14, AW.186) | [tables/video2f.tables](tables/video2f.tables) |
| [colour.md](colour.md) | what RAD's own converter does to a decoded frame, as exact arithmetic: the judge's ruler | none |

## What the six discs hold

Counted off every file's header on 2026-12-10 (495 files found by their first bytes, nothing decoded):

| Game | Bink 1 `BIKi` | `KB2f` | `KB2g` | `KB2i` |
|---|---|---|---|---|
| Spyro's Adventure | 66 | | | |
| Giants | 61 | | | |
| Swap Force | 5 | 17 | 72 | |
| Trap Team | | | | 53 |
| SuperChargers | | 1 | | 86 |
| Imaginators | 1 | | | 133 |
| frames | 138,936 | 19,916 | 93,269 | 317,720 |

- Every Bink 1 file is revision `i` with video flags 0 and ONE keyframe, the first frame.
- No file of either family has an alpha plane.
- Every audio track is the DCT variant (flags `0x5000` mono, `0x7000` stereo) at 48,000 or 44,100 Hz, with
  two 32,000 Hz tracks (Trap Team's `fmv7.mov` and `beenoxlogo.avi`). No RDFT track exists, so the decoder
  refuses RDFT by name instead of carrying code nothing can test.
- Sizes: 1280×720 mostly, then 1024×576, 1040×620, 1280×704, 1024×608, 1024×640, one 640×480 and six
  32×32 placeholders. 1040×620 is the one that isn't a whole number of blocks in either family.
- A file's extension says nothing: Giants' and Trap Team's are `.mov`, four `.bk2` files are Bink 1 (three
  of Swap Force's, one of Imaginators', by the same walk) and one Trap Team movie is named `.avi` (a count
  by extension missed it). The first four bytes decide.

## Where the format comes from (provenance)

The decoder is written SPEC-FIRST (chotchki's call, 2026-12-10): one party reads the sources and writes
these pages, another writes the Rust from these pages and never opens a decoder's source. It's the
oracle rule (observe, write it down in our own words, implement from that) applied to a codec. The
reason is the licences: Bink is proprietary, RAD publishes no bitstream description, and every complete
public description is somebody's decoder, most under a licence this repo can't take code from.

Read for these pages, and nothing else:

1. MultimediaWiki's Bink pages and Kostya Shishkov's posts on codecs.multimedia.cx.
2. FFmpeg's Bink 1 video, Bink Audio and Bink container code (LGPL-2.1-or-later), and the Bink 2
   decoder patches posted to ffmpeg-devel in 2019 and 2020 under the same header.
3. ByroRedux's `bink2` and `binkaudio` crates (MIT), written from the wiki and black-box probes of RAD's
   own DLL and measured bit-exact against it, and `mercs2_bink` (MIT).
4. codingkoala/bink2-decoder's documents (Apache-2.0), as a lead to check and never as an authority.
5. Our own experiments: the discs' files read in place, and reference decoders run as black boxes.

Never read, by the spec's authors or the decoder's: librempeg's Bink 2 source (GPL-3-or-later, which a
GPL-2.0-only repo can't combine with), NihAV (AGPL-3), bink2enc (AGPL-3), binko (no licence), any game
engine's Bink code, RAD's SDK. RAD's binaries are run as documented and never disassembled.

Each rule in a page carries the tag of where it came from (`[ffmpeg:bink.c]`, `[wiki:Bink_Video_2]`,
`[byroredux]`, `[probe:…]`), and an `OPEN:` line marks what no source settled.

The tables are the codec's own constants. They are lifted from the sources above by script, kept in
`tables/*.tables` as plain numbers and compared against the decoder's arrays by a unit test, so nobody
retypes one.

What this is and isn't, said plainly:

- It's a PROCEDURAL clean room, not a legal one. Both parties are AI models, and models like them were
  very probably trained on FFmpeg's source. The decoder's authors work from these pages alone, but
  nobody can rule out that prior knowledge shaped a guess.
- One forbidden source was read once, and we did not use it. A summariser read librempeg's `bink2.c`
  before any rule existed (the options were still being weighed) and reported a handful of facts: how
  the slice count depends on the revision, four frame flag bits, when the loop filter runs. The
  orchestrating session kept them out of every brief, and the Bink 2 page establishes each from a
  source on the list above or from an experiment.
- Whether that is enough for a relicence one day is a question for counsel. Today the crate is
  GPL-2.0-only with the rest of the repo.

## What the decoder is checked against

A page is right when the decoder written from it agrees with a reference on real files.

| Reference | Covers | How exact a match is asked for |
|---|---|---|
| Stock FFmpeg (`/opt/homebrew/bin/ffmpeg`) | Bink 1 video, every audio track of both families | video byte for byte; audio by the pass in [audio.md](audio.md#what-was-checked), which decides (in short: equal sample counts, floats within a bound scaled by the track's peak and looser at the first samples of a track's first block and of the first block after a reset, every value within 1 as 16-bit) |
| A librempeg build outside the tree | Bink 2 revisions `g` and `i` | byte for byte with two of its three known faults reproduced behind test-only switches: 343 of the 344 files, 410,629 frames. As it is, NOT a measure of `g` or of 1024×576 `i` (below); RAD decides each faulted rule. NO measure of revision `f`, keyframes included: as it is it equals the decoder on 133 of the 149 `f` keyframes (all 149 with its two keyframe faults reproduced) and on 1,240 of the 19,767 inter frames, 45 of them outside the six placeholders |
| RAD's own Video Tools under Wine | any file, in RGB only | pixel for pixel, our planes put through [colour.md](colour.md)'s arithmetic (equality since openspec AW.55); the measure of revision `f`, 19,916 of 19,916 frames equal (openspec AW.186) |

librempeg is NOT a measure everywhere. On revision `f` it is none at all, keyframes included. Its inter frames leave
RAD through two faults in residual blocks ([video2f.md](video2f.md) section 11, openspec AW.56), and a frame it gets
wrong is the reference for the rest of its run. Counted 2026-12-11 over all 18 `f` files, the reference as it is
against our decoder as it ships (whose frames equal RAD's on all 19,916, openspec AW.186): it equals ours on 1,240 of
the 19,767 inter frames, 1,195 of them in the six placeholders (`sky1_outro`'s still text 1,050, the five 32×32 files
145) and 45 of the 18,572 in the 12 files with real pictures, every one before the first differing frame of its run
(`clarify-5/fcount.log` in the research folder's `bink-ref/notes/`). In a sampled run `fmv12a` falls to 25.5 dB by
frame 299 (openspec AW.2). On keyframes it is one level off RAD in 1 or 2 samples on 16 of the 149, through its float
arithmetic, which [video2f.md](video2f.md) section 11 pins (a dequantiser order and fused multiply-adds, both needed:
with both reproduced the decoder equals it on all 149 keyframes, with neither on 133), so RAD alone decides `f`. On
`g` and `i` it has three faults, each pinned by experiment in [video2.md](video2.md)'s verification record. It
garbles the 32×32 `g` file (V8), filters the last edge line of the 1024×576 `i` files whatever the map says (V14)
and keeps the half pel of an odd vertical vector in a `g` padding quadrant where RAD drops it (V18). They aren't
corner cases: as it is, it leaves RAD on 71 of the 72 `g` files (the bottom macroblock row of 70 of them, 7,639
frames, plus all 360 frames of the 32×32 one) and on 133,162 frames of 153 of the 154 1024×576 `i` files (from
frame 0 in 42 of them, by up to 97 levels). Only on 1280×720 `i` does it equal RAD on every frame sampled. With the
V14 and V18 faults reproduced the decoder matches it byte for byte on 343 of the 344 files (410,629 frames; the
32×32 file is the one left), and the rule under each fault is RAD's alone. Since [colour.md](colour.md) reproduces
RAD's RGB exactly (openspec AW.55), RAD decides by equality: the decoder equals RAD on every frame of the 71 real
`g` files (92,909), the 154 1024×576 `i` files (180,867), the 32×32 file and the sampled 1280×720 runs (openspec
AW.90, AW.93, AW.13).

The reference binaries, their versions and how each is run are in `REFERENCE.md` under the research
folder's `bink-ref/notes/` (outside the tree, with everything they decode). The disc tests are
`#[ignore]`d and take the references from the environment
([`guacamole-dev-env.md`](../guacamole-dev-env.md)).
