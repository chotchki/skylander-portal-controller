# Backlog

Unphased work on the 1.x line. Promoting a line means proposing a change and deleting the line. The order is chotchki's (2026-12-22): figures without dumps, the better on-disc textures, easier installation. Every line keeps the invariant in [`config.yaml`](config.yaml): the game's own code runs in RPCS3 and makes every gameplay and rendering decision.

## The three priorities

- **Figures without dumps** ("remove the figure dumping usage"). Today a figure is a `.sky` file from a pack of dumps, forked into a per-profile working copy on first use. The emulator already carries a creator: [`skylander_dialog.cpp`](../vendor/rpcs3/rpcs3/rpcs3qt/skylander_dialog.cpp) holds `list_skylanders` (toy id and variant to name, every game) and `skylander_creator_dialog`, which writes a blank figure. The shape: a new verb in the P-series creates a figure for a toy id and variant, the server forks working copies from that, and the pack step leaves the wizard.
  - Known pitfall (chotchki): "the rpcs3 figure creator has bugs/flaws and may need oracle style research to fix it". So the first box is a measurement with AZ's harness: every creatable figure placed on the portal one at a time, with what the game does to it recorded (accepted, refused, wrong character, wrong variant). 2.0's `sweep` did this through its own game-memory readers; the 1.x version reads the screen and the portal traffic P4 already surfaces.
  - [`crates/sky-parser`](../crates/sky-parser) already holds the figure crypto, and its round-trip has one known trap: a written-empty block is zero plaintext with non-zero ciphertext, so encrypt needs the source ciphertext to tell it from a never-written one (the v1.5.0 files RPCS3 rejected).
  - Stands on AY (the creator code is whatever the new pin has) and AZ.

- **The figure library without the pack or the wiki** (the other half of the same priority). On main the names, elements and categories come from [`crates/indexer`](../crates/indexer) walking the pack's folders, and the images from the wiki scrape under [`data/images`](../data/images); [`data/figures.json`](../data/figures.json) is read by nothing at runtime. Once the pack goes, both need a new source.
  - Names come from that `list_skylanders` table (GPL, as this repo already is).
  - Giants and Spyro's Adventure figures: the Giants disc through AX's `disc-reader`. 123 figures (54 and 69), each with its element, category, name in 12 languages and a 256x256 portrait.
  - The gap: no reader exists for the other five discs. Trap Team is a later archive and object version, Swap Force, SuperChargers and Imaginators are big-endian archives, Spyro's Adventure on PS3 is another format entirely. Until a disc has a reader its figures keep the committed wiki images, so "no wiki data" arrives a disc at a time, and the wiki scrape tool goes only with the last one.
  - Ids: the disc keeps bit 10 of a figure's variant word and the product masks it (`0x0BFF`), so 12 ids differ. 2.0's migration `20261018000003_disc_roster_ids.sql` lists them.
  - The known-dump table holds one hash, the Mac's Giants dump. The HTPC's may hash differently, so the gate becomes the title id and version with the hash advisory.

- **The better on-disc textures** ("add support for the better on disc textures"). chotchki's own read, 2026-12-22: "I strongly suspect the better graphics stem from having full control of the entire stack and not having to deal with the emulation layers. We'll have to see what can be done."
  - What is known: Giants' textures are mostly 128 to 512 px with full mip chains (13,275 unique paths, 2.0's design doc), so the disc holds no hidden high-resolution set. What 2.0 showed was those textures at mip 0, filtered and lit by a renderer of its own.
  - First a measurement, with AZ's harness and nothing else: per scene, which mip the game uploads against the disc's mip 0 (a frame capture beside `disc-formats`' texture decoder), and what the emulator's own settings already buy (resolution scale, anisotropic override, the 2x surface pass of Phase S).
  - A change gets proposed only if the measurement shows something the emulator can be given or told. A renderer of our own is outside the invariant.

- **Easier installation** ("make installation easier").
  - macOS RPCS3 ignores `RPCS3_CONFIG_DIR` (Windows-only upstream), so the bundled emulator is location-locked to `~/Library/Application Support/rpcs3`. A P-series patch honours it (was U.10).
  - The PS3 firmware step and the games scan: what the wizard can find or check by itself.
  - End to end on a clean Mac from the signed dmg (was U.7), and on the HTPC from the MSI.
  - Distribution docs are winget-first (was R.2).

## Carried from the old plan

[`PLAN.md`](../PLAN.md) at `bcc1bce0` had 34 open boxes. 2.0's review (`bca81d27`, chotchki's call) archived T, A, 14 and U as shipped and cancelled V and R. What survives:

- **The launcher's exit button is cut off on the 86" 4K TV** (was R.1): the action row at 4K with 6% overscan.
- **The `.app` staple that never shipped** (was U.4.3) and the macOS release docs (was U.8).
- **The Developer ID certificate expires 2027-02-01.** The rotation playbook is in [`docs/dev/release-signing.md`](../docs/dev/release-signing.md); the app-specific password rotates yearly.
- **Re-enable the winget auto-PR** in [`release.yml`](../.github/workflows/release.yml) (was 14.6.4), off since 2026-06-26.
- **Delete the local `.p12` export** (was 14.3.3), a personal chore.
- V.8 (live-validate v1.10.0 on real hardware) is NOT carried: AY replaces the pin v1.10.0 shipped, and AY.7 is that validation on the new one. v1.10.0 stays a prerelease, its tag never deleted.

## Tooling

- **The emulator harness on Windows.** AZ's harness is Mac-only (the isolated home and the launch are Unix code, PINE is TCP on Windows). The HTPC is where the product runs.
- **The research folder exists on one disk.** `~/workspace/guacamole-research/` (177 GiB after the 2026-12-22 cleanups, the written notes 90 MB of it) and `~/workspace/guac-lanes/` are on the Mac and nowhere else. The notes, captures and playtest records in them are the written-down knowledge of how Giants works. Next step: chotchki names where a second copy lives (an external disk or a private bucket) and the notes, captures and playtest folders get copied there; the caches and logs can stay behind.
- **What fills the research folder** (measured 2026-12-22, after the build outputs and the per-lane extract clones went): emulator captures 51 GiB, screenshots 36 GiB, the main extract cache 13 GiB, video and reference frames 12 GiB, logs and run data about 30 GiB. A run can make any of it again; which of it goes is chotchki's word.
- **Ten 2.0-era branches are still local only**: `as-210-way4`, `as-210-way5`, `as-210-way6`, `as-210-way8`, `as-210-way9`, `as-210-way10`, `as-looks-wash`, `as-level-end`, `solid` and `as-208-stuck-on-look`. The three chotchki asked for went to origin on 2026-12-22 (`as-210-way7`, `as-kids-faults`, `as-bomb-faults`). Push these too, or delete them.
