# Bink 1 video, revision `i`

How a Bink 1 video packet (magic `BIKi`) becomes three 8-bit planes, written so a decoder can be built
from this page alone and agree BIT FOR BIT with the reference (stock FFmpeg 9.0.2's `binkvideo`, run as a
black box). The container page ([container.md](container.md)) says how a frame's bytes split into audio
packets and the video packet; this page starts at the video packet. Every number table lives in
[tables/video1.tables](tables/video1.tables), lifted from the source by script; this page names each table
where it's used and says how it's indexed.

Sources, and the tag each rule carries:

- `[ffmpeg:bink.c]`, `[ffmpeg:binkdsp.c]`, `[ffmpeg:binkdata.h]`, `[ffmpeg:blockdsp.c]`,
  `[ffmpeg:get_bits.h]`, `[ffmpeg:vlc.c]`, `[ffmpeg:get_buffer.c]`, `[ffmpeg:utils.c]`: FFmpeg's sources
  (master of 2026-12-10, every file's header LGPL-2.1-or-later), read as a description of the format.
  `libavcodec/bink.c` at tag `n9.0.2` (the reference binary's version) differs from master only in how it
  counts the packet's remaining bits; `binkdata.h` and `binkdsp.c` are identical.
- `[wiki:Bink_Video]`, `[wiki:Bink_Container]`: MultimediaWiki.
- `[blog:bundling]`, `[blog:coefficients]`: Kostya Shishkov's "Bink bitstream bundling" and "Bink encoder:
  coefficients coding" (codecs.multimedia.cx, October 2023), an encoder author's description of the same
  structures.
- `[mercs2]`: the `SPEC-video.md` that the MIT crate `mercs2_bink` 0.1.1 ships, a description of RAD's own
  32-bit DLL written by its authors. Used ONLY to cross-check (its source code was not opened); where it and
  FFmpeg disagree the page says so, and FFmpeg wins because FFmpeg is the reference.
- `[probe:<name>]`: an experiment on the discs' files, under `bink-ref/notes/video1-probes/` in the research
  folder (outside the tree). [Verification](#verification) lists them with their numbers.

`OPEN:` marks what no source settled, with what would settle it.

## Notation

- `bits(n)` reads the next `n` bits as an unsigned number ([Reading bits](#reading-bits)); `bit()` is
  `bits(1)`.
- `x >> n` on a signed number is an arithmetic shift (rounds toward minus infinity).
- `wrap32(x)` is `x` reduced to a signed 32-bit two's-complement value (keep the low 32 bits, read them as
  signed).
- Positions inside an 8×8 block are NATURAL positions `0..63`, `row * 8 + column`, unless a sentence says
  SCAN position.
- Pseudocode is Python-flavoured and neutral; it fixes the order of reads, not how a decoder is structured.

## Scope: what this page covers and what a decoder refuses

The discs hold 133 Bink 1 files, every one revision `i`, video flags 0, one keyframe (frame 0), at 1280×720
(128 files), 1040×620 (3), 1024×576 (1) and 640×480 (1), 138,936 frames `[probe:headers]`. This page
specifies that, completely. The rest is recognised only so it can be refused by name:

| Header says | Recognised by | What changes, where the source makes it plain |
|---|---|---|
| revision `b` | magic byte 3 = `b` | a different scheme: fixed-width bundles read per block row, its own quantiser tables built at start-up `[ffmpeg:bink.c]` |
| revision `d` | byte 3 = `d` | listed by the wiki `[wiki:Bink_Container]`; FFmpeg's demuxer doesn't accept it `[ffmpeg:bink.c demuxer]` |
| revisions `f`, `g` | byte 3 = `f`, `g` | no lead word; the chroma planes are NOT swapped (the first chroma plane is Cb); colour bytes are sign-magnitude, see [Colours](#colours) `[ffmpeg:bink.c]`, `[wiki:Bink_Container]` |
| revision `h` | byte 3 = `h` | no lead word; chroma swapped as in `i`; colour bytes sign-magnitude `[ffmpeg:bink.c]` |
| revision `k` | byte 3 = `k` | the block-type and sub-type counts are XORed with `0xBB`; each plane opens with a bit that, set, fills the whole plane with an 8-bit value and skips its blocks; full-range colour; one more header word `[ffmpeg:bink.c]` |
| alpha | video flags bit 20 (`0x00100000`) | a fourth, luma-sized plane coded first, behind its own lead word `[ffmpeg:bink.c]`, `[wiki:Bink_Container]`, `[mercs2]` |
| grayscale | video flags bit 17 (`0x00020000`) | the packet holds no chroma planes `[mercs2]`, `[wiki:Bink_Container]`. FFmpeg defines the bit and never reads it |
| scaling | video flags bits 28-30 (`0x70000000`) | a display hint (doubled or interlaced height and/or width); the coded size is the header's `[wiki:Bink_Container]`, `[mercs2]`. FFmpeg ignores it |

A decoder for this page accepts `BIKi` with video flags exactly 0 and refuses every other revision and
every set flag bit by name. It also refuses an odd width or height: none exists on the discs, and FFmpeg's
chroma for those is a size this page doesn't pin down.

## Planes and the block grid

Three planes, 4:2:0. For header width `W` and height `H` (both even here):

| Plane | Visible size | Grid, in 8×8 blocks (`bw` × `bh`) | Width used for count fields (`Wc`) |
|---|---|---|---|
| luma (Y) | `W` × `H` | `ceil(W/8)` × `ceil(H/8)` | `W` |
| each chroma | `W/2` × `H/2` | `ceil(W/16)` × `ceil(H/16)` | `W >> 1` |

`[ffmpeg:bink.c]` (`bw` and `bh` per plane and the count-field width). `[mercs2]` gives the same grid as
`ceil(ceil(W/2)/8)`, equal for even `W`.

A plane is decoded as WHOLE blocks covering its grid (`8·bw` × `8·bh` pixels); the output keeps the visible
top-left part and drops the rest ([Output](#output)). A scaled block ([Scaled](#type-1-scaled-16x16)) can
reach 8 pixels past the grid's right or bottom edge when `bw` or `bh` is odd, so a decoder's pixel store
for a plane needs `8·bw + 8` columns and `8·bh + 8` rows, or rounds the grid up to an even number of blocks
each way. Those extra pixels are never shown and never read back in a valid stream.

The four sizes on the discs:

| Size | Luma grid | Luma decoded | Chroma visible | Chroma grid | Chroma decoded |
|---|---|---|---|---|---|
| 1280×720 | 160×90 | 1280×720 | 640×360 | 80×45 | 640×360 |
| 1040×620 | 130×78 | 1040×624 | 520×310 | 65×39 | 520×312 |
| 1024×576 | 128×72 | 1024×576 | 512×288 | 64×36 | 512×288 |
| 640×480 | 80×60 | 640×480 | 320×240 | 40×30 | 320×240 |

So 1040×620's luma has a half block row at the bottom (rows 620-623 decoded, not shown) and its chroma an
odd number of block columns and rows; 1280×720's chroma has an odd number of block rows (45). See
[Edges](#edges-odd-grids-and-partial-blocks) for what that means for scaled blocks.

## The video packet

```
packet = lead word (32 bits)
         luma plane       , then align to 32 bits
         first chroma     , then align to 32 bits   -> output Cr (V)
         second chroma    , then align to 32 bits   -> output Cb (U)
```

- The lead word is skipped by FFmpeg `[ffmpeg:bink.c]`. It is the byte length of the lead word plus the
  luma plane (after its alignment), so the first chroma plane starts that many bytes into the packet
  `[wiki:Bink_Video]`, `[mercs2]`, and it agrees with where the luma plane really ends in every sampled
  disc frame `[probe:lead-word]`. A decoder reads planes in sequence and needs the word only as a
  cross-check.
- Each plane starts on a 32-bit boundary counted from the packet's first bit: after a plane's last block,
  skip to the next multiple of 32 bits (nothing to skip if already there) `[ffmpeg:bink.c]`. The 32-bit
  alignment after the third plane ends the packet: it lands exactly on the packet's end in every sampled
  disc frame `[probe:packet-end]`.
- Plane order for `i`: luma, then the plane FFmpeg outputs as Cr (V), then the one it outputs as Cb (U)
  `[ffmpeg:bink.c]` (it swaps the chroma planes for `h` and later). The wiki names them the other way
  round ("`f` and `g` store Y, V, U; later revisions Y, U, V") `[wiki:Bink_Container]`, while RAD's DLL
  feeds the first chroma plane to the red-difference input `[mercs2]`, which agrees with FFmpeg. Checked
  against the reference: the first coded chroma plane matches its V plane and the second its U plane
  `[probe:prototype]`.
- Each plane is self-contained: it carries its own symbol maps and bundles, and nothing from one plane's
  decode reaches the next except the bit position.
- FFmpeg stops decoding (and leaves the remaining planes as whatever its frame buffer held) when a plane
  ends with no bits left in the packet `[ffmpeg:bink.c]`. A valid `i` packet always carries all three
  planes, so a decoder refuses a packet that runs out early.

## Reading bits

The packet is a sequence of bits: bit `k` is bit `k mod 8` (counting from the least significant) of byte
`k div 8`. `bits(n)` returns the next `n` bits with the FIRST bit read as the least significant bit of the
result, and advances by `n` `[ffmpeg:get_bits.h]` (little-endian reader), `[wiki:Bink_Video]`, `[mercs2]`.
Equivalently: refill from 32-bit little-endian words and take bits from the low end of the word.

- Apart from the 32-bit lead word (which a decoder may just skip), `n` is at most 15.
- There is no byte alignment inside a plane; the only alignment is the 32-bit step between planes.
- Reading past the packet's end is corruption. (FFmpeg reads zero bits there `[ffmpeg:get_bits.h]`; no
  compared or sampled disc packet does it `[probe:prototype]`, `[probe:parse-every10]`.)

## Prefix codes and symbol maps

Every Huffman-coded value is a 4-bit symbol (0-15) read through a CODER: one of 16 fixed prefix codes
(chosen by number) plus a 16-entry symbol map read from the stream.

### The 16 code tables

`tree_codes[t][leaf]` and `tree_lengths[t][leaf]` (tables `tree_codes`, `tree_lengths`, both `16x16`,
index `[code table 0..15][leaf 0..15]`) give each leaf's codeword and its length in bits (1 to 7)
`[ffmpeg:binkdata.h]`. Codeword bit 0 is the first bit in the stream `[ffmpeg:vlc.c]` (the little-endian
code flag bit-reverses the codes before building the lookup), so a leaf matches when

```
peek(tree_lengths[t][leaf]) == tree_codes[t][leaf]
```

where `peek(n)` is `bits(n)` without advancing. Each table is a complete prefix code under that reading
(the lengths' Kraft sum is exactly 1 and no codeword is the low bits of another), so exactly one leaf
matches anywhere in a stream `[probe:tables]`. Table 0 is sixteen 4-bit codewords equal to their leaf,
i.e. a raw nibble. A decoder typically peeks 7 bits and looks the leaf up in a 128-entry table per code
table; near the packet's end a peek may look past it, which is fine as long as only the matched length is
consumed.

`sym(coder)` = read one leaf with the coder's code table, return `map[leaf]`.

### Reading a coder

```
read_coder():
    t = bits(4)                          # code table number
    if t == 0:
        map = [0, 1, ..., 15]
    elif bit() == 1:                     # explicit head
        n = bits(3) + 1
        head = [bits(4) for each of n]
        map = head + [v for v in 0..15 if v not in head]     # then cut to 16 entries
    else:                                # interleave passes
        passes = bits(2) + 1
        map = [0, 1, ..., 15]
        w = 1
        repeat passes times:
            for s in 0, 2w, 4w, ... below 16:
                map[s : s+2w] = interleave(map[s : s+w], map[s+w : s+2w])
            w = 2w
    return (t, map)

interleave(A, B):                        # A and B the same length
    out = []
    while A and B both non-empty:
        out.append(A.pop_front() if bit() == 0 else B.pop_front())
    return out + A + B                   # whichever is left, in order
```

`[ffmpeg:bink.c]`, `[wiki:Bink_Video]`, `[mercs2]`. Notes that bite:

- `t == 0` reads nothing more, not even the head/interleave bit.
- In the explicit head, values may repeat in a hostile stream; the rule still makes 16 entries (head, then
  the values the head lacks in ascending order, cut at 16).
- Interleave pass `p` (0-based) merges neighbouring runs of length `2^p`, every group from the map as it
  stood when the pass began. A merge reads one bit per output entry only while both inputs have entries
  left.

## A plane

```
decode_plane(plane):
    coders, each by read_coder(), in this order:
        TYPES, SUBTYPES
        COLOUR_HIGH[0], COLOUR_HIGH[1], ..., COLOUR_HIGH[15]
        COLOUR_LOW
        PATTERN, MOVE_X, MOVE_Y, RUN
    colour_context = 0
    every bundle: empty and open
    for by in 0 .. bh-1:
        refill, in this order: TYPES, SUBTYPES, COLOURS, PATTERNS, MOVE_X, MOVE_Y,
                               INTRA_DC, INTER_DC, RUNS
        decode the block row by          # Blocks
    align to 32 bits
```

That is 23 coders a plane, read back to back before the first row `[ffmpeg:bink.c]`, `[mercs2]`,
`[wiki:Bink_Video]`. TYPES, SUBTYPES, MOVE_X and MOVE_Y each serve the bundle of the same name; COLOURS uses
the COLOUR_HIGH set and COLOUR_LOW, PATTERNS uses PATTERN, RUNS uses RUN; the two DC bundles have none.

### Bundles and the refill rule

A bundle is a queue of decoded values that blocks take from in order. Each plane's nine bundles start
empty and OPEN. At the start of each block row, each bundle in the order above is refilled by this rule
`[ffmpeg:bink.c]`, `[mercs2]`:

```
refill(bundle):
    if bundle is closed: return                    # reads nothing
    if bundle still holds values: return           # reads nothing
    count = bits(width of this bundle's count field)
    if count == 0: close the bundle; return        # closed for the rest of this plane
    decode count values (the bundle's own coding, below) and queue them
```

- A bundle refills only once it has been taken down to exactly empty. In a valid stream every value
  decoded is taken by some block in the plane; taking from an empty or closed bundle is corruption.
  (FFmpeg reads stale memory there `[ffmpeg:bink.c]`; RAD's DLL skips the block or reads garbage
  `[mercs2]`; no compared or sampled disc frame does it `[probe:prototype]`, `[probe:parse-every10]`.)
- A refill may decode values for more than one row; the next refill of that bundle then waits until they
  are used up. An encoder decides per bundle how far ahead to send `[blog:bundling]`, and the discs do it
  (Giants' `eruptor.mov` frame 1 refills TYPES once for four block rows,
  [Checkpoints](#checkpoints-for-a-first-bring-up)).
- Since a refill only happens on an empty queue, a queue never holds more than `2^width - 1` values.
- Values still queued when the plane ends are dropped; neither reference complains, and no sampled disc
  frame leaves any `[probe:parse-every10]`.

Count-field widths `[ffmpeg:bink.c]`, with `Wc` from [Planes](#planes-and-the-block-grid),
`Wa = max(Wc, 8)` rounded up to a multiple of 8, `bw` the plane's grid width, and
`fl(x) = floor(log2(x))`:

| Bundle | Count-field width |
|---|---|
| TYPES | `fl(Wa/8 + 511) + 1` |
| SUBTYPES | `fl(Wa/16 + 511) + 1` (integer division) |
| COLOURS | `fl(64·bw + 511) + 1` |
| PATTERNS | `fl(8·bw + 511) + 1` |
| MOVE_X, MOVE_Y, INTRA_DC, INTER_DC | `fl(Wa/8 + 511) + 1` |
| RUNS | `fl(48·bw + 511) + 1` |

On the discs (computed from the formulas):

| Plane | TYPES | SUBTYPES | COLOURS | PATTERNS | MOVE_*, *_DC | RUNS |
|---|---|---|---|---|---|---|
| 1280×720 luma | 10 | 10 | 14 | 11 | 10 | 13 |
| 1280×720 chroma | 10 | 10 | 13 | 11 | 10 | 13 |
| 1040×620 luma | 10 | 10 | 14 | 11 | 10 | 13 |
| 1040×620 chroma | 10 | 10 | 13 | 11 | 10 | 12 |
| 1024×576 luma | 10 | 10 | 14 | 11 | 10 | 13 |
| 1024×576 chroma | 10 | 10 | 13 | 10 | 10 | 12 |
| 640×480 luma | 10 | 10 | 13 | 11 | 10 | 13 |
| 640×480 chroma | 10 | 10 | 12 | 10 | 10 | 12 |

`[mercs2]` gives the same widths with `bw = Wa/8` throughout (equal to the grid width for every size here).

### Block types and sub-types (TYPES, SUBTYPES)

Both use the same coding, each with its own coder `[ffmpeg:bink.c]`, `[wiki:Bink_Video]`, `[mercs2]`:

```
if bit() == 1:                       # one value for all
    v = bits(4)                      # raw, NOT through the map
    queue v, count times
else:
    last = 0                         # starts at 0 on every refill
    while fewer than count queued (this refill):
        s = sym(coder)
        if s < 12: queue s; last = s
        else:
            n = type_repeat_lengths[s - 12]          # 4, 8, 12 or 32
            if n > count - queued so far: corruption
            queue last, n times
```

`type_repeat_lengths` (table `type_repeat_lengths`, `4`, index `s - 12`). A repeat of `last` before any
literal in the refill repeats 0 (skip). Values 10 and 11 are legal to code and illegal to use as a block
type; 12-15 can only arrive through the one-value path, and are illegal to use too.

### Colours

```
one_for_all = bit()
repeat (1 if one_for_all else count) times:
    high = sym(COLOUR_HIGH[colour_context]); colour_context = high
    low  = sym(COLOUR_LOW)
    colour = high * 16 + low
if one_for_all: queue that colour, count times
else: queue each colour as decoded
```

`[ffmpeg:bink.c]`, `[wiki:Bink_Video]`, `[mercs2]`. The high nibble is decoded first, through the coder
picked by the PREVIOUS colour's high nibble; `colour_context` starts at 0 when the plane's coders are read
and carries across rows. A colour is an unsigned byte, used as a pixel value as is. (Revisions before `i`
read the byte as sign-magnitude and add 128: `v = 128 + (v & 0x7F)` if bit 7 is clear, else
`128 - (v & 0x7F)` `[ffmpeg:bink.c]`. Not for `i`.)

### Patterns

No one-for-all bit. Each value: `low = sym(PATTERN)`, then `high = sym(PATTERN)`, value `high * 16 + low`
`[ffmpeg:bink.c]`, `[mercs2]`.

### Motion (MOVE_X, MOVE_Y)

```
if bit() == 1:
    v = bits(4)                       # raw
    if v != 0 and bit() == 1: v = -v
    queue v, count times
else each of count:
    v = sym(coder)
    if v != 0 and bit() == 1: v = -v
    queue v
```

Values -15..15, whole pixels `[ffmpeg:bink.c]`, `[mercs2]`. The sign bit is read only for a non-zero
magnitude.

### Runs (RUNS)

`if bit() == 1: v = bits(4)` (raw), queue `v` count times; else each value is `sym(RUN)`. Values 0-15; a
run block uses value + 1 `[ffmpeg:bink.c]`, `[mercs2]`.

### DC values (INTRA_DC, INTER_DC)

No coder. Signed 16-bit values, delta-coded within one refill `[ffmpeg:bink.c]`, `[wiki:Bink_Video]`,
`[mercs2]`:

```
if bundle is INTRA_DC: v = bits(11)                         # 0..2047
else:                  v = bits(10); if v != 0 and bit() == 1: v = -v
queue v
left = count - 1
while left > 0:
    g = min(8, left)
    width = bits(4)
    repeat g times:
        if width != 0:
            d = bits(width); if d != 0 and bit() == 1: d = -d
            v = v + d
            if v < -32768 or v > 32767: corruption
        queue v                                             # width 0 repeats v
    left = left - g
```

That delta chain is the ONLY DC prediction: no block predicts its DC from a neighbour.

## Blocks

The block row `by` walks `bx` from 0 to `bw - 1`. Block `(bx, by)` covers plane pixels `8bx .. 8bx+7` ×
`8by .. 8by+7`; `P` below is that 8×8 area in the frame being decoded, and `REF` the same plane of the
reference frame ([The reference frame](#the-reference-frame)).

```
bx = 0
while bx < bw:
    t = take(TYPES)
    if t == 1 and (by is odd or bx is odd):
        bx = bx + 2                      # the lower half (or a stray copy) of a scaled block: nothing else
        continue
    decode block type t at (bx, by)
    bx = bx + (2 if t == 1 else 1)
```

`[ffmpeg:bink.c]`. A scaled block is coded once, on its even row at an even column, and covers two block
columns of two block rows; the encoder repeats a type-1 entry at the same column on the odd row below,
where it only advances past the two columns `[mercs2]`. A type-1 entry at an odd column on an even row is
treated the same way (skip two, nothing written) by FFmpeg; a valid stream doesn't contain one.

The sixteen codes `[ffmpeg:bink.c]`, `[wiki:Bink_Video]`, `[mercs2]`:

| Code | Block | Takes from bundles | Reads from the stream, in order |
|---|---|---|---|
| 0 | skip | nothing | nothing |
| 1 | scaled 16×16 | SUBTYPES, then the sub-block's | the sub-block's |
| 2 | motion | MOVE_X, MOVE_Y | nothing |
| 3 | run | RUNS, COLOURS | 4-bit scan choice, one bit a run |
| 4 | residue | MOVE_X, MOVE_Y | 7-bit budget, residue bits |
| 5 | intra DCT | INTRA_DC | coefficient bits, 4-bit quantiser |
| 6 | fill | COLOURS (1) | nothing |
| 7 | inter DCT | MOVE_X, MOVE_Y, INTER_DC | coefficient bits, 4-bit quantiser |
| 8 | pattern | COLOURS (2), PATTERNS (8) | nothing |
| 9 | raw | COLOURS (64) | nothing |
| 10-15 | (none) | | corruption |

Bundles and the stream are separate sources, so only the order WITHIN each matters; the column says that
order.

### Type 0, skip

`P = REF` at the same position (8×8 copy) `[ffmpeg:bink.c]`.

### Type 2, motion

`mx = take(MOVE_X)`, `my = take(MOVE_Y)`; `P` = the 8×8 of `REF` whose top-left is
`(8bx + mx, 8by + my)` `[ffmpeg:bink.c]`. See [Motion](#motion-and-the-reference-frame) for the range.

### Type 3, run

```
order = run_scans[bits(4)]               # 64 natural positions
i = 0
loop:
    n = take(RUNS) + 1                   # 1..16
    if i + n > 64: corruption
    if bit() == 1:
        c = take(COLOURS)
        for j in 0..n-1: pixel at order[i + j] = c
    else:
        for j in 0..n-1: pixel at order[i + j] = take(COLOURS)
    i = i + n
    if i >= 63: stop
if i == 63: pixel at order[63] = take(COLOURS)
```

`run_scans` (table `run_scans`, `16x64`, index `[choice 0..15][step 0..63]`, value a natural position)
`[ffmpeg:bink.c]`, `[ffmpeg:binkdata.h]`, `[mercs2]`. The run length is taken from RUNS before the run's
bit is read; the stream and the bundles are separate sources, so that order only matters to a decoder that
interleaves them. When the runs end at exactly 63 positions, the 64th gets its own colour with no run
value and no bit.

### Type 4, residue

```
mx, my = take(MOVE_X), take(MOVE_Y)
P = REF 8×8 at (8bx + mx, 8by + my)          # as motion
budget = bits(7)
R = residue(budget)                          # 64 signed values, natural positions
P[p] = (P[p] + R[p]) mod 256  for every p
```

`[ffmpeg:bink.c]`, `[mercs2]`. The residue coder is below.

### Type 5, intra DCT

```
C = 64 zeros; C[0] = take(INTRA_DC)
coefficients(C)                              # fills C at natural positions
q = bits(4)
dequantise(C, intra_quant[q])
P = idct(C) written with the put rule
```

`[ffmpeg:bink.c]`, `[mercs2]`.

### Type 6, fill

`P` = 64 copies of `take(COLOURS)` `[ffmpeg:bink.c]`.

### Type 7, inter DCT

```
mx, my = take(MOVE_X), take(MOVE_Y)
P = REF 8×8 at (8bx + mx, 8by + my)          # as motion
C = 64 zeros; C[0] = take(INTER_DC)
coefficients(C)
q = bits(4)
dequantise(C, inter_quant[q])
P = P plus idct(C), the add rule
```

`[ffmpeg:bink.c]`, `[mercs2]`.

### Type 8, pattern

`c0 = take(COLOURS)`, `c1 = take(COLOURS)`; then for each row `r` = 0..7, `m = take(PATTERNS)` and pixel
`(r, j)` = `c1` if bit `j` of `m` is set, else `c0` (bit 0 is the left column) `[ffmpeg:bink.c]`,
`[mercs2]`.

### Type 9, raw

64 values `take(COLOURS)`, row by row, left to right `[ffmpeg:bink.c]`.

### Type 1, scaled 16x16

```
s = take(SUBTYPES)
build an 8×8 tile T by sub-block type s:
    3 run, 5 intra DCT, 8 pattern, 9 raw: exactly as the 8×8 block of that type, into T
    6 fill: T = 64 copies of take(COLOURS)
    anything else (0, 1, 2, 4, 7, 10-15): corruption
write T doubled: plane pixel (8by + 2r + i, 8bx + 2c + j) = T[r][c]  for i, j in {0, 1}
```

`[ffmpeg:bink.c]`, `[ffmpeg:binkdsp.c]`, `[mercs2]`. A scaled intra tile uses `INTRA_DC`, the coefficient
coder, the quantiser and `intra_quant` exactly as type 5, and its IDCT output goes into the tile with the
put rule's wrap before doubling. The block covers columns `8bx .. 8bx+15` and rows `8by .. 8by+15`.

### Edges: odd grids and partial blocks

Every block is decoded whole; partial blocks at the right or bottom are cropped only at output. Two cases
need care:

- A scaled block at the last column when `bw` is odd (1040×620 chroma: column 64 of 65), or on the last
  row when `bh` is odd (1280×720 chroma: row 44 of 45; 1040×620 chroma: row 38 of 39), covers 8 pixels
  past the grid. FFmpeg decodes it normally and writes those pixels into its buffer's padding
  `[ffmpeg:bink.c]`, `[ffmpeg:utils.c]` (Bink's buffers are padded to a multiple of 32 luma columns and
  32 luma rows, so there's always room). RAD's DLL instead takes the type and does NOT decode the block:
  at the right edge it advances 8 pixels without taking a sub-type, at the bottom it takes the sub-type
  and advances 8 `[mercs2]`. The two then read the rest of the plane differently, so a file holding one
  decodes right in at most one of them. No sampled disc frame holds one `[probe:edges]`, and the reference
  decodes every disc frame without an error `[probe:reference]`. A decoder follows FFmpeg (decode, keep
  the 8 extra pixels in its store or drop them) or refuses the frame; both agree with the reference on
  everything compared.
- What the encoder does instead on an odd last row: 8×8 blocks. Giants' `eruptor.mov` frame 0 codes each
  chroma plane as 880 scaled fills over rows 0-43 and 80 plain fills on row 44
  ([Checkpoints](#checkpoints-for-a-first-bring-up)).
- 1040 is a multiple of 8 (130 blocks), so 1040×620's luma has a partial block ROW (616-623) and no
  partial column.

## The coefficient coder

Used by intra (5), inter (7) and scaled intra blocks. It fills `C[1..63]` (natural positions, through the
scan order) with signed values; `C[0]` already holds the DC from its bundle and is never touched here
`[ffmpeg:bink.c]`, `[mercs2]`.

The 63 AC coefficients are addressed by SCAN position `k` (1..63), stored at natural position
`coef_scan[k]` (table `coef_scan`, `64`, index scan position, value natural position; `coef_scan[0] = 0`).
They're coded by bit plane, most significant first, through a WORK LIST of entries `(kind, k)`:

| Kind | Stands for |
|---|---|
| SPAN20 | scan positions `k .. k+19` |
| SPAN16 | `k .. k+15` |
| QUAD | `k .. k+3` |
| ONE | `k` alone |

```
coefficients(C):
    work = [(SPAN20, 4), (SPAN20, 24), (SPAN20, 44), (ONE, 1), (ONE, 2), (ONE, 3)]
    levels = bits(4)                       # 0 means no AC coefficient at all
    for b = levels-1 down to 0:
        i = 0
        while i < len(work):
            kind, k = work[i]
            if bit() == 0:
                i = i + 1                  # not yet significant: leave it for a lower level
                continue
            if kind == SPAN20:
                work[i] = (SPAN16, k + 4)
                quad(k)                    # and stay on work[i]: it's tested again, as SPAN16
            elif kind == SPAN16:
                work[i] = (QUAD, k)
                append (QUAD, k+4), (QUAD, k+8), (QUAD, k+12) to the end of work
                                           # and stay on work[i]: tested again, as QUAD
            elif kind == QUAD:
                remove work[i]             # i now names the entry that followed it
                quad(k)
            else:                          # ONE
                remove work[i]
                C[coef_scan[k]] = value(b)

    quad(k):                               # four scan positions k..k+3, in order
        for j in 0..3:
            if bit() == 1:
                insert (ONE, k + j) at the FRONT of work; i = i + 1
                                           # (i still names the entry being worked on)
            else:
                C[coef_scan[k + j]] = value(b)

    value(b):
        if b == 0: return -1 if bit() == 1 else +1
        m = bits(b) + 2^b                  # the top bit is implied
        return -m if bit() == 1 else m
```

What the pseudocode pins down, in words:

- A level walks the list from its front, as the front stood when the level began, to its end, INCLUDING
  entries appended during the level (they are reached later in the same walk).
- Entries inserted at the front during a level are not visited in that level; the next level visits them
  first, most recently inserted first (each insertion goes in front of the previous one).
- A SPAN20 that tests significant codes its first four positions at once, then becomes a SPAN16 for the
  rest and is tested again immediately with a fresh bit; a SPAN16 that tests significant becomes four
  QUADs (the first in its place, tested again immediately, three at the end).
- Inside `quad`, bit 1 means "not significant at this level yet" (deferred as a ONE), bit 0 means "give
  its value now". Note the inversion against the list's own test bit, where 1 means significant.
- A coefficient gets its whole value the first time it's given one (magnitude in `[2^b, 2^(b+1))`, then
  a sign bit, 1 negative); there are no refinement passes. Every scan position is given at most one value.

`[wiki:Bink_Video]` names the bundles and lists but leaves this "TODO". `[mercs2]` describes the same
walk from RAD's DLL entry for entry; `[blog:coefficients]` describes the same tree from the encoder's side
(the 4-23 node splitting into 4-7 and four quads, 1-3 as leaves listed last, deferred leaves prepended).

## Dequantisation

After the coefficients, `q = bits(4)` picks one of 16 quantisers. With `Q = intra_quant[q]` for intra and
scaled-intra blocks or `inter_quant[q]` for inter blocks (tables `intra_quant`, `inter_quant`, `16x64`,
index `[q][SCAN position]`):

```
for k in 0..63:
    p = coef_scan[k]
    C[p] = wrap32(C[p] * Q[k]) >> 11
```

`[ffmpeg:bink.c]` (which multiplies only the DC and the coded positions; the rest are 0 either way). The
table is indexed by SCAN position, not natural position. The DC is multiplied by `Q[0]` like the rest. The
multiply wraps to 32 bits before the shift (FFmpeg multiplies as unsigned 32-bit and reinterprets as
signed `[ffmpeg:bink.c]`); a valid stream doesn't overflow, but the wrap is the defined result. `[mercs2]`
holds the same tables in natural order and does the same arithmetic.

## The inverse DCT

Integer, separable: first each COLUMN of `C` through the 1-D transform below, results kept unrounded;
then each ROW of that result through the same transform, each output then rounded as
`(x + 127) >> 8` `[ffmpeg:binkdsp.c]`, `[mercs2]`.

The 1-D transform of inputs `x0..x7` (for a column `c`, `xr = C[8r + c]`; for a row `r`, `xc` = the column
pass's output at `(r, c)`), with `M(a, v) = wrap32(a · v) >> 11`:

```
e0 = x0 + x4           e1 = x0 - x4
e2 = x2 + x6           e3 = M(2896, x2 - x6)
o0 = x5 + x3           o1 = x5 - x3
o2 = x1 + x7           o3 = x1 - x7
f0 = o0 + o2
f1 = M(3784, o1 + o3)
f2 = M(-5352, o1) - f0 + f1
f3 = M(2896, o2 - o0) - f2
f4 = M(2217, o3) + f3 - f1

y0 = e0 + e2 + f0      y7 = e0 + e2 - f0
y1 = e1 + e3 - e2 + f2 y6 = e1 + e3 - e2 - f2
y2 = e1 - e3 + e2 + f3 y5 = e1 - e3 + e2 - f3
y3 = e0 - e2 - f4      y4 = e0 - e2 + f4
```

All additions are 32-bit; a decoder uses wrapping arithmetic so hostile input can't trap (a valid stream
stays well inside 32 bits). `y0..y7` go back to the same column (or row) positions `0..7`.

- The shortcut "if `x1..x7` of a column are all zero, every output is `x0`" gives the same result as the
  full transform, so it's optional `[ffmpeg:binkdsp.c]`, `[mercs2]`.
- PUT rule (intra and scaled-intra): pixel = `((y + 127) >> 8) mod 256`.
- ADD rule (inter): pixel = `(pixel + ((y + 127) >> 8)) mod 256`, the pixel being the motion copy.
- NO CLAMP in either: out-of-range results wrap `[ffmpeg:binkdsp.c]`, `[mercs2]`. The discs do reach it
  `[probe:wraps]`.

## The residue coder

Type 4's correction, added to the motion copy pixel by pixel (no transform). Values are coded as bit
planes from a starting mask down to 1, with refinement of values already started, and stop after a budget
of updates `[ffmpeg:bink.c]`, `[mercs2]`, `[blog:coefficients]`.

```
residue(budget):
    R = 64 zeros                            # signed, natural positions
    work = [(SPAN20, 4), (SPAN20, 24), (SPAN20, 44), (QUAD, 0)]
    started = []                            # natural positions, in the order they got a value
    mask = 2 ^ bits(3)                      # 1, 2, 4 .. 128
    while mask >= 1:
        for p in started (as it stands now):
            if bit() == 1:
                R[p] = R[p] - mask if R[p] < 0 else R[p] + mask
                budget = budget - 1; if budget < 0: return R
        walk the work list exactly as in the coefficient coder, except that giving
        scan position k a value means:
            p = coef_scan[k]; started.append(p)
            R[p] = -mask if bit() == 1 else mask
            budget = budget - 1; if budget < 0: return R
        mask = mask / 2
    return R
```

- The list starts with a QUAD for scan positions 0..3 (the DC position too); there are no initial ONEs.
- Refinement first, then the walk, at every mask; a position started during a mask is refined from the
  next mask on.
- `return` ends the block's residue at once: no further bit of it is read, and the stream continues with
  the next block. The budget counts updates (starts and refinements alike); the update that takes it below
  zero is still applied, so a budget of `n` allows `n + 1` updates.
- Values stay within `-255..255`. FFmpeg keeps them as 16-bit `[ffmpeg:bink.c]`; RAD's DLL keeps them as
  signed BYTES, so a value that passes 127 flips sign for the next refinement's direction test `[mercs2]`.
  The two differ only when the starting mask is 128 and the value is then refined; this page follows
  FFmpeg. No sampled disc frame has a residue block at all `[probe:parse-every10]`, so the difference
  can't show there ([Open](#open)).

## Motion and the reference frame

### The reference frame

Skip, motion, residue and inter blocks read the PREVIOUS decoded frame, the same plane, at whole-pixel
offsets. They never read the frame being decoded, so the order blocks are written in can't change what a
copy sees, and a copy can't overlap its own destination `[ffmpeg:bink.c]`, `[mercs2]` (two buffers in
turn).

Nothing else crosses a frame boundary: coders, bundles and the colour context all start over with every
plane of every frame.

- A keyframe flag in the frame index changes nothing in the decoder `[ffmpeg:bink.c]` (it never sees it).
  The first frame of every disc file is the only keyframe, and it uses no block that reads the reference
  `[probe:keyframes]`.
- Before the first frame there is no reference. FFmpeg then points the reference at the frame being
  decoded, which is in a fresh zero-filled buffer `[ffmpeg:bink.c]`, `[ffmpeg:get_buffer.c]`. A decoder
  treats a skip, motion, residue or inter block in the first frame it decodes as corruption, or uses an
  all-zero reference; the discs have none, so both agree with the reference there.
- After a frame that fails to decode, FFmpeg keeps the last good frame as the reference and outputs
  nothing for the failed one.

### Range

`mx` and `my` are whole pixels in `-15..15`, no sub-pixel. The source block's top-left is
`(sx, sy) = (8bx + mx, 8by + my)` in the reference plane. A valid stream keeps the whole source 8×8 inside
the plane's grid:

```
0 <= sx and sx + 8 <= 8·bw and 0 <= sy and sy + 8 <= 8·bh
```

No sampled disc frame breaks it `[probe:motion-range]`. A decoder refuses a source outside it.

FFmpeg's own check is looser and depends on its buffer layout: it computes the source as one address in
its row-major buffer and fails the WHOLE FRAME only when that address is before the grid's first pixel or
after the top-left pixel of the grid's last block `[ffmpeg:bink.c]`. So a source outside the grid either
fails the frame or quietly reads the buffer's padding columns or the end of a neighbouring pixel row,
depending on where it sticks out and on the buffer's stride (the width rounded up to 32 pixels for luma,
half that for chroma, then to the CPU's alignment `[ffmpeg:utils.c]`, `[ffmpeg:get_buffer.c]`): one
sticking out left or right on an inner row passes, one sticking out above or below almost always fails. RAD's DLL makes the same one-address check against its own stride and, when it
fails, writes nothing and reads no more of that block `[mercs2]`. Neither behaviour is portable, which is
why the page draws the line at the grid.

## Output

The reference outputs, per frame, `yuv420p`: the top-left `W`×`H` of luma, then `W/2`×`H/2` of Cb, then of
Cr (which coded plane is which: [The video packet](#the-video-packet)). Values are the decoded bytes as
they are; the reference tags the stream as limited (MPEG) range for `i` and touches nothing
`[ffmpeg:bink.c]`.

## Limits on hostile input

A decoder fails the frame (or the file) on any of these rather than trusting the stream:

- a revision other than `i`, any video flag bit set, an odd width or height, a size past the crate's cap
  ([Scope](#scope-what-this-page-covers-and-what-a-decoder-refuses));
- a bit read past the packet's end; a packet that ends before the third plane is done;
- a block-type repeat that would queue more values than its refill's count;
- a DC value leaving `-32768..32767`;
- a take from an empty or closed bundle;
- a type 10-15 block; a scaled block whose sub-type isn't 3, 5, 6, 8 or 9;
- a run block whose runs pass 64 positions;
- a motion source outside the grid; a skip/motion/residue/inter block with no previous frame;
- optionally, a scaled block reaching past the edge of an odd grid ([Edges](#edges-odd-grids-and-partial-blocks));
- arithmetic: dequantisation and the IDCT wrap at 32 bits (never trap), pixel writes wrap at 8 bits.

Bounds that need no check because the format makes them so: every 4-bit field is 0-15, so the quantiser,
scan choice and code-table numbers are always in range; a work list never holds more than 64 entries
(live entries stand for disjoint sets of scan positions); a queue never holds more than `2^width - 1`
values. FFmpeg additionally caps the values a bundle may decode in one plane
at its buffer size (64 bytes per luma block, two bytes a DC value) and RAD's DLL caps each refill's count
`[mercs2]`; a decoder that keeps the refill rule above needs neither.

## Verification

A decoder written from this page alone agreed with the reference on every plane of all 2,283 frames it
was compared on, from 9 files at all four sizes. The probes ran on chotchki's Mac against the discs in
place (read-only); scripts, logs and the reference's per-frame hashes are under
`bink-ref/notes/video1-probes/` in the research folder, and decoded pixels never left it.

| Tag | Probe | Result |
|---|---|---|
| `[probe:headers]` | `scan_headers.py`: magic and header of the 494 files named `.bik`, `.mov` or `.bk2` (the README's count by first bytes adds one Bink 2 `.avi`; no Bink 1 file hides under another name) | 133 `BIKi`, each with video flags 0 and one keyframe (frame 0); 128 at 1280×720, 3 at 1040×620, 1 at 1024×576, 1 at 640×480; 138,936 frames |
| `[probe:reference]` | `ref_scan.sh`: the reference decodes every frame of the 133 files (`framemd5` kept) | 138,936 frames out of 138,936, no error line, so FFmpeg's motion check never fails a disc frame |
| `[probe:tables]` | `check_tables.py` over [`video1.tables`](tables/video1.tables) | the 16 code tables are complete and prefix-free read first-bit-low; `coef_scan` and every `run_scans` row are permutations of 0..63; quantisers run 24,862..8,818,519 (intra) and 10,289..6,858,849 (inter) |
| `[probe:prototype]` | `proto_bink1.py`: a Python decoder written from this page alone, its tables read from [`video1.tables`](tables/video1.tables); every plane of every frame compared byte for byte with the reference | 2,283 of 2,283 frames bit-exact on all three planes, table below |
| `[probe:parse-every10]` | the same prototype parsing (no pixels) every 10th frame of all 133 files, frame 0 included | 13,952 frames, no corruption raised; counts below |

`[probe:prototype]`, file by file (each run decodes from frame 0, so every frame's reference is the
prototype's own previous frame):

| Game, file | Size | Frames compared | Bit-exact |
|---|---|---|---|
| Giants, `eruptor.mov` | 1280×720 | 363 (all) | 363 |
| Giants, `fmv01.mov` | 1280×720 | 120 of 7,643 | 120 |
| Spyro's Adventure, `eruptor.bik` | 1280×720 | 473 (all) | 473 |
| Spyro's Adventure, `credit.bik` | 1280×720 | 150 of 13,804 | 150 |
| Swap Force, `gsbp_vvisions.bk2` | 1040×620 | 270 (all) | 270 |
| Swap Force, `fg4_outro_town_state10.bk2` | 1040×620 | 382 (all) | 382 |
| Swap Force, `fg2_outro_town_state9.bk2` | 1040×620 | 120 of 1,733 | 120 |
| Imaginators, `c509_airvikingheavyinro.bk2` | 1024×576 | 150 of 485 | 150 |
| Spyro's Adventure, `xpeclogo.bik` | 640×480 | 255 (all) | 255 |

Those frames exercise every block type but 3 and 4 (the discs don't use them, below), every scaled
sub-type (51,206 scaled run tiles, 6,061 scaled raw), 129,707 raw blocks, the inter ADD rule's wrap
(below), both chroma planes' assignment, 1040×620's odd chroma grid (65×39) and half luma block row, and
1280×720's odd chroma row count (45). MOVE_X and MOVE_Y were refilled with equal counts at every row of
the 1,920 frames the second prototype run covered (RAD's DLL relies on that, `[mercs2]`).

What `[probe:parse-every10]` counted over its 13,952 frames, which the tags in the page point to:

- `[probe:lead-word]`: the lead word equals the byte offset where the aligned luma plane ends in 13,952 of
  13,952 frames.
- `[probe:packet-end]`: the third plane's alignment lands on the packet's end in 13,952 of 13,952.
- `[probe:keyframes]`: frame 0 of all 133 files has no skip, motion, residue or inter block.
- `[probe:motion-range]`: 93,948,240 motion sources (motion, residue and inter blocks), every one inside
  its plane's grid. Since this samples one frame in ten, the reference's clean run over every frame
  (`[probe:reference]`) is the other half of the evidence; it rules out most sources sticking out above or
  below, not horizontal wraps.
- `[probe:edges]`: no scaled block at the last column of an odd-width grid or on the last row of an
  odd-height grid; no type-1 entry at an odd column of an even row.
- Block types met: skip 118,096,294; scaled 12,882,241; motion 69,769,273; intra 19,775,286; fill
  12,332,325; inter 24,178,967; pattern 3,259,233; raw 133,834. RUN (3) and RESIDUE (4) NEVER: no sampled
  frame has an 8×8 run block or a residue block. Scaled sub-types: run 257,976 (67 files), intra
  8,117,670, fill 3,540,862, pattern 954,311, raw 11,422.
- Coders: table 0 557,645, explicit head 374,620, interleave with 1/2/3/4 passes 1,043 / 1,748 / 6,268 /
  21,364. One-for-all refills: TYPES 11,777, COLOURS 1,560, MOVE_Y 209, MOVE_X 58; SUBTYPES and RUNS
  never.
- No value was left in a bundle at a plane's end, and no block took from an empty bundle.
- `[probe:wraps]` (from the compared frames, not the parse): the inter ADD rule's sum left 0..255 on
  1,833 pixels and every one of those frames matched, so the reference wraps where a clamp would differ.
  No intra IDCT output left 0..255, so the PUT rule's wrap rests on the source alone.

### Checkpoints for a first bring-up

Giants' `eruptor.mov` (1280×720, 1 track), from `proto_bink1.py --trace`; bit positions count from the
plane's first bit unless they say packet. Coders are listed as `table/kind` (`0` = table 0, `headN` =
explicit head of N values, `passN` = N interleave passes), in reading order.

| Frame, plane | Coders end at | Row 0 refill counts (TYPES SUBTYPES COLOURS PATTERNS MOVE_X MOVE_Y INTRA_DC INTER_DC RUNS) | Last block ends at | Blocks |
|---|---|---|---|---|
| 0, luma (packet bit 32) | 140 | 560 560 560 0 0 0 0 0 0, bit 362 after | 1,700 | 3,600 scaled fill |
| 0, first chroma (packet bit 1,760) | 144 | 520 520 520 0 0 0 0 0 0, bit 359 | 629 | 880 scaled fill, 80 fill |
| 0, second chroma (packet bit 2,400) | 144 | the same | 629 | the same |
| 1, luma (packet bit 32) | 112 | 640 0 0 0 0 0 0 0 0, bit 215 | 545 | 14,400 skip |
| 1, first chroma (packet bit 608) | 108 | 560 0 0 0 0 0 0 0 0, bit 210 | 300 | 3,600 skip |
| 1, second chroma (packet bit 928) | 108 | the same | 300 | the same |

A refill count of 0 there means the bundle closed at row 0. Frame 0's coders: luma `7/head3 7/head3`,
then table 0 for colour-high 0-13, `1/head1` for colour-high 14, table 0 for 15, `1/head1` for colour-low,
table 0 for the last four. The lead words are 220 (frame 0) and 76 (frame 1), the byte where each luma
plane ends. Frame 1's single TYPES refill of 640 covers four block rows of 160, the multi-row refill of
[the refill rule](#bundles-and-the-refill-rule) in action.

### Comparing with the reference

```
ffmpeg -nostdin -v error -i file:<path> -map 0:v:0 -fps_mode passthrough -f rawvideo -pix_fmt yuv420p -
```

writes frames back to back in the [Output](#output) layout, `3·W·H/2` bytes each. Every frame of every
disc file comes out (`[probe:reference]`), so frame `i` of the output is frame `i` of the file.

## Open

- `OPEN:` the 8×8 RUN block (type 3) and the RESIDUE block with its coder (type 4) are specified from the
  sources alone. No sampled disc frame uses either (`[probe:parse-every10]`), so no comparison exercised
  them. The scaled run tile shares the run block's whole body and IS verified, and the residue coder's
  list walk is the coefficient coder's (verified); what no disc data has tested is the run block's
  placement at 8×8, the residue's refinement passes, its budget stop and the 7-bit and 3-bit fields.
  Settled by a parse of all 138,936 frames to find any frame that uses them, then a compare there (the
  Python prototype parses at 0.11-0.25 s a frame, so about six hours; the reference decoded every frame
  in about five minutes).
- `OPEN:` motion sources and edge scaled blocks were checked on one frame in ten. The full parse above
  settles both for every frame.
- `OPEN:` RAD's player and FFmpeg differ on residue values past 127 and on edge scaled blocks (see those
  sections). No sampled disc frame reaches either; which one RAD's player produces is settled by RAD's
  tools under Wine, and only matters for files off the discs.
- Out of scope and refused, so not open: [Scope](#scope-what-this-page-covers-and-what-a-decoder-refuses)'s
  other revisions, flags and odd sizes.
