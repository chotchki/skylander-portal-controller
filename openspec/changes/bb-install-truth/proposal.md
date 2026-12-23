# Proposal

## Why

BB changes how the product is set up and what it reports when setup is wrong. Nothing the game does moves.

Setup says one thing and does another in nine places, and the steps there are have to do what they say before any is taken away. That is the first half of chotchki's third priority for 1.x (2026-12-22: "make installation easier"). The nine come from a read of the wizard, the config loader, the launch path and the install docs on 2026-12-23, nothing run, notes under the research folder in `bb-install-research/NOTES.md`:

- **Demo mode on a Mac isn't demo.** START DEMO MODE returns a mock config, and the loader then ignores the saved driver and picks the real emulator whenever the bundle holds one ([`config.rs`](../../../crates/server/src/config.rs)), on that first run too. It goes on to write network settings into the user's RPCS3 config.
- **The Mac wizard asks for a folder the emulator ignores.** RPCS3 on a Mac reads `~/Library/Application Support/rpcs3` and nothing moves it. The wizard asks where the data folder is, describes the Windows layout and guesses by it ([`wizard.rs`](../../../crates/server/src/wizard.rs)). A game listed from the picked folder is booted against the default folder's firmware and saves.
- **Nothing checks for PS3 firmware**, in setup or before a launch, and neither the README nor the wizard tells a user to install it. A launch without it ends in an emulator dialog or a 180 s wait, and the phone says "Launch failed: HTTP 500" because it drops the server's message ([`api.rs`](../../../phone/src/api.rs)).
- **`--reconfigure` is destructive.** It fills the form from guesses, not from the config, and writes a new pairing key, the default port and 2x off. Every paired phone stops working. [`docs/setup.md`](../../../docs/setup.md) calls it non-destructive.
- **The server recreates a config folder that has moved**, holding only the three network keys, and the phone then says no games were found.
- **The wizard says "We use your install only to find your firmware and games"** while the server writes three settings into that install at every start and never undoes it.
- **A failed setup can exit without a word.** The wizard runs before logging starts, and the Windows release build has no console.
- **A failed launch may leave the emulator running on a Mac.** The Unix process handle doesn't kill its child when it is dropped ([`process_unix.rs`](../../../crates/rpcs3-control/src/process_unix.rs)). Read, not shown.
- **The wizard's own code is first compiled on a release tag.** It sits behind the release feature set, which the push hook, the lanes' gate and CI's push jobs never build.

The docs are behind the product as well: the README says the Mac build is source only (signed dmgs have shipped since v1.9.19) and its first install step is winget, whose automatic submission has been off since 2026-06-26.

## What Changes

- **The release feature set is type-checked** by the push hook, the lanes' gate and CI, so a wizard that doesn't compile is found before a tag.
- **Demo mode sticks** on a Mac and writes nothing into RPCS3's folder.
- **The Mac wizard asks for no folder.** It shows what it found in the one folder the emulator uses: the games it recognises and the firmware version.
- **Firmware is looked for** in setup and before a launch. A launch without it is refused at once with a sentence the phone shows, and the phone shows the server's reason for any refused launch.
- **`--reconfigure` starts from the existing config** and keeps the pairing key, the port and the render setting.
- **A missing RPCS3 folder is reported**, on the TV and the phone, and is not recreated.
- **Setup says what it writes** into the user's RPCS3 config and why, in the wizard and the README.
- **A setup failure is shown** in a window and written to a log.
- **The emulator is stopped when its handle goes**, on a Mac as on Windows.
- **The install docs describe the product as it ships**, both systems, firmware and games steps included.

Not in this change: fewer steps. A data folder of the app's own, firmware installed from a file the user picks and games found by scanning a folder are the next change, and they turn on a decision of chotchki's (the [backlog](../../backlog.md) has the sketch). The Windows half of the network-keys bug is AY.83 and the Mac bundle's library paths are AY.92, both found the same day.

## Capabilities

### New Capabilities

- `first-launch-setup`: what setup asks, what it checks, what it writes outside the app's own folder and what a user is told when it fails.

### Modified Capabilities

None. `openspec/specs/` holds only what BA adds.

## Impact

- **Code:** [`wizard.rs`](../../../crates/server/src/wizard.rs), [`config.rs`](../../../crates/server/src/config.rs), [`main.rs`](../../../crates/server/src/main.rs), [`rpcs3_config.rs`](../../../crates/server/src/rpcs3_config.rs), the launch route in [`http.rs`](../../../crates/server/src/http.rs), [`process_unix.rs`](../../../crates/rpcs3-control/src/process_unix.rs), [`api.rs`](../../../phone/src/api.rs) and the game picker on the phone, [`.githooks/pre-push`](../../../.githooks/pre-push), [`gate.sh`](../../../tools/lanes/gate.sh), [`ci.yml`](../../../.github/workflows/ci.yml).
- **Owning docs:** [CLAUDE.md](../../../CLAUDE.md) "Data & paths", "Distribution" and "macOS support" own the install model, the [README](../../../README.md) and [`docs/setup.md`](../../../docs/setup.md) are what a user reads, [`docs/dev/ci.md`](../../../docs/dev/ci.md) owns the hook and the lanes.
- **Release reach:** ships in the next `v*` tag after it lands (the Windows zip and MSI, the macOS dmg and tarball). An existing install keeps its config. The one behaviour an existing user can notice is a launch refused with "PS3 firmware isn't installed" where it used to hang, and `--reconfigure` keeping their phones paired.
- **The disc:** none read.
- **Stands on:** nothing. No box needs the emulator to run except BB.8's live check on a Mac, which waits on a Mac build that boots (AY.90).
