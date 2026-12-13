# Bink 2 video: the integer bitstream (`KB2g`, `KB2i`)

Draft 1, 2026-12-10. Written so that a decoder built from this page alone matches RAD's decoder bit for bit on the
344 integer-bitstream files on the discs (72 `KB2g`, 272 `KB2i`); how far that has been checked, and against what,
is [section 19](#19-verification-record). Every rule says where it comes from; a rule resting on
one source, or on sources that disagree, says so where it stands (test those first); anything not settled
is an `OPEN:` line, ranked in [section 20](#20-open-items-ranked). The older float bitstream of `KB2f`
(18 files) is [Appendix A](#appendix-a-revision-f-notes-for-the-next-document), notes only.

Numeric tables live in [tables/video2.tables](tables/video2.tables), named here in `code` (`scan`,
`dc_mult` and so on). A script extracted every one of them from the sources below and compared ByroRedux's
measured values with the ffmpeg-devel patch's: they agree on every entry ([V10](#19-verification-record)).

Not here: the container (header, frame index, audio and video packets) is [container.md](container.md).
This page starts from one video packet plus four things the container hands over: the revision letter,
width and height, the video flags word and the index's keyframe bit.

## 0. Sources and tags

| Tag | Source | Licence, version |
|---|---|---|
| `[wiki:Bink_Video_2]` | MultimediaWiki, Bink Video 2 (wikitext fetched 2026-12-10) | public documentation |
| `[kostya:pNNN]` | Kostya Shishkov on codecs.multimedia.cx: [p692](https://codecs.multimedia.cx/?p=692) (2014), [p1727](https://codecs.multimedia.cx/?p=1727), [p1729](https://codecs.multimedia.cx/?p=1729), [p1735](https://codecs.multimedia.cx/?p=1735) (2019) | prose, no code |
| `[ffmpeg-devel:bink2.c]`, `[ffmpeg-devel:bink2g.c]`, `[ffmpeg-devel:bink2f.c]` | ["avcodec: add bink2 video decoder"](https://ffmpeg.org/pipermail/ffmpeg-devel/2020-March/258764.html), Paul B Mahol, 2020-03-20: the last revision posted (2019's earlier one was superseded; nothing later reached the list). Every file it adds carries FFmpeg's header, "GNU Lesser General Public License ... either version 2.1 of the License, or (at your option) any later version", copyright Konstantin Shishkov 2014 and Paul B Mahol 2019. Read in full: the archive holds the whole patch (869, 1125 and 1197 lines, matching its diffstat). Its authors called it unfinished (no in-loop filter) | LGPL-2.1-or-later |
| `[ffmpeg:bink.c demuxer]` | FFmpeg master `libavformat/bink.c` | LGPL-2.1-or-later |
| `[byroredux:Pn]`, `[byroredux:STATE]`, `[byroredux:src/<file>]` | [ByroRedux `crates/bink2`](https://github.com/matiaszanolli/ByroRedux/tree/69655af6aacdead6666ba08df4b58ce191672596/crates/bink2) at 69655af6 (2026-11-21): `docs/spec/probes.md` (probe Pn), `docs/spec/STATE.md`, the Rust source. Every rule there came from black-box probes of RAD's own `bink2w64.dll` (Fallout 4's for `KB2g`, Starfield's for `KB2j`); it decodes all 54 of its game files, 74,680 frames, to planes identical to the DLL's | MIT |
| `[koala:SPEC §n]` | [codingkoala/bink2-decoder SPEC.md](https://github.com/codingkoala/bink2-decoder/blob/HEAD/docs/SPEC.md), draft 9 (2026-11-23): written from the ffmpeg-devel patch, then corrected against RAD's player on `KB2n` files through RGB exports (so to within rounding, not bit-exact) | Apache-2.0; a lead, not an authority |
| `[probe:Vn]` | this page's experiments, [section 19](#19-verification-record) | ours |

How the sources rank: for `KB2g`, ByroRedux measured RAD's DLL directly and wins over the patch wherever they
differ. Nobody had measured RAD on `KB2i`; its rules here are the ones `g` and `j` share (both measured by
ByroRedux) plus the patch's revision switches, and this page checked them by decoding the discs' files with a
prototype written from it ([section 19](#19-verification-record)) against two black boxes: a librempeg build of
ffmpeg (planes, compared bit for bit) and RAD's own converter (RGB only; first compared to within its colour
conversion, a largest channel difference of 2, and since [colour.md](colour.md) reproduced that conversion exactly,
pixel for pixel). Where the prototype, librempeg and ByroRedux disagree, RAD's output decided, and the page says so
at the rule. librempeg is wrong in three known places, each named at its rule with the experiment that pins it: the
32 x 32 `g` file ([6.3](#63-slices), V8), the last edge line of the 576-line `i` files ([15.5](#155-edge-maps), V14)
and odd vertical vectors in `g`'s padding quadrants ([13.4](#134-vectors-that-leave-the-picture), V18). They are not
rare: as it is, librempeg leaves RAD on 71 of the 72 `g` files and 153 of the 154 576-line `i` files, and matches it
only on the 1280 x 720 `i` frames sampled (V15). It is the bit-for-bit measure only with the last two of those
faults reproduced, where it equals this page's decode on 343 of the 344 files (the 32 x 32 file is the one left); RAD
is the judge.

## 1. Conventions

- Integers are signed two's complement. `a >> n` on a signed value is an arithmetic shift (rounds toward
  minus infinity). `a << n` multiplies by 2^n. Division appears only on non-negative values.
- `clip8(v)` = `min(max(v, 0), 255)`. `clamp(v, lo, hi)` = `min(max(v, lo), hi)`.
- `med(a, b, c)` = the middle of three values.
- `grad(L, T, TL)` = `clamp(L + T - TL, min(L, T, TL), max(L, T, TL))`: the gradient predictor, clamped to
  the range of its three inputs.
- DC unit: a block DC value `d` stands for a flat block of pixel value `(8d + 32) >> 6`, so eight DC units
  per pixel level (`d = 1024` is mid grey, 128).
- `ceil_to(v, n)` rounds `v` up to a multiple of `n`.

## 2. Revisions

The fourth magic byte picks the bitstream `[byroredux:P30]` `[ffmpeg-devel:bink2.c]`:

| Revision | On the discs | What to do |
|---|---|---|
| `a` to `f` | 18 `f` files | float bitstream: [Appendix A](#appendix-a-revision-f-notes-for-the-next-document). Not this page |
| `g` | 72 files (Swap Force) | this page |
| `h` | none | the patch treats `h` exactly like `i` except that the container has no extra header word `[ffmpeg-devel:bink2.c]` `[ffmpeg:bink.c demuxer]`. Nobody has a sample: refuse it until one turns up |
| `i` | 272 files (Trap Team, SuperChargers, Imaginators; one of them, Trap Team's `beenoxlogo.avi`, hides behind an `.avi` name: walk by the magic, not the extension) | this page |
| `j` | none | ByroRedux decodes it bit-exactly; [section 18](#18-revision-differences) lists what changes from `i`. Decodable from this page plus that list, but untested here: refuse it unless a `j` file turns up |
| `k` and later | none | refuse |

## 3. What comes in from the container

- **Width `W`, height `H`**: the visible picture.
- **Video flags** (header offset 36). `0x10` on every `g` and `i` file on the discs `[probe:V1]`.
  - Bits 0-1 (revision `i` and later): the slice count selector, [section 6.3](#63-slices).
  - Bit 4: no effect on the decoded planes (clearing it changes nothing on `g` or `j` `[byroredux:P34]`), but it
    is the colour range for display: RAD's converter turns the planes of a file with bit 4 into RGB as BT.601
    FULL range, and those of a file without it as BT.601 limited range, upsampling chroma bilinearly from
    sample positions centred between the luma samples (the reference lane's black-box fit of RAD's own
    converter, `bink-ref/notes/REFERENCE.md`; ByroRedux measured the same full-range BT.601 on a bit-4 `j` file
    `[byroredux:P33]`). Six `f` files lack it (Appendix A) and convert as limited range.
  - Bit 20: an alpha plane follows each macroblock's chroma `[ffmpeg-devel:bink2.c]` `[wiki:Bink_Video_2]`.
    No disc file has one. Refuse.
  - Bits 28-30 (`g`): the DLL reports a frame twice as tall, or twice as big each way `[byroredux:P34]`. Refuse.
  - Rule: accept a video flags word whose bits other than 4 (and, for `i`, 0-1) are clear; refuse any
    other. Every disc file passes `[probe:V1]`.
- **The extra header word of `KB2i`** (`0x02040c00` on 218 files, `0x02040300` on 54: all 53 of Trap Team's plus one
  Imaginators file `[probe:V1]`). No source says what it means; FFmpeg skips it as an "unknown new field"
  `[ffmpeg:bink.c demuxer]`. It does NOT pick the slice count (the video flags do; measured on `j`
  `[byroredux:P34]`), and files with either value decode with the same rules to output that matches RAD's
  `[probe:V5,V15]`. Ignore it. (A guess with no source behind it: the bytes read as an encoder version, 2.4.12
  and 2.4.3. Nothing here depends on the guess.)
- **Keyframe bit**: bit 0 of the frame's index entry `[ffmpeg:bink.c demuxer]` `[koala:SPEC §2.2]`. A
  keyframe codes every macroblock as INTRA and reads no block types. Frame 0 of every disc file is a
  keyframe; later ones are sparse (510 in 317,720 `KB2i` frames, 240 in 93,269 `KB2g` frames) `[probe:V1]`.
- **The video packet**: the frame's bytes after its audio packets.

## 4. Geometry

```
PW  = ceil_to(W, 32)     PH  = ceil_to(H, 32)       the coded (padded) picture
MBW = PW / 32            MBH = PH / 32              macroblocks across and down
H16 = ceil_to(H, 16)                                the vertical motion and filter bound
```

- Three planes, all kept at padded size and all decoded: **Y** (PW x PH), then the two chroma planes **C1**
  and **C2** (PW/2 x PH/2 each). C1 is coded first in every macroblock and is Cr (V); C2 is Cb (U): RAD's DLL
  orders its planes Y, Cr, Cb and the plane after Y moves red `[byroredux:P1c,P33]`; the patch writes the
  first chroma into Cr `[ffmpeg-devel:bink2g.c]`; koala checked the colours against RAD `[koala:SPEC §6]`;
  the reference binary and RAD's converter agree `[probe:V5,V15]`. For a `yuv420p` output (Y, U, V) write Y, then C2, then C1.
- The padding is real picture: it is decoded like the rest, motion compensation reads it, the filters run
  over it, and pixels below `H` reach visible ones through DC prediction and the filters. Keep the whole
  padded frame as the reference.
- **Output**: the top-left `W x H` of Y and `ceil(W/2) x ceil(H/2)` of each chroma plane. (Every `g` and `i`
  size on the discs has even sides. Of them only 1040 x 620 is not a multiple of 32 across: PW 1056, PH 640,
  H16 624. 1280 x 720 has PH 736 and H16 720. 1024 x 576 has no padding at all.)
- A **macroblock** (MB) covers 32 x 32 Y pixels and 16 x 16 of each chroma plane; MBs run in raster order. A
  MB splits into four **quadrants**, numbered 0 top-left, 1 top-right, 2 bottom-left, 3 bottom-right: 16 x
  16 of Y and 8 x 8 of each chroma plane. Quadrants carry the motion vectors.
- **Blocks** are 8 x 8. A MB has 16 Y blocks coded in the order `luma_block_pos` gives: block `k` sits at row
  `luma_block_pos[k] >> 2`, column `luma_block_pos[k] & 3` of the MB's 4 x 4 grid, which runs two by two
  inside each quadrant, quadrants in order 0, 1, 2, 3 `[wiki:Bink_Video_2]` `[byroredux:P4,P5]`
  `[ffmpeg-devel:bink2.c]`. Each chroma plane has 4 blocks in raster order (0 top-left, 1 top-right, 2
  bottom-left, 3 bottom-right).
- Each plane has a frame-wide **block grid**: Y (PW/8) x (PH/8), chroma (PW/16) x (PH/16). DC prediction,
  the filters and the per-block state of [section 15.2](#152-block-state) all live on it.

## 5. The bit reader

- The video packet is a byte string read least significant bit first: bit 0 of byte 0, bit 1, ..., bit 7,
  then bit 0 of byte 1 `[wiki:Bink_Video_2]` `[byroredux:P3, src/bits.rs]` `[ffmpeg-devel:bink2.c]`.
  Reading 32-bit little-endian words and taking their bits from bit 0 up is the same thing; the refill size
  is free.
- `bits(n)` puts the first bit read in bit 0 of the result. `bits(0)` = 0. `bit()` = `bits(1)`.
- `ones(max)`: count 1 bits until a 0 bit, which is consumed. If `max` 1 bits come first, stop there and
  consume nothing more. `zeros(max)`: the same with 0 and 1 swapped.
- `code(T)`: one codeword of code table `T`. Each code table in
  [video2.tables](tables/video2.tables) gives every symbol's code length and code value, with the FIRST bit
  read in bit 0 of the value; read bits one at a time until the bits so far equal some symbol's code of that
  length. All three code tables are complete prefix codes (Kraft sum exactly 1) `[probe:V9]`: every bit
  string decodes, so there is no "invalid code" case.
- Positions count from bit 0 of the video packet. Slices start on 32-bit boundaries of that count
  ([section 6.3](#63-slices)).
- Past the end of the packet: refuse a frame whose macroblocks read past the packet's last bit. RAD's
  encoder never does that: none of ByroRedux's 74,680 frames reads even one bit past `[byroredux:STATE]`,
  and every frame decoded here ends 0 to 31 bits before the packet's end `[probe:V4,V5]`.

## 6. The video packet

### 6.1 Layout

```
u32 LE   frame flags
u32 LE   slice offsets, slices 2 .. S          (S - 1 words)
...      bitstream, from byte 4*S:
           [revision i, frame flag 16]  the edge maps          (section 15.5)
           slice 1's macroblocks; slice 2's from the next 32-bit boundary; ...
```

**S**, the number of packet words:
- `g`: S = 2, ALWAYS, even when the picture is under 4 MB rows tall and has one slice; the offset word is
  then still there (0 on the discs) `[byroredux:P2,P22]` `[probe:V8]`. The patch reads only the flags word
  for a one-slice `g` frame `[ffmpeg-devel:bink2.c]`, and so does the reference binary: that turns the
  discs' 32 x 32 `KB2g` file into a grey block and chroma noise, while two words decode it to the clean black
  frames ByroRedux's black-keyframe grammar predicts, which is what RAD shows on all 360 `[probe:V8,V15]`.
- `i` (and `h`, `j`): S = `slice_count[video flags & 3]`, i.e. 2, 3, 4 or 8 `[ffmpeg-devel:bink2.c]` (single
  source for the table; ByroRedux measured `j` at 2, or 4 with video flags bit 1, consistent with it
  `[byroredux:P30]`). Every disc `KB2i` file has `video flags & 3 = 0`: two slices, two words.

The offset words give the byte offset (from the packet start) where each later slice begins. A decoder does
not need them: RAD's `g` decoder ignores them and starts each slice at the next 32-bit boundary after the
previous slice's last macroblock (offset words of 0, 9999 or a wrong value decode the same) `[byroredux:P22]`.
On the discs they always agree with that boundary: all 410,989 `g` and `i` frames have offset words inside
the packet and 4-aligned `[probe:V3]`, and every frame decoded here started slice 2 exactly at its offset word
`[probe:V4,V5]`. Use them to start slices in parallel (checking each start afterwards, as ByroRedux does
`[byroredux:STATE]`) and as a desync alarm.

"The next 32-bit boundary" means AT OR AFTER: with `end` the position just past the previous slice's last bit, the
next slice starts at `(end + 31) & ~31`. A slice that ends exactly on a multiple of 32 is followed directly by the
next one, with no padding bits and no padding word between them. ByroRedux aligns this way
`[byroredux:src/bits.rs]` and found that padding inserted between the slices breaks slice 2 in the DLL
`[byroredux:P22]`. On the discs, every frame decoded here whose slice 1 ended exactly on a multiple of 32 (24
frames, 11 `g` and 13 `i`) has its offset word naming that same byte, never the word after it `[probe:V17]`.

### 6.2 Frame flags

| Bit | Meaning | Revisions | Source |
|---|---|---|---|
| 0-7 | flat-block smoother threshold, in pixel levels; 0 = smoother off ([15.3](#153-the-flat-block-smoother)) | g, i | `[byroredux:P15,P29]` `[koala:SPEC §3.2]` |
| 13 | must be set: the `g` DLL decodes nothing without it | g, i | `[byroredux:P8]`; `[kostya:p1727]` describes 0x2000 as selecting the newer bitstream syntax |
| 14 | no edge filtering across vertical block edges, both stages ([14](#14-the-residual-edge-filter), [15.4](#154-the-frame-edge-filter)) | g, i | `[byroredux:P31]` `[koala:SPEC §4.10]` |
| 15 | no edge filtering across horizontal block edges, both stages | g, i | same |
| 16 | edge maps precede slice 1 ([15.5](#155-edge-maps)) | i (and j) | `[byroredux:P32]` (j) `[ffmpeg-devel:bink2.c]` `[koala:SPEC §3.3]` `[probe:V5]` |
| 17 | vectors leaving the picture are clamped ([13.4](#134-vectors-that-leave-the-picture)); without it, the `g` rule | i (and j) | `[byroredux:P30]` (j) `[probe:V16]`; see the `OPEN:` there |
| 18 | `j` only: no residual edge filter, no luma CBP codebook bit when the CBP is 0, a wider residual DC range | j | `[byroredux:P30]`. The patch and koala tie the CBP rule to this bit instead of the revision. Never set on the discs; in an `i` frame RAD does something else with it, so refuse (Rules below) `[probe:V19]` |

What the discs carry, every frame of every file `[probe:V2]`:

| Revision | Frame flags words (frames) |
|---|---|
| `g` | `0x2018` (86,962), `0xe000` (6,288), `0x20ff` (19) |
| `i` | `0x32018` (213,109), `0x2e000` (79,559), `0x36018` (19,497), `0x2e018` (4,225), `0x3a018` (1,199), `0x320ff` (109), `0x3a0ff` (17), `0x2e0ff` (5) |

(Keyframes included; they use the same values. The per-game split is in the probe log.) So in `i`: bits 13 and 17 are
on every frame and bit 18 on none; every frame with edge filtering in some direction (bit 14 or 15 clear) has
bit 16, and every frame without bit 16 has both 14 and 15 set. In `g`: bits 16-18 never appear. The low byte is
0x18 or 0 (0xff on 150 frames): the smoother threshold is 24 pixel levels, or 255.

Rules, by the frame's revision. Every bit has one; this line is what [section 20](#20-open-items-ranked) means by a
flag "listed", so a bit it ignores is listed, not refused.

- `g`: bits 0-7, 14 and 15 as the table says. Refuse a frame without bit 13, or with bit 16 (no `g` file has it and
  what `g` would do with it is unmeasured). Ignore bits 17 and 18: the `g` DLL does `[byroredux:P30]`.
- `i`: bits 0-7 and 14-17 as the table says. Refuse a frame without bit 13, or with bit 18 `[probe:V19]`.
- Both: ignore bits 8-12 and 19-31 (never set on the discs, meaning unknown).

Why an `i` frame with bit 18 is refused: RAD does something with it, and it is neither ignoring the bit nor `j`'s
three changes. A disc `i` keyframe with the bit set comes out of RAD's converter with all of slice 1 changed (two
MB rows of garbage, then zero planes for the rest of the slice); a flagged inter frame turns its residual edge
filter off as `j` does, then leaves both `j`'s rules and `i`'s, and RAD abandons its slices the same way
`[probe:V19]`. Decoding it either way gives a wrong picture; refusing keeps the previous reference. 9.2, 11.3, 14
and section 18 state `i`'s codebook bit, its +-1023 clamp and its residual filter by revision, for the frames that
are decoded. `OPEN:` what RAD's `i` decoder parses under bit 18. A real `i` or `j` stream that sets it, or RAD's
DLL through its API, would settle it; no disc frame sets it `[probe:V2]`.

### 6.3 Slices

A slice is a band of whole MB rows decoded with fresh state ([section 7](#7-state)). Which rows:

- **`g`**: MBH < 4: one slice, all rows. Otherwise two: rows `[0, MBH/2)` and `[MBH/2, MBH)`, the division
  rounding DOWN `[byroredux:P22]` (measured on heights 96 to 250, and a 720-line file splits at row 11). The
  patch's `((H/2 + 16) & ~31) / 32` `[ffmpeg-devel:bink2.c]` gives the same row for every `g` size on the
  discs (620: 10, 720: 11, 32: one slice) but differs when H is an odd multiple of 32 (H = 160: ByroRedux
  measured 2, the formula gives 3).
- **`i`** (and `h`, `j`), with S slices:
  ```
  start = 0; end = PH + 32*S - 1
  for k in 0 .. S-2:
      start += ((end - start) / (S - k)) & ~31     // integer division, then down to a multiple of 32
      end   -= 32
      first_row[k + 1] = start / 32
  first_row[0] = 0;  slice k covers first_row[k] .. first_row[k+1] - 1, the last one up to MBH - 1
  ```
  `[ffmpeg-devel:bink2.c]`. With S = 2 the first slice gets `ceil(MBH/2)` rows, one MORE than `g` when MBH is
  odd: a 720-line `KB2i` frame (MBH 23) splits into rows 0-11 and 12-22. The `g` split desynchronises slice 2
  of a 720-line `KB2i` keyframe at once; this one lands slice 2 on its offset word and the frame's last MB on
  the packet's last bits `[probe:V7]`, and every 720-line `KB2i` frame decoded here does the same
  `[probe:V5]`. With S = 4 it gives the "first slices take the extra rows" split ByroRedux measured on `j`
  (34 rows: 9, 9, 8, 8) `[byroredux:P30]`. A slice with no rows (possible with large S on short pictures)
  reads nothing and takes no alignment `[byroredux:src/lib.rs]`.
- Slice 1 starts at byte 4*S, after the edge maps if there are any; later slices start on the 32-bit
  boundary of 6.1, at or after the previous slice's end (4*S is a multiple of 4, so the boundary is the same
  counted from the packet or from the bitstream start). The bits up to the boundary, 0 to 31 of them, are padding.
- A picture smaller than a slice, worked through on the discs' 32 x 32 `KB2g` file (the reference binary's first fault,
  6.1): PW = PH = H16 = 32, one MB. Two packet words, the second 0; one slice of one row, so no
  alignment and no second slice; MB data from bit 64. Every vector bound is N = 32 (whole pel valid for
  s in 0..16, half pel for 2..12, 13.4). The filters still run over the whole 32 x 32 (vertical edges at x = 8, 16,
  24; horizontal ones at y = 8, 16, 24, all above H16). Keyframes are 38 bits, inter frames one 3-bit SKIP, and the
  picture is black, as RAD shows `[probe:V8,V15]`. A one-row `i` picture with S = 2 gives `first_row[1]` = 1 = MBH:
  slice 2 is empty, reads nothing and takes no alignment.

## 7. State

What lasts how long. Left, top and top-left MB mean (mbx-1, mby), (mbx, mby-1) and (mbx-1, mby-1); a neighbour
is **available** only if it lies inside the picture and in the current slice (its row at or after the
slice's first row).

| State | Lives for | Starts as |
|---|---|---|
| intra-quantiser map and residual-quantiser map (a value per MB) | slice | empty |
| quadrant vectors (a vector per quadrant) | slice | empty |
| six CBP histories: intra Y, C1, C2 and residual Y, C1, C2 | MB row | the row's first MB sees 0 |
| block-type list | MB row | `[MOTION, RESIDUAL, SKIP, INTRA]` `[byroredux:P20]` `[wiki:Bink_Video_2]` `[ffmpeg-devel:bink2g.c]` |
| per-block state of each plane: DC, AC count, intra flag ([15.2](#152-block-state)) | frame | empty |
| quadrant vectors for the frame filter (a frame-wide copy of the coded vectors) | frame | (0, 0) |
| the reference picture | stream | replaced by each decoded frame, after its filters |

Nothing predicts across a slice's top edge `[byroredux:P17,P22]`, so slices decode independently once their
start bits are known `[koala:SPEC §4.1]`. A keyframe resets nothing beyond that (everything already restarts
per frame or slice); it simply needs no reference. An inter frame needs the previous decoded frame.

## 8. Macroblock layer

### 8.1 Block type (inter frames only)

Keyframes read no type: every MB is INTRA. In an inter frame each MB starts with an index into its row's
block-type list:

| Bits in read order | List entry |
|---|---|
| `1` | 0 |
| `01` | 1 |
| `001` | 3 |
| `000` | 2 |

(`zeros(3)`: 0 zeros gives entry 0, 1 gives 1, 2 gives 3, 3 gives 2.) After reading entry `j > 0` swap
entries `j-1` and `j`: the type moves one place toward the front `[byroredux:P20]` (every type at every
position) `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]`.

### 8.2 The four types, in bitstream order

**INTRA** (every MB of a keyframe; a list type in inter frames):
1. Inter frames only: give the four quadrants their predicted vectors as if four zero deltas had been coded
   ([13.2](#132-prediction)). Nothing is read `[byroredux:P23]` `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]`.
2. `dq` ([9.1](#91-quantiser-delta)); `q = predicted intra q + dq` ([section 10](#10-quantiser-prediction)).
3. Y: luma CBP ([9.2](#92-luma-cbp)) against the intra-Y history; the DC flag and DC levels
   ([9.4](#94-dc-levels)); the AC data of each coded block ([9.5](#95-ac-block)) in block order.
4. C1: chroma CBP ([9.3](#93-chroma-cbp)) against the intra-C1 history; DC flag and levels; AC.
5. C2: the same, against the intra-C2 history.
6. Reconstruct each plane: DCs ([11.2](#112-intra-dc-prediction)), AC dequantisation and transform
   ([section 12](#12-ac-coefficients-and-the-transform)), PUT.

**SKIP**: reads nothing. All four vectors are (0, 0); predict exactly as a MOTION MB with four zero vectors,
edge adjustment included ([13.4](#134-vectors-that-leave-the-picture)) `[byroredux:src/inter.rs]`
`[koala:SPEC §4.2]`: a quadrant wholly below H16 is fetched from higher up, not copied from its own place.

**MOTION**: vectors ([9.6](#96-motion-vectors)), prediction ([13.2](#132-prediction)), motion compensation of
all three planes ([13.5](#135-luma-interpolation), [13.6](#136-chroma-interpolation)).

**RESIDUAL** (motion plus a correction):
1. Vectors, prediction, motion compensation, as MOTION.
2. `dq`; `q = predicted residual q + dq`.
3. Y: luma CBP against the residual-Y history; DC flag and levels; AC of each coded block.
4. One bit, **chroma present**. If 1: C1 (chroma CBP against the residual-C1 history, DC flag and levels, AC)
   then C2 the same. If 0: no chroma residual, and this MB's residual-C1 and residual-C2 histories become 0
   `[byroredux:P20,P21,P28]` `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]`.
5. Reconstruct each coded plane's residual ([11.3](#113-residual-dc-prediction), [12](#12-ac-coefficients-and-the-transform)),
   run the residual edge filter ([section 14](#14-the-residual-edge-filter)), ADD to the prediction with `clip8`.

The prediction depends only on the reference and the vectors, so reconstruction may wait until the MB's last
bit is read.

### 8.3 After every non-INTRA MB (inter frames)

1. Compute the **offered DC** of each of its blocks in all three planes from the MB's reconstructed pixels
   ([11.4](#114-the-dc-a-non-intra-block-offers)). Later INTRA MBs predict from them.
2. **Hold** what it did not code, so later MBs can predict from it `[byroredux:P23,P26,P28]`
   `[ffmpeg-devel:bink2g.c]`:

| MB type | intra q map | residual q map | intra CBP histories | residual CBP histories |
|---|---|---|---|---|
| INTRA | the coded q | its prediction | the coded CBPs | the left MB's (0 at a row start) |
| SKIP, MOTION | its prediction | its prediction | the left MB's | the left MB's |
| RESIDUAL | its prediction | the coded q | the left MB's | Y: the coded one. C1, C2: the coded ones, or 0 when chroma present = 0 |

"Its prediction" is what [section 10](#10-quantiser-prediction) predicts for this MB in that map. Holding the
left MB's CBP makes each history the last CBP of its kind coded in the row (0 if none yet). A keyframe has
only the INTRA row of this table.

## 9. Elements

### 9.1 Quantiser delta

```
n = zeros(4)                         // counts 0 bits; a 1 ends it
if n == 3:   n += bit()              // 3 or 4
elif n == 4: n += bits(5) + 1        // only when zeros() hit its limit: 5 .. 36
if n != 0 and bit() == 1: n = -n
dq = n
```
`[wiki:Bink_Video_2]` `[byroredux:P10]` `[ffmpeg-devel:bink2g.c]`. This unary counts ZEROS; the DC and AC
level codes count ones `[byroredux:P10]`.

### 9.2 Luma CBP

A CBP is a 32-bit word: bit `k` (k < 16; < 4 for chroma) says block `k` has AC data, bit `16 + k` picks the
second AC run code table for block `k`. `prev` is the history ([8.3](#83-after-every-non-intra-mb-inter-frames)).

```
c = popcount(prev & 0xFFFF); flip = 0
if c >= 8: c = 16 - c; flip = 0xFFFF
p = 0
if bit() == 0:
    if c >= 4: p = bits(16)
    else:
        for g in 0 .. 3:                      // nibble g = blocks 4g .. 4g+3
            if bit() == 0: p |= bits(4) << 4g
p ^= flip
if bit() == 1: p |= p << 16                  // the codebook bit; g and i ALWAYS read it
cbp = p
```
`[wiki:Bink_Video_2]` `[byroredux:P8,P10]` `[ffmpeg-devel:bink2g.c]`. `j` drops the codebook bit when `p` is 0
`[byroredux:P30]`; the patch and koala drop it when `p` is 0 AND frame flag 18 is set. `i` always reads it:
the `j` variant desynchronises the first `KB2i` keyframe tried inside slice 1, the always-read rule decodes it
to its exact slice ends and to the reference binary's picture `[probe:V6]`. (Flag 18 never appears in `i`, so
the patch's rule agrees.)

### 9.3 Chroma CBP

```
if bit() == 1:                                // reuse
    cbp = (prev & 0xF0000) | chroma_cbp_reuse[prev & 0xF]
else:
    p = bits(4)
    if bit() == 1: p |= p << 16
    cbp = p
```
`[wiki:Bink_Video_2]` `[byroredux:P10]` `[ffmpeg-devel:bink2g.c]`. `chroma_cbp_reuse[x]` is 15 when `x` has two
or more bits set, else 0. On reuse the codebook bits come from `prev` unchanged.

### 9.4 DC levels

Every plane of a MB carries a **DC flag** bit; only if it is 1 follow one DC level per block of the plane (16
for Y, 4 for chroma) in block order. Otherwise every level is 0 and the DCs are pure prediction. One level:

```
n = ones(11)
if n == 11: bit()                           // one more bit, consumed and ignored
v = n
if n >= 4: v = (1 << (n - 3)) + bits(n - 3) + 2
if v != 0 and bit() == 1: v = -v            // the sign comes after the magnitude bits
```
`[byroredux:P6,P7,P27]`. Values 0-3 code themselves; prefixes 4 to 11 code 4-5 up to 258-513.

The eleventh-one rule rests on ByroRedux alone (one real Fallout 4 frame and three probe streams
`[byroredux:P27]`). The patch reads up to 12 ones (`ones(12)`), which agrees whenever the 12th bit is 0;
the wiki writes `get_unary(0, 11)` without the extra bit. The discs don't decide between them: of 2,187,196 DC levels
in two `g` clips, 33 reach eleven ones and every one is followed by a 0, which both readings take the same way; the
`i` clips decoded here have none `[probe:V12]`.

### 9.5 AC block

For each block `k` of the plane, in block order, whose CBP bit `k` is set (the others read nothing and have no
AC). The run code table is `ac_run_code1` when CBP bit `16 + k` is set, else `ac_run_code0`
`[byroredux:P11]` `[ffmpeg-devel:bink2g.c]` (the patch tests the codebook bits of the whole group of 4 blocks;
for any CBP the readers above produce, that is the same bit).

```
i = 1                   // scan index; 0 is the DC
free = 0                // coefficients still to come without a run code
while i < 64:
    if free > 0:
        free -= 1; run = 0
    else:
        s = code(run table)
        if s == 12: stop                           // end of block
        if s <= 10: run = s
        if s == 11: run = bits(6)
        if s == 13: run = 0; free = 6              // this coefficient and 6 more in a row
    i += run
    if i >= 64: stop
    m = ones(12) + 1                               // 1 .. 13
    if m >= 4: m = (1 << (m - 3)) + bits(m - 3) + 2
    if bit() == 1: m = -m                          // always read: levels are never 0
    the level at scan index i is m
    i += 1
```
`[byroredux:P11,P16]` `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]` (the wiki's listing reads the level
before the run; ByroRedux's probes and the patch read the run first, and the discs decode that way
`[probe:V4,V5]`). The block's **AC count** is the number of levels read ([15.2](#152-block-state)). A run
that overshoots ends the block without a level. Reading one more bit after 12 level ones changes nothing in
any file ByroRedux has `[byroredux:P27]`; read none. No level on the discs decoded here reaches 12 ones (0 of
22,011,777) `[probe:V12]`.

### 9.6 Motion vectors

```
count = (bit() == 1) ? 1 : 4
dx[0 .. count-1] = component() each        // all x components first
dy[0 .. count-1] = component() each        // then all y components
component():
    s = code(mv_code)                      // its value column, or the escape (symbol 15)
    if s is not the escape: return value
    u = zeros(12)
    t = bits(u + 4)
    mag = (8 << u) + (t >> 1)
    return (t & 1) ? mag : -mag
```
`[byroredux:P20,P21]` `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]`. Units: half luma pixels (quarter chroma
pixels). The patch writes the escape as `t + 2^(u+4) - 1`, halved, odd meaning negative: the same mapping.
(The wiki's escape drops the `- 1` on the negative branch; both implementations disagree with it.)

## 10. Quantiser prediction

Two maps per slice, one value per MB: intra q and residual q. INTRA MBs code into the intra map, RESIDUAL MBs
into the residual map, and every MB holds a value in both ([8.3](#83-after-every-non-intra-mb-inter-frames)).
Prediction for a MB in either map:

| Available neighbours | Prediction |
|---|---|
| neither left nor top (the slice's first MB) | 16 |
| left only (the slice's first row) | left |
| top only (column 0) | top |
| both | `med(left, top, top-left)` |

`[byroredux:P17,P23]` (240 of 240 MBs of a real frame) `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]` (the 16).
The plain median, NOT the gradient predictor `[byroredux:P17]`.

A coded q outside 0..36 is an error: refuse the frame `[ffmpeg-devel:bink2g.c]`. (RAD's DLL turns q >= 37 into
output nobody has reproduced `[byroredux:P29]`, and the tables end at 36.) Predictions of in-range values stay
in range.

## 11. DC values

### 11.1 Dequantisation

```
qd   = max(q, 8)                                   // the DC quantiser has a floor of 8
mag  = (|level| * dc_mult[qd] + 512) >> 10
delta = (level < 0) ? -mag : mag                   // magnitude first, then the sign
```
`[byroredux:P13,P16,P28]` (7,587 measured (q, level) pairs over q 0..36, 0 misses). `dc_mult[q] =
((dc_root[q & 3] << (q >> 2)) + 256) >> 9`: 4 x 2^(q/4) x 1024 from 19-bit fixed-point roots; the patch's own
table holds the same 37 numbers `[ffmpeg-devel:bink2.c]` `[probe:V10]`. The patch multiplies the signed level
(`(level * dc_mult + 512) >> 10`), which differs from magnitude-first only when `|level| * dc_mult` is an odd
multiple of 512; magnitude-first is the measured one `[byroredux:P13]`.

### 11.2 Intra DC prediction

INTRA blocks predict across the frame-wide block grid of their plane, MB edges included `[byroredux:P14,P17]`
`[ffmpeg-devel:bink2g.c]`. For each block in coding order (Y: `luma_block_pos` order; chroma: raster) take its
left (L), top (T) and top-left (TL) blocks in the grid. L is available unless the block is in grid column 0;
T and TL are available unless the block is in its slice's first block row (TL also needs a column to the
left). The coding order guarantees every available neighbour is already decoded. A neighbour's value is its
DC if it belongs to an INTRA MB, its offered DC ([11.4](#114-the-dc-a-non-intra-block-offers)) otherwise.

| Available | Prediction P |
|---|---|
| none | 1024 |
| L only | L |
| T only | T |
| L and T (then TL is too) | `grad(L, T, TL)` |

`dc = clamp(P + delta, 0, 2047)`, and the clamped value is what later blocks predict from `[byroredux:P26]` (the
0 end confirmed on a real file; 2047 is assumed and never reached `[byroredux:STATE]`). The wiki agrees on the
gradient form and the order but says 1023 for the first block; the DLL says 1024 `[byroredux:P12,P14]`. The
patch's two-predictor form `min(max(A, B), max(min(A, B), 2A - B))` always equals A, so it agrees with the
table's one-neighbour rows.

### 11.3 Residual DC prediction

RESIDUAL MBs predict inside the MB only, starting from 0 `[byroredux:P21]` `[ffmpeg-devel:bink2g.c]`: the table
of 11.2 over the MB's own block grid (nothing outside the MB is ever available), with 0 in place of 1024.
`dc = clamp(P + delta, -1023, 1023)`, and the clamped value predicts later blocks `[byroredux:P27]`
`[ffmpeg-devel:bink2g.c]` (`j` drops this clamp, [section 18](#18-revision-differences)).

### 11.4 The DC a non-intra block offers

For every 8 x 8 block of a SKIP, MOTION or RESIDUAL MB, after the MB is reconstructed (residual added) and before
any frame filter:

```
avg(x, y) = (x + y + 1) >> 1
for each of the block's 8 pixel columns, pixels p0 .. p7 top to bottom:
    col = avg(avg(avg(p0, p1), avg(p2, p3)), avg(avg(p4, p5), avg(p6, p7)))
offered DC = the sum of the 8 col values
```
`[byroredux:P23]` (fitted on 192 cases and unique among every halving order tried; a plain mean fails)
`[ffmpeg-devel:bink2g.c]` (the same cascade) `[wiki:Bink_Video_2]` ("the average is calculated on those
blocks"). It is 8 x the block's mean, in DC units, from the current frame's pixels. Only INTRA blocks of
inter frames read it.

## 12. AC coefficients and the transform

### 12.1 Dequantisation

Each coded block's 8 x 8 coefficient array starts at zero, so every raster position that no level lands on is 0:
the patch clears each block's 64 entries before reading its AC `[ffmpeg-devel:bink2g.c]` and ByroRedux builds the
transform's input from a zeroed array plus the levels read `[byroredux:src/idct.rs]`. A block with no AC (CBP bit
clear) is all zero but its DC term (12.2). The level at scan index `i` lands at raster position `pos = scan[i]`
(row = vertical frequency; `scan` is the JPEG zig-zag):

```
coef[pos] = (((level * M[q & 3][pos]) << (q >> 2)) + 64) >> 7          // signed, floored
```
`[byroredux:P12,P13,P16]` `[ffmpeg-devel:bink2g.c]` `[wiki:Bink_Video_2]`. Unlike the DC, the sign is inside: a
negative level floors toward minus infinity `[byroredux:P16]`. Matrices `M`:

| MB type, plane | Table |
|---|---|
| INTRA, Y | `ac_mult_intra_luma` |
| INTRA, C1 and C2 | `ac_mult_intra_chroma` |
| RESIDUAL, any plane | `ac_mult_inter` |

ByroRedux measured these (P13 Y, P18 chroma, P21 inter; a few chroma and inter entries were picked among
measured candidates, then confirmed by bit-exact real frames); the patch holds the same numbers in its
transposed storage `[probe:V10]`. Residual chroma using the inter table is checked only through whole-file
bit-exactness `[byroredux:P21]`, and the patch agrees. Compute the product in 64 bits. The largest a stream can
make: a level reaches 2049 (9.5) and the shift reaches 9 only at q 36, which reads row 0 (36 & 3 = 0), whose largest
entry is 13768 (`ac_mult_intra_luma`), so 2049 x 13768 << 9 = 14,443,843,584 (112,842,528 after the `>> 7`). The
largest entry of any row, 23155 (row 3), meets a shift of 8 at most (q 35): 2049 x 23155 << 8 = 12,145,816,320. Both
pass 32 bits before the `>> 7`; the results fit in 32.

### 12.2 The DC term

`coef[0] = 8 * dc + 32`, `dc` being the block's final DC from section 11 `[wiki:Bink_Video_2]` `[byroredux:P12]`
`[ffmpeg-devel:bink2g.c]`. The +32 is the rounding of the transform's final `>> 6`.

### 12.3 Inverse transform

A 1-D pass maps `s0 .. s7` to eight outputs, with `A(v) = v + (v >> 2)`, `B(v) = v >> 1`,
`C(v) = v - (v >> 2) - (v >> 4)`, `D(v) = v + (v >> 2) - (v >> 4)`, `E(v) = v >> 2`:

```
even half                          odd half
e0 = s0 + s4                       g = s3 + s5;   h = s3 - s5
e1 = s0 - s4                       u = s1 + g;    w = s1 - g
p  = A(s2) + B(s6)                 r = h + s7;    t = h - s7
m  = B(s2) - A(s6)                 o0 = D(u) + E(r)
E0 = e0 + p;   E3 = e0 - p         o3 = E(u) - D(r)
E1 = e1 + m;   E2 = e1 - m         o1 = w + C(t)
                                   o2 = C(w) - t
out = [E0+o0, E1+o1, E2+o2, E3+o3, E3-o3, E2-o2, E1-o1, E0-o0]
```
`[wiki:Bink_Video_2]` `[byroredux:P12]` `[ffmpeg-devel:bink2g.c]`.

1. Run the pass on each ROW of the coefficient array (along the horizontal frequencies), no shift.
2. Run it on each COLUMN of the result.
3. Shift every value `>> 6`.

Rows first is measured; columns first fails `[byroredux:P12]` (63 of 63 single-coefficient blocks). The patch
stores the array transposed and names its passes the other way round: the same computation. There is no
rounding between the passes; the +32 of the DC term is the only one. A block with no AC comes out flat at
`(8*dc + 32) >> 6` by this same arithmetic, so that shortcut is exact.

Width: the patch keeps intermediates in 16 bits; ByroRedux uses 32 (64 once a coefficient reaches 2^24) and is
bit-exact on all its files. Use at least 32. `OPEN:` what RAD does when an intermediate leaves 16 bits:
ByroRedux has one probe keyframe of extreme high-frequency levels its arithmetic does not reproduce
`[byroredux:STATE]`; no game file comes near.

### 12.4 Put and add

- INTRA: `pixel = clip8(out)`.
- RESIDUAL: `out` is a residual, kept unclamped through the residual edge filter ([section 14](#14-the-residual-edge-filter)),
  then `pixel = clip8(prediction + residual)` `[byroredux:P21,P25]`.

## 13. Motion

### 13.1 Vectors per MB

A MOTION or RESIDUAL MB codes one vector (all four quadrants take it) or four (quadrants 0 to 3)
([9.6](#96-motion-vectors)); each coded component is a delta against a prediction. SKIP has four (0, 0)
vectors; INTRA in an inter frame four predicted vectors with zero deltas.

### 13.2 Prediction

On the slice's quadrant grid, quadrant k of MB (mbx, mby) is (qx, qy) = (2*mbx + (k & 1), 2*mby + (k >> 1)), and
`top` = 2 x the slice's first MB row. `V(qx, qy)` is a stored final vector (prediction + delta), never an
edge-adjusted one. Per component:

| Where | Predictor |
|---|---|
| qx > 0 and qy > top | `med(V(qx-1, qy), V(qx, qy-1), V(qx-1, qy-1))` |
| qy = top, qx = 1 | `V(0, top)` |
| qy = top, qx >= 2 | `med(V(qx-1, top), V(qx-2, top), V(qx-1, top+1))` |
| qx = 0, qy = top+1 | `V(0, top)` |
| qx = 0, qy >= top+2 | `med(V(0, qy-1), V(0, qy-2), V(1, qy-1))` |
| qx = 0, qy = top | (0, 0) |

Order: quadrants 0, 1, 2, 3, except in the slice's first MB row, where it is 0, 2, 1, 3 (quadrant 1 there needs
quadrant 2). A one-vector MB takes quadrant 0's predictor and stores `predictor + delta` in all four.
`[byroredux:P21,P22]` (the inner rule fits 15 of 15 random four-vector MBs, the edge rules 70 of 70, the slice's
first MB 14 of 14) `[ffmpeg-devel:bink2g.c]` (the same medians, written per edge case) `[koala:SPEC §4.6]`.
Three sources agree.

### 13.3 What the vectors feed

- The coded vectors (13.2) predict later vectors and feed the frame edge filter ([15.4](#154-the-frame-edge-filter)).
- Motion compensation uses each quadrant's vector after the edge adjustment of 13.4. Chroma uses the adjusted
  LUMA vector `[byroredux:P22]`.

### 13.4 Vectors that leave the picture

Per quadrant and per axis: `p0` = the quadrant's luma origin on that axis (x0 or y0), `m` = the vector
component in half pels, `N` = the axis bound, **PW** across and **H16** down `[byroredux:P22]` (measured: widths
70 and 80 behave as 96 = PW; heights 70, 80, 96 as 80, 80, 96 = H16). `s = p0 + (m >> 1)` is the integer source
start.

**`g`** `[byroredux:P22]` (384 of 384 and 720 of 720 random-field quadrants; every probe frame bit-exact):
```
m even:  keep m if 0 <= s <= N-16
         else s = N-16                       // also when s < 0: an unsigned compare
m odd:   keep m if 2 <= s <= N-20
         else if s is 0 or 1: s = 2, whole pel
         else: s = N-21, whole pel           // the half-pel filter is dropped on this axis only
m' = 2*(s - p0), plus 1 where the half pel is kept
```
Each axis is adjusted on its own and the other keeps its filter.

This is RAD's rule for every quadrant, the ones wholly below H16 included, and it is where the reference binary's
third fault sits. In a quadrant wholly below H16 (y0 >= H16, padding only) whose vertical component is odd with
s = N-19, the reference keeps the coded vector, half pel at N-19, where this rule moves the start to N-21 at whole
pel. Visible quadrants it adjusts by the rule, s = N-19 included (V18 counts them), and none of the 14 files
counted codes a padding quadrant's odd start past N-19 or under 2, so that one case is the whole fault there (what
the reference does past N-19 is unseen). The quadrant is never shown, but its pixels reach the last visible block
row through the offered DCs (11.4), the intra DCs predicted from them (11.2) and the smoother's row below (15.3).
The reference's bottom MB row then drifts 1 to 8 levels from RAD's, from the first frame where such a quadrant sits
beside a flat intra block, and motion can carry the drift up the picture later; the page's rule stays at RAD's
floor there `[probe:V18]`. A decoder follows the rule. To compare a `g` file with the reference binary, reproduce
the fault behind a test-only switch, as for 15.5's.

**`i`**: frame flag 17, set on every `KB2i` frame `[probe:V2]`, replaces the `g` rule by a clamp that keeps the
half pel; ByroRedux measured that meaning on `j` `[byroredux:P30]`:
```
m even:  s = clamp(s, 0, N-16)
m odd:   s = clamp(s, 2, N-19)                // where the 6-tap filter stays inside
m' = 2*(s - p0) + (m & 1)
```
An `i` frame WITHOUT flag 17 takes the `g` rule above: ByroRedux separated bits 17 and 18 on `j` by decoding the
same streams under frame flags 0x02000, 0x22000, 0x42000 and 0x62000, and only bit 17 switches the DLL from P22's
rule to the clamp `[byroredux:P30, src/lib.rs]`. That branch never runs on the discs; it rests on the `j` measurement
exactly as the clamp does.
Measured on `j` only `[byroredux:P30]`; for `i` the evidence is indirect but consistent. The `g` DLL ignores the flag
in `g` files, yet `i` sets it on every frame. On the discs' `i` files nearly every vector the rule moves belongs to a
quadrant wholly below H16 (2,714 in 60 frames of a 720-line clip, none in a visible quadrant), and the two rules
disagree on a handful of those (6 there) `[probe:V16]`. Decoded with the clamp, every 720-line `KB2i` frame here
matches the reference binary's planes bit for bit and sits at RAD's floor; decoded with the `g` rule, that clip
breaks both once (frame 18: 23 pixels of the last rows, one level above RAD's floor) `[probe:V16]`. And the two
rules really are different machines: the clamp applied to a `g` file breaks its right margin within six frames (errors up to 47
against the reference binary, which matches RAD on that file) `[probe:V11]`. koala (on `KB2n`) keeps the half pel
too but adjusts only quadrants wholly
below H16 `[koala:SPEC §4.7]`; for vectors inside the picture all three agree. `OPEN:` (low risk) a `KB2i` frame
whose vector leaves the picture from a visible quadrant has not been seen; RAD's output for one would settle it.

Reads that still fall outside the reference plane (the 6-tap window's two pixels before and three after,
chroma's one extra pixel) take the nearest pixel of the padded plane: clamp the coordinates per axis
`[byroredux:src/inter.rs]` `[koala:SPEC §4.7]`.

### 13.5 Luma interpolation

A 16 x 16 block from source start (sx, sy) = (x0 + (m'x >> 1), y0 + (m'y >> 1)), fractions fx = m'x & 1, fy =
m'y & 1. The six-tap half-pel filter over a, b, c, d, e, f (the output sits between c and d):

```
F(a, b, c, d, e, f) = (a - 4b + 19c + 19d - 4e + f + 16 - ((c + d) & 1)) >> 5
```
A halfway sum rounds up when c + d is even and down when it is odd: 112 of 112 halfway cases `[byroredux:P20]`.

| (fx, fy) | Output pixel (x, y), x and y in 0..15 |
|---|---|
| (0, 0) | `ref(sx+x, sy+y)` |
| (1, 0) | `clip8(F(ref(sx+x-2 .. sx+x+3, sy+y)))` |
| (0, 1) | `clip8(F(ref(sx+x, sy+y-2 .. sy+y+3)))` |
| (1, 1) | `h(x, r) = F(ref(sx+x-2 .. sx+x+3, r))` for rows r = sy-2 .. sy+18, NOT clamped; then `clip8(F(h(x, sy+y-2 .. sy+y+3)))` |

Horizontal first, intermediate unclamped `[byroredux:P20,P26]` (one pixel of a real frame needs the unclamped
256). The sources disagree on rounding: the patch and koala compute
`(((19(c+d)) >> 1) - 2(b+e) + ((a+f) >> 1) + 8) >> 4`, which differs from F exactly when a + f is odd and the
sum sits on a rounding boundary; the wiki's 5-tap line is garbled `[byroredux:P20]`. F is measured against RAD's
DLL, and the reference binary's planes agree with F on every frame decoded here `[probe:V4,V5]`, as does RAD's
output `[probe:V15]`. The patch also clips
the (1, 1) intermediate; ByroRedux and koala do not.

### 13.6 Chroma interpolation

An 8 x 8 block of C1 and of C2 at chroma origin (cx0, cy0) = (16*mbx + 8*(k & 1), 16*mby + 8*(k >> 1)) for
quadrant k, from source start (cx0 + (m'x >> 2), cy0 + (m'y >> 2)), fractions fx = m'x & 3, fy = m'y & 3: the
adjusted luma vector read in quarter chroma pixels.

```
out(x, y) = ((4-fx)(4-fy)*A + fx(4-fy)*B + (4-fx)fy*C + fx*fy*D + 8) >> 4
A = ref(sx+x, sy+y)   B = ref(sx+x+1, sy+y)   C = ref(sx+x, sy+y+1)   D = ref(sx+x+1, sy+y+1)
```
One bilinear step, no intermediate rounding, exact on U and V for every quarter and half combination
`[byroredux:P20]`; koala reached the same after correcting the patch `[koala:SPEC §4.7]`. The patch runs two
separable passes, rounding and clipping in between; the wiki's `(6A + 2B + 1) >> 3` has the right weights and
the wrong rounding.

### 13.7 Reference

The previous decoded frame AFTER its in-loop filters ([section 15](#15-the-frame-filters-in-loop)), all three
planes at padded size `[byroredux:P25]` (block interiors: 485 pixels differ against the filtered reference,
7,589 against the unfiltered one) `[koala:SPEC §4.10]`.

## 14. The residual edge filter

Inside every RESIDUAL MB, on each coded plane's residual (the 32 x 32 Y or 16 x 16 chroma grid of `out` values,
before the prediction is added), across the internal block edges only `[byroredux:P25,P31]`:

1. if frame flag 14 is clear, the vertical edges (x = 8, 16, 24 in Y; 8 in chroma) of every block row;
2. then, if frame flag 15 is clear, the horizontal edges (y = 8, 16, 24; 8).

An edge between block A (left or above) and block B (right or below), AC counts nA and nB, residual DCs dA and dB
(the clamped values of 11.3), is filtered when `nA != 0 or nB != 0 or |dB - dA| > 32` (32 never, 33 and up
always `[byroredux:P25]`). Filtering it, at each of its 8 positions, with p1 and p0 on A's side (p0 next to the
edge) and q0 and q1 on B's side, all read before this position changes:

```
step = q0 - p0
d0 = (step + 2) >> 2;   d1 = (step + 4) >> 3
if nA <  8: p0 += d0
if nA <= 3: p1 += d1
if nB <  8: q0 -= d0
if nB <= 3: q1 -= d1
```
No clamping here; these are residuals. An uncoded plane (chroma present = 0) is not filtered. Single source
`[byroredux:P25]`: the patch and the wiki don't have this filter, and koala lists it as reported but not
covered. `j` turns it off with frame flag 18; `i` never sets 18, and the `KB2i` clips decoded here match the
reference binary's planes and RAD's output with the filter on `[probe:V5,V15]`.

## 15. The frame filters (in-loop)

### 15.1 Order

After every slice of the frame is decoded, each plane goes through three passes, in this order, over the WHOLE
padded plane `[byroredux:P19,P24,P25]` `[koala:SPEC §4.10]`:

1. the flat-block smoother, if the frame flags' low byte is not 0;
2. the frame edge filter on vertical edges, unless flag 14;
3. the frame edge filter on horizontal edges, unless flag 15.

The result is both the output and the next frame's reference.

### 15.2 Block state

For every 8 x 8 block of every plane, record while decoding:

- **intra**: the block belongs to an INTRA MB (every block of a keyframe).
- **n**, the AC count, for INTRA blocks: the number of AC levels read for the block (0 when its CBP bit is
  clear). Only an intra block's n is ever read (15.3, and both intra rows of 15.4's table); section 14's residual
  edge filter counts the RESIDUAL MB's own blocks while that MB decodes. A SKIP, MOTION or RESIDUAL block's n is
  read by no rule, so a decoder may leave it at any value (ByroRedux stores the residual's count there and never
  reads it back `[byroredux:src/filters.rs]`).
- **dc**: INTRA, the final clamped DC (11.2); otherwise the offered DC (11.4).
- the **vector** of its quadrant (Y block (bx, by) -> quadrant (bx >> 1, by >> 1); chroma block (bx, by) ->
  quadrant (bx, by)): the coded vector of 13.2, (0, 0) for SKIP. Never read for INTRA blocks.

### 15.3 The flat-block smoother

Every block with intra set and n = 0 (a **flat block**) is replaced by a smooth surface through the DCs of its
3 x 3 neighbourhood `[byroredux:P24,P29]` (exact on 950 probe keyframes and the real files) `[koala:SPEC §4.10]`
(the same weights written as 16-bit multipliers). With `thr = 8 * (flags & 0xFF)` in DC units and `c` the
block's DC:

- A neighbour is **usable** when it lies inside the plane's padded block grid, is a flat block and differs
  from `c` by LESS than `thr` `[byroredux:P29]` (thresholds measured from 8 to 704 DC units).
- Fill `g[row][col]` (rows above, own, below; columns left, own, right): `g[1][1] = c`; `g[1][0]` and `g[1][2]`
  are the left and right DCs if usable, else `c`; each entry of the rows above and below is that neighbour's DC
  if usable, else the own-row value in its column (`g[1][col]`, after the substitution) `[byroredux:P24]`.
- With `blend(v, lo, hi, k) = v + ((Wt[k] * (lo - v)) >> 7) + ((Wt[7-k] * (hi - v)) >> 7)` and `Wt` =
  `filter_b_weight` (52, 36, 24, 14, 8, 4, 1, 0), each product floored on its own:
  ```
  for r in 0..2, x in 0..7:  row[r][x] = blend(g[r][1], g[r][0], g[r][2], x)
  for y in 0..7, x in 0..7:  pixel(x, y) = clip8((blend(row[1][x], row[0][x], row[2][x], y) + 4) >> 3)
  ```
  Horizontal first; vertical first misses 4 % of pixels `[byroredux:P24]`.

Every new block comes from DCs only, so the order among blocks doesn't matter. In inter frames non-INTRA blocks
are never flat blocks, so only INTRA neighbours count `[byroredux:P25]`.

### 15.4 The frame edge filter

Vertical edges first: every block row, every block column bx >= 1, the edge at x = 8*bx between A = (bx-1, by)
and B = (bx, by). Then horizontal edges: every block row by >= 1 whose edge lies ABOVE H16 (Y: `8*by < H16`;
chroma: `16*by < H16`), every column, A above and B below. An edge an edge map (15.5) switches off is left
alone. Per edge:

| A, B | Filter with (nA, nB) |
|---|---|
| both intra | skip if nA = nB = 0, else (nA, nB) |
| one intra | the intra side's n; the other side doesn't move (treat it as n = 64) |
| neither intra | if either vector component differs by 2 or more half pels: (0, 0), full strength both sides; else skip |

`[byroredux:P19,P25]` (intra and intra exact on keyframes; the vector rule from 6,202 rows with a difference of 1
left alone and every row with 2 or more filtered) `[koala:SPEC §4.10]` (the same decisions as per-block
strengths). The arithmetic is section 14's on pixels, every written pixel `clip8`-ed; each position reads the
pixels as the edges before it in the pass left them (within one direction no two edges share a pixel; between
the passes the order matters).

The H16 limit on horizontal edges is RAD's: on a 1040 x 620 `KB2g` file (H16 624 < PH 640) a decode with it sits
at RAD's colour-conversion floor on all 122 frames, and the same decode filtering the edges at y = 624 and 632 drifts
off it in 118 of them (channel errors up to 20) `[probe:V13,V15]`. koala found the limit on RAD's output too
(`KB2n` 3840 x 2160: without it the last 4 rows go wrong from the first frame) `[koala:SPEC §4.10]`, and the
reference binary has it. In a frame with a horizontal map it changes nothing (edges past the map are off anyway,
15.5). ByroRedux filters these edges in map-less `g` frames `[byroredux:src/filters.rs]`: follow this page, not
it, there. Its corpus never showed the difference (its 1080-line files have H16 = PH; its one 2160-line `g` file is
a mostly flat logo).

### 15.5 Edge maps

A `KB2i` frame with flag bit 16 starts its bitstream with one map per enabled direction: the horizontal-edge map
first (if flag 15 is clear) over `n = H16/8` block lines, then the vertical-edge map (if flag 14 is clear) over
`n = PW/8` `[byroredux:P32]` `[ffmpeg-devel:bink2.c]` `[koala:SPEC §3.2]`. (The patch sizes the vertical map from
`ceil_to(W, 16)`; ByroRedux measured PW and koala corrected to it; every disc width is a multiple of 32, so it
makes no difference here.) A map gives `off[i]` for lines i = 1 .. n-1 (line 0 is the plane's edge):

```
if bit() == 0:                                   // plain form
    off[1 .. n-1] = one bit each, in order
else:                                            // coded form
    pos = 1; carry = none
    while pos <= n-1:
        left = n - pos                           // lines still to code, this one included
        w = (left < 16) ? 4 : 5
        if bit() == 0:                           // a group of up to 5 lines
            cnt = min(5, left)
            off[pos] = (carry != none) ? carry : bit()
            off[pos+1 .. pos+cnt-1] = one bit each
            pos += cnt; carry = none
        else:                                    // a run of equal lines
            if carry != none: v = carry;  base = w + 1
            else:             v = bit();  base = w + 2
            longest = false
            if left <= base: len = left
            else: c = bits(w); len = base + c; longest = (c == 2^w - 1)
            if len > left: error
            off[pos .. pos+len-1] = v; pos += len
            carry = (pos <= n-1 and not longest) ? (not v) : none
```
`[byroredux:P32]` (every real bit-16 map of their 40 `j` files decodes to the lines the DLL's output shows)
`[ffmpeg-devel:bink2.c]` (the same parse; its 2/4/5 widths make no difference, because a run never reads a
length with under 4 lines left) `[koala:SPEC §3.3]`. `off = 1` means the edge line is NOT filtered
`[byroredux:P32]` `[koala:SPEC §4.10]`. Use:

- Y: the vertical edge at x = 8*bx uses `off[bx]`; the horizontal edge at y = 8*by uses `off[by]`.
- Chroma: the edge at chroma 8*i uses `off[2*i]`, the co-located luma line `[byroredux:P32]`.
- An edge whose index is past its map (n or more) is NOT filtered `[byroredux:src/filters.rs]`
  `[koala:SPEC §4.10]`; for horizontal edges that is the H16 limit of 15.4.
- Without flag 16, every edge of an enabled direction is filtered (up to H16 for horizontal ones). In `i` that
  case never occurs: without bit 16 both directions are off `[probe:V2]`.

The map's last line follows its flag like every other, even where it is the plane's last horizontal edge (H16 = PH,
the 1024 x 576 files: line 71 at y = 568). That case is the one place the reference binary goes wrong on `KB2i`: it
filters that line whatever the flag says. It is a LUMA fault only: line n-1 = 71 is odd and chroma reads only even
lines (`off[2*i]`), so no chroma edge sits on it, and chroma's last mapped edge (line 70, chroma y = 280) follows its
flag in the reference binary too. The prototype's switch (`--mapvariant=hlaston`) moves only the luma map's last line
`[probe:V14]`, and the decoder lane's test-only switch, the luma edge at y = 568 alone, reproduced the reference
binary on all 154 of the 576-line files, 180,867 frames (openspec AW.12). On the three 576-line files decoded here,
a decode that follows the flag sits at RAD's conversion floor on every frame compared (`sky3_outro` 121 of 121, `hub02_introa` 60 of 60,
`c510_bossoutro` 80 of 80, frames 0-39 and 120-159), while the same decode with the reference binary's behaviour
reproduces the reference binary bit for bit (241 of 241 frames) and leaves RAD's floor in 118 of the 221 frames
compared (errors up to 29) `[probe:V14,V15]`. That is the 1024 x 576 drift the reference lane measured between
the reference binary and RAD. It is common: 91,974 of the 576-line frames switch line 71 off. The 720-line files never hit it (their last
mapped line, 89, is not the plane's last edge, which lies past H16).

The wiki and Kostya read these two lists as per-row and per-column flags that steer the CBP codebook bit
`[wiki:Bink_Video_2]` `[kostya:p1727]`. They don't: `KB2i` frames with maps decode with [9.2](#92-luma-cbp)'s CBP
unchanged, to exact slice ends, to the reference binary's planes and to RAD's output `[probe:V5,V6,V15]`.

## 16. Across frames

- Only the reference ([13.7](#137-reference)) crosses a frame boundary: every map, history, vector and block
  state restarts per frame or per slice.
- Keyframes decode with no reference. An inter frame with no decoded predecessor can't be decoded: refuse it
  (seeking starts at a keyframe).

## 17. Limits on hostile input

Refuse the frame (and keep the previous reference) when:

- the packet is shorter than its 4*S header bytes, or a slice would start past the packet's end;
- a macroblock reads past the packet's last bit ([section 5](#5-the-bit-reader));
- a coded quantiser leaves 0..36 ([section 10](#10-quantiser-prediction));
- an edge-map run is longer than the lines left ([15.5](#155-edge-maps));
- frame flag 13 is clear, a `g` frame has flag 16, or an `i` frame has flag 18 ([6.2](#62-frame-flags));
- it is an inter frame with no reference.

Arithmetic: AC levels reach +-2049 and the dequantised product passes 32 bits (12.1: use 64); DC levels reach +-513
(fits); vector components can grow through repeated prediction (use 32-bit sums and refuse an overflow, as ByroRedux
does `[byroredux:src/inter.rs]`); the edge adjustment of 13.4 brings any vector back near the picture, and every
remaining read outside the plane clamps. Header limits (sizes, frame counts) are container.md's.

## 18. Revision differences

**`g` against `i`** (everything else on this page is shared):

| Topic | `g` | `i` | Evidence |
|---|---|---|---|
| packet words | 2, always | `slice_count[vflags & 3]`: 2 on the discs | `[byroredux:P2,P22]` `[ffmpeg-devel:bink2.c]` `[probe:V7,V8]` |
| slice rows (2 slices) | first slice `floor(MBH/2)` rows; one slice under 4 rows | the even split: first slice `ceil(MBH/2)` rows | `[byroredux:P22]` `[ffmpeg-devel:bink2.c]` `[probe:V7]` |
| edge maps (flag 16) | never | whenever flag 16 is set | `[byroredux:P32]` `[probe:V2,V5]` |
| vectors off the picture | the `g` rule (13.4) | the flag-17 clamp (OPEN) | `[byroredux:P22,P30]` `[probe:V5,V11]` |
| frame flags in use | 0x2018, 0xe000, 0x20ff | 0x32018, 0x2e000, 0x36018, 0x2e018, 0x3a018 and 0xff variants | `[probe:V2]` |
| container | no extra header word | one extra word, ignored | `[ffmpeg:bink.c demuxer]` |

Shared even though a later revision differs: the luma CBP codebook bit is always read (unlike `j`); residual DCs
clamp to +-1023 (unlike `j`); the residual edge filter runs (flag 18 never appears in `i`, and an `i` frame with it
is refused, 6.2).

**`h`**: per the patch, `i` without the extra header word. No sample; refuse.

**`j`** (ByroRedux decodes it bit-exactly; not tested here): `i` plus
- no luma CBP codebook bit when the CBP is 0 `[byroredux:P30]`;
- no +-1023 clamp on residual DCs (+-1280 seen; ByroRedux uses +-2047, and the patch and koala clamp at +-2047
  under flag 18) `[byroredux:P30]` `[koala:SPEC §4.3]`;
- flag 18 turns the residual edge filter off, and every real `j` frame sets it `[byroredux:P30]`;
- 4 slices when video flags bit 1 is set (the slice table); video flag bits 0, 2, 20, 24 and 25 change the frames in
  ways nobody has modelled: refuse those `[byroredux:P34]`.

## 19. Verification record

The scripts, logs and decoded frames are outside the repo, in
`guacamole-research/bink-ref/notes/video2-probes/` (decoded frames are game data and stay there). `proto.py` is a
throwaway Python decoder written from this page; `cmp.py` compares its visible `yuv420p` output with the reference
binary's planes, frame by frame; `check.py` decodes one frame from the reference binary's previous frame (exact on
pictures without padding); the reference lane's `cmpframes` compares the prototype's output with RAD's converter's
BMP frames (BT.601 full range, centred bilinear chroma; a right decode shows a largest channel difference of 2).
That comparison cannot see every one-level error in a single sample (the conversion floor is 2), so "at RAD's
floor" in V13-V16 is strong evidence, not bit-exactness. Since [colour.md](colour.md) reproduced RAD's conversion
exactly, RAD's frames are compared pixel for pixel through it (`rgb-exact`): that is how V15's whole-corpus figures and
V19 are measured. The plane comparisons are bit-exact.

- **V1 header scan** (`bk2scan.py`, `analyze.py`): all 362 Bink 2 files, found by magic bytes: revisions, sizes, video flags, extra word,
  track counts as quoted here; every frame of every file walks cleanly through its audio packets.
- **V2 frame-flag histogram**: every frame of every file (6.2).
- **V3 slice offset words**: 410,989 `g` and `i` frames: every second packet word is 4-aligned and inside the packet,
  except 360 frames whose word is 0: exactly the frames of the one-slice 32 x 32 `g` file.
- **V4, V5 against the reference binary**, chained decodes from frame 0, every frame compared on every visible
  pixel. Slice 2 started at its offset word in every frame, and every frame's last MB ended 0 to 31 bits before the
  packet's end. Bit for bit against the reference binary's planes: `KB2g` `brn1_outro` (1040 x 620) 213 of 213
  frames, `soul_gem_miner_mix_360` (1280 x 720) 40 of 40, `outlands01_outro` (1040 x 620) 114 of 122; `KB2i`
  `atvinewlogo_640` 40 of 40, `soulgem_460` 60 of 60 (Trap Team, extra word 0x02040300) and
  `cyos_class_preview_doubler` 60 of 60 (Imaginators, 0x02040c00), all 1280 x 720. The exceptions are the
  reference binary's errors, not ours: `outlands01_outro` frames 91-98 (64 chroma samples one level apart) are its
  padding-quadrant fault (V18), where it leaves RAD's floor and the prototype doesn't (V15); the 1024 x 576 files
  are V14's and the 32 x 32 `pvploading` is V8's. The other `g` runs here ended before that fault first shows
  (`soul_gem_miner_mix_360` at frame 110, `brn1_outro` never), so they read as exact and the reference binary is
  NOT: it leaves RAD in 71 of the 72 `g` files (V15), and only `brn1_outro` never meets its faults.
- **V6 CBP codebook bit in `i`**: the `j` variant (no bit when the CBP is 0) on the `sky3_outro` keyframe reaches a
  quantiser of 49 inside slice 1, a desync; the always-read rule ends slice 1 on its offset word and matches the
  reference binary on every pixel.
- **V7 `i` slice split**: the `atvinewlogo_640` keyframe (MBH 23): the ceil split lands slice 2 on its offset word
  (byte 676) and ends 2 bits before the packet's end, every pixel equal to the reference binary's; the floor split
  desynchronises (quantiser 40).
- **V8 one-slice `g` packets**: `pvploading` (32 x 32, one MB): with two header words every keyframe is 38 bits
  (ByroRedux's black-keyframe grammar exactly) and every inter frame a single 3-bit SKIP; the reference binary,
  reading one word, outputs a 123-grey block and chroma noise; RAD shows black (V15).
- **V9 code tables**: the Kraft sums of `ac_run_code0`, `ac_run_code1` and `mv_code` are exactly 1 (longest codes 9, 8
  and 7 bits).
- **V10 tables** (`gen_tables.py`, which writes [video2.tables](tables/video2.tables)): ByroRedux's and the patch's
  tables agree on all three matrix sets at every AC position (the patch's transposed), the scan, the luma block
  order, the chroma reuse table, both run code tables, the vector code table and all 37 DC multipliers.
- **V11 `g` across the right margin**: on `outlands01_outro` (PW 1056 > W 1040) the clamp rule applied to `g` breaks
  the right margin against the reference binary within 6 frames (errors up to 47); the `g` rule does not.
- **V12 long codes** (counters in the prototype): DC levels with eleven ones: 21 in `brn1_outro`, 12 in
  `soul_gem_miner_mix_360`, every one followed by a 0 bit; none in the `i` clips (`sky3_outro`, `soulgem_475`,
  `c510_bossoutro`). AC levels with twelve ones: none in 22,011,777. Vector escapes are common (10 to 34 % of components).
- **V13 the H16 limit**: without it, the prototype leaves the reference binary in the bottom MB row of
  `outlands01_outro` from frame 2 and of `soul_gem_miner_mix_360` from frame 12, and leaves RAD's floor in 118 of 122
  `outlands01_outro` frames (errors up to 20); with it, both match (V4, V15).
- **V14 the last edge line at 576**: on `sky3_outro`, `hub02_introa` and `c510_bossoutro` the prototype following the
  map leaves the reference binary on 70, 60 and 17 of 121, 60 and 60 frames; filtering the plane's last horizontal
  edge regardless (`--mapvariant=hlaston`) reproduces the reference binary on all 241. Against RAD the map-following
  decode is the right one (V15). The rule matters on 91,974 of the 576-line frames, which switch line 71 off (78,527
  of them in plain maps, 13,447 in coded ones); the frame-flag mix of the 576-line and 720-line files is the same
  (`0x32018` 66 % and 68 %, `0x2e000` 29 % and 20 %, the rest under 10 %), so the geometry, not a flag, separates them.
- **V15 against RAD's converter** (RGB, `cmpframes`, BT.601 full range): every frame compared sits at the floor
  (largest channel difference 2 or less): `pvploading` 360 of 360 (RAD black, as the prototype; the reference binary
  is wrong there), `outlands01_outro` 122 of 122, `soulgem_475` (`KB2i` 1280 x 720) 40 of 40,
  `cyos_class_preview_doubler` 60 of 60, `sky3_outro` 121 of 121, `hub02_introa` 60 of 60, `c510_bossoutro` frames
  0-39 and 120-159 (80 of 80; the reference binary is up to 11 off there by frame 240). 843 frames, none above the
  floor.

  A decoder written from this page equals RAD pixel for pixel (through colour.md) on every frame of all 71 real `g`
  files (92,909 frames), of all 154 `KB2i` 1024 x 576 files (180,867 frames) and of 19 sampled runs, 1,080 frames:
  three runs of 40 from each of six files (two `g`, two `KB2i` 1280 x 720, two `KB2i` 1024 x 576) and all 360
  frames of `pvploading` (RAD's full-range black, Y 0 with U and V 128). Measured by the g/i decoder lane (openspec
  AW.90, AW.93 and AW.13's second round; its first round held the same runs to the floor of 2). The reference
  binary, as it is, against the same RAD frames:
  - `g`: it leaves RAD in the bottom MB row of 70 of the 72 files, 7,639 frames, through a padding quadrant's half
    pel vector (V18), and garbles all 360 frames of `pvploading` (V8). It equals RAD on one file, `brn1_outro`. Its
    planes differ from a correct decode on 7,640: on `soul_gem_fangirl_mix_360` frame 183 they are off and still
    convert to RAD's frame.
  - `KB2i` 1024 x 576: off RAD on 133,162 frames in 153 of the 154 files, from frame 0 in 42 of them, by up to 97
    levels (the last edge line, V14).
  - `KB2i` 1280 x 720: equal to RAD on every frame sampled.

  With the V14 and V18 faults reproduced behind test-only switches the same decoder equals the reference binary byte
  for byte on 343 of the 344 files, 410,629 frames (run four times, the merge's among them); the 32 x 32 file of V8 is
  the one left.
- **V16 flag 17 in `i`**: counters in the prototype over `cyos_class_preview_doubler` (60 frames): the clamp moved 2,714
  quadrant vectors, all in quadrants wholly below H16, and the `g` rule would have given another vector for 6 of them.
  Decoded with the `g` rule instead, frame 18 leaves the reference binary (23 pixels in rows 718-719) and RAD's floor
  (largest difference 3). On `sky3_outro` (no padding) no vector ever leaves the picture: 518,808 adjustments
  computed, none moved.
- **V17 a slice that ends on a boundary** (`proto_s.py`, a parse-only copy of the prototype, in
  `bink-ref/notes/clarify-v2/`): every frame of `cyos_class_preview_doubler` (268) and `sky3_outro` (121), both
  `KB2i`, and of `soul_gem_scorpion_mix_360` (347) and `outlands01_outro` (122), both `KB2g`. Slice 1 ended exactly
  on a multiple of 32 bits in 24 of the 858 frames (7, 6, 7 and 4); in all 24 the offset word names that boundary's
  byte, and slice 2 decodes from there to the packet's end like every other frame.
- **V18 the reference binary's padding-quadrant fault** (`proto_c.py`, the prototype with `--pady=` variants, and
  `proto_v.py`, a parse-only vector count, both in `bink-ref/notes/clarify-v2/`). The decoder lane found 70 of the 72
  `KB2g` files leaving the reference binary after frame 0, first in the bottom MB row (openspec AW.12). The
  prototype leaves it at the same frame and sample on each file tried: `soul_gem_cowboy_mix_360` frame 15 Y
  (438, 713), `soul_gem_dunebug_mix_360` 13 U (549, 358), `soul_gem_windup_mix_360` 14 U (340, 359), `fg1_outro` 6 U
  (518, 305), `ww3_outro` 9 U (494, 307), `outlands01_outro_outlands02` 8 Y (217, 618). In cowboy's frame 15 the
  cause is one RESIDUAL MB, (11, 22): its quadrant 3 (y0 = 720 = H16) codes m = -37, so s = 701 = N-19, which 13.4
  moves to 699 at whole pel; the INTRA MBs right of it predict their padding blocks' DCs from its offered DCs, and
  the smoother of block row 89 reads those. Keeping a padding quadrant's odd vertical vector as coded at s = N-19
  reproduces the reference binary bit for bit on whole files (`fg1_outro` 297 of 297 frames, `soul_gem_cowboy_mix_360`
  358 of 358, `soul_gem_dunebug_mix_360` 348 of 348, `outlands01_outro` 122 of 122, its frames 91-98 included) and
  on runs (`tt_outro` 0-720, `ww3_outro` and `outlands01_outro_outlands02` 0-14, `soul_gem_windup_mix_360` 0-20).
  `tt_outro`, the one file whose first difference is not in the bottom MB row, is the same fault carried up by
  motion: by the rule the prototype leaves the reference binary at frame 709, Y (613, 558) in MB row 17, exactly
  where the lane's decode does, and with the fault reproduced it stays equal through frame 720.
  What fails: N-20 at half pel instead (cowboy at frame 15, dunebug at 13); leaving even components of padding
  quadrants unmoved as well (cowboy at 14: the reference binary moves SKIP's (0, 0) up to N-16 as the rule does);
  the change applied to visible quadrants too (cowboy at frame 2). Counted over every frame of 14 `KB2g` files
  (11,009 frames, parse only): 3,467 odd vertical components at s = N-19 in padding quadrants and 10,195 in visible
  ones, none past N-19 or under 2 in a padding quadrant, so keeping, clamping to N-19 and the `i` clamp all give the
  same planes here. In every one of those files the first padding event comes at or before the lane's first
  difference (cowboy 15 and 15, `fg1_outro` 3 and 6, `tt_outro` 8 and 709, `soul_gem_miner_mix_360` 14 and 110),
  and `brn1_outro`, never different, has 45 that never reach a visible pixel. Against RAD (the decoder lane's judge,
  openspec AW.13 and AW.90, 10 whole files, 3,066 frames): the page's rule stays at the floor on all 10, and the
  reference binary leaves it on 7 (`fg1_outro` from frame 129, 167 frames, largest difference 8; cowboy from frame 15,
  5; `soul_gem_dunebug_mix_360` from 119, 15 frames, 4).
- **V19 frame flag 18 in an `i` frame** (copies of `sky3_outro`, `KB2i` 1024 x 576, under `bink-ref/out/aw105/` with
  bit 18 set in one frame's flags word, the disc file untouched; RAD's converter as a black box, compared through
  colour.md; the prototype with `--i18=j`, `j`'s three changes when the bit is set, and `--tolerant`, which goes on
  to the next slice after a parse error). Unflagged, the prototype equals RAD's frames 0 and 1 on every pixel.
  - Keyframe (frame 0, `0x32018` made `0x72018`): RAD changes all of slice 1 (MB rows 0-8): rows 0-1 garbage, rows
    2-8 zero planes (Y, U and V 0, RGB (0, 136, 0)); slice 2 decodes as unflagged. The `j` codebook rule (no luma
    CBP codebook bit when the CBP is 0) desynchronises from MB (0, 0) to a quantiser of 49 at MB (15, 4), also
    changes slice 2 and matches none of RAD's slice 1; so do the same rule on the CBP before its flip and the rule
    applied to the chroma CBP as well.
  - Inter frame (frame 1, `0x32018` made `0x72018`): along MB row 0 RAD equals the `j` decode (residual edge filter
    off) on every pixel, while the `i` decode differs in 28 of its 32 MBs; from MB row 1 RAD leaves both, and its
    later rows of both slices are zero planes again.

  What RAD parses there is the `OPEN:` of 6.2.

## 20. Open items, ranked

Everything that bit the decodes here is settled above; what is left, most likely to bite first:

1. `OPEN:` errors RAD's RGB cannot show. RAD writes no planes, and the reference binary is no measure of its own
   (V15: as it is, it leaves RAD on 71 of the 72 `g` files and 153 of the 154 576-line `i` files). What stands in:
   - RAD's RGB, pixel for pixel through colour.md: a decoder from this page equals it on every frame of every `g`
     file and every 576-line `i` file and on sampled runs of the 720-line ones (V15).
   - The reference binary with its V14 and V18 faults reproduced: byte for byte on 343 of the 344 files (V15).

   An RGB pixel pins the planes nearly, not entirely: a one-level chroma change can leave every pixel's RGB the
   same, so a sample off in a way RAD's conversion hides would pass both checks if the reference binary shared it.
   A plane-exact RAD comparison (its DLL through the exported API, as ByroRedux does) would close it. Until then the
   practical target is this page's planes with RAD's RGB as the judge: run
   `guacamole-research/bink-ref/notes/video2-probes/proto.py <file> <first> <count> <out.yuv>` as a black box (its
   defaults are this page's rules; it writes visible `yuv420p`), not as source to read.
2. `OPEN:` a `KB2i` vector leaving the picture from a visible quadrant (13.4): never seen, so the flag-17 clamp there
   rests on ByroRedux's `j` measurement alone.
3. `OPEN:` the right and bottom margins of sizes not on the discs (H an odd multiple of 32 with S = 2 in `g`, widths
   not a multiple of 16 for the vertical map): each has one source.
4. `OPEN:` 16-bit overflow inside the transform (12.3); the intra DC upper clamp, 2047 assumed (11.2); the DC prefix-11
   extra bit (9.4), single source (on the discs its bit is always 0, V12). No disc frame decoded here reaches the
   others.
5. `OPEN:` `h`, `j`, alpha and every video or frame flag not listed: refused rather than guessed.

## Appendix A: revision `f`, notes for the next document

Moved to its own page: [video2f.md](video2f.md).
