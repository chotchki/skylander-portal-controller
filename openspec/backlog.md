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
  - Until then the Mac wizard misleads: it asks where the RPCS3 data lives ([`wizard.rs`](../crates/server/src/wizard.rs), and offers `~/.config/rpcs3` as a second guess), the server reads `games.yml` and writes `config.yml` there ([`main.rs`](../crates/server/src/main.rs)), the emulator keeps to its own folder. Setup says "found" and shows no error. A game listed from the picked folder is then booted against the default folder's firmware, settings and saves: with no firmware there the launch should fail (HTTP 500 or the 180 s timeout), with firmware it runs on whatever `Net` settings that folder has. Read from source, never run.
  - The emulator in the Mac bundle is built for a newer macOS than the app declares: [`build-mac.sh`](../.ci-local/build-mac.sh) targets 14.4, [`build-macos-app.sh`](../tools/build-macos-app.sh) writes `LSMinimumSystemVersion` 11.0 and the published `rpcs3-patched-accfecd2d` (the one the release bundles) is stamped 14.4 on `rpcs3` but 15.0 on 141 of its bundled libraries (`otool`, 2026-12-22). The emulator's own `Info.plist` says 15.0. So on macOS 11 to 14 the app opens and the game may not start: nobody has tried. The stamps alone don't stop it (on macOS 27 a test binary and library stamped 99.0 still ran, 2026-12-22), a system symbol the old macOS lacks would. The declared minimum is made honest in [`build-macos-app.sh`](../tools/build-macos-app.sh): chotchki's choice between 15.0 (drops those Macs, whether or not the game would have run) and building the libraries for something older.
  - On Windows the server's three `Net` keys can go to a file the emulator never reads. [`rpcs3_config.rs`](../crates/server/src/rpcs3_config.rs) writes `<config_dir>/config.yml`, upstream at `717274790b` reads `<config_dir>/config/config.yml` and moves a root one there only when none exists (`Emulator::Init`, `System.cpp`, the same lines at `accfecd2d`, the build the release bundles; read, never run). An install that has its config keeps its own `Net` settings, the freeze the keys exist to stop (PLAN 16.10) included. The recorder's save-state swap prefers the root file too ([`state.rs`](../crates/server/src/state.rs)). First check on the HTPC which file it has.
  - That write is into the user's own RPCS3 settings (a stock install, not a copy), is never undone and no user doc says so. The wizard says the opposite: "We use your install only to find your firmware and games" ([`wizard.rs`](../crates/server/src/wizard.rs)).
  - The PS3 firmware step and the games scan: what the wizard can find or check by itself.
  - End to end on a clean Mac from the signed dmg (was U.7), and on the HTPC from the MSI.
  - Distribution docs are winget-first (was R.2).

## Carried from the old plan

The old plan file at `bcc1bce0` (its last state is the closing section of [`PLAN_ARCHIVE.md`](../PLAN_ARCHIVE.md)) had 34 open boxes. 2.0's review (`bca81d27`, chotchki's call) archived T, A, 14 and U as shipped and cancelled V and R. What survives:

- **The launcher's exit button is cut off on the 86" 4K TV** (was R.1): the action row at 4K with 6% overscan.
- **The `.app` staple that never shipped** (was U.4.3) and the macOS release docs (was U.8).
- **The Developer ID certificate expires 2027-02-01.** The rotation playbook is in [`docs/dev/release-signing.md`](../docs/dev/release-signing.md); the app-specific password rotates yearly.
- **Re-enable the winget auto-PR** in [`release.yml`](../.github/workflows/release.yml) (was 14.6.4), off since 2026-06-26.
- **Delete the local `.p12` export** (was 14.3.3), a personal chore.
- V.8 (live-validate v1.10.0 on real hardware) is NOT carried: AY replaces the pin v1.10.0 shipped, and AY.7 is that validation on the new one. v1.10.0 stays a prerelease, its tag never deleted.

## Launcher

- **A closed game window can toast an error on the phones every half second** (found at AY.4, 2026-12-22, read from source, never run). The patched window's destructor clears P7's `WINDOW_SET` hook but leaves P2's published handle, so `WINDOW` still names a window while `WINDOW_SET` answers `ERR no_window`. On the Mac in Desktop mode, with the game not embedded, [the launcher](../crates/server/src/ui/mod.rs) sends `WINDOW_SET` at least every 0.5 s for as long as it holds a handle, and [the driver worker](../crates/server/src/state.rs) turns each refusal into an error event. It needs the window to close with the emulator still running. Two ends to fix: the destructor zeroes the handle too, and a refused re-tile gets logged, not toasted.

## Tooling

- **Six e2e servers at once miss the page's waits.** One test at a time (`--test-threads=1`) is what keeps the suite steady: the six `regressions` tests miss their ten-second page wait when run together on a warm tree (2.0's AD.4).
- **A RAM disk for the test step, if the tests ever write enough to pay for it.** 2.0's hook ran its workspace tests with their temp files on a RAM disk; on main it lost both times it was measured (AX.4: 17.8 to 19.6 s plain against 19.9 to 32.7 s wrapped, 11 s of it detaching the disk). The adapted script is at `~/workspace/guacamole-research/ax-port-back/ram-tmpdir.sh`. Measure again only when a suite that writes gigabytes of temp files joins the workspace test.
- **The emulator harness on Windows.** AZ's harness is Mac-only (the isolated home and the launch are Unix code, PINE is TCP on Windows). The HTPC is where the product runs.
- **The research folder exists on one disk.** `~/workspace/guacamole-research/` (101 GiB after the 2026-12-22 cleanups, the written notes 90 MB of it) and `~/workspace/guac-lanes/` are on the Mac and nowhere else. The notes, run notes and playtest records in them are the written-down knowledge of how Giants works. Next step: chotchki names where a second copy lives (an external disk or a private bucket) and the notes and playtest folders get copied there; the caches and logs can stay behind.
- **What still fills the research folder** (2026-12-22, after the build outputs, the per-lane extract clones, the emulator captures and the screenshots went: "I'd delete: Emulator captures, Screenshots. The rest we'll keep for now"): the main extract cache 13 GiB, the emulator's sources and firmware copies about 13 GiB, video and reference frames 12 GiB, logs and run data about 30 GiB, the playtest frames 2 GiB. A run can make any of it again but the playtest frames; which of it goes next is chotchki's word.
