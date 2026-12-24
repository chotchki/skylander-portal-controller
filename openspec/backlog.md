# Backlog

Unphased work on the 1.x line. Promoting a line means proposing a change and deleting the line. The order is chotchki's (2026-12-22): figures without dumps, the better on-disc textures, easier installation. Every line keeps the invariant in [`config.yaml`](config.yaml): the game's own code runs in RPCS3 and makes every gameplay and rendering decision.

## The three priorities

- **The figure library without the wiki** (the second half of "remove the figure dumping usage"; the first half, a figure's file made without a dump and the list taken from a committed catalogue, is [BA](changes/ba-figures-without-dumps/proposal.md), proposed 2026-12-23). On main the images come from the wiki scrape under [`data/images`](../data/images), and [`data/figures.json`](../data/figures.json) is read by nothing at runtime.
  - Names can come from the emulator's own table, `list_skylanders` in [`skylander_dialog.cpp`](../vendor/rpcs3/rpcs3/rpcs3qt/skylander_dialog.cpp) (GPL, as this repo already is): 472 entries, a name each and nothing else.
  - Giants and Spyro's Adventure figures: the Giants disc through AX's `disc-reader`. 123 figures (54 and 69), each with its element, category, name in 12 languages and a 256x256 portrait.
  - The gap: no reader exists for the other five discs. Trap Team is a later archive and object version, Swap Force, SuperChargers and Imaginators are big-endian archives, Spyro's Adventure on PS3 is another format entirely. Until a disc has a reader its figures keep the committed wiki images, so "no wiki data" arrives a disc at a time, and the wiki scrape tool goes only with the last one.
  - Ids: the disc keeps bit 10 of a figure's variant word and the product masks it (`0x0BFF`), so 12 ids differ. 2.0's migration `20261018000003_disc_roster_ids.sql` lists them.
    - 2026-12-23, counted from source and the 2.0 roster notes, not run: more than those 12 differ. That migration covered a catalogue with no Series 2 or LightCore rows, and the disc names a Series 2 figure `-0800` and a LightCore `-0200` where a pack file's id is `-0801` and `-0206`. A disc-id scheme needs a mapping by kind for both, not a list of pairs.
  - The known-dump table holds one hash, the Mac's Giants dump. The HTPC's may hash differently, so the gate becomes the title id and version with the hash advisory.

- **The better on-disc textures** ("add support for the better on disc textures"). chotchki's own read, 2026-12-22: "I strongly suspect the better graphics stem from having full control of the entire stack and not having to deal with the emulation layers. We'll have to see what can be done."
  - What is known: Giants' textures are mostly 128 to 512 px with full mip chains (13,275 unique paths, 2.0's design doc), so the disc holds no hidden high-resolution set. What 2.0 showed was those textures at mip 0, filtered and lit by a renderer of its own.
  - First a measurement, with AZ's harness and nothing else: per scene, which mip the game uploads against the disc's mip 0 (a frame capture beside `disc-formats`' texture decoder), and what the emulator's own settings already buy (resolution scale, anisotropic override, the 2x surface pass of Phase S).
  - A change gets proposed only if the measurement shows something the emulator can be given or told. A renderer of our own is outside the invariant.

- **Easier installation** ("make installation easier"). The first half, setup doing what it says and the docs saying the same, is [BB](changes/bb-install-truth/proposal.md), whose own open boxes are in its task list. What is left is fewer steps, and it turns on a decision of chotchki's.
  - Counted 2026-12-23, a new Windows user does nine things: installs RPCS3, downloads the PS3 firmware and installs it there, dumps each disc, boots each game once so RPCS3 lists it, finds figure files ([BA](changes/ba-figures-without-dumps/proposal.md) takes this one away, one kind at a time, and none is switched on yet), installs the app, runs the wizard, adds it to Steam and sets the artwork. BB wrote those steps into the [README](../README.md) and took none away. The emulator is bundled, so the user's own RPCS3 is needed only as the place its data lives.
  - The sketch, read from the emulator's source at `717274790b` and never run: the app keeps the emulator's data in a folder of its own, so no RPCS3 install is needed and the app writes into nobody's settings. Firmware goes in from the update file the user downloads and picks (`--headless --installfw` installs with no dialog and seems to exit 0 on a failure too, so the check is the version file). A game is found by scanning a folder the user names for each disc's `PARAM.SFO` title id, and the app writes `games.yml` itself (a flat map of serial to folder). The emulator's first-run welcome dialog has no `--no-gui` guard, so a fresh folder needs it switched off in the GUI settings file first.
  - The decision: that reverses PLAN 16.9.0b ("point the wizard at your existing RPCS3 install") for new installs. An install that already points at one would keep it.
  - On Windows the folder is `RPCS3_CONFIG_DIR`, which the launch already passes. macOS RPCS3 ignores `RPCS3_CONFIG_DIR` (Windows-only upstream), so the bundled emulator is location-locked to `~/Library/Application Support/rpcs3`. A P-series patch honours it (was U.10), or the launch gives the emulator a `HOME` of its own as the dev harness does. A `portable` folder beside the executable also wins on every system, but inside a signed app it breaks the seal.
  - A wizard a controller alone can finish: today it needs a mouse and a keyboard, before the server is up, so the phone can't help either.
  - A Steam shortcut and its artwork written by the app (not looked at).
  - End to end on a clean Mac from the signed dmg (was U.7), and on the HTPC from the MSI.

## Carried from the old plan

The old plan file at `bcc1bce0` (its last state is the closing section of [`PLAN_ARCHIVE.md`](../PLAN_ARCHIVE.md)) had 34 open boxes. 2.0's review (`bca81d27`, chotchki's call) archived T, A, 14 and U as shipped and cancelled V and R. What survives:

- **The launcher's exit button is cut off on the 86" 4K TV** (was R.1): the action row at 4K with 6% overscan.
- **The `.app` staple that never shipped** (was U.4.3) and the macOS release docs (was U.8).
- **The Developer ID certificate expires 2027-02-01.** The rotation playbook is in [`docs/dev/release-signing.md`](../docs/dev/release-signing.md); the app-specific password rotates yearly.
- **Re-enable the winget auto-PR** in [`release.yml`](../.github/workflows/release.yml) (was 14.6.4), off since 2026-06-26.
- **Delete the local `.p12` export** (was 14.3.3), a personal chore.
- V.8 (live-validate v1.10.0 on real hardware) is NOT carried: AY replaces the pin v1.10.0 shipped, and AY.7 is that validation on the new one. v1.10.0 stays a prerelease, its tag never deleted.

## Phone

- **Take the old-key trade out of the page a release after cookie pairing ships** (BC). The page looks once for a key an earlier version stored and trades it for the cookie ([`pairing.rs`](../phone/src/pairing.rs)); after a release every phone in use has done that or has a home-screen start address that pairs it.
- **A certificate of its own for an owner with a domain** (BC's non-goal). A certificate a phone trusts needs a public name; an owner who has one could be handed one by hand. Not looked at.

## Launcher

- **The emulator inherits the launcher's stdin** (was AZ.100, found at AZ.91, 2026-12-22). `UnixRpcsProcess::spawn` in [`process_unix.rs`](../crates/rpcs3-control/src/process_unix.rs) and the Windows launches in [`process.rs`](../crates/rpcs3-control/src/process.rs) set none; the dev harness's `launch_spec` gives a null one. No case found where it hurts: at pin `717274790b` RPCS3 reads stdin only under `--decrypt` (no launch passes it) and Finder and the Dock hand `/dev/null`. Unknown: what Steam hands the launcher (it wasn't running to look), on either OS. Promote when a launch path hands the launcher a stdin something else holds, or a pin bump reads stdin in a no-GUI boot; the test is a stand-in that reports what its stdin held.

- **A closed game window can toast an error on the phones every half second** (found at AY.4, 2026-12-22, read from source, never run). The patched window's destructor clears P7's `WINDOW_SET` hook but leaves P2's published handle, so `WINDOW` still names a window while `WINDOW_SET` answers `ERR no_window`. On the Mac in Desktop mode, with the game not embedded, [the launcher](../crates/server/src/ui/mod.rs) sends `WINDOW_SET` at least every 0.5 s for as long as it holds a handle, and [the driver worker](../crates/server/src/state.rs) turns each refusal into an error event. It needs the window to close with the emulator still running. Two ends to fix: the destructor zeroes the handle too, and a refused re-tile gets logged, not toasted.

## Tooling

- **Six e2e servers at once miss the page's waits.** One test at a time (`--test-threads=1`) is what keeps the suite steady: the six `regressions` tests miss their ten-second page wait when run together on a warm tree (2.0's AD.4).
- **A RAM disk for the test step, if the tests ever write enough to pay for it.** 2.0's hook ran its workspace tests with their temp files on a RAM disk; on main it lost both times it was measured (AX.4: 17.8 to 19.6 s plain against 19.9 to 32.7 s wrapped, 11 s of it detaching the disk). The adapted script is at `~/workspace/guacamole-research/ax-port-back/ram-tmpdir.sh`. Measure again only when a suite that writes gigabytes of temp files joins the workspace test.
- **The emulator harness on Windows.** AZ's harness is Mac-only (the isolated home and the launch are Unix code, PINE is TCP on Windows). The HTPC is where the product runs.
- **The research folder exists on one disk.** `~/workspace/guacamole-research/` (101 GiB after the 2026-12-22 cleanups, the written notes 90 MB of it) and `~/workspace/guac-lanes/` are on the Mac and nowhere else. The notes, run notes and playtest records in them are the written-down knowledge of how Giants works. Next step: chotchki names where a second copy lives (an external disk or a private bucket) and the notes and playtest folders get copied there; the caches and logs can stay behind.
- **What still fills the research folder** (2026-12-22, after the build outputs, the per-lane extract clones, the emulator captures and the screenshots went: "I'd delete: Emulator captures, Screenshots. The rest we'll keep for now"): the main extract cache 13 GiB, the emulator's sources and firmware copies about 13 GiB, video and reference frames 12 GiB, logs and run data about 30 GiB, the playtest frames 2 GiB. A run can make any of it again but the playtest frames; which of it goes next is chotchki's word.
