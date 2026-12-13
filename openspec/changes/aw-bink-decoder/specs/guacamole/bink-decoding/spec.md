# Spec Delta

## Purpose

What a Bink movie from the user's own disc becomes when guacamole decodes it itself: its pictures, its sound and the clock they share, how a movie is converted to formats other tools read, and what is refused. Every number below was measured on the six discs, read in place, against references run as black boxes, but where a scenario names a movie built in code for a case no disc holds. Stock FFmpeg is the reference for Bink 1 and every audio track. RAD's own converter is the measure for Bink 2; it writes RGB alone, so guacamole's planes go through RAD's colour arithmetic, which reproduces RAD's RGB exactly. An open Bink 2 decoder is a second check and never the measure.

## ADDED Requirements

### Requirement: A movie is known by its content
guacamole SHALL tell a Bink movie's family and revision from its first four bytes and never from its name or extension: `BIK` and a letter is Bink 1, `KB2` and a letter is Bink 2. Read that way, the six discs hold 495 Bink movies among their 18,392 files: 133 Bink 1 movies of revision `i` and 362 Bink 2 movies, 18 of revision `f`, 72 of `g` and 272 of `i`.

#### Scenario: A Giants intro
- **WHEN** Giants' `eruptor.mov` is opened
- **THEN** it is read as a Bink 1 movie of revision `i`, 1280 by 720, 363 frames

#### Scenario: A Bink 1 movie under a Bink 2 name
- **WHEN** one of the four `.bk2` files on the discs whose first bytes are `BIKi` is opened
- **THEN** it is decoded as Bink 1

#### Scenario: A Bink 2 movie under another name
- **WHEN** Trap Team's `beenoxlogo.avi` is opened
- **THEN** it is read as Bink 2 revision `i`, 201 frames, where a count by extension missed it

### Requirement: Bink 1 pictures match the reference exactly
For every frame of every Bink 1 movie on the six discs (133 movies, 138,936 frames), guacamole's decoded luma and both chroma planes SHALL equal those of stock FFmpeg's Bink 1 decoder byte for byte, over the picture's own width and height. Where FFmpeg and RAD's own decoder part, on a residue value past 127, guacamole SHALL follow RAD, keeping residue values as signed bytes; no disc frame holds a residue block, so the discs can't tell the two apart.

#### Scenario: Every Bink 1 frame
- **WHEN** every Bink 1 movie on the discs is decoded beside stock FFmpeg
- **THEN** no plane of any frame differs: 138,936 of 138,936 frames equal

#### Scenario: A size that isn't whole blocks
- **WHEN** Swap Force's 1040 by 620 Bink 1 movie `gsbp_vvisions.bk2` (270 frames) is decoded
- **THEN** its right and bottom edges match the reference too, and through RAD's colour arithmetic its frames 0 to 39 equal RAD's pixel for pixel

#### Scenario: RAD's residue rule
- **WHEN** a movie built in code, its residue blocks started at mask 128 and refined past 127, is decoded and judged against RAD's converter
- **THEN** every pixel of its 4 frames equals RAD's, where FFmpeg's 16-bit rule would differ on up to 2,365 of a frame's 6,144 samples

### Requirement: Bink 2 pictures of revisions g and i match RAD's decoder
RAD's own converter is the measure for Bink 2. For every movie of revisions `g` and `i` on the discs (344 movies, 410,989 frames), guacamole's frames, put through RAD's colour arithmetic, SHALL equal RAD's frames pixel for pixel. Judged whole: every `g` movie (72, 93,269 frames) and every 1024 by 576 `i` movie (154, 180,867 frames). Judged in runs of 40 frames: three 1280 by 720 `i` movies, the size where the open reference equals RAD on every frame sampled.

#### Scenario: Every revision g movie whole
- **WHEN** each of the 71 revision `g` movies with real pictures (92,909 frames) is decoded whole and put beside RAD's frames
- **THEN** every frame equals RAD's, 0 differing pixels, where the open reference as it is leaves RAD on 7,639 frames of 70 of them, mostly in the bottom macroblock row (`tt_outro`'s first at row 558)

#### Scenario: A movie the open reference gets wrong
- **WHEN** each of the 154 1024 by 576 revision `i` movies (180,867 frames) is decoded whole and put beside RAD's frames, where the open reference as it is leaves RAD on 133,162 frames of 153 of them, from frame 0 in 42, by up to 97 levels a channel
- **THEN** every frame equals RAD's, 0 differing pixels

