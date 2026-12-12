# Bink 2 video: revision `f`, the float bitstream (`KB2f`)

Draft 3, 2026-12-11, its record brought up to date the same day (openspec AW.202). The bitstream of the 18 `KB2f`
files on the discs, written so that a decoder built from this page, plus the sections of the `g`/`i` page
([video2.md](video2.md)) it names as shared, decodes them; how close that gets to RAD is
[section 12](#12-verification-record): the decoder written from this draft (openspec AW.14, AW.186) equals RAD pixel
for pixel on every frame of all 18 files, 19,916 of 19,916 (F12). Draft 2's decoder left RAD in five files, only at
7.1's last step, which this draft restates from a probe (F11). What is still open is in
[section 13](#13-open-items-ranked). Tables are in [tables/video2f.tables](tables/video2f.tables) (`code` names
here); a script extracted every one from the ffmpeg-devel patch and checked those the wiki lists against it (all
agree), except the two smoother tables, which come from this page's probes (7.1).

The patch's `[ffmpeg-devel:bink2f.c]` (LGPL-2.1-or-later, the 2020-03-20 revision, read in full) is the only full
description of `f`, and ByroRedux covers no `f` at all; sources and tags are otherwise the `g`/`i` page's
([its section 0](video2.md#0-sources-and-tags)). Every rule here rests on the patch, the wiki's KB2f section or
koala's float section, then on this page's experiments `[probe:Fn]` against the reference binary (planes) and RAD's
converter (RGB), on disc files and on movies built for one question each (F6-F11). Where an experiment overrode the
patch the rule says so; five rules are in no source at all (5.4's `b >= 10` start, 5.6's premultiplied dequantiser,
5.8's DC-only quadrants and add order, 7.1's smoother and its last step).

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
| in-loop frame filters | the same passes, flag bits, flat blocks and DC grid; the smoother's surface is `f`'s own (7.1) | [g/i 15](video2.md#15-the-frame-filters-in-loop) |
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
  the reference binary (which equals RAD on all 13 of that file's keyframes, F12) in 255,014 luma samples by up to
  19; with `g`'s filters in 80,043 by at most 2 `[probe:F4]`; with 7.1's smoother it equals it (F1).

(The frame-45 figures above are draft 1's, against RAD's floor of 2 and with `g`'s smoother; they still rank the
choices, and section 12 has this draft's exact figures.)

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
run code tables. In the loops below `j` is a set bit's VALUE (1, 2, 4 or 8), not its index, as the patch's loop runs
it `[ffmpeg-devel:bink2f.c]`: `h |= j` sets that very bit, which `h &= m` then keeps (read as an index, a one-bit
nibble's codebook bit would land on the wrong bit, or on none for bit 0). The decoder reading it so parses every disc
frame and equals RAD on all 19,916 (F12).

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
        for j in 1, 2, 4, 8, where m & j: if bit() == 1: h |= j    // j the bit's value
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
for j in 1, 2, 4, 8, where lo & j: if bit() == 1: h |= j      // j the bit's value, as in 5.1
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
    else:
        start = 0                                 // no start value, and block 0 predicts from 0, not 1024
delta[i] = float32(level[i]) * f_dc_scale[q]      // a float32 product
```
`[ffmpeg-devel:bink2f.c]` `[wiki:Bink_Video_2]` `[koala:SPEC §5.3]`. The wiki writes the start value one bit wider (its
`add_bits` table is `f_dc_start_base - 1` and it subtracts 1 again); the patch's width is the one that parses
`[probe:F2]`. The start value is read for each of the three intra planes of the first MB, never for a residual plane.

The `else` branch is RAD's and in no source: when `b >= 10` (a first MB whose levels need 9 or 10 bits at quantisers
0-6, 8 or more at 7-9, and so on down the table) the plane's first block starts from 0 instead of 1024. Built
keyframes with `b` of 10 and 11, in luma and in chroma, at quantisers 0, 5, 7 and 12, come out of RAD's converter
equal to a decode with this rule and 28 to 68 levels off without it; the reference binary and the patch keep 1024
`[probe:F9]`. One plane on the discs reaches it (17,499 slice-first intra planes parsed, F1): `fmv12b` frame 322, an
inter frame whose first MB is INTRA with luma `q` 7 and `w` 8. Decoded with the rule, that MB and the MBs predicted
from it equal RAD; with 1024 they are off in 9,379 pixels.

Prediction is [g/i 11.2](video2.md#112-intra-dc-prediction) (intra) and [g/i 11.3](video2.md#113-residual-dc-prediction)
(residual) in float32, with the same neighbours, the same 1024 (but see above) and 0 starts and the same clamps
(0..2047 and -1023..1023) `[ffmpeg-devel:bink2f.c]`. Compute the gradient as `(T + L) - TL`, each step rounded to float32; the DCs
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

Float32:

```
coef[scan[i]] = float32(v) * float32(f_ac_scale[q] * M[scan[i]])  // the scale times the matrix first, then the level
coef[0]       = dc * 0.125 + 512.5                                 // DC term plus the output bias (5.8)
```

The patch multiplies left to right, `(v * f_ac_scale[q]) * M` `[ffmpeg-devel:bink2f.c]`. RAD premultiplies
`[probe:F7]`: the two orders round differently in a sample now and then, and both whole-file differences left
once RAD decided the ties (F3's oracle: two intra chroma samples of `fmv12a` frame 61, a residual luma sample of
`brn2_outro` frame 4, each one level, then carried) go away with the premultiplied table and with nothing else
tried (the other product order, float64 or fused multiply-adds in the transform). The reference binary multiplies in
the patch's order, one of the two places it leaves RAD on keyframes (section 11).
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

The bias passes through unchanged (the DC gain is 1), so every output is the true value plus 512.5. Decoded this way,
every one of the 19,916 disc frames equals RAD (F12), so the pass order, the constants and the float32 rounding are
right as written. Each op rounds on its own: the reference binary fuses three of them into multiply-adds, its other
place off RAD (section 11).

### 5.8 Making samples

- **INTRA**: `sample = clip8(trunc(out - 512.0))`, the subtraction rounded to float32, `trunc` toward zero
  `[ffmpeg-devel:bink2f.c]`. With the bias that is round-half-up of the true value.
- **RESIDUAL**, per quadrant: luma blocks `4g .. 4g+3` (the quadrant of CBP nibble `g`), or a chroma plane's four
  blocks.
  - If any block of the quadrant read a non-zero AC level (5.5), every block of the quadrant goes through the
    transform: `sample = clip8(trunc(prediction + (out - 512.0)))`, the subtraction first, each step rounded to
    float32 `[probe:F7]`. The patch writes `(prediction + out) - 512.0` `[ffmpeg-devel:bink2f.c]`; that order is
    off RAD by one level in a few samples a frame (8 pixels in `brn2_outro` frame 1), this one is not.
  - Otherwise (a DC-only quadrant, which includes a block whose CBP bit is set but whose levels were all coded zeros,
    a case only built streams have: F6, F12) there is no transform. Each block adds one integer to its 64 prediction
    samples, `sample = clip8(prediction + R)`:
    ```
    R = trunc(dc / 8 + 1/2)          // toward zero, so -24 gives -2 where the transform path gives -3
    except dc = 4 gives 0 and dc = 12 gives 1
    ```
    `[probe:F6]`, in no source. `dc` is the block's final residual DC (5.4), a whole number. The two exceptions
    are the only `dc` where `dc/8 + 1/2` is exactly 1 or 2; 3, 4 and up (dc 20, 28, ...) truncate as written.
    Measured for levels -16..16 at every quantiser and for every multiple of 4, 6 or 7 in -1023..1023 (876 values
    in all); R depends on `dc` alone, not on the plane, the quantiser or the prediction. Intra blocks do not have this
    path (intra `dc` 4 and 12 come out 1 and 2). The two exceptions are the constant of 7.1's last step:
    `R = trunc(dc * 0.125 + half)`, the sum rounded to float32 with 7.1's `half` (0x3EFFFFFD), equals the rule above at
    every `dc` in -1023..1023 (a script's check of the two forms, `notes/clarify-f/`), so one constant serves both.

  There is no residual edge filter (section 7).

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

- **In-loop frame filters**: the order and passes of [g/i 15](video2.md#15-the-frame-filters-in-loop), driven by the
  frame flags (2.1): on `0x20` frames the smoother (7.1, NOT `g`'s) and then `g`'s edge filter both ways
  ([g/i 15.4](video2.md#154-the-frame-edge-filter)), on `0xc000` frames nothing. Block state as
  [g/i 15.2](video2.md#152-block-state), with `n` from 5.5 and the intra DCs of 5.4 (no padding, section 2, so the
  H16 limit never acts).
- **No residual edge filter** ([g/i 14](video2.md#14-the-residual-edge-filter)): adding it to `f` RESIDUAL MBs takes
  `fmv12a` off RAD's floor at frame 36 (largest difference 5 where none is needed) `[probe:F3]`.

### 7.1 The flat-block smoother

Which blocks are smoothed and the 3 x 3 grid `g[row][col]` of DCs they are smoothed from are `g`'s
([g/i 15.3](video2.md#153-the-flat-block-smoother)): flat blocks, `thr = 8 * (flags & 0xFF)` (256 on every `0x20`
frame), a neighbour usable when inside the plane's block grid, flat and less than `thr` from `c`, left and right
replaced by `c`, the rows above and below by the own row's value in their column. The surface is `f`'s own
`[probe:F8]` and in no source; RAD computes it in float32 in exactly this order `[probe:F10]`:

```
r = float32(1 / 29032)                                 // bit pattern 0x381078C5; 29032 = 8 * 3629
for each sample (x, y) of the block, x and y in 0 .. 7:
    acc = 0.0                                          // float32
    for i in 0, 1, 2:                                  // grid column: left, own, right   (columns OUTER)
        for j in 0, 1, 2:                              // grid row: above, own, below     (rows inner)
            W = box[x][i] * par[y][j] + par[x][i] * box[y][j]      // whole number, 0 .. 2496 (below)
            w = float32(W) * r                                      // rounded to float32
            acc = acc + w * float32(g[j][i])                        // the product, then the sum, each rounded to float32
    sample = clip8(floor(acc + half))                  // half = 0x3EFFFFFD (0.49999991), NOT 0.5; sum in float32
```

`box` is `f_smooth_box` and `par` is `f_smooth_par` ([tables/video2f.tables](tables/video2f.tables)); `w` depends
only on `(x, y, j, i)`, so a decoder builds its 576 values once. `W` runs 0 to 2496: the own cell (`i = j = 1`) gives
1140 to 2496, the largest at the four centre samples (`x` and `y` in 3..4: 8 x 156 + 156 x 8), the eight other cells
0 to 1340 (256 of the 576 are 0, cells no tap reaches), and the nine of a sample always sum to 3630, the kernel's
weight below (a script's count over the tables, `notes/clarify-f-2/wrange.py`). In exact arithmetic the result is
`floor(S / 29032 + 1/2)` with `S` the sum of `W * g[j][i]` over the nine cells, which is how the kernel was found and
what the float32 evaluation gives everywhere except on exact halves (below).

The kernel is an 11 x 11 `50 - dx^2 - dy^2` (`|dx|, |dy| <= 5`, zero at the corners) centred on the sample and run over the image in which each of the nine blocks is flat at its grid value. `box[x][i]` counts the taps
`x-5 .. x+5` that land in block column `i`, `par[x][i]` sums `25 - d^2` over them, and `box * par + par * box` is the
kernel summed block by block. Its weights sum to 3630 and RAD normalises by 3629 (times 8 for DC units): a gain of
3630/3629 that is real, not a rounding artefact (unit gain leaves 299,377 of the probe's samples off).

On exact halves the evaluation order is the whole rule. Of 16,672 samples built to land on one (F10, levels 49.5 to
214.5), the float32 evaluation above rounds 1,669 down, and it gets all 16,672 right. Rows outer misses 1,785, the
reverse raster order 2,694; the same order with `W / 29032` rounded once to float32 misses 326; float64 accumulation
5,003.

The last step's constant is RAD's and in no source `[probe:F11]`: `half` is the float32 three steps under 1/2. Against
`floor(acc + 0.5)` it changes exactly three float32 sums in 0 .. 256, each by one level down: 0.49999997 and 0.5 give 0,
and 1.5 gives 1. A sum one step above (0.50000006, 1.5000001) still rounds up, and from 2.5 up `acc + half` rounds back
onto the whole number, so every half rounds up as with 0.5. Draft 2 had 0.5 here, which put 14 luma samples of the
discs one level over RAD, each where the float32 sum is exactly 1.5 (`fmv11` frame 1601, Y block (76, 54), sample
(3, 3), grid [[12, 8, 8], [12, 12, 16], [12, 18, 18]]: `S` = 43,548, draft 2's sample 2, RAD's 1), and carried them
into the frames predicted from them (F12). F10's halves all lie where `half` and 0.5 agree, so it could not see this.

The kernel came from impulses: `0x20` keyframes with single-block DC steps measured all nine weights at every sample
to 1e-5, and they are whole multiples of 1/3630 of rank 2 (not separable, so `g`'s product form cannot fit) that
`box * par + par * box` reproduces exactly. Random DC fields (1 level to past the threshold) and steps at block, MB
and slice edges then checked it: `g`'s smoother leaves 2.4 million of their 9.4 million samples off by up to 3
levels, the float32 rule above none. That settles F4's OPEN (`g`'s smoother left `ninjini` keyframe 11 80,043 samples
off).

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
| dequantisation and transform | float32, level times a premultiplied scale-and-matrix, column pass first, 512.5 bias, truncation | integer, row pass first |
| residual quadrant without AC | no transform: `trunc(dc/8 + 1/2)` per block, dc 4 and 12 give 0 and 1 (7.1's `half` in place of 1/2) | the transform (its DC-only result is exact) |
| residual add | `prediction + (out - 512.0)`, float32 | integer add |
| slice-start DC | a value of `10 - b` bits; none when `b >= 10`, and then block 0 starts from 0 | none (1024) |
| residual chroma | always coded, chroma matrix | behind a bit, residual matrix |
| smoother | 11 x 11 kernel `50 - dx^2 - dy^2`, gain 3630/3629, float32 with grid columns outer, last step `floor(acc + 0x3EFFFFFD)` | the `filter_b_weight` blend |
| vectors | always 4, fixed-width, slice-start offset; inner `c2 = med(T2, c0, c1)` | 1 or 4 from a code table; inner `c2 = med(L1, L3, c0)` |
| frame flags | 0x20 or 0xc000, never bit 13 | bit 13 always; 16-18 in `i` |
| residual edge filter | none | on with the edge directions |
| shared | bit reader, geometry, DC neighbours, offered DC, interpolation, vector edge rule, filter order, flat-block choice and grid, frame edge filter | |

## 11. Where the reference binary leaves RAD on `f`

On inter frames, two faults, both in RESIDUAL blocks, found from its planes `[probe:F5]` and pinned on the built
sweeps `[probe:F6]`:

1. It dequantises residual CHROMA DCs with a fixed scale of 4 (what `f_dc_scale` gives for q 0..4) whatever the
   quantiser. Its value in every one of the sweep's 984 chroma tests (q 0-15) is that of scale 4; its 492 luma tests
   and all intra DCs use `f_dc_scale[q]`, as RAD does.
2. It has no DC-only quadrant path (5.8): every residual block goes through the transform, so a quadrant without AC
   rounds half up where RAD truncates (600 of the sweep's 1,476 tests differ from RAD on that alone).

On keyframes its float32 arithmetic differs from RAD's in two places, each moving a sample by one level now and then
`[probe:F13]`:

3. It dequantises in the patch's order, `(v * f_ac_scale[q]) * M`, where RAD premultiplies (5.6).
4. Its transform fuses three multiply-adds of each 1-D pass, product and sum rounded once to float32:
   `b = fma(x2 - x6, k1, -a)`, `o1 = fma(h, k3, z2) - s` and `o3 = fma(f, k4, -z2) + o2`, where 5.7 rounds every
   product on its own.

With both, as written, the prototype equals the reference binary's planes on every one of the 149 `KB2f` keyframes.
With neither (this page) it equals them on 133; the other 16 are one level off in 1 or 2 samples each (20 samples, one
of them chroma): `fmv02` 1391 and 1851, `fmv05` 692 and 1541, `fmv06` 1428, `fmv09` 2738, `fmv10` 187, `fmv11` 781
(the chroma one), 1214, 2076 and 2716, `fmv12b` 4, 280, 1717, 2313 and 2513, and on each RAD sides with this page
(F12). Neither alone is the reference, since each moves samples the other moves back: the patch's order alone equals
it on 137 (5 of the 16, and `fmv05` 1813 lost), the fused multiply-adds alone on 142 (11 of the 16, and two keyframes
this page matches lost, one chroma sample each: `fmv05` 1429, U (242, 316), 129 where the reference has 130, and
`fmv11` 707, V (411, 259), 137 against 138). Why it fuses is not known (its source is not read); a compiler that
contracts `a * b + c` on arm64, the build here, would.

Flat blocks reach neither (no AC level to dequantise, and a lone DC term leaves every multiply-add at 0), which is why
its planes are a sound measure of the smoother: it follows 7.1 down to the last step's constant on F11's probes.

Everything else seen it does as RAD does: the add order `prediction + (out - 512.0)` (F7: the patch's order is the one
off RAD) and `f`'s smoother (F8, F10, F11). On built streams it also keeps 1024 when `b >= 10` (F9, 5.4). With faults
1 and 2 the prototype reproduced it bit for bit on `brn2_outro` frames 0-2 and `fmv12a` 0-36; fault 1 alone took
`fmv12a` 20 levels off RAD by frame 45 and `brn2_outro` 46 by frame 5, compounding through the reference frame.

## 12. Verification record

The prototype `proto_f.py` (Python, numpy float32) decodes from this page; its log of every frame, the comparisons and
all variant runs are in `guacamole-research/bink-ref/notes/video2-probes/` (`out/fx_*` for this draft). RAD frames come
from the reference lane's `rad-frames.sh`. Draft 1 compared them with `cmpframes` (BT.601, a decode right sat at a
largest channel difference of 2); this draft compares with `rgb-exact`, RAD's own conversion reproduced exactly
([colour.md](colour.md)), so "equal" below means 0 differing pixels.

- **F1 parse and keyframes**: all 18 files, 19,916 frames, parsed with this page's syntax by a second, parse-only
  implementation (`kb2f_parse.rs`): no parse error, every frame ends 0 to 31 bits before its packet's end, and slice 2
  starts on its offset word in all 19,766 two-slice frames (the 150 frames of the five 32 x 32 placeholders have one
  slice and an offset word of 0). The flags histogram is 2.1's (14,751 `0x20`, 5,165 `0xc000`). The 15 keyframes of
  `brn2_outro`, `fmv12a` and `ninjini` (six `0xc000`, nine `0x20`) equal the reference binary's planes bit for bit.
  (With the rational of 7.1 rounded up in place of its float32 order, the nine `0x20` ones were off in 1 to 6
  samples each, all exact halves.) F1 checked those 15 alone: over all 149 the reference binary leaves this page on
  16, and RAD sides with this page on each (F12, section 11).
- **F2 the DC start width**: the wiki's width desynchronises the first `fmv12a` keyframe; the patch's parses every frame.
- **F3 whole files against RAD**, every frame, pixels off RAD's own RGB:

  | File | Frames | This page (7.1 in float32) | 7.1's rational, halves rounded up | Exact halves (RAD's downs) |
  |---|---|---|---|---|
  | `brn2_outro` | 103 | equal in every frame | 26 pixels in 11 frames, largest 1, no growth | 121 (8) |
  | `fmv12a` | 300 | equal in every frame | 381 pixels in 80 frames, all by one level, no growth | 1,171 (50) |
  | `soul_gem_ninjini_mix_360` (limited range) | 335 | equal in every frame | equal to frame 7, then carried, up to 3 % of a frame's pixels from frame 245, largest 5 levels | 2,976 (212) |

  So this page decodes the three files as RAD does on all 738 frames, with nothing growing along a run. The middle
  column is why 7.1's order matters: an exact half rounded the wrong way becomes a reference sample and an offered
  DC. Before the order was found, an oracle (the filters run with halves up and with halves down, each keeping
  whichever RAD's RGB shows; a `notes/video2-probes` diagnostic) had already shown the halves to be the only
  difference left, and its 4,999 decided halves are part of F10's check. Draft 1's figures (the floor-of-2
  comparison, before 5.4, 5.6, 5.8 and 7.1 were found) were drifts of 7 to 68 levels in the same files.

  Variants that were tested and lose against RAD (each named at its rule above): no filters on `0x20`; edge filter, smoother or
  luma alone; 32-unit smoother threshold; counting coded zeros; residual edge filter; `g`'s inner `c2`; the patch's
  interpolation; luma matrix for residual chroma; shared or per-slice quantisers; no residual DC prediction; offered DCs
  from the reference frame; for residuals, every rounding of a single block tried in draft 1; the horizontal edge pass
  before the vertical one (31,846 pixels off in `fmv12a` frame 61).
- **F4 `0x20` keyframes against the reference binary**: `ninjini` keyframe 11 with `g`'s smoother; settled by F8.
- **F5 the reference binary's `f` rules**: section 11.

F6 to F11 use movies built for the question: `kb2f_writer.py` writes a `KB2f` file from this page's syntax (header,
no audio track, index, packets of flags word, slice-2 offset and two slices) and RAD's converter took every one.
Levels are read off RAD's RGB with `rgb-exact` or with calibration keyframes of flat levels 0-255 in the same movie.

- **F6 residual without AC** (5.8): a flat keyframe, then RESIDUAL MBs with one plane's residual DC set.
  - 1,476 tests, every plane, quantiser 0-15 and level -16..16: RAD departs from the transform path's rounding in 600,
    and `trunc(dc/8 + 1/2)` with the two exceptions accounts for all 1,476.
  - 1,142 tests with `dc` every multiple of 4, 6 or 7 in -1023..1023 (876 values): the same rule, no other exception.
  - 240 tests at prediction levels 60-201: no dependence on the prediction.
  - 520 luma tests with one AC level (plus or minus 1 or 3, scan index 1 or 2) in block 0, read per pixel: the AC
    block's quadrant follows the transform path, the other three quadrants the DC-only rule, 0 pixels off.
  - 320 random quadrant mixes, read per pixel: 0 pixels off once a quadrant counts as DC-only by its non-zero levels;
    81 of them have a CBP bit set over all-zero levels, and counting by CBP bits leaves 55 of those off.
- **F7 float order on the transform path** (5.6, 5.8), both found on disc frames against RAD:
  - the add: with `prediction + (out - 512.0)` `brn2_outro` frames 1-3 (`0xc000`) equal RAD; with the patch's
    `(prediction + out) - 512.0` they are off in 8, 10 and 6 pixels, each at one sample of an AC block.
  - the dequantiser: 5.6's two frames (1 and 15 pixels off with the patch's order) equal RAD with
    `v * (scale * M)`; `(v * M) * scale`, a float64 transform and fused multiply-adds each leave them.
- **F8 the smoother** (7.1): 40 `0x20` keyframes of impulses on a 3-block lattice, chroma included, against the
  reference binary's planes (the weights); then 48 keyframes of 512 x 256 (random DC fields of 12 spreads up to the
  whole range, steps of 1 to 64 levels in rows and checkerboards) against both. Decoded with 7.1 the 48 equal RAD's
  RGB in all 6,291,456 pixels and the reference binary's planes in every sample outside frame 11 (where it keeps
  1024, F9). With the rational rounded up they were off in 24, the exact halves both of them round down.
- **F9 the slice-start value** (5.4): 16 keyframes whose first MB has `b` from 7 to 11 in luma or chroma at quantisers
  0, 5, 7 and 12: 0 pixels off RAD with the `b >= 10` rule; without it the five with `b >= 10` are off in every pixel
  (up to 68). One of the smoother probe's keyframes (a DC field across the whole range) had found it.
- **F10 the smoother's evaluation order** (7.1): 24 `0x20` keyframes (`mk_tieprobe.py`) of isolated one-directional
  grids (rows or columns constant, separators 700 DC units away), at DC scales 4, 6, 7 and 8, each built so that one
  row or column of its block lands exactly on a half at all eight samples: 2,084 such lines, 16,672 samples, decoded
  by the reference binary (whose two keyframe differences need AC levels, section 11, so it decides a flat probe as
  RAD does: F8, F11). Every non-tie sample of those blocks matches the rational. On the ties the direction varies with
  the position along the line and with the values (in a block varying only vertically, row 0 at output level 192 goes
  down at columns 0 and 5 when the row above is darker and at column 3 when it is lighter), which is float rounding,
  not a positional rule. A search over weight constructions (`float32(W) * float32(1/29032)`, `float32(W / 29032)`,
  float32 division, the normaliser 3630 with the gain later), value units (DC or levels), accumulation orders (rows
  outer, columns outer, centre first, reversed, row sums) and final roundings found one fit: the order of 7.1, 16,672
  of 16,672. It then reproduces the 48-keyframe smoother probe at every one of its 9,437,184 samples, the 4,999 ties
  RAD's frames decided in F3's oracle runs, and both tie probes' 4,718,592 samples.
- **F11 the smoother's last step** (7.1), scripts in the research folder's `bink-ref/notes/clarify-f/`: 16 `0x20`
  keyframes of 512 x 256 (`mk_lowhalf.py`, q 0, no AC, so every block is flat) holding 2,048 isolated 3 x 3 groups of
  small luma DCs (0 to 64 DC units), chosen so that many samples land on an exact half of the rational at 0.5 to 4.5
  with 7.1's float32 sum on the half or 1 to 3 float32 steps either side. Chroma is flat 128, so RAD's RGB is a
  function of luma and the pixel's row and column parity, and `read_lowhalf.py` reads RAD's luma back through the
  inverse of `rgb-exact` on a ramp. Every one of the 2,097,152 samples is read; at the exact halves (`f11_table.py`):

  | float32 sum | samples | RAD's sample | `floor(acc + 0.5)` |
  |---|---|---|---|
  | 0.49999997 | 60 | 0 | 1 |
  | 0.5 | 600 | 0 | 1 |
  | 0.50000006 | 13 | 1 | 1 |
  | 1.4999999 | 150 | 1 | 1 |
  | 1.5 | 500 | 1 | 2 |
  | 1.5000001 | 153 | 2 | 2 |
  | 1.5000002 | 43 | 2 | 2 |
  | 2.4999998 | 101 | 2 | 2 |
  | 2.5 | 149 | 3 | 3 |
  | 2.5000002 | 100 | 3 | 3 |
  | 2.5000005 | 3 | 3 | 3 |
  | 3.4999998 | 60 | 3 | 3 |
  | 3.5 | 150 | 4 | 4 |
  | 3.5000002 | 60 | 4 | 4 |
  | 3.5000005 | 60 | 4 | 4 |
  | 4.5 | 6 | 5 | 5 |
  | 4.5000005 | 1 | 5 | 5 |

  and the other 2,094,943 samples as the rational. 16 more keyframes (`mk_lowhalf_c.py`) put the groups in Cr, then
  Cb, with luma flat at 255 so that a low Cr shows in R and a low Cb in B, unclipped. Whole planes through `rgb-exact`
  against RAD (`judge_planes.py`), luma movie and chroma movie: `floor(acc + half)` with `half` the float32 0x3EFFFFFD
  leaves 0 and 0 pixels off; 0.5 leaves 1,160 and 1,160; the neighbouring constants 0x3EFFFFFF 1,100 and 842,
  0x3EFFFFFE 500 and 413, 0x3EFFFFFC 13 and 116 (the 0.50000006 sums). One float32 fits, in both planes. The reference
  binary's planes of both movies equal the 0x3EFFFFFD decode byte for byte.
- **F12 the decoder** (`crates/guac-bink`, written from draft 2 as openspec AW.14, its smoother's last step brought to
  draft 3 as AW.186; its logs under the research folder's `aw-bink/f/`), every frame of all 18 files against RAD
  through `rgb-exact`: **all 19,916 frames equal, 0 differing pixels** (`judge-all-a10eba22.log`), the five 32 x 32
  placeholders and both limited-range files among them. It held again on `d5931087` after the review's fixes, and an
  independent checker that judged 6,919 frames of its own choosing across all 18 files found them equal too. Draft
  2's decoder (`floor(acc + 0.5)` at 7.1's last step) had left RAD on 210 frames of five files (`fmv05` 4 frames,
  `fmv09` 11, `fmv10` 13, `fmv11` 181 growing to 6 levels from one sample at frame 1601, `fmv12b` 1), all from 14
  luma samples (frames `fmv05` 252 and 1024; `fmv09` 678, 1294 and 1637 twice; `fmv10` 191 twice, 207, 239, 245 and
  296; `fmv11` 1601; `fmv12b` 394). Draft 3 inferred that no disc sample sits at the other two sums where 7.1's last
  step parts from `floor(acc + 0.5)`; the decoder's counted walk (`walk-c5a97065.log`) measured it: 0 smoothed
  samples at a float32 sum of 0.49999997, 0 at 0.5 and 14 at 1.5 (those 14), so no other disc sample moved. The same
  walk says what the rules meet on the discs: flags as 2.1; every quantiser 0 to 15 in all six plane and kind pairs;
  macroblocks intra 3,190,577 (keyframes' included), skip 2,130,502, motion 1,815,817, residual 9,086,822; residual
  quadrants with AC 35,288,999 and DC-only 19,231,933 (DC-only blocks at dc 4 628,517, at dc 12 55,796); 17,499
  slice-first intra planes, one with `b >= 10` (5.4); and NO coded block whose levels are all coded zeros, so 5.8's
  case of a CBP bit set over all-zero levels occurs only in built streams (F6). Beside the reference binary: its planes equal this page's on 133 of the
  149 keyframes, and on the other 16 RAD sides with this page (section 11).
- **F13 the reference binary's keyframe arithmetic** (section 11): the prototype with its diagnostic switches for the
  patch's dequantiser order and for fused multiply-adds in the transform (`fma(a, b, c)` computed in float64, then
  rounded to float32: a float32 product is exact in float64, so this parts from a single-rounding fma only where the
  float64 sum lands on a float32 midpoint), against the reference binary's planes of all 149 keyframes: this page 133
  equal, both switches 149, the dequantiser order alone 137, the multiply-adds alone 142, each with the keyframes
  section 11 names (`allkeys.py` in `notes/clarify-f/` for the first two, `allkeys2.py` in `notes/clarify-f-2/` for
  each alone). With the dequantiser order and only two of the three fused, each choice loses keyframes: `b` rounded
  in two steps 147, `o1` 142, `o3` 145, so the reference fuses all three, in 11's form. With neither switch and with
  each alone the prototype leaves the reference binary on the same keyframes as the decoder (F12) at the same
  samples, and an independent checker's runs give the same four counts. Draft 3 gave the multiply-adds alone as
  "11 of the 16": `variants.py` had run them on those 16 (and `fmv05` 1813) only, so it could not see the two they
  lose.
- **Tables**: `gen_tables_f.py` writes [video2f.tables](tables/video2f.tables) from the patch and checks the wiki's KB2f
  codebooks (quantiser, both level tables, both run tables: all agree) and Kraft sums (all exactly 1); it also writes
  the two smoother tables of 7.1, computed from the kernel.

## 13. Open items, ranked

Draft 2's first item, coverage, is closed: every frame of all 18 files has been decoded and judged by RAD, and the
decoder written from this draft equals it on all 19,916 (F12), the five files draft 2 left off at 7.1's last step
included once F11 settled it.

1. `OPEN:` alpha (no `f` file has it; the patch skips alpha in MOTION and RESIDUAL MBs), sizes that need padding, and
   quantisers past 15: none on the discs. Refuse them.
