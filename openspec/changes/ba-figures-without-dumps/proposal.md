# Proposal

## Why

BA changes what goes into the emulator: a figure's file is made by the product, to the recipe the emulator's own creator uses, where today it is a dump of a toy. The game's code still decides what to make of the file.

chotchki's first priority for 1.x, 2026-12-22: "remove the figure dumping usage". Every figure the phone offers today is a `.sky` dump out of a pack the user has to find or make, and the first-launch wizard asks for that pack. It is the hardest step of an install and the one nearest the line the project otherwise keeps clear of (no figure files are bundled, for that reason). The emulator ships a creator that writes a blank figure for a toy id and a variant, and nothing in that file needs a toy.

What the source says, read 2026-12-23 and never run (notes under the research folder, `ba-figures-research/NOTES.md`):

- **No emulator patch is needed.** The creator's file is 1024 zero bytes with the sector access bytes, a two-byte serial, the toy id, the variant and one header checksum ([`skylander_dialog.cpp`](../../../vendor/rpcs3/rpcs3/rpcs3qt/skylander_dialog.cpp), the create button's handler). Nothing in it is encrypted and the emulator serves a file's blocks untouched, so the server can write the same bytes with [`crates/sky-parser`](../../../crates/sky-parser), which already holds the checksum.
- **Existing installs carry over.** A figure's id in the product is already its toy id and masked variant, read from the file's header ([`crates/indexer`](../../../crates/indexer/src/lib.rs)), not its path. A working copy, a saved layout and a usage row keep meaning the same figure.
- **Nobody has measured a creator-made figure in a game.** 2.0's sweep placed copies of pack files (99 of 99 fine). chotchki's warning is untested: "the rpcs3 figure creator has bugs/flaws and may need oracle style research to fix it".
- **What reads as a flaw before any run:** the serial is the toy id OR'd with the variant plus one, so 42 serials are shared by 118 of the table's 472 entries and every copy of one figure has the same serial; the bytes a real tag's maker writes are zero; a trap, a vehicle and a creation crystal get the same blank as a character.
- **The emulator's table holds names and nothing else.** A figure's game, element and category come from the pack's folder names today, and the list filter and Kaos both need them.

## What Changes

- **A measurement before product code**, on AZ's harness, one game at a time, Giants first. A figure's dump goes on the portal and the screen is kept, then a blank of the same toy goes on and the two pictures are compared. The dump is the control, so no reference is drawn by hand and nothing reads the game's memory. The figure's file is read back afterwards to see what the game wrote into it. The harness gains what a sweep needs: a figure list, a result per figure, the console's saves put back between figures, the portal events it discards today.
- **A blank-figure builder** in `sky-parser`: the emulator's recipe to start with, then whatever the measurement shows a game wants (a serial of its own per file is the first candidate).
- **A committed catalogue**, `data/catalogue.json`: for each toy id and variant its name, game, element, category and variant grouping, built once by a dev tool from the pack's index as it is today and checked against the emulator's table. Facts about toys, no figure data.
- **The server takes its figure list from the catalogue** and makes a working copy from a blank when no pack holds the figure. A pack that is configured is still used for a first copy (the design's first open question). A working copy that exists is never replaced.
- **The wizard stops asking for a pack**, and a fresh install lists figures with none.

Not in this change: portraits and names read from the user's disc (the other half of the priority in the [backlog](../../backlog.md), which needs the product to call the disc reader), taking pack support out altogether (after every game's sweep), the wiki scrape tool and its images.

## Capabilities

### New Capabilities

- `figure-library`: which figures the phone offers and where a figure's file comes from.

### Modified Capabilities

None. `openspec/specs/` is empty.

## Impact

- **Code:** [`crates/sky-parser`](../../../crates/sky-parser/src/lib.rs) (the builder), a catalogue tool under `tools/`, [`crates/core`](../../../crates/core/src/figure.rs) (a figure no longer needs a file path), the server's start-up index, [`working_copies.rs`](../../../crates/server/src/working_copies.rs), [`http.rs`](../../../crates/server/src/http.rs) (a locked session loads the pack's own file today, which the game can then write to), [`wizard.rs`](../../../crates/server/src/wizard.rs), [`tools/emu-harness`](../../../tools/emu-harness) (the sweep). No change under `rpcs3-patches/`.
- **Owning docs:** [CLAUDE.md](../../../CLAUDE.md) "Data & paths" and "Portal behavior" own the pack and the working copy, [`SkylanderFormat.md`](../../../docs/research/sky-format/SkylanderFormat.md) owns the figure format, [the harness doc](../../../docs/dev/emu-harness.md) owns the harness, [SPEC.md](../../../SPEC.md) holds the pack's Q&A.
- **Release reach:** ships in the next `v*` tag after it lands (the Windows zip and MSI, the macOS dmg and tarball). An install that has a pack keeps using it and keeps its working copies, so nothing changes for it until the pack is removed by hand. A blank a game turns out to dislike is fixed forward in a patch release, and RESET on the figure then makes a new one.
- **The disc:** the sweeps boot chotchki's own dumps in the harness's HOME, read-only: `BLUS30968` (Giants) first, then `BLUS31076`, `BLUS31442`, `BLUS31545` and `BLUS31600` as each gets a place in play where a figure shows. Spyro's Adventure (`BLUS30779`) is not on the Mac. Screenshots, savestates and the per-figure tables stay under the research folder. The pack is only ever read, and a figure from it reaches the emulator as a copy.
- **Stands on:** AY (the creator is whatever the pin holds) and AZ.8 and AZ.9 (the harness has to have met a real emulator before a sweep is built on it).