#### Scenario: A one-macroblock movie
- **WHEN** Swap Force's 32 by 32 revision `g` movie `pvploading.bk2` is decoded
- **THEN** all 360 frames are the black RAD shows (luma 0, both chroma planes 128), not the checker the open reference shows

### Requirement: The open reference is a second check on revisions g and i
Where the open reference decoder equals RAD, on the 1280 by 720 revision `i` movies, guacamole's planes SHALL equal its planes byte for byte on every frame. Two of its three known faults can be reproduced behind test-only switches the shipping decoder never takes; with both on, guacamole's planes SHALL equal the reference's byte for byte on every `g` and `i` movie but the one it misreads, so a difference from it points at a rule to check against RAD.

#### Scenario: Every 1280 by 720 revision i movie
- **WHEN** the 118 1280 by 720 revision `i` movies (136,853 frames, Trap Team's `soulgem_475.mov` and `beenoxlogo.avi` among them) are decoded beside the open reference, no switch on
- **THEN** no plane of any frame differs

#### Scenario: Every g and i movie with the faults reproduced
- **WHEN** every revision `g` and `i` movie is decoded beside the open reference with both switches on
- **THEN** 343 of the 344 movies (410,629 frames) equal it byte for byte, and the one left is `pvploading.bk2`, which it misreads

### Requirement: Bink 2 pictures of revision f match RAD's decoder
For the 18 Bink 2 movies of revision `f` on the discs (19,916 frames), guacamole's frames, put through RAD's colour arithmetic, SHALL equal RAD's frames pixel for pixel over the whole of every file. The open reference decoder is no measure here: on inter frames it leaves RAD through two faults in residual blocks (`fmv12a` falls to 25.5 dB by frame 299 in a sampled run), and on 16 of the 149 keyframes it is one level off in 1 or 2 samples, where RAD sides with guacamole's decode.

#### Scenario: Every revision f frame
- **WHEN** all 18 revision `f` movies are decoded whole and set beside RAD's frames in runs of 300
- **THEN** all 19,916 frames equal RAD's, 0 differing pixels, the 1280 by 704 `fmv11` (3,762 frames) among them

#### Scenario: The smoother's halves
- **WHEN** a smoothed sample's float32 sum lands on exactly 1.5, as 14 luma samples on the discs do
- **THEN** it decodes one level under rounding half up, as RAD's does; every half from 2.5 up rounds up

#### Scenario: A placeholder
- **WHEN** one of the five 32 by 32 revision `f` movies is decoded
- **THEN** it decodes to its 30 frames without an error, each equal to RAD's

#### Scenario: Keyframes beside the open reference
- **WHEN** the 149 revision `f` keyframes are decoded beside the open reference
- **THEN** 133 equal its planes byte for byte and the other 16 are one level off in 1 or 2 samples, RAD siding with guacamole on each; all 149 equal it with the reference's dequantiser order and fused multiply-adds switched on

### Requirement: Pictures are read in the range the header gives
guacamole SHALL read a decoded picture as BT.601, full range when header video flag `0x10` is set and limited range when it isn't, its chroma centred between luma samples. Every Bink 1 movie on the discs is unflagged, every revision `g` and `i` movie flagged and 6 of the 18 revision `f` movies unflagged. A player's conversion SHALL sit within 2 levels a channel of RAD's converter, whose dither and rounding are a converter's and not what a player draws with.

#### Scenario: A flagged movie
- **WHEN** Trap Team's `soulgem_475.mov` is converted to RGBA, and to Y4M
- **THEN** it is read as full range, within 2 levels a channel of RAD's frames, and its Y4M says full range

#### Scenario: An unflagged movie
- **WHEN** Giants' `cynder.mov` is converted to RGBA
- **THEN** it is read as limited range, within 2 levels a channel of RAD's frames

### Requirement: Sound matches the reference
For every audio track of every Bink movie on the discs, guacamole's decoded samples SHALL pass three clauses against stock FFmpeg's Bink Audio decoder: the same number of samples, in whole blocks; every float within 2e-5 · max(1, peak), or 1e-4 · max(1, peak) at a channel's first four samples of a track's first block and of the first block after a reset; and every value within 1 of FFmpeg's as 16-bit, each side rounded by the same rule.

#### Scenario: Every track on the discs
- **WHEN** every audio track on the discs is decoded beside stock FFmpeg
- **THEN** all 4,371 pass (591 in Bink 1 movies, then 167, 1,068 and 2,545 in revisions `f`, `g` and `i`) and none of the 10,990,414,080 values is more than 1 apart as 16-bit; the largest float distance is 3.346e-5 at a track's first sample (5.493e-6 past a channel's first four), inside the head's looser bound where FFmpeg's own single-precision rounding peaks

