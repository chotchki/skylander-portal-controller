# Spec Delta

## Purpose

What a Bink movie from the user's own disc becomes when guacamole decodes it itself: its pictures, its sound and the clock they share, how a movie is converted to formats other tools read, and what is refused. The numbers are measured on all six discs.

## ADDED Requirements

### Requirement: A movie is known by its content
guacamole SHALL tell a Bink movie's family and revision from its first four bytes and never from its name: `BIK` and a letter is Bink 1, `KB2` and a letter is Bink 2. The six discs hold 133 Bink 1 movies of revision `i` and 362 Bink 2 movies of revisions `f`, `g` and `i`.

#### Scenario: A Giants intro
- **WHEN** Giants' `eruptor.mov` is opened
- **THEN** it is read as a Bink 1 movie of revision `i`, 1280 by 720

#### Scenario: A Bink 1 movie under a Bink 2 name
- **WHEN** one of the four `.bk2` files on the discs whose first bytes are `BIKi` is opened
- **THEN** it is decoded as Bink 1

### Requirement: Bink 1 pictures match the reference exactly
For every frame of every Bink 1 movie on the six discs (133 movies, 138,936 frames), guacamole's decoded luma and both chroma planes SHALL equal those of FFmpeg's Bink 1 decoder byte for byte, over the picture's own width and height.

#### Scenario: Every Bink 1 frame
- **WHEN** every Bink 1 movie on the discs is decoded beside the reference
- **THEN** no plane of any frame differs

#### Scenario: A size that isn't whole blocks
- **WHEN** a 1040 by 620 Bink 1 movie is decoded
- **THEN** its right and bottom edges match the reference too

### Requirement: Bink 2 pictures of revisions g and i match RAD's decoder
RAD's own converter is the measure for Bink 2. For every movie of revisions `g` and `i` on the discs (344 movies, 410,989 frames), guacamole's frames, put through RAD's colour arithmetic, SHALL equal RAD's frames pixel for pixel on every sampled run. Where the open reference decoder agrees with RAD, guacamole's planes SHALL also equal its planes byte for byte.

#### Scenario: Trap Team's movies
- **WHEN** Trap Team's 53 movies, at a size where the open reference agrees with RAD, are decoded beside that reference
- **THEN** no plane of any frame differs

#### Scenario: A movie the open reference gets wrong
- **WHEN** a 1024 by 576 revision `i` movie, where the open reference drifts from RAD by up to 11 of 255, is decoded
- **THEN** guacamole's frames equal RAD's to the end of the run

#### Scenario: A one-macroblock movie
- **WHEN** Swap Force's 32 by 32 revision `g` movie is decoded
- **THEN** every frame is the black RAD shows, not the checker the open reference shows

### Requirement: Bink 2 pictures of revision f match RAD's decoder
For the 18 Bink 2 movies of revision `f` on the discs (19,916 frames), guacamole's frames SHALL sit within RAD's colour-conversion floor of RAD's (2 of 255 a channel) on every sampled run, with no error that grows along a run. The open reference decoder is no measure here: only its keyframes agree with RAD.

#### Scenario: A revision f movie
- **WHEN** a 1280 by 704 revision `f` movie from Swap Force is decoded and 40-frame runs from its start, middle and end are set beside RAD's
- **THEN** every frame is within 2 of RAD's and the last run is no further off than the first

#### Scenario: A placeholder
- **WHEN** one of the five 32 by 32 revision `f` movies is decoded
- **THEN** it decodes to its frame count without an error

### Requirement: Sound matches the reference
For every audio track of every Bink movie on the discs, guacamole SHALL decode the same number of samples as FFmpeg's Bink Audio decoder and each 16-bit sample SHALL be within 1 of the reference's.

#### Scenario: A cinematic's thirteen tracks
- **WHEN** Giants' `fmv01.mov` is decoded
- **THEN** each of its 13 tracks has the reference's sample count and no sample differs by more than 1

#### Scenario: Sound inside a Bink 2 movie
- **WHEN** a revision `i` movie's stereo track is decoded
- **THEN** it matches the reference the same way

