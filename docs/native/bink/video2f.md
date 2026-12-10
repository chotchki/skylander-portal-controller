# Bink 2 video: revision `f`, the float bitstream (`KB2f`)

Draft 1, 2026-12-10. The bitstream of the 18 `KB2f` files on the discs, written so that a decoder built from this
page, plus the sections of the `g`/`i` page ([video2.md](video2.md)) it names as shared, decodes them; how close
that gets to RAD is [section 12](#12-verification-record), and it is NOT yet at RAD's floor on every frame:
[section 13](#13-open-items-ranked) says where and by how much. Tables are in
[tables/video2f.tables](tables/video2f.tables) (`code` names here); a script extracted every one from the
ffmpeg-devel patch and checked those the wiki lists against it (all agree).

The patch's `[ffmpeg-devel:bink2f.c]` (LGPL-2.1-or-later, the 2020-03-20 revision, read in full) is the only full
description of `f`, and ByroRedux covers no `f` at all; sources and tags are otherwise the `g`/`i` page's
([its section 0](video2.md#0-sources-and-tags)). Every rule here rests on the patch, the wiki's KB2f section or
koala's float section, then on this page's experiments `[probe:Fn]` against the reference binary (planes) and RAD's
converter (RGB). Where an experiment overrode the patch the rule says so.

## 1. What `f` shares with `g` and `i`

| Topic | Rule | Where |
|---|---|---|
| bit reader, `bits`, `ones`, `zeros`, `code` | the same | [g/i 5](video2.md#5-the-bit-reader) |
| conventions, `clip8`, `med`, DC units | the same; arithmetic is float32 where this page says so | [g/i 1](video2.md#1-conventions) |
| geometry, MB grid, quadrants, `luma_block_pos`, C1 = Cr, C2 = Cb | the same | [g/i 4](video2.md#4-geometry) |
| video flags | bit 4 is the display colour range only; bit 20 alpha (refuse) | [g/i 3](video2.md#3-what-comes-in-from-the-container) |
| DC neighbours and their edge cases | the same rules, in float | [g/i 11.2](video2.md#112-intra-dc-prediction), [g/i 11.3](video2.md#113-residual-dc-prediction) |
| the DC a non-intra block offers | the same cascade | [g/i 11.4](video2.md#114-the-dc-a-non-intra-block-offers) |
| luma and chroma interpolation | the same formulas | [g/i 13.5](video2.md#135-luma-interpolation), [g/i 13.6](video2.md#136-chroma-interpolation) |
| vectors leaving the picture | the `g` rule | [g/i 13.4](video2.md#134-vectors-that-leave-the-picture) |
| in-loop frame filters | the same three passes and flag bits (one arithmetic detail is OPEN, section 7) | [g/i 15](video2.md#15-the-frame-filters-in-loop) |
| reference | the previous frame after its filters | [g/i 13.7](video2.md#137-reference) |

Everything else differs: block types, per-plane quantisers, CBP, DC and AC coding, vector coding and prediction, the
float dequantisation and transform, and which frame flags occur.

## 2. Inputs and the packet

- **Header**: no extra word after the audio track count `[ffmpeg:bink.c demuxer]`. Video flags 0x10, except 0 on the
  five 32 x 32 placeholders and `soul_gem_ninjini_mix_360`; RAD's converter shows the planes of a 0 file as BT.601
  limited range (the reference lane's fit).
- **Sizes**: 1280 x 704 (8 files), 1024 x 608 (4), 1024 x 640 (1), 32 x 32 (5). All multiples of 32 both ways, so no
  padding: PW = W, PH = H = H16 `[probe:V1]`.
- **Packet**: `u32` frame flags, `u32` byte offset of slice 2, then the bitstream from byte 8 `[ffmpeg-devel:bink2.c]`
  `[wiki:Bink_Video_2]`.
- **Slices**: two. Slice 1 is `((H/2 + 16) & ~31) / 32` MB rows, slice 2 the rest `[ffmpeg-devel:bink2.c]` (608
  lines: 10 of 19; 640: 10 of 20; 704: 11 of 22; 32: the one row, slice 2 empty and read not at all). Slice 2 starts
  at the next 32-bit boundary after slice 1's last MB, which is where its offset word points in every frame decoded
  here `[probe:F1]`. Each slice starts with fresh state (section 3).
- **Keyframes**: the index bit. Frame 0 of every file is one; 149 in 19,916 frames `[probe:V1]`.

### 2.1 Frame flags

Only two words occur: `0xc000` (5,165 frames) and `0x20` (14,751) `[probe:V2]`. Bit 13, set on every `g` and `i`
frame, never appears; Kostya writes that 0x2000 selects the newer bitstream `[kostya:p1727]`, which fits. Read with
the `g` meanings ([g/i 6.2](video2.md#62-frame-flags)), `0xc000` is "no edge filtering either way, no smoother" and
`0x20` is "edge filtering both ways, smoother threshold 32 levels". That reading is RAD's `[probe:F3]`:

- `fmv12a`'s frames 0-35 are `0xc000` and the rest `0x20`. Decoded with no filters on `0xc000` and the three passes of
  [g/i 15](video2.md#15-the-frame-filters-in-loop) on `0x20`, it stays at RAD's floor up to frame 36. With no filters
  at all it leaves the floor at frame 36, the first `0x20` frame (largest difference 7 there, 59 by frame 59).
- Each pass is needed: the edge filter alone (7 by frame 45), the smoother alone (19), luma only (15) or a 32-unit
  smoother threshold (7) each do worse than all three at the `g` settings (5).
- On a `0x20` keyframe the filters are there too: without them `soul_gem_ninjini_mix_360`'s keyframe 11 differs from
  the reference binary (which matches RAD on `f` keyframes) in 255,014 luma samples by up to 19; with them in 80,043
  by at most 2 `[probe:F4]`.

So the "bit 5" of 0x20 is not a flag of its own: it is the low byte, the smoother threshold, exactly as in `g` (0x20 =
32 pixel levels = 256 DC units). Rule: decode the flags word as [g/i 6.2](video2.md#62-frame-flags) does for `g`, minus
bit 13 (never set in `f`); refuse a frame with any of bits 8-13 or 16-31 set (none occurs).

## 3. State

| State | Lives for | Starts as |
|---|---|---|
| six quantisers: Y, C1, C2, each intra and residual | MB row | 8 at the start of every MB row `[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]` |
| six CBP histories, the same six | MB row | 0 |
| quadrant vectors | slice | empty |
| per-block state for the filters (DC, AC count, intra flag) | frame | empty |
| reference picture | stream | the previous decoded frame after its filters |

No spatial quantiser prediction and no block-type list: both came with `g` `[kostya:p692]`. Sharing one quantiser
between the planes or the two kinds, or resetting per slice instead of per row, drives the quantiser out of range or
far off RAD within two frames `[probe:F3]`.

## 4. Macroblock layer

Keyframes code every MB as INTRA and read no type. In an inter frame each MB starts with `bits(2)`: 0 INTRA, 1 SKIP,
2 MOTION, 3 RESIDUAL `[ffmpeg-devel:bink2f.c]` `[koala:SPEC §5.1]`. The slice's **first MB** (its first row, column
0) carries extra start values (5.4, 6.1).

- **INTRA**: in an inter frame, first store the predicted vectors with zero deltas (6.2); then Y, C1, C2 as coded
  planes (section 5) of the intra kind.
- **SKIP**: reads nothing; vectors (0, 0); the MB is copied from the reference.
- **MOTION**: vectors (6.1), prediction (6.2), motion compensation of all three planes.
- **RESIDUAL**: as MOTION, then Y, C1 and C2 as coded planes of the residual kind. There is NO chroma-present bit: all
  three planes are always coded `[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]`.

After every non-INTRA MB compute its blocks' offered DCs ([g/i 11.4](video2.md#114-the-dc-a-non-intra-block-offers)).

## 5. A coded plane

In this order: CBP, quantiser delta, DCs, AC `[wiki:Bink_Video_2]` `[ffmpeg-devel:bink2f.c]`. Each of the six (plane,
kind) pairs keeps its own CBP history and quantiser.

### 5.1 Luma CBP

A CBP is a 32-bit word as in `g`: bit `k` = block `k` has AC data, bit `16 + k` = block `k` uses the second level and
run code tables.

```
if bit() == 1:
    if bit() == 1: return prev                    // all of it reused, codebook bits included
    lo = prev & 0xFFFF
else:
    lo = 0; nib = (prev >> 4) & 0xF               // starts from nibble 1 of prev, not nibble 0
    for g in 0 .. 3:
        if bit() == 0: nib = bits(4)              // else the previous nibble repeats
        lo |= nib << 4g
hi = 0; h = (prev >> 20) & 0xF                    // nibble 1 of prev's upper half
for g in 0 .. 3:
    m = (lo >> 4g) & 0xF
    if popcount(m) == 0: h = 0
    elif popcount(m) == 1 or bit() == 0:
        h = 0
        for each set bit j of m, lowest first: if bit() == 1: h |= j
    // else (two or more set and the bit read was 1): h keeps its value
    h &= m
    hi |= h << 4g
return lo | (hi << 16)
```
`[ffmpeg-devel:bink2f.c]` `[koala:SPEC §5.2]`; the wiki's prose ("11 reuse in full, 10 reuse low bits, 0 nibbles")
agrees `[wiki:Bink_Video_2]`. The nibble-1 starting points look odd but are what the parse needs: every frame decoded
here ends its slices on the offset word `[probe:F1]`.

### 5.2 Chroma CBP

```
if bit() == 1:
    if bit() == 1: return prev
    lo = prev & 0xF
else:
    lo = bits(4)
if popcount(lo) == 0: return lo
if popcount(lo) >= 2:
    h = (prev >> 16) & lo
    if bit() == 1: return lo | (h << 16)
h = 0
for each set bit j of lo, lowest first: if bit() == 1: h |= j
return lo | (h << 16)
```
`[ffmpeg-devel:bink2f.c]` `[koala:SPEC §5.2]` `[wiki:Bink_Video_2]`.

### 5.3 Quantiser

`m = code(f_dq_code)`; if `m != 0`, one sign bit (1 = negative). `q = the pair's quantiser + delta`, which must lie in
0..15 (refuse the frame otherwise) and becomes the pair's quantiser `[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]`.

### 5.4 DC values

```
w = bits(3); if w == 7: w += bits(2)              // width 0 .. 10
level[0 .. n-1] = 0                               // n = 16 for Y, 4 for chroma
if w > 0:
    for each group of 4 blocks, in block order:
        level[the 4] = bits(w) each
        for each of the 4 that is not 0: if bit() == 1: negate it
if INTRA and this is the slice's first MB:
    b = (f_dc_start_base[q] - 1) + w
    if b < 10:
        v = bits(10 - b)
        if v != 0: v <<= w; if bit() == 1: v = -v
        level[0] += v
delta[i] = float32(level[i]) * f_dc_scale[q]      // a float32 product
```
`[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]` `[koala:SPEC §5.3]`. The wiki writes the start value one bit wider (its
`add_bits` table is `f_dc_start_base - 1` and it subtracts 1 again); the patch's width is the one that parses
`[probe:F2]`. The start value is read for each of the three intra planes of the first MB, never for a residual plane.

Prediction is [g/i 11.2](video2.md#112-intra-dc-prediction) (intra) and [g/i 11.3](video2.md#113-residual-dc-prediction)
(residual) in float32, with the same neighbours, the same 1024 and 0 starts and the same clamps (0..2047 and
-1023..1023) `[ffmpeg-devel:bink2f.c]`. Compute the gradient as `(T + L) - TL`, each step rounded to float32; the DCs
are whole numbers in practice, so the rounding never shows. Dropping the residual prediction leaves RAD's floor at once
`[probe:F3]`.

### 5.5 AC block

For each block `k` (block order) whose CBP bit `k` is set, with `f_ac_level_code1` and `f_ac_run_code1` when CBP bit
`16 + k` is set, else the `0` tables `[ffmpeg-devel:bink2f.c]`:

```
i = 1; free = 0
loop:
    s = code(level table)                         // the level comes FIRST
    if s == 0: v = 0                              // a coded zero, no sign
    else:
        v = s if s <= 3 else bits(s - 3) + (1 << (s - 3)) + 2
        if bit() == 1: v = -v
    coefficient at array position scan[i] = v     // dequantised as 5.6
    if i > 62: stop
    i += 1; free -= 1
    if free < 1:
        r = code(run table)
        free = 7 if r == 13 else 0
        i += bits(6) if r == 11 else f_run_advance[r]     // 12 advances 62: the block ends
    if i >= 64: stop
```
`[ffmpeg-devel:bink2f.c]` `[koala:SPEC §5.3]` `[wiki:Bink_Video_2]`. Unlike `g`: the first coefficient is always coded,
the run follows the level, a level can be 0, symbol 12 means "advance 62", and after symbol 13 the next seven
coefficients come without run codes. `scan` is `f_scan_luma` for Y, `f_scan_chroma` for chroma; both index the
transform's array row by row (row = vertical frequency), NOT transposed.

A block's AC count `n` (for the filters) counts the non-zero levels read: counting coded zeros too moves `fmv12a`
further from RAD `[probe:F3]`.

### 5.6 Dequantisation

Float32, in this order `[ffmpeg-devel:bink2f.c]`:

```
coef[scan[i]] = (float32(v) * f_ac_scale[q]) * M[scan[i]]        // two float32 products, left to right
coef[0]       = dc * 0.125 + 512.5                                 // DC term plus the output bias (5.8)
```
`M` is `f_mat_luma_intra` for intra Y, `f_mat_luma_inter` for residual Y and `f_mat_chroma` for chroma of either kind
`[ffmpeg-devel:bink2f.c]` `[koala:SPEC §5.3]`. Using the luma residual matrix for residual chroma, as `g` does, leaves
RAD's floor at once `[probe:F3]`. The float tables hold float32 bit patterns: use them as float32, never via double.

### 5.7 Float transform

A 1-D pass over `x0 .. x7`, every operation rounded to float32, in exactly this order (no fused multiply-add), with
`k1 .. k4` the first four entries of `f_transform_const` (1.4142135, 1.847759, 2.613126, 1.0823922):

```
a = x2 + x6;          b = (x2 - x6) * k1 - a
c = x0 + x4;          d = x0 - x4
g = x3 + x5;          h = x3 - x5
e = x1 + x7;          f = x1 - x7
E0 = c + a;  E3 = c - a;  E1 = d + b;  E2 = d - b
s  = e + g
z1 = (e - g) * k1
z2 = (f - h) * k2
o1 = h * k3 + z2 - s                              // (h*k3 + z2) - s
o2 = z1 - o1
o3 = f * k4 - z2 + o2                             // ((f*k4) - z2) + o2
out = [E0 + s, E1 + o1, E2 + o2, E3 - o3, E3 + o3, E2 - o2, E1 - o1, E0 - s]
```
`[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]` `[koala:SPEC §5.5]`. Output 3 SUBTRACTS `o3` and output 4 adds it.

1. `coef[0]` already holds `dc * 0.125 + 512.5` (5.6).
2. Run the pass down each COLUMN of the 8 x 8 array first (vertical frequencies).
3. Then along each ROW of the result.
4. The sample at (row r, column c) is `a[8r + c]`: not transposed.

The bias passes through unchanged (the DC gain is 1), so every output is the true value plus 512.5. Every keyframe
without filters decoded this way equals the reference binary's planes bit for bit `[probe:F1]`, so the pass order, the
constants and the float32 rounding are right as written.

### 5.8 Making samples

- **INTRA**: `sample = clip8(trunc(out - 512.0))`, the subtraction rounded to float32, `trunc` toward zero
  `[ffmpeg-devel:bink2f.c]`. With the bias that is round-half-up of the true value.
- **RESIDUAL**: `sample = clip8(trunc((prediction + out) - 512.0))`, each step rounded to float32
  `[ffmpeg-devel:bink2f.c]`. (The reference binary computes `prediction + (out - 512.0)`; against RAD the two orders
  measure the same, `[probe:F3]`.) There is no residual edge filter (section 7).

## 6. Motion

### 6.1 Vectors

Always four, never one `[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]`:

```
for component c in (x, y):
    w = bits(3); if w == 7: w += bits(2)
    d[0..3].c = 0
    if w > 0:
        d[0..3].c = bits(w) each
        for each of the four that is not 0: if bit() == 1: negate it
    if this is the slice's first MB:
        o = bits(5) * 16; if o != 0 and bit() == 1: o = -o
        d[0..3].c += o
```
Units as `g`: half luma pels, quarter chroma pels.

### 6.2 Prediction

Per component on the slice's quadrant grid as [g/i 13.2](video2.md#132-prediction), with these formulas (L, T, TL = the
left, top and top-left MB's stored quadrant vectors; `c` this MB's results; `d` the deltas) `[ffmpeg-devel:bink2f.c]`:

| MB position | Formulas, in this order |
|---|---|
| the slice's first MB | `c_k = d_k` for all four (no prediction; the start offset of 6.1 is in `d`) |
| the slice's first row | `c0 = d0 + med(L0, L1, L3)`; `c2 = d2 + med(L1, L3, c0)`; `c1 = d1 + med(L1, c0, c2)`; `c3 = d3 + med(c0, c1, c2)` |
| column 0 | `c0 = d0 + med(T0, T2, T3)`; `c1 = d1 + med(T2, T3, c0)`; `c2 = d2 + med(T2, c0, c1)`; `c3 = d3 + med(c0, c1, c2)` |
| elsewhere | `c0 = d0 + med(TL3, T2, L1)`; `c1 = d1 + med(T2, T3, c0)`; `c2 = d2 + med(T2, c0, c1)`; `c3 = d3 + med(c0, c1, c2)` |

The last row's `c2` is where `f` differs from `g` (whose inner `c2` is `med(L1, L3, c0)`). koala flagged it as
unverified; it is right: the `g` formula there takes `fmv12a` off RAD's floor from its first moving frame (7 at frame
31, 126 by frame 45), the `f` formula keeps it on `[probe:F3]`. SKIP stores (0, 0); INTRA stores its predicted vectors.

### 6.3 Compensation

As `g`: [g/i 13.4](video2.md#134-vectors-that-leave-the-picture) (no padding on any `f` size, so it acts only on vectors
that really leave the picture), [g/i 13.5](video2.md#135-luma-interpolation) and
[g/i 13.6](video2.md#136-chroma-interpolation). The patch's own interpolation (the halved 6-tap rounding and the
two-pass chroma) is wrong for `f` as for `g`: luma or chroma, each leaves RAD's floor within the first moving frames
of `fmv12a` `[probe:F3]`.

## 7. Filters

- **In-loop frame filters**: [g/i 15](video2.md#15-the-frame-filters-in-loop), driven by the frame flags (2.1): on
  `0x20` frames the smoother (threshold 256 DC units) and the edge filter both ways, on `0xc000` frames nothing. Block
  state as [g/i 15.2](video2.md#152-block-state), with `n` from 5.5 and the intra DCs of 5.4. No `f` size has padding,
  so the H16 limit never acts.
- `OPEN:` the smoother's arithmetic in `f` is not `g`'s to the last level. On `0x20` keyframes (which the reference
  binary decodes like RAD), `g`'s smoother leaves 80,043 of 901,120 luma samples of `soul_gem_ninjini_mix_360` keyframe
  11 one or two levels off the reference binary, nearly all one level LOW and spread over the smoothed blocks' interiors;
  computing the blend without flooring each weighted term halves that (37,969), and adding 1/16 to the final rounding
  takes it to 28,563, but no single rounding fixes it `[probe:F4]`. The edge filter is not the cause (the differences
  are not at block edges). Until settled, use `g`'s smoother: it is the measured one, and it keeps `0x20` frames within
  2 levels.
- **No residual edge filter** ([g/i 14](video2.md#14-the-residual-edge-filter)): adding it to `f` RESIDUAL MBs takes
  `fmv12a` off RAD's floor at frame 36 (largest difference 5 where none is needed) `[probe:F3]`.

## 8. Across frames

Only the filtered reference crosses a frame boundary. Quantisers and CBP histories restart per MB row, vectors per
slice, block state per frame.

## 9. Limits

As [g/i 17](video2.md#17-limits-on-hostile-input), and: refuse a frame whose quantiser leaves 0..15; DC and vector widths
top out at 10 bits, the vector start offset at +-496.

## 10. `f` against `g` and `i`

| Topic | `f` | `g`, `i` |
|---|---|---|
| block type | 2 bits | recency-list index |
| quantiser | per plane and kind, 0..15, 8 at every MB row, coded per plane | one per MB per kind, 0..36, spatially predicted |
| order in a plane | CBP, quantiser, DCs, AC | quantiser per MB first, then CBP, DCs, AC |
| CBP | reuse codes, nibbles from nibble 1, per-block codebook bits | popcount-steered codes, one codebook bit |
| DC | fixed width per plane, signs per group of 4, slice-start value | unary-prefixed per value |
| AC | level code then run code; zero levels; symbol 12 = advance 62 | run code then unary level |
| dequantisation and transform | float32, column pass first, 512.5 bias, truncation | integer, row pass first |
| residual chroma | always coded, chroma matrix | behind a bit, residual matrix |
| vectors | always 4, fixed-width, slice-start offset; inner `c2 = med(T2, c0, c1)` | 1 or 4 from a code table; inner `c2 = med(L1, L3, c0)` |
| frame flags | 0x20 or 0xc000, never bit 13 | bit 13 always; 16-18 in `i` |
| residual edge filter | none | on with the edge directions |
| shared | bit reader, geometry, DC neighbours, offered DC, interpolation, edge rule, frame filters | |

## 11. Why the reference binary goes wrong on `f` inter frames

Found from the planes alone `[probe:F5]`. On `f` inter frames the reference binary does two things this page does not:

1. It dequantises RESIDUAL chroma DCs with a fixed scale of 4 (what `f_dc_scale` gives for q 0..4) whatever the quantiser,
   instead of `f_dc_scale[q]`. Luma residual DCs and all intra DCs use `f_dc_scale[q]` there as here.
2. It adds a residual as `prediction + (out - 512.0)` rather than `(prediction + out) - 512.0`.

With both, the prototype reproduces the reference binary bit for bit (`brn2_outro` frames 0-2, `fmv12a` frames 0-36). The
second changes nothing against RAD; the first is the fault: it takes `fmv12a` off RAD's floor at frame 35 (largest
difference 20 by frame 45, against 5 without it) and `brn2_outro` to 46 by frame 5 (7 without). So the reference
binary's `f` drift is, at its root, the residual chroma DC scale, compounded through the reference frame (and on `0x20`
frames by whatever its filters do differently, a smaller effect: section 7).

## 12. Verification record

The prototype `proto_f.py` (Python, numpy float32) decodes from this page; its log of every frame, the comparisons and
all variant runs are in `guacamole-research/bink-ref/notes/video2-probes/` (`out/fv_*`, `out/kv_*`). RAD frames come from
the reference lane's `rad-frames.sh`, compared with `cmpframes` (BT.601, full range for video flag 0x10, limited without;
a frame decoded right sits at a largest channel difference of 2).

- **F1 parse and keyframes**: 968 frames of five files decoded with these rules (`fg3_outro` 30, `brn2_outro` 103,
  `sky1_outro` 200, `soul_gem_ninjini_mix_360` 335, `fmv12a` 300): slice 2 started on its offset word in every one and
  every frame ended 0 to 31 bits before the packet's end. Every `0xc000` keyframe is bit-exact with the reference
  binary's planes (8 of 8: the four files' frame 0 and `ninjini` frames 0, 149, 150, 151); `0x20` keyframes are not (F4).
- **F2 the DC start width**: the wiki's width desynchronises the first `fmv12a` keyframe; the patch's parses every frame.
- **F3 inter frames against RAD**, largest channel difference per frame, with the page's rules:
  - `fg3_outro` (32 x 32 placeholder): 30 of 30 at the floor (largest 1), and bit-exact with the reference binary.
  - `sky1_outro` (static 1024 x 640): frames 0-199 at the floor (largest 2).
  - `fmv12a`: frames 0-36 at the floor, then a slow drift on `0x20` frames: 3-5 to frame 60, 11-14 by 70-90, 21-27
    by 100-120, 54-65 by 240-260 (68 at frame 262); it dips as scenes change and never resets (one keyframe).
  - `brn2_outro`: off the floor from frame 1 (3), growing (7 by frame 3, 12 by 10, 63 at frame 50, 25-40 after its
    scene change).
  - `soul_gem_ninjini_mix_360`: off from frame 1 (4), 19 by frame 30; its keyframes come back to 2-5 (frames 11, 12,
    135, 147-155) and the error grows again after each (largest 56, frame 298).

  Variants that were tested and lose against RAD (each named at its rule above): no filters on `0x20`; edge filter, smoother or
  luma alone; 32-unit smoother threshold; counting coded zeros; residual edge filter; `g`'s inner `c2`; the patch's
  interpolation; luma matrix for residual chroma; shared or per-slice quantisers; no residual DC prediction; offered DCs
  from the reference frame; and, for residuals, truncation, floor, round-half-even, half-down, half-toward-zero and
  bias-free rounding, on all residual blocks or only those without AC data, and shifted or fixed chroma DC scales.
- **F4 `0x20` keyframes against the reference binary**: `ninjini` keyframe 11, see section 7.
- **F5 the reference binary's `f` rules**: section 11.
- **Tables**: `gen_tables_f.py` writes [video2f.tables](tables/video2f.tables) from the patch and checks the wiki's KB2f
  codebooks (quantiser, both level tables, both run tables: all agree) and Kraft sums (all exactly 1).

## 13. Open items, ranked

1. `OPEN:` the chroma of `f` inter frames. On `brn2_outro` and `soul_gem_ninjini_mix_360` the decode leaves RAD's floor
   from frame 1 in chroma alone (luma stays on it), by one level per sample at first, then compounding. The first
   instance traced is a RESIDUAL MB of `brn2_outro` frame 1 at (24, 3) whose Cb blocks have no AC and a residual DC of 12
   (q 9, level 1, so 1.5 levels): this page adds 2, RAD (from its RGB) and the reference binary add 1, and the INTRA MBs
   to its right inherit the difference through DC prediction. Every rounding and scale rule tried that fixes that block
   breaks more elsewhere (F3). What would settle it: RAD's own planes (its DLL through the exported API, as ByroRedux
   does) for a handful of `brn2_outro` frame-1 blocks, or a tiny handcrafted `KB2f` stream with one residual chroma
   block per DC value, through RAD's converter.
2. `OPEN:` the smoother's arithmetic on `0x20` frames (section 7): within 2 levels, not exact.
3. `OPEN:` alpha (no `f` file has it; the patch skips alpha in MOTION and RESIDUAL MBs), sizes that need padding, and
   quantisers past 15: none on the discs. Refuse them.
