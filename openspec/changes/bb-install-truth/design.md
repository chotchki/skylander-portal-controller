# Design

## Context

Setup is a fullscreen egui wizard that runs inside the config loader, before logging and before the server binds ([`main.rs`](../../../crates/server/src/main.rs), [`config.rs`](../../../crates/server/src/config.rs)). It exists only in builds without the `dev-tools` feature, so no test, hook or CI push job compiles its screens. It saves `config.json` in the app's own folder. The loader then recomputes the driver and the emulator's path at every launch and keeps the saved RPCS3 folder.

What the emulator does with that folder, read from its source at the pin (`Utilities/File.cpp`, `Emu/System.cpp`, `rpcs3.cpp`):

- A `portable` folder beside the executable wins on every system. Otherwise Windows honours `RPCS3_CONFIG_DIR` and keeps `config.yml` and `games.yml` under `config\`, and a Mac uses `~/Library/Application Support/rpcs3` with both files at its root and no way to move it but `HOME`.
- Firmware is installed when `dev_flash/sys/external/liblv2.sprx` exists (the boot path's own test), and `dev_flash/vsh/etc/version.txt` holds its version.
- A boot without firmware under `--no-gui` raises a fatal-error dialog and the process waits on it.

## Goals / Non-Goals

**Goals:**

- Every sentence setup shows is true on the system it is shown on.
- Whatever is missing (firmware, a game, the RPCS3 folder) is named to the person who can fix it, on the screen they are looking at.
- Setup's own code is compiled by the same checks as the rest.

**Non-Goals:**

- Fewer steps. No firmware install, no game scan, no data folder of the app's own (the next change).
- A wizard a controller alone can finish, or setup from the phone. Setup still wants a keyboard and a mouse once.
- Signing, the dmg's layout and the minimum macOS. They need a signed release run to prove and a choice of chotchki's (BB.11 records them).

## Decisions

1. **Type-check the release feature set, don't build it.** `cargo check` with the release features, in the dev profile, compiles the wizard's screens and the release loader in the push hook, the lanes' gate and CI's Windows job. A full release build is several times the cost and finds nothing more for this purpose. Where logic can live outside the feature gate it moves out (as `wizard_needed` already has), so unit tests reach it.

2. **Demo is a saved choice, and it outranks the bundle.** The loader's rule on a Mac becomes: demo if the config says demo, else the bundled emulator if there is one, else demo. The rule that an old mock-only config moves to the real emulator stays for configs written before the bundle existed, told apart by a marker the wizard writes from now on. The network-keys write follows the driver that results, so demo writes nothing.

3. **On a Mac the wizard reports the folder instead of asking for it.** One folder is possible, so a path field is a way to be wrong. The page shows that folder, the games recognised in it and the firmware version, each as found or missing with what to do. The saved config keeps the field for Windows; a Mac's loader doesn't read a folder saved there (BB.40).

4. **Firmware is a check in two places.** Setup shows it. The launch route tests it before starting the emulator and answers with a reason, because a boot without firmware ends in a dialog nobody at the TV can dismiss. The check is two file tests under the config folder, the same file the emulator's own boot tests.

5. **The phone shows the server's reason.** A refused launch carries a short sentence written for a person, and the phone shows that in place of the status code. AX.120's wording for two phones starting a game at once uses the same path.

6. **`--reconfigure` edits.** The form starts from the saved config. The pairing key, the port and the render setting are not on the form, so they pass through untouched. A wizard run with no config still makes a new key.

7. **The server never creates the RPCS3 folder.** It writes its three keys only into a folder that exists. A missing folder becomes a state of its own that the TV names and the phone's game picker repeats, in place of an empty games list.

8. **A setup failure opens a window.** Logging starts before the config loads, to a file in the app's folder. A load error or a cancelled wizard shows a small window with the error and the log's path before the process exits.

## Risks / Trade-offs

- [The firmware test refuses a launch that would have worked, if a user's firmware lives somewhere else by RPCS3's own virtual-filesystem setting] → the check reads that setting first. If the setting can't be read, the launch goes ahead and the check only logs.
- [The demo marker misreads an old config] → BB.2 tests each kind of config that has shipped: mock-only from before the bundle, real and demo chosen in the wizard.
- [The Mac wizard page still describes a folder the emulator at a later pin stops using] → the folder comes from one function that the launch uses too, with the emulator's source lines cited beside it and a line in the patches' rebase procedure.
- [Killing the emulator when its handle drops takes a game down where today it survives a server panic] → that is what Windows already does through its job object. BB.8 says so in the doc.

## Migration Plan

None. Saved configs load as before, with one exception (BB.40): on a Mac a real emulator runs on its one data folder whatever `config_dir` was saved, the file left as it is, and one log line names both when they differ. A Mac config from an old demo run loads as the real emulator exactly as it does today, and choosing demo again in `--reconfigure` now sticks.

## Open Questions

1. For chotchki: the wording of the sentence that says what the app writes into his users' RPCS3 config (BB.9 drafts it).
2. For chotchki: the minimum macOS the app declares, 15.0 to match the emulator it bundles or older with the libraries rebuilt (BB.11).
3. Whether a controller-only setup is wanted at all once the next change takes the typing out of it.