### Requirement: Sound and picture share one clock
guacamole SHALL show frame `i` of a movie at `i` times the rate's denominator over its numerator seconds, and SHALL play a track's samples in file order from time zero, whichever frame carried them.

#### Scenario: A rate that isn't round
- **WHEN** a movie whose rate is 1,087,911 over 33,250 is decoded
- **THEN** each frame's time comes from that fraction, and the last frame ends at the frame count times its inverse

#### Scenario: Sound carried ahead
- **WHEN** a movie's first frame carries 36,480 samples of a 48,000 Hz track
- **THEN** those samples play from time zero and later packets follow them without a gap

### Requirement: A track is chosen by its id
guacamole SHALL pick a movie's audio track by the id the file gives it, never by its position among the tracks.

#### Scenario: A language track
- **WHEN** the track with id 1 is asked for in a movie whose tracks carry ids 0, 1, 5 and up
- **THEN** that track is decoded, wherever it sits in the file

#### Scenario: An id the movie lacks
- **WHEN** an id no track carries is asked for
- **THEN** the answer names the ids the movie has

### Requirement: A movie converts to open formats
`guac-extract bink convert` SHALL write a movie's pictures as a Y4M file carrying every frame once at the movie's own rate and size, and a chosen track as a 16-bit WAV file. `guac-extract bink info` SHALL print the movie's family, revision, size, rate, frame count, keyframe count and each track's id, rate and channels.

#### Scenario: A Giants intro converted
- **WHEN** `eruptor.mov` is converted
- **THEN** a stock player given the two files shows every frame FFmpeg's own decode shows, with the same sample count of sound

#### Scenario: Nothing lands in a checkout
- **WHEN** the output path is inside a git working tree as the file system resolves it, a symbolic link and a `..` after one included
- **THEN** the conversion is refused before anything is written, since a converted movie is game data

#### Scenario: Nothing lands in a disc dump
- **WHEN** the output path is inside a disc dump as the file system resolves it
- **THEN** the conversion is refused before anything is written, since a dump is read in place and never written

#### Scenario: Nothing lands beside the dump the movie came from
- **WHEN** the movie is read from a disc dump (the outermost one on the movie's path as the file system resolves it) and the output path, as the file system resolves it, is under the folder holding that dump: the dump's parent, widened to the folder above it when that folder holds another dump beside the parent (directly or a level down) and is neither a filesystem root, the home folder nor a folder holding it
- **THEN** the conversion is refused before the movie is read, naming that folder and saying an output goes outside it

#### Scenario: No folder rule where it would take a whole disk or home
- **WHEN** the dump's parent is a filesystem root (a disk's own root included), the home folder or a folder holding it, however either is spelled
- **THEN** no folder beside the dump is refused and nothing there is listed, the dump's own marker still guarding the dump

#### Scenario: A failed conversion leaves the earlier files
- **WHEN** a conversion fails at any point, its last rename included, with files already under the names asked for
- **THEN** each name still holds the file it held, and nothing new is left beside it

### Requirement: What can't be decoded is refused by name
guacamole SHALL refuse, with an error naming what it met, a movie with an alpha plane, an RDFT audio track, a revision it has no decoder for, the `SMUS` wrapper, a size past its limit, or a header, index or frame that doesn't hold together. No input SHALL make the decoder crash, and its memory SHALL be bounded by the movie's declared size.

#### Scenario: A cut-off movie
- **WHEN** a movie that ends in the middle of a frame is decoded
- **THEN** the frames before the cut decode and the error names the frame that is short

#### Scenario: Bytes that only look like a movie
- **WHEN** random bytes behind a Bink magic are decoded
- **THEN** an error comes back and nothing crashes or grows without bound

### Requirement: A decode can start at any keyframe
A decode started at a keyframe SHALL give the same pictures from there on as a decode from the first frame. On the discs 207 of the 362 Bink 2 movies have more than one keyframe, and every Bink 1 movie has only its first.

#### Scenario: Starting in the middle
- **WHEN** a Bink 2 movie with several keyframes is decoded from its second one
- **THEN** every frame from there equals the same frame of a decode from the start
