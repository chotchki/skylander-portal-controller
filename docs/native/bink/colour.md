# RAD's colour conversion

RAD's converter turns a decoded yuv420p frame into RGB with fixed integer arithmetic. Chroma is upsampled
bilinearly and kept at 1/16 precision. Each colour term is a table of 12-bit coefficients rounded to 1/8 of
an output step. A static 2×2 ordered dither is added, then the sum is shifted down and clamped. Written out
below, the arithmetic reproduces RAD's BMPs byte for byte: 0 differing pixels in 3.29 billion wherever the
reference decode is right. A decode can therefore be judged against RAD by EQUALITY, not by the "within 2
of 255" floor [README.md](README.md) used before.

Source: black-box measurement only `[probe:rad-colour]`. RAD Video Tools 2026.12 (`radvideo64.exe binkconv`
to 24-bit BMP, run as `REFERENCE.md` documents) is the device under test. The input is the reference decode's
planes: stock FFmpeg for Bink 1, librempeg for Bink 2, both run as black boxes. RAD's binary was run, never
inspected. No decoder or converter source was read for this page. The experiments, their tools and every
number are in `bink-ref/notes/rad-colour/NOTES.md` in the research folder (outside the tree).

## Which range

Header video flag `0x10` (bytes 36-39) set means FULL range, clear means LIMITED `[probe:rad-colour-verify]`.
Measured limited: Bink 1 `BIKi` (5 files), `KB2f` with the flag clear (13 keyframes of one file, a 32×32
stub). Measured full: `KB2g` (4 files), `KB2i` (4 files), `KB2f` with the flag set (a keyframe, a static
file). Every `KB2g` and `KB2i` on the discs has the flag set.

## Chroma upsampling

Chroma planes are `cw` = ceil(w/2) by `ch` = ceil(h/2). For output pixel (x, y), counted from the top-left:

```
cx  = x >> 1                     cy  = y >> 1
cx' = x even ? max(cx-1, 0)      cy' = y even ? max(cy-1, 0)
             : min(cx+1, cw-1)                : min(cy+1, ch-1)

u16 = 9*U[cy][cx] + 3*U[cy][cx'] + 3*U[cy'][cx] + U[cy'][cx']      (0..4080, units of 1/16)
v16 = the same over V
```

- Weights 9/3/3/1: samples sited centred between luma pixels (MPEG-1/JPEG siting) `[probe:rad-colour-upsample]`.
- NO rounding: `u16` and `v16` enter the colour terms at 1/16 precision. Every other candidate leaves pixels
  off (share of pixels, largest difference, over 31 frames of three files) `[probe:rad-colour-upsample]`:
  the same filter rounded to whole chroma first 20-43% (1) or floored 29-59% (2), two rounded 3:1 passes in
  either order 20-46% (3),
  cosited horizontal siting 22-49% (29), nearest 21-49% (57), and interpolating the colour terms in place of
  the chroma 1.6-5.6% (1).
- Edges replicate (the clamps above). Mirroring instead (the outside neighbour of sample 0 is sample 1)
  puts 0.03-0.14% of pixels off, every one within 2 pixels of an edge `[probe:rad-colour-edges]`.

## One pixel

All sums are in units of 1/8 of an output step. `>>` is an arithmetic shift of a signed value (a floor);
32-bit integers hold every intermediate, since no product passes 2^25.

```
d = [0, 4, 6, 2][(y & 1)*2 + (x & 1)]       dither: (y0,x0) (y0,x1) (y1,x0) (y1,x1)

full range (flag 0x10 set):
  base = 8*Y
  r = base + ((5743*(v16-2048) + 6144) >> 13)                                 + d - 6
  g = base + ((-1410*(u16-2048) + 4096) >> 13) + ((-2925*(v16-2048) + 6144) >> 13) + d + 3
  b = base + ((7258*(u16-2048) + 4096) >> 13)                                 + d - 8

limited range (flag clear):
  base = (4768*(Y-16)) >> 9
  r = base + ((6536*(v16-2048)) >> 13)                                        + d - 7
  g = base + ((-1603*(u16-2048) + 2048) >> 13) + ((-3332*(v16-2048)) >> 13)       + d + 4
  b = base + ((8265*(u16-2048) + 2048) >> 13)                                 + d - 9

R = clamp(r >> 3, 0, 255)    G = clamp(g >> 3, 0, 255)    B = clamp(b >> 3, 0, 255)
```

Reading it:

- Coefficients are over 4096. `>> 13` takes chroma at 1/16 times a coefficient at 1/4096 down to 1/8 of a
  step (4 + 12 - 3 bits). Each chroma term is rounded to 1/8 ON ITS OWN before the sum; that per-term
  rounding is why G fits no single fixed-point sum at any precision `[probe:rad-colour-tables]`.
- In the limited Y term 4768/512 = 149/16, so `base` is floor(149·(Y-16)/16).
- The dither is static (every frame of every file uses the same cells) and periodic in 2×2: with flat chroma
  the colour is an exact function of (Y, U, V, y & 1, x & 1) and of no coarser key `[probe:rad-colour-dither]`.
  Its steps are a quarter of an output step (2 in these units), so a value whose fraction is f comes out one
  step larger in 0, 1, 2 or 3 of the four cells as f crosses 1/4, 1/2 and 3/4: cell (y1,x0) first, (y0,x0)
  never.