#### Scenario: A cinematic's thirteen tracks
- **WHEN** Giants' `fmv01.mov` is decoded
- **THEN** each of its 13 tracks passes the same way, and converted, ids 0 and 1 end at 11,235,210 samples a channel, the movie's length, where FFmpeg's whole blocks run to 11,235,840

#### Scenario: Sound inside a Bink 2 movie
- **WHEN** the 2,545 tracks inside revision `i` movies are decoded
- **THEN** each passes the same way, and converted, Trap Team's `soulgem_475.mov` stereo track ends at 550,950 samples a channel, the movie's length

### Requirement: Where a track ends
A track SHALL end at the lesser of the movie's length (`floor(frames × rate × den / num)` samples a channel) and the sum of its packets' decoded words, with nothing padded, which is where RAD's converter ends one. On every disc track the movie's length is the lesser.

#### Scenario: Decoded words past the movie's end
- **WHEN** a track's decoded words sum past the movie's length, as on 168 disc tracks by 1 or 2 samples
- **THEN** the track ends at the movie's length

#### Scenario: Decoded words short of the movie's end
- **WHEN** a movie built in code, 40 frames at 30 a second with one packet stating 3,940 samples, is converted
- **THEN** its track ends at 3,940 samples a channel and nothing is padded

### Requirement: Sound and picture share one clock
guacamole SHALL time frame `i` of a movie at `i` times the rate's denominator over its numerator seconds, the header's rate kept as its exact fraction, and SHALL play a track's samples in file order from time zero, whichever frame carried them.

#### Scenario: A rate that isn't round
- **WHEN** Giants' `eruptor.mov`, whose rate is 1,087,911 over 33,250, is decoded
- **THEN** each frame's time comes from that fraction, kept unreduced (a Y4M of it reads back at `1087911/33250`), and its 44,100 Hz track ends with the 363rd frame at 489,264 samples a channel

#### Scenario: Sound carried ahead
- **WHEN** a movie's first frame carries 36,480 samples a channel of a 48,000 Hz track and each frame after it 1,920
- **THEN** those samples play from time zero and later packets follow them without a gap

### Requirement: A track is chosen by its id
guacamole SHALL pick a movie's audio track by the id the file gives it, never by its position among the tracks. On the discs 298 movies carry more than one track, none repeats an id and 38 of the 487 with sound don't put id 0 first.

#### Scenario: A cinematic's bed
- **WHEN** id 0 is asked of Giants' `fmv01.mov`, whose 13 tracks put the stereo bed (id 0) last behind 12 mono voices with ids from 1 to 23
- **THEN** the bed is decoded from position 12, and id 1 gives the mono track at position 0

#### Scenario: An id the movie lacks
- **WHEN** an id no track carries is asked for, or none is asked of a movie with several tracks
- **THEN** the answer names every id the movie has, in header order

### Requirement: A movie converts to open formats
`guac-extract bink convert` SHALL write a movie's pictures as a Y4M file carrying every frame once at the movie's own size, its rate as the header's exact fraction, 4:2:0 with centred chroma and the range the header's flag gives, and a chosen track as a 16-bit WAV ending where the track ends. `guac-extract bink info` SHALL print the movie's family, revision, size, rate, frame count, keyframe count, length and range, then a line a track with its id, rate, channels and samples a channel.

#### Scenario: A Giants intro converted
- **WHEN** `eruptor.mov` is converted
- **THEN** stock FFmpeg's frame hashes of the Y4M equal its own decode of the movie on 363 of 363 frames and ffprobe reads it back at `1087911/33250`, limited range with centred chroma; the WAV holds 489,264 samples a channel (the movie's length, where FFmpeg's whole blocks hold 489,600), every value within 1 of FFmpeg's

