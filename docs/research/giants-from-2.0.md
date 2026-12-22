# Giants, as 2.0 wrote it down

What the native engine learned about the Giants disc (BLUS30968) stays on the frozen `2.0` branch and in the research folder, and this page only says where. Figure identity, the disc's roster, portraits and textures serve the [backlog](../../openspec/backlog.md)'s priorities. Most of the rest is the engine's alone. The figure CREATOR (the other half of "figures without dumps") is in neither, it starts from the emulator's own code per the backlog.

## Reading 2.0 without checking it out

`2.0:<path>` below is a path on that branch (`origin/2.0` in a clone with no local one):

```sh
git show 2.0:<path>
git show 2.0:docs/native/guacamole-design.md | grep -n '^#'   # the design doc is long, headings first
git ls-tree -r --name-only 2.0 -- <folder>
git grep -n <word> 2.0 -- <folder>
```

2.0's docs link each other and the old crate paths relatively, so those links only resolve on 2.0.

## Start here, by priority

| Priority | Read | Holds |
|---|---|---|
| Figures without dumps | design doc, "Figures" | a figure as toy type + variant off the disc, no `.sky` read |
| | `2.0:tools/oracle-harness/src/sweep/` | every roster figure with a character model placed on the emulated portal one a boot, and what the game then held for it (needs a `.sky` per figure) |
| | [`SkylanderFormat.md`](sky-format/SkylanderFormat.md), [`crates/sky-parser`](../../crates/sky-parser/README.md) | how a figure is stored, already on main (2.0's only edit under the parser is its manifest) |
| Figure library | design doc, "Giants in detail" and "Figures" | toy type to character archive, the disc roster, where the old wiki catalogue was wrong |
| | `~/workspace/guacamole-research/ae-roster/FINDINGS.md` | the roster research: tags, names, element, portraits, variant words, differences from the wiki data |
| On-disc textures | design doc, "Textures (AC.6)" | the image formats, swizzle and row order, checked against what the emulator was handed |
| | design doc, "The extractor" | the local upscale pipeline as planned (the backlog wants a measurement first) |
| Easier installation | design doc, "Persistence and setup" | finding disc dumps by scanning folders (nothing on firmware or RPCS3's config) |

## The design doc by section

`2.0:docs/native/guacamole-design.md`. "Engine only" means nothing on main reads it for a priority.

| Section | Holds | Bears on |
|---|---|---|
| What Guacamole is | the native engine's aim and bar | engine only |
| Decisions | chotchki's calls, batch by batch | engine only (the figure-id calls are restated under Figures) |
| Deliberate departures from the original | where it meant to differ | engine only |
| Architecture | the two binaries, the server split | engine only |
| Persistence and setup | its database, data roots, the dump folder scan | installation (the scan alone) |
| The six games | engine, container, mesh, audio and video per disc | figure library (which discs a reader is missing for) |
| The whole-disc census (2026-12-07) | what carries from Giants to the other five | figure library |
| Giants in detail | disc contents, the archive container, scripts, audio, video, roster, figure to asset | figure library, textures |
| IGZ v6 (AC.5) | the object file that holds the roster and images | figure library, textures |
| Field layouts: the static registry (AC.4, AC.14) | how type layouts were recovered | figure library, textures |
| Textures (AC.6) | images and how they reach the emulated GPU | textures |
| Edge meshes, and where skinning runs (AC.7) | meshes and skinning | engine only |
| Havok skeletons and clips (AC.8) | animation | engine only |
| What carries past Giants | how far the readers reach per later game | figure library |
| Why Giants first | the ordering | engine only |
| Method | observe, spec, build | engine only |
| RE toolchain | decrypt, Ghidra, the registry scanner | none directly (the method if a disc question needs a new layout) |
| The oracle | the patched RPCS3 as test bench: extra verbs, own HOME, guest memory, captures, savestates, what it can't repeat | the emulator harness, so figures without dumps and textures |
| The extractor | dump identity, the known-dump table, output roots and refusals, the cache layout | figure library, textures, installation (dump identity) |
| Renderer | its own renderer | engine only (outside [the invariant](../../openspec/config.yaml)) |
| Controllers | pad mapping in the engine | engine only |
| The TV's UI | Bevy UI | engine only |
| The original's interface | the game's menus on its script VM | engine only |
| Figures | identity, catalogue rules, portraits, per-profile instances | figures without dumps, figure library |
| Milestone ladder | rung order | engine only |
| Risks | the engine's risks | engine only |
| No game bytes in the repo | the rule and the game-magic guard | none of the three (the guard is AX.8) |
| Measuring progress | no estimates | engine only |
| Open questions | the Home button, the Wii decompilation | engine only |

## The rest of 2.0's writing

| Path | Holds |
|---|---|
| `2.0:openspec/specs/guacamole/disc-extraction/spec.md` | required behavior around a dump: known or reported, never changed, output outside a checkout |
| `2.0:openspec/specs/guacamole/character-intros/spec.md` | intro movies on figure placement (engine only) |
| `2.0:openspec/changes/ac-giants-decode-gate/` | the format decode gate, dated notes with its measurements |
| `2.0:openspec/changes/ae-animated-turntable/` | the disc roster's decisions (ids, Series 2 and LightCore) |
| `2.0:openspec/changes/ae-animated-turntable/specs/guacamole/figure-roster/spec.md` | required behavior of a figure list read off the disc: the 123 by category, names, elements, portraits, no wiki data (never merged into 2.0's specs folder) |
| `2.0:openspec/changes/archive/2026-10-18-ab-giants-extract-and-intros/` | the extractor and dump identity |
| `2.0:openspec/changes/archive/2026-10-19-af-oracle-foundation/` | the emulator harness and every one of its numbers |
| `2.0:docs/native/guacamole-dev-env.md` | env keys, the harness's commands and savestate recipes |
| `2.0:docs/native/guacamole-crate-map.md` | what lives where in the engine's crates |
| `2.0:docs/native/bink/` | the video codec (engine only, the game plays its own movies) |

## Code that is the write-up

The module docs carry layouts the design doc only summarizes. AX.6 and AX.7 in [AX's tasks](../../openspec/changes/ax-port-back-from-2-0/tasks.md) bring these across under new crate names.

| Path | Holds |
|---|---|
| `2.0:crates/guac-formats/src/sfo.rs` | a dump's title and version |
| `2.0:crates/guac-formats/src/iga.rs` | the archive |
| `2.0:crates/guac-formats/src/igz.rs` | the object file (its `igz/layouts/` folder has the types) |
| `2.0:crates/guac-formats/src/toys.rs` | the game's toy table |
| `2.0:crates/guac-formats/src/roster.rs` | the figures that table defines |
| `2.0:crates/guac-formats/src/language.rs` | display names per language |
| `2.0:crates/guac-formats/src/exports.rs` | cross-file references into the global archive |
| `2.0:crates/guac-formats/src/texture.rs` | image to standard block textures |
| `2.0:crates/guac-extract/src/roster.rs` | roster and portraits off a dump |
| `2.0:crates/guac-extract/src/known.rs` | the known-dump table |
| `2.0:crates/guac-server/migrations/20261018000003_disc_roster_ids.sql` | the figure ids that differ between the disc and the product |
| `2.0:rpcs3-patches/oracle/` | the harness's emulator patches, over main's [patch series](../../rpcs3-patches/) |
| `2.0:tools/oracle-harness/` | the harness's driver |
| `2.0:tools/rrc-dump/` | reads an emulator frame capture, the textures a draw had bound included (its `FORMAT.md` is the write-up; not on main) |

## The research folder

`~/workspace/guacamole-research/` is on the Mac and nowhere else. It holds decrypted code and disc-derived data, so it gets cited and NEVER copied into the tree. It has over a million files: name the folder you want, no `find`, `du` or glob over it.

| Path under it | Holds |
|---|---|
| `~/workspace/guacamole-research/README.md` | the reverse engineering setup (Ghidra, the decrypt, what was patched) |
| `FOR_CHOTCHKI.md` | what each build and playtest asked of chotchki, newest first |
| `NIGHT_LOG.md`, `RESUME.md` | the session log and a stopping point, both October 2026 only |
| `<lane>/` (`ae-roster/`, `ah150/`, `as-208-stuck/`, ...) | one per unit of work, reviews in `<lane>-review/` |
| `<lane>/notes/` | that lane's written findings (there is no top-level notes folder) |
| `PLAYTEST-AU.md`, `PLAYTEST-1213.md` and the other `PLAYTEST-*.md` | each playtest's points and where they went |
| `playtest-1213/` and the other `playtest-*/`, `playtest-flags/` | the captures a playtest took |
| `captures/` | the harness's runs and the first attended session, a folder a run under `captures/BLUS30968/`: only their text is left (notes, summaries, input scripts) |
| `extract/BLUS30968-01.00-5e933248/` | the main extract of the disc (`ir/roster.ron` and `portraits/` among it): game data |
| `oracle-home*/`, `rpcs3-oracle-accfecd2d*/` | the harness's HOMEs and emulator builds |
| `oracle/`, `rpcs3-09d602fd5/` | the attended session's config and backups, and the older emulator build it ran on (before the harness) |
| `giants/` | the decrypted executable and the Ghidra project: game code |
| `tools/` | Ghidra and its scripts' source |
| `build-dcc55d4/` | the newest engine build |

### What the 2026-12-22 cleanups removed

Two passes, figures as AX.10's box records them:

- First: cargo build folders, compiled binaries and the per-lane extract clones (free space 23 to 510 GiB).
- Second, on chotchki's word: the data files under `captures/` (37,865 files, 49.9 GiB, leaving 1,796 text files) and 19,805 screen-shaped PNGs (26.4 GiB). Free space 576 GiB, the folder 101 GiB.

Kept: every note, log, run and script, the newest game build, the emulator builds and homes. The second pass left the extract cache, the tools, those builds and homes and the `playtest*` folders' screenshots alone, and kept sheets, crops and decoded art everywhere. So a note that cites a capture or a screenshot elsewhere may point at nothing: rerun it to get it back.