- The constants are measured, not derived. The full-range coefficients are round(4096·c) of the usual
  BT.601 set (1.402, 0.344136, 0.714136, 1.772); note 5743/4096 = 1.40210, and 1.402 itself does not fit. Of
  the limited ones only Y's 4768 is the usual rounding (of 1.164); the usual 1.596, 0.391, 0.813 and 2.018
  would give 6537, 1602, 3330 and 8266, and only 6536, 1603, 3332 and 8265 fit. Each is the only value
  within ±3 that fits, and at 2^13 and 2^14 resolution only its exact multiple does `[probe:rad-colour-scan]`.
- The rounding offsets (6144 and 4096 in full range, 2048 and 0 in limited) each sit inside a narrow measured
  range, listed under the record below. They follow the plane, not the channel: both V terms of a range
  share one offset and so do both U terms.
- Grey does not map to grey. Full-range grey Y gives R = Y-1 (Y in cell y1x0), G = Y (Y+1 in cell y1x0)
  and B = Y-1, clamped. Limited Y=16 gives (0, 0 or 1, 0) and Y=235 gives (254, 255, 253 or 254). A
  decoder test that expects grey to stay grey in RGB fails against RAD.

## The record

What the probes measured (2026-12-10, every frame of each file unless noted):

| Set | Files | Pixels compared | Differing pixels |
|---|---|---|---|
| fit | Giants `tfb_logo_640x456.mov`, `cynder.mov` (limited); Swap Force `soul_gem_scorpion_mix_360.bk2`, `brn1_outro.bk2` (`KB2g`); Trap Team `soulgem_475.mov`, Imaginators `bumper_tfb.bk2` (`KB2i`) | 1,612,824,000 | 65 |
| hold-out, Bink 1 (limited) | Giants `bash.mov`, Swap Force `gsbp_vvisions.bk2` (1040×620), Imaginators `c509_airvikingheavyinro.bk2` (1024×576) | 794,701,440 | 0 |
| hold-out, Bink 2 (full) | Imaginators `cyos_class_preview_doubler.bk2`, Trap Team `beenoxlogo.avi` (`KB2i`); Swap Force `soul_gem_aviator_mix_360.bk2`, `outlands01_outro.bk2` (`KB2g`) | 841,750,400 | 5,239 |
| hold-out, `KB2f` keyframes | Swap Force `soul_gem_ninjini_mix_360.bk2` (13 keyframes, limited, 1280×704), `brn2_outro.bk2` (frame 0, full, 1024×608) | 12,337,152 | 0 |
| extra | Swap Force `fg3_outro.bk2` (32×32, limited), SuperChargers `sky1_outro.bk2` frames 0-39 (1024×640, full) | 26,245,120 | 0 |

- We fitted the constants on the fit set's flat-chroma pixels (pixels whose 3×3 chroma neighbourhood is
  constant, 476 million of them) and picked the upsampling on 10 frames of one file. The narrower offset
  ranges below came afterwards from all of the fit set's pixels. The hold-out and extra files served the
  comparison and nothing else.
- Every differing pixel (5,304) sits in the bottom 64 rows of 37 frames of three `KB2g` files. Each frame
  examined is the REFERENCE decode differing from RAD's, not the conversion: one luma sample off by one
  (scorpion frames 76, 234 and 241), two U or two V samples off by one (scorpion 190 and 191, aviator 74),
  eight U samples along the last chroma row (outlands 91, first of the run 91-98). Aviator 268-283 starts
  in rows 704-719 (64 one-sample edits, nearly all luma +1, clear 73 of frame 268's 217 pixels), reaches
  row 656 by frame 279 and clears at 284, the shape of a bottom-edge decode error carried by motion. A
  conversion fault would show on every frame.
- `KB2f` inter frames are left out: librempeg's decode diverges there ([README.md](README.md)).
- `rgb-exact`, the measuring tool, writes BMPs byte-identical to RAD's, header included, on the 83 frames
  checked. A second converter written from this page alone (Python, nothing shared with the tool) matches
  RAD on all 6 frames tried, full and limited `[probe:rad-colour-verify]`.

Measured offset ranges (in the units of the formulas; the stated value lies in each)
`[probe:rad-colour-scan]`:

| Term | Full | Limited |
|---|---|---|
| R from V | 6140..6145 | 0..7 |
| G from U | 4094..4097 | 2047..2049 |
| G from V | 6144..6145 | 0..3 |
| B from U | 4092..4097 | 2046..2050 |
| Y | (none) | 0..31 over 512, all one table |

## Open

- OPEN: odd widths and heights. No file on the discs has one, so whether RAD treats an odd last column or
  row the way the formulas above do is unmeasured, and so is the dither's anchor. RAD writes bottom-up BMPs
  and every measured width and height is even, so a dither anchored to the bottom-left corner is
  indistinguishable from one anchored to the top-left.
- OPEN: offsets inside the ranges above. Values in a range agree on every input the files exercised (3,446
  to 4,065 of the 4,081 chroma values, all 256 luma values); they could differ on an input none of them holds.
- OPEN: this is RAD Video Tools' converter. What the PS3 games drew on screen went through the console
  build's own conversion, which is not measured here and need not match.
- OPEN: the planes behind RAD's RGB were never compared directly (RAD writes no YUV). Equal RGB implies but
  doesn't prove equal planes: two planes can convert to the same RGB, a luma step hidden by the clamp for one.
