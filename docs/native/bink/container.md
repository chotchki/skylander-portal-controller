# The Bink container

One layout holds both families. A Bink 1 file and a Bink 2 file differ in the magic, in one optional
header word and in what the video packet means. Everything here is little-endian.

Sources: FFmpeg's `libavformat/bink.c` `[ffmpeg:bink.c demuxer]`, MultimediaWiki's Bink Container page
`[wiki:Bink_Container]`, and the disc walk of all 495 files on the six discs on 2026-12-10
`[probe:container]` (the header, the whole frame index and every frame, by
[`tests/discs.rs`](../../../crates/guac-bink/tests/discs.rs): 0 files off the layout below).
Track ids, 2026-12-11: `[probe:trackids]` the ids in the walk by first bytes (`bink-ref/notes/audio-probes/`
`census-content.json`, the census [audio.md](audio.md#what-was-checked) counts from), script and log
`trackids.py` and `trackids.log` in `bink-ref/notes/clarify-tools-2/`; `[probe:dupid]` a synthetic `BIKi`
(no game bytes) with two mono 48 kHz tracks both id 0, 3 and 2 blocks, through stock FFmpeg 9.0.2:
`ffprobe` lists two audio streams with id `0x0`, and `-map 0:a:0` and `0:a:1` decode 5,760 and 3,840
samples of different content (`shortdup.py` and `shortdup.log`, same folder); `[probe:rad-noid0]` the
research folder's `REFERENCE.md`, "Two Swap Force Bink 1 files RAD can't convert" (2026-12-10);
`[probe:rad-end]` is [audio.md](audio.md#what-was-checked)'s, RAD's converter on six tracks.
`[mercs2:audio]` the `SPEC-audio.md` the MIT crate `mercs2_bink` 0.1.1 ships, its authors' description of
RAD's own 32-bit Bink 1 DLL (the `binkw32.dll` of Mercenaries 2's PC install), read for its text alone, its
source code never opened. `[probe:rad-dupid]` (2026-12-11) RAD's converter, a WAV asked for as in
`[probe:rad-end]`, on four movies built by the crate's own writers (synthetic Bink 1, no game bytes, 40
frames; every track mono 48 kHz, each block a DC level of its own plus a slope, each track offset from the
others, so a sample names its track): track ids 0, 0; 0, 0, 0; 0, 0, 7; and 1, 0. Script `rad-wav5.sh`,
`analyze5.py` and the logs in `bink-ref/notes/clarify-5/`. `[probe:discs_seek]` the fuzz lane's disc test
[`tests/discs_seek.rs`](../../../crates/guac-bink/tests/discs_seek.rs) (2026-12-11, openspec AW.183).

## Header

| Offset | Size | Field | Notes |
|---|---|---|---|
| 0 | 3 | family | `BIK` is Bink 1, `KB2` is Bink 2 |
| 3 | 1 | revision | an ASCII letter. On the discs: `i` for Bink 1; `f`, `g`, `i` for Bink 2 |
| 4 | 4 | file size less 8 | equals the real size less 8 on every disc file `[probe:container]` |
| 8 | 4 | frame count | at least 1 |
| 12 | 4 | largest frame | the byte length of the longest frame, audio packets included. Exact on every disc file `[probe:container]`. A reader sizes nothing from it: the index gives the longest frame |
| 16 | 4 | frame count, again | equal to the first on every disc file `[probe:container]`. FFmpeg skips it |
| 20 | 4 | width | pixels |
| 24 | 4 | height | pixels |
| 28 | 4 | rate numerator | frames a second is numerator over denominator; both non-zero |
| 32 | 4 | rate denominator | |
| 36 | 4 | video flags | handed to the video decoder; its bits are the video pages' |
| 40 | 4 | audio track count | 0 to 15 on the discs `[probe:container]` |
| 44 | 4 | extra word | present ONLY for `KB2` revisions `i`, `j`, `k` and `BIK` revision `k` `[ffmpeg:bink.c demuxer]`. On the discs `0x02040c00` (218 files) or `0x02040300` (54) `[probe:container]`; the Bink 2 page found nothing it changes |

Call the end of that fixed part `T`: 44, or 48 with the extra word. With `n` tracks, three tables follow:

| Offset | Size | A track's |
|---|---|---|
| `T` + 4·k | 4 | largest decoded packet, in bytes of 16-bit PCM. No packet's own count exceeds it `[probe:container]` |
| `T` + 4·n + 4·k | 2 + 2 | sample rate in Hz, then flags |
| `T` + 8·n + 4·k | 4 | id |

Track flags `[ffmpeg:bink.c demuxer]`: `0x1000` the DCT variant (clear means RDFT), `0x2000` stereo
(clear means mono). The discs set `0x4000` on every track `[probe:container]`; the audio page says what it is.

A track's id is the game's language key, not its position. The game asks for a track by id, so a reader
keeps both.

Asked for an id, a reader takes the FIRST track in header order that carries it, and a file that repeats
an id is read whole, not refused. That is OUR reader's rule, taken from RAD's DLL: for each id a game asks
for, its open lists the first track whose id equals it `[mercs2:audio]` (section 3.2). RAD's converter
takes the LAST track carrying the id instead. Two id-0 tracks give a WAV of the second's samples, three of
the third's and ids 0, 0, 7 of the second's, so it's the last track with the id and not the last track:
every one of each WAV's 64,000 samples is within 1 of that track's, and no other track of the movie matches
more than 66 `[probe:rad-dupid]`. A game asks the DLL for its track, never the converter, so the reader
follows the DLL. Which one the games' own PS3 library takes isn't measured; on the discs the two RAD
programs never part (the first bullet below). FFmpeg checks nothing here, giving every track its own
stream with the id copied, so a repeated id yields two streams that each decode their own samples
`[ffmpeg:bink.c demuxer]` `[probe:dupid]`. The later track stays readable by its position. What the discs
show `[probe:trackids]`:

- no file repeats an id (487 of the 495 have sound, 298 more than one track, up to 15);
- 38 don't put id 0 first: there position 0 holds another id. RAD's converter writes the id-0 track
  wherever it sits (Trap Team's `darkexp.mov` keeps id 0 last, at position 12 of 13: RAD's WAV is that
  track) `[probe:rad-end]`, as on a built movie with ids 1, 0 (the second track's) `[probe:rad-dupid]`;
- 2 have no id 0 at all, Swap Force's `archives/fg2_outro_town_state9.bk2` (one track, id 5) and
  `archives/fg4_outro_town_state10.bk2` (one track, id 1). RAD's converter stops on "Error opening the
  audio input file." on both, even when writing pictures only `[probe:rad-noid0]`.

## Frame index

At `T` + 12·n: `frames` + 1 words. For entry `i`:

- bit 0 set means frame `i` is a keyframe. Frame 0 is one in every disc file, and the last entry (the
  end marker) never has the bit `[probe:container]`. Neither is a reason to refuse a file: FFmpeg takes
  frame 0 as a keyframe whatever its bit says and never reads the end marker `[ffmpeg:bink.c demuxer]`,
  and a reader does the same.
- the rest (the word with bit 0 cleared) is the frame's offset from the start of the file.

Frame `i` is the bytes from entry `i`'s offset up to entry `i` + 1's. Three rules hold on every disc
file `[probe:container]`, and a reader refuses a file that breaks one, since each would otherwise become
a read out of bounds:

1. offsets strictly increase (FFmpeg refuses on this one too `[ffmpeg:bink.c demuxer]`);
2. the first is the byte after the index;
3. the last entry is the header's size field plus 8. That is where FFmpeg ends the last frame, and a
   reader holding only a prefix can check it. An odd size field plus 8 can never match, since an entry's
   bit 0 is the keyframe flag.

The file's real length is a separate matter. On the discs it equals the size field plus 8. A file cut
short of that still has a whole header and index if the cut comes later: its frames that lie inside the
file decode, and the first that doesn't is refused by its number.

Bink 1 files on the discs have exactly one keyframe. 207 of the 362 Bink 2 files have more than one, so
a Bink 2 player can seek to them.

## A frame

A frame holds, in track order, one audio packet a track, then the video packet:

```
for each track, in header order:
    u32   length          bytes that follow for this track; 0 means no audio in this frame
    if length > 0:
        u32   decoded     bytes of 16-bit PCM this packet decodes to, all channels together
        ...   length - 4 bytes of audio bitstream (the audio page's)
the rest of the frame is the video packet
```

`[ffmpeg:bink.c demuxer]`, and on the discs `[probe:container]`: every audio length and every video
packet is a whole number of 32-bit words, and no sampled frame lacks a video packet.

`decoded` divided by 2 and by the channel count is the samples a channel the packet yields. The first
packet of a track is long (36,480 samples at 48,000 Hz, 34,560 at 44,100) and the following ones short
(1,920 at those rates), so sound runs AHEAD of picture in the file: a player decodes audio as it meets
it and plays the samples in order from time 0, and never pairs a frame's audio with that frame's
picture.

Our reader takes a frame's audio packets from a PREFIX of the frame, walking the length words alone: track
by track a length word, then the packet it announces, stopping at the video packet's first byte
(`Header::split_audio`). That is OUR reader's rule, not the format's, which only puts the packets first:
it's how a player places a track's sound after a seek ([audio.md](audio.md#after-a-seek)) without reading
a picture. A prefix ending inside the audio part is answered with what to read next, counted from the
FRAME's first byte, never the file's: the next length word, or the packet the last word announced with the
next track's word after it, never past the audio part or the frame. Once a prefix holds the length words a
refusal rests on it refuses as the whole frame would ([What a reader refuses](#what-a-reader-refuses)). On
the discs the audio parts of all 569,841 frames come to 1,802,591,908 bytes, 8.7% of the frames'
20,820,458,176 `[probe:discs_seek]`. The walk reads each earlier track's packet to reach track `k`'s word; a
reader after one track's clock alone may skip those packets by their length words instead, which the
layout allows and `split_audio` doesn't do.

## Time

The rate is constant. Frame `i` is shown at `i` · denominator / numerator seconds and the movie ends at
`frames` · denominator / numerator. Rates on the discs are not always round (Eruptor's intro is
1,087,911 / 33,250), so times are computed from the fraction, not from a rounded frame rate.

## What a reader refuses

By name, before allocating anything sized by the file:

- a family that is neither `BIK` nor `KB2`, and a revision the decoder has no page for;
- a frame count of 0 or over 1,000,000, a zero rate numerator or denominator, more than 256 tracks
  (FFmpeg's own bounds `[ffmpeg:bink.c demuxer]`);
- a width or height of 0 or past the decoder's cap (FFmpeg's probe accepts up to 7680×4800; ours is
  set in the crate, well under that, since nothing on the discs passes 1280×720);
- an index that breaks one of the three rules above;
- a frame the file is too short to hold (the file is cut there), named by its number;
- a frame whose audio lengths run past its end, or an audio length under 4 that isn't 0.

One refusal is a track's alone, made when that track is opened, and the file still reads without it: a
track whose largest-decoded-packet word is 0 or past the decoder's cap of 4 MiB. The discs run from
69,120 to 145,920 bytes over their 4,371 tracks `[probe:container]`. The word bounds what one packet may
decode to, so an unchecked one would let a small file ask for gigabytes, and a word of 0 leaves no packet
that fits: the track can't yield a sample, and saying so once at the open beats refusing its every packet.
That one is our reader's rule and no source's (FFmpeg never reads the word `[ffmpeg:bink.c demuxer]`).

Not supported, and refused by name: the `SMUS` wrapper `[ffmpeg:bink.c demuxer]` some games put
around a Bink 1 file. Such a file's first four bytes are `SMUS`, and the Bink file sits inside it at a
later multiple of 512 bytes: FFmpeg steps 512 bytes at a time until a block starts with `BIK`, and frame
offsets then count from that block. No disc has one, so a file starting `SMUS` is refused on those four
bytes.

## OPEN

OPEN: which track the games' own PS3 library takes when two carry the id asked for. RAD's two PC programs
part ([Header](#header)): the converter takes the last `[probe:rad-dupid]` and the DLL the first
`[mercs2:audio]`, which our reader follows. The PS3 library is a third build of RAD's code and nothing here
ran it. A movie with two tracks of one id played in the RPCS3 oracle would settle it; no disc file repeats
an id, so nothing on the discs waits on it.