#### Scenario: Bink 2 movies converted
- **WHEN** Trap Team's `soulgem_475.mov` (revision `i`, 1280 by 720) and Swap Force's `brn1_outro.bk2` (revision `g`, 1040 by 620) are converted
- **THEN** stock FFmpeg's frame hashes of each Y4M equal the open reference's decode of the movie on every frame (344 and 213) and ffprobe reads full range with centred chroma back; every WAV value is within 1 of FFmpeg's

#### Scenario: A failed conversion leaves the earlier files
- **WHEN** a conversion fails at any point, its last rename included, with files already under the names asked for
- **THEN** each name still holds the file it held, and nothing new is left beside it

### Requirement: A conversion writes outside checkouts and dumps
`convert` SHALL refuse, before anything is written, an output inside a git working tree or a disc dump and one under the folder holding the dump the movie is read from, every path as the file system resolves it. Known limits, said and not fixed: a folder of dumps the movie is not read from is guarded only inside each dump; only the folder holding the dumps is fenced, not the folder around it; and the home folder is the one `HOME` names, trusted.

#### Scenario: Nothing lands in a checkout
- **WHEN** the output path is inside a git working tree as the file system resolves it, a symbolic link and a `..` after one included
- **THEN** the conversion is refused before anything is written, since a converted movie is game data

#### Scenario: Nothing lands in a disc dump
- **WHEN** the output path is inside a disc dump as the file system resolves it
- **THEN** the conversion is refused before anything is written, since a dump is read in place and never written

#### Scenario: Nothing lands beside the dump the movie came from
- **WHEN** the movie is read from a disc dump (the outermost one on the movie's path as the file system resolves it) and the output path, as the file system resolves it, is under the folder holding that dump: the dump's parent, widened to the folder above it when that folder holds another dump beside the parent (directly or a level down) and is neither a filesystem root, the home folder nor a folder holding it
- **THEN** the conversion is refused before the movie is read, naming that folder and saying an output goes outside it

#### Scenario: The discs' own folder
- **WHEN** a movie from any of the six dumps under RPCS3's `game_discs/` is to be converted
- **THEN** the folder refused is `game_discs/` itself, Spyro's Adventure's (its dump a level under its title folder) by the widening

#### Scenario: No folder rule where it would take a whole disk or home
- **WHEN** the dump's parent is a filesystem root (a disk's own root included), the home folder or a folder holding it, however either is spelled
- **THEN** no folder beside the dump is refused and nothing there is listed, the dump's own marker still guarding the dump

#### Scenario: A movie read from no dump
- **WHEN** a movie in no dump, such as one loose in a folder of dumps, is converted
- **THEN** an output beside it is written, only the inside of each dump being refused

### Requirement: What can't be decoded is refused by name
guacamole SHALL refuse, with an error naming what it met, a movie with an alpha plane, an RDFT audio track, a revision it has no decoder for, the `SMUS` wrapper, a size past its limit (4096 a side, a million frames, 256 tracks), an audio track stating its largest decoded packet as 0 or past 4 MiB (that track alone) or a header, index or frame that doesn't hold together. No input SHALL make the decoder crash, and its memory SHALL be bounded by the movie's declared size.

#### Scenario: The discs' own movies
- **WHEN** every movie on the six discs is opened and decoded
- **THEN** none of the 495 meets a refusal, their tracks' largest decoded packets running from 69,120 to 145,920 bytes

#### Scenario: A track past the cap
- **WHEN** a movie built in code has one track stating a largest decoded packet past 4 MiB
- **THEN** that track is refused when it is opened and the rest of the file reads

#### Scenario: A cut-off movie
- **WHEN** a movie that ends in the middle of a frame is decoded
- **THEN** the frames before the cut decode and the error names the frame that is short

#### Scenario: Bytes that only look like a movie
- **WHEN** random bytes behind a Bink magic are decoded
- **THEN** an error comes back and nothing crashes or grows without bound

### Requirement: A decode can start at any keyframe
A decode started at a keyframe SHALL give the same pictures from there on as a decode from the first frame. On the discs 207 of the 362 Bink 2 movies have more than one keyframe (9 of revision `f`, 59 of `g` and 139 of `i`), and every Bink 1 movie has only its first, so a Bink 1 decode starts at frame 0.

#### Scenario: Starting in the middle
- **WHEN** each of the 207 Bink 2 movies with several keyframes is decoded from its second one
- **THEN** every frame from there equals the same frame of a decode from the start: 97,433 frames of revisions `g` and `i` and 17,827 of `f`, where a fresh decoder at each of `f`'s 131 later keyframes gives the same as well
