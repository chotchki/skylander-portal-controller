# Design

## Context

A figure reaches the game as a 1024-byte file the emulator opens read-write and serves a block at a time. Today the file starts as a dump: the pack is walked at start ([`crates/indexer`](../../../crates/indexer/src/lib.rs)), a figure's first use copies its dump into the profile's folder ([`working_copies.rs`](../../../crates/server/src/working_copies.rs)) and the game writes to that copy from then on.

Read from source on 2026-12-23 (nothing run):

- The emulator's creator writes zeros, the sector access bytes, a serial, the toy id, the variant and the header checksum. It computes nothing else, and the emulator checks nothing when a file is loaded over P1's `LOAD` (the emulator's own portal server, off by default, does check the size and the header checksum).
- A game's first save writes a figure's data areas whole. [`crates/sky-parser`](../../../crates/sky-parser/src/lib.rs) has done the same for an edit to a never-played figure since AX.14, and no game has read one of those yet ([AX.70](../ax-port-back-from-2-0/tasks.md)).
- The product's figure id is the toy id with the variant masked to `0x0BFF`. The mask drops the year a figure was made in, so seven pairs in the emulator's table share an id (Flood Flask and its Legendary, Anchors Away and Tidal Wave Gill Grunt, five more). They share it in a pack's index today too.
- The emulator's table has 472 entries. Of the 474 ids the repo holds images for, 29 are not in it (creation crystals, some senseis, adventure packs, two items the table lists only as LightCore).
- The harness places a copy of a file with the product's own `LOAD`, takes a screenshot and compares two pictures. It has never met a real emulator (AZ.8 and AZ.9 are open) and it throws away the portal events P4 sends.

## Goals / Non-Goals

**Goals:**

- A fresh install offers figures and places one with no pack configured.
- What a game does with a made figure is measured, per kind of figure, on every game chotchki has, before that kind is offered without a pack behind it.
- An install that has working copies and a pack behaves exactly as before.

**Non-Goals:**

- Reading the game's memory to judge a figure. The screen, the figure's own file and the portal's traffic are the signals.
- A figure with progress in it (a level, gold, hats). A made figure is what a new toy is. Editing stays the STATS screen's job.
- Portraits and names from the disc, and the end of the wiki images. That is the next change.
- A CREATE verb in the emulator. Nothing needs it.

## Decisions

1. **The server writes the blank, with `sky-parser`.** The other way is a new verb in the P-series that calls the creator. The recipe sits inside a Qt button handler, so a verb would copy its ten lines into the emulator core, and every pin bump would carry one more patch. The file has no encrypted part, so Rust can write it byte for byte, and a test can hold the builder to the recipe by building the expected bytes in code.

2. **The dump is the control.** For each figure the sweep places a copy of the pack's dump and keeps the picture, clears, then places a blank of the same toy id and raw variant and compares the two pictures with FLIP. Same picture: the game shows the blank as that figure. The alternative, a reference per figure checked by eye, is 500 judgements nobody will make twice. A figure whose dump has progress in it can differ from its blank where the screen shows a level, so the comparison masks those regions or the control is reset to fresh by the game's own means first (BA.3 finds out which).

3. **Three signals, none of them the game's memory.** The screen, the figure's file read back after the game has had it (the emulator rewrites the whole file on every block the game writes, so a first save shows up as data areas with good checksums) and P4's portal events counted per placement (how many queries and writes the game made). The harness client starts keeping the events it drops today.

4. **One figure a boot, from a savestate, saves put back.** 2.0's sweep learned it the hard way: the game saves console data when a new figure arrives, so the home's saves are restored before each figure or the sweep's later figures meet a different game than its first.

5. **The catalogue is committed data, built once from today's index.** The emulator's table has no game, element or category, and the disc reader covers two games of six. So a dev tool walks the pack as the indexer does today and writes `data/catalogue.json`: toy id, raw variant, name, game, element, category, variant group and tag. It then reports every difference from the emulator's table (a name, an entry only one side has). The file is facts about toys and holds nothing read from a figure's data beyond the two id words. The indexer stays as that tool's library and leaves the server.
   - The raw variant is kept beside the masked id because the blank has to carry the year the mask drops.
   - The seven pairs that share an id stay as they are in BA. The catalogue lists both of each pair and says which one the id opens, as the last-wins index does today. Telling them apart means a wider id and a migration of usage rows and layouts, which is a box of its own.

6. **A serial of its own per file, if the game takes it.** The creator's serial is shared between different figures, the emulator prefers the slot that last held a serial and P1's `STATUS` reports a slot by its serial. Two figures with one serial on the portal together is the case to measure first. The candidate fix is four random bytes with the check byte a real tag has, and the builder takes it only once the sweep shows a game accepts it.

7. **Kinds are switched on as they are measured.** A blank is offered for a kind of figure (character, giant, item, sidekick, adventure pack, trap, vehicle, creation crystal, sensei) once a sweep on a game that knows the kind shows the game takes it. Until then the kind needs the pack, and without one its figures are listed as unavailable with the reason. A trap, a vehicle and a crystal each hold data a character does not, so they are the likeliest to need more than the creator writes.

## Risks / Trade-offs

- [A game refuses blanks of some kind] → that kind stays on the pack (decision 7) and a research box compares the blank with a dump of the same toy, field by field with `sky-parser` and byte by byte in the header, and tries the smallest addition in the sweep.
- [A game accepts a blank and breaks later, at its first save or a level up] → BA.5 plays one blank through a first save and reads the file back, and AX.70's check covers the edited case. A longer soak is chotchki's family playing a prerelease.
- [The sweep needs a place in each game where a placed figure shows, and getting there by pad script from a cold boot is slow to write] → Giants uses AZ.9's portal screen. Each later game gets its own box, sequenced by which kinds it unlocks (Trap Team for traps, SuperChargers for vehicles, Imaginators for crystals and senseis).
- [The harness has never run] → BA starts after AZ.8 and AZ.9. What they find about the harness on a real emulator may change BA.1.
- [A made figure has no web code and the same maker bytes as every other] → nothing the product shows uses them. Recorded, not fixed, unless a game objects.
- [The catalogue goes stale when a pin bump changes the emulator's table] → the tool's difference report runs in the pin-bump procedure, as a line in the patches' README.

## Migration Plan

Nothing to migrate for an existing install: ids don't change, a working copy that exists is used as it is, and a configured pack stays the source of first copies. A fresh install has no pack and gets blanks for the kinds switched on. Rolling back is a patch release that turns a kind off, after which RESET on a figure made in the meantime needs a pack again.

## Open Questions

1. **For chotchki: the pack stays optional through BA, and comes out in a later change once every game's sweep is in.** The other way is to remove it here. Optional keeps the family's install on the files it has always used while blanks earn their place a kind at a time. BA is written for optional.
2. Whether RESET on a figure whose first copy came from a dump should make a blank or go back to the dump while a pack is configured. BA keeps today's behaviour (the dump) and a blank only when no pack holds the figure.
3. Whether the emulator's own portal server (off by default at this pin) should replace P1 some day. It refuses a file with a bad header checksum, which a made figure passes, so BA doesn't depend on the answer.
