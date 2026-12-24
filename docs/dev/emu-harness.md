# The emulator harness

Dev-only tooling that lets a test start the patched emulator hidden, in a HOME of its own, hold it at a frame, press pad buttons on exact frames, place a figure with the product's own `LOAD`, take a screenshot, read memory while paused and compare pictures. It exists so a change to what the product puts INTO the emulator can be checked without a person at the TV. Mac only (the Rust side is Unix code and an empty crate on Windows). OpenSpec `az-emulator-test-harness`; this doc owns it.

**NOTHING here has met a real emulator yet (2026-12-22).** Every test so far ran against fakes and stand-ins, and the harness builds have run `--version` and nothing else. The live tests (AZ.8) and the first product test (AZ.9) are open and [wait for chotchki's word](../../openspec/changes/az-emulator-test-harness/tasks.md). Read every "does" below as what the code and the patches say.

## What it is not

The invariant in [`openspec/config.yaml`](../../openspec/config.yaml) binds it: the game's own code, running in RPCS3, makes every gameplay and rendering decision.

- Ships to nobody. Release CI never applies the patches and no product binary links the crate.
- No reader or decoder of a game's memory structures in the tree. PINE is read-only (the client has no write op) and answers only while paused. What a research question reads lives with that research, outside the repo.
- No game-specific fixture and no game bytes.

## The pieces

| Piece | Where | What it is |
|---|---|---|
| Patch series | [`rpcs3-patches/harness/`](../../rpcs3-patches/harness/) | H1 (capture and control verbs), H2 (frame-locked pads), H3 (no dialogs), on top of the product's series (P1-P11) |
| Gate | `SKYLANDER_HARNESS=1` | in the emulator's environment. Without it every H1/H2 verb answers `ERR unknown_cmd` and H3's branches are upstream's code |
| Build | [`build.sh`](../../rpcs3-patches/harness/build.sh) | a second emulator binary, built in a clone outside the repo |
| Crate | [`tools/emu-harness/`](../../tools/emu-harness/) | `skylander-emu-harness`: codec, client, pad and session scripts, PINE, FLIP, the launch, the fakes |
| CLI | [`cli.rs`](../../tools/emu-harness/src/cli.rs) | the `emu-harness` binary |
| Home | [`home.rs`](../../tools/emu-harness/src/home.rs) | the isolated HOME the emulator runs in |
| Launch type | [`LaunchSpec`](../../crates/rpcs3-control/src/lib.rs) | exe, args, socket and environment of one boot ([`process_unix.rs`](../../crates/rpcs3-control/src/process_unix.rs)) |

`boot` spawns the binary with `--no-gui` and the dump's `EBOOT.BIN` (or `--savestate <a copy>`), with `HOME` and `TMPDIR` its own, the gate set, `SKYLANDER_BORDERLESS=1` (P8, so no game window shows), and `SKYLANDER_SURFACE_2X`, `RPCS3_CONFIG_DIR`, the two `XDG_*_HOME` keys and `XDG_SESSION_TYPE` removed. The verbs go over P1's AF_UNIX socket in the run's own dir. PINE's socket (`rpcs3.sock`) sits beside it.

## A first run

Commands run from the repo root. Every path the harness writes has to be outside every git work tree.

**1. A harness emulator.** Use a build that exists or make one. The one on record as of 2026-12-23 is AY.90's, `~/workspace/guacamole-research/ay-94-carry-fix/harness/rpcs3.app` (check it first: [which binary is current](#which-binary-is-current)), and step 2's `HARNESS_EXE` is its `Contents/MacOS/rpcs3`. To build one instead:

```bash
HARNESS_EXE=$HOME/emu-harness/install/rpcs3.app/Contents/MacOS/rpcs3 \
  rpcs3-patches/harness/build.sh $HOME/emu-harness/rpcs3
```

The argument is the clone (made when missing). Refused before anything is made: a clone path in a work tree of this repo, an install target in ANY git work tree, a bundle at `HARNESS_EXE` that this script didn't install, a clone that is dirty or holds anything but the pin or the pin plus both series. `HARNESS_EXE` comes from the environment only here: the script doesn't read `.env.dev`. [`build-mac.sh`](../../.ci-local/build-mac.sh)'s keys pass through (`RPCS3_BUILD_JOBS`, `CCACHE_DIR`). The script leaves Homebrew as it is (`RPCS3_NO_SYSTEM_CHANGES=1`), so a machine missing the formulae needs `RPCS3_NO_SYSTEM_CHANGES=0`, which INSTALLS AND RELINKS Homebrew packages.

**2. The keys**, in `.env.dev` at the root of the checkout the CLI is built from:

```
HARNESS_EXE=/Users/you/emu-harness/install/rpcs3.app/Contents/MacOS/rpcs3
HARNESS_HOME=/Users/you/emu-harness/home
HARNESS_OUT_DIR=/Users/you/emu-harness/out
```

Full paths: the file is read as text, so `~` and `$HOME` are not expanded. [Keys](#keys) has the rest.

**3. Build the CLI and the home.**

```bash
cargo build -p skylander-emu-harness
target/debug/emu-harness home init --dump <dir>
```

`<dir>` is the folder holding `PS3_GAME`, only read. The PS3 firmware (`dev_flash`) is copied from your real RPCS3 config folder, only read (`--from <dir>` takes it from another). It prints `home ready: <home> (<title id> from <dump>)`.

**4. Boot**, in a shell of its own:

```bash
target/debug/emu-harness boot
```

It prints the [identity line](#which-binary-is-current) then `booted pid <n>; output in <dir>; close stdin (Ctrl-D) or Ctrl-C to end` and holds. The wait for the socket caps at 900 s and gives up after 180 s with no growth in `RPCS3.log` (`--ready-secs`, `--stall-secs`). A fresh home compiles the game's modules before the socket opens.

**5. A screenshot**, from a second shell with the same home:

```bash
target/debug/emu-harness screenshot
```

It prints `<path> flip=<n>`. The socket opens before the renderer, so `emulator refused SCREENSHOT: no_renderer` right after a boot means try again.

**6. Aim a pause.** `pause-at` and `pad-load` take a flip AHEAD of the counter, and `state` reads it:

```bash
target/debug/emu-harness state
```

It prints `status=<s> frames=<n> progr=<done>/<total> seg=<done>/<total>`, the product's `STATE`. A running game's counter moves on between your two commands, so aim well past `<n>`; paused, it holds. `frames=0` right after a boot means no renderer yet, and `pause-at` answers `no_renderer` until there is one.

**7. End.** Ctrl-D (or Ctrl-C) in the first shell. It prints `ended (Graceful); the real RPCS3 folders: <n> entries, unchanged`. The session's dir under `HARNESS_OUT_DIR` (`<title id>-<time>-<pid>-<n>/`) holds `identity.txt`, the shot, `RPCS3.log` and `real-folders.txt`.

## Verbs

One line a request on P1's socket, one line back: `OK…` or `ERR <reason>`. `<flip>` is the display engine's counter, the one `STATE` reports as `frames=`. All eight below are behind the gate (a build without the series answers them the same way, `ERR unknown_cmd`). The codec is [`verbs.rs`](../../tools/emu-harness/src/verbs.rs), the C++ the patches.

| Request | Does | `ERR` reasons |
|---|---|---|
| `PAUSE_AT <flip>` | pauses on that flip (1 to 19 digits, not 0). A target the counter jumps over is dropped | `bad_flip`, `no_renderer`, `past` |
| `RESUME` | resumes, `OK` once it ran | `not_paused` |
| `SCREENSHOT` | writes a PNG under the home's `screenshots/`, `OK flip=<n>`. Paused, it re-presents the named frame | `busy`, `no_renderer`, `timeout` (no present in 5 s) |
| `SAVESTATE` | asks for a savestate: stop, write under `savestates/`, boot it again. `OK` means ASKED | `not_running` |
| `RSXCAP` | arms an RSX capture: written under `captures/`, then a pause | `busy`, `no_renderer` |
| `PAD <port> <flip> <d1> <d2> <lx> <ly> <rx> <ry>` | port 0 or 1 reads this from `<flip>` until the port's next entry. `d1`/`d2` hex to `ff` (no PS button), axes 0-255, 65,536 entries a port | `bad_args`, `bad_port`, `bad_flip`, `bad_button`, `bad_axis`, `no_renderer`, `past`, `full` |
| `PAD_CLEAR` | drops both schedules, the host's input again | `bad_args` |
| `PAD_STATE <port> [<flip>]` | what the guest read: its last read, or `<flip>`'s first. `OK flip= reads= differ= d1= d2= lx= ly= rx= ry=` (4,096 flips kept) | `bad_args`, `bad_port`, `bad_flip`, `no_read` |

The harness also uses the product's `STATE`, `LOAD`, `CLEAR` and P5's `RECONNECT` on the same socket (not gated). H3 adds no verb.

## CLI commands

`emu-harness [--home <dir>] <command>`, the home from `HARNESS_HOME` otherwise. Any unknown command or flag prints the usage.

| Command | Does | Refuses |
|---|---|---|
| `home init --dump <dir> [--from <rpcs3 config dir>] [--gdb-port <n>]` | builds or refreshes the home (`dev_flash` copied once, config rewritten) | a home in a work tree, overlapping the real folders, the dump or the firmware source, or non-empty without the marker; links in it; no `dev_flash`; no usable title id; a running session or emulator |
| `boot [--savestate <file>] [--ready-secs <n>] [--stall-secs <n>] [--hash-contents] [--gate-off]` | boots and holds until stdin closes or Ctrl-C, then checks the real folders. A state comes up paused (`resume` starts it). `--gate-off` leaves `SKYLANDER_HARNESS` unset: every H1/H2 verb is refused and H3 is OFF, so a fatal error opens a DIALOG on the desktop | the [preflight](#what-a-boot-refuses) |
| `run <script.ron> [--ready-secs <n>] [--stall-secs <n>] [--hash-contents]` | loads and checks the script, boots, plays it, ends | `--gate-off` (the script's waits, pads and shots would be refused, and a fatal error's dialog would open on an unattended run: use `boot --gate-off`); a script that doesn't load (file and line); the preflight; a failing step ends the session and is reported as `step <n> failed` |
| `state` | the product's `STATE`, gate on or off: `status=<s> frames=<n> progr=<done>/<total> seg=<done>/<total>`. `frames` is the flip `pause-at` and `pad-load` aim ahead of | no session |
| `pause-at <flip>` | `PAUSE_AT` (then `RESUME` when it was paused), waits for the pause: `paused: frames=<n>` | no session; the verb's `ERR`s; `PAUSE_AT <n> went by without a pause on it` |
| `resume` | `RESUME` | no session; `not_paused` |
| `screenshot` | `SCREENSHOT`, waits for the whole PNG, copies it into the session's dir | no session; the verb's `ERR`s; `no new Screenshot under …` after 120 s |
| `savestate` | `SAVESTATE`, waits for the file and the reboot's pause, sends `RECONNECT` | no session; `not_running`; `RPCS3 turned the savestate down at frame <n>, the run left as it was: …`; `the state is written (…), but its reboot failed` |
| `pad-load <script.ron> <frame>` | `PAD_CLEAR`, then the script with offset 0 on `<frame>` (paused, `<frame>` ahead of the counter). Never appends | no session; a script that doesn't load (`<file>: line <n>: …`); an offset past 19 digits (nothing sent); a refusal part way (both ports cleared again) |
| `pad-clear` | `PAD_CLEAR` | no session |
| `pad-state <port> [<frame>]` | `PAD_STATE` | no session; the verb's `ERR`s |
| `read <addr> <len>` | hex dump of guest memory over PINE (`0x` hex or decimal, 1 to 65536 bytes) | no session; not paused; an unmapped address |
| `compare <reference> <other> [--bound <f> \| --exact] [--mask <x,y,w,h>]...` | prints the FLIP mean (0 to 1); `--bound` fails over it; `--exact` counts differing pixels and fails on any. No session needed | a picture in a work tree; sizes that differ; a mask that is empty or off the picture; `--exact` with `--bound` |

"No session" reads `no session is running in <home> (start one with `emu-harness boot`)`. No command sends `RSXCAP`.

### What a boot refuses

In the order met: a folder `home init` didn't build (`isn't a harness home`); no real RPCS3 config folder (`the real-folder check would be of nothing`); a binary that is missing, not executable or has a `portable/` dir beside it; a home that fails its isolation checks again (links, `vfs.yml`, a config RPCS3 would apply over the harness's); a second session on the home (`is in use by pid …: one emulator a home`); an RPCS3 already running from it; an output root in a work tree, the real folders or the dump; a binary without P8 (`it would open its game window on the desktop`) or without H3 (`a fatal error would open a dialog on the desktop`); a listener on the home's GDB port or on 2345 (`another RPCS3 is running`); no `EBOOT.BIN`; a `TMPDIR` too long for the sockets (`use a shorter TMPDIR`) or overlapping the home; a binary whose `--version` fails.

## Pad scripts

RON ([`pad.rs`](../../tools/emu-harness/src/pad.rs)). From a frame offset on, what port 0, port 1 or both hold; a port holds it until its next step.

```ron
(
    steps: [
        (at: 0, pads: {0: (left: (x: 128, y: 0)), 1: ()}),
        (at: 60, pads: {0: (buttons: [South], left: (x: 128, y: 0))}),
        (at: 64, pads: {0: ()}),
    ],
)
```

- Buttons go by position: `South East North West` (face), `LeftTrigger RightTrigger` (L1, R1), `LeftTrigger2 RightTrigger2` (L2, R2), `Select Start`, `LeftThumb RightThumb` (L3, R3), `DPadUp DPadDown DPadLeft DPadRight`. A printed name (`Cross`) and the PS button are refused.
- Sticks are a DualShock 3's bytes: 128 centred, x 0 full left, y 0 full up. `()` is a pad at rest.
- Before a port's first step it reads the host's input, so a script that owns a port sets it at 0.
- A refusal names the line (a comma or bracket missing at a line's end is refused on the next token's line).
- A load starts with `PAD_CLEAR`, which takes the paused flip's entry too: a second script loaded at a pause lets go there of what the first held.

No committed script walks a real game's menus.

## Session scripts

What `run` plays ([`script.rs`](../../tools/emu-harness/src/script.rs), [`runner.rs`](../../tools/emu-harness/src/runner.rs)). This one uses the pad script above as `pads.ron`:

```ron
(
    steps: [
        Boot(),
        WaitFrame(frame: 600),
        Pads(script: "pads.ron"),
        Load(figure: "figure.sky"),
        WaitFrame(frame: 900),
        Screenshot(name: "placed"),
        Compare(shot: "placed", reference: "refs/placed.png", bound: 0.02,
            masks: [(x: 0, y: 0, w: 64, h: 16)]),
        Clear(slot: 0),
    ],
)
```

| Step | Does | Checked at load |
|---|---|---|
| `Boot()`, `Boot(savestate: "<file>")` | the first step, once. A state comes up paused and gets `RECONNECT` | the file exists |
| `WaitFrame(frame: n)` | runs to flip `n` and pauses there | `n` isn't 0 |
| `Pads(script: "<file>")` | loads at the pause with offset 0 on the next frame, runs to the frame after its last step | a pause before it; the pad script parses; the script before it ended at rest |
| `Load(figure: "<file>")` | `LOAD`s a COPY into slot 0 (always slot 0) | the file exists |
| `Clear(slot: n)` | `CLEAR` | `n` is 0 to 7 |
| `Screenshot(name: "<n>")` | a shot, kept as `<n>.png` in the session's dir | letters, digits, `-`, `_`; no two alike, case aside |
| `Compare(shot: "<n>", reference: "<png>", bound: b, masks: [...])` | FLIP of the shot against the reference, fails over `b` | a shot by that name earlier; `b` 0 to 1; the reference exists, outside every work tree |

Paths are relative to the script's folder, and everything above is checked before anything boots. So a `Compare` can't be written until its reference exists: run once without it, look at the shot, copy it out as the reference.

## The home, and why it exists

chotchki's real RPCS3 folders (`~/Library/Application Support/rpcs3`, `~/Library/Caches/rpcs3`) are READ-ONLY to the harness. RPCS3 on the Mac keeps everything under `$HOME`, so a `HOME` of its own keeps every write away from them (a savestate load wipes hdd0 and hdd1, too).

- `home init` makes: a marker (`.emu-harness-home`), a copy of `dev_flash`, empty `dev_hdd0` and `dev_hdd1`, and the config. The config is rewritten before EVERY boot, so a hand edit doesn't last: null audio, never fullscreen, `Start Paused` savestates, PINE on, the GDB stub on 2346, pads 0 and 1 on the keyboard handler, no welcome dialog or update check ([`template.rs`](../../tools/emu-harness/src/template.rs)).
- The check: before the spawn, `boot` lists every entry under the two real folders, and the dump when it sits outside them, with size and mtime (`--hash-contents` adds SHA-256, over tens of GiB). Links are followed. It compares at the session's end and after a failed boot, and no flag skips it.
- **A failure** (`the real RPCS3 folders (or the dump) changed during the session:`, then `added`/`removed`/`changed` lines) means something under them moved while the session ran. The harness can't tell who: your own RPCS3 or the installed controller running meanwhile fails it too. Read the names before blaming the run, and don't run either beside a session.
- LIMIT: a harness process killed with SIGKILL has its emulator stopped by a watchdog, and NOTHING compares that run.

## When the harness dies

A session that ends or is dropped stops its emulator itself. An interrupt or a kill runs no destructor, so a watchdog process ([`session.rs`](../../tools/emu-harness/src/session.rs)) sees the harness's pipe close and sends the emulator's process group SIGTERM, then SIGKILL after 10 s BY THE CLOCK (10 to 11 s after the death, plus one poll; a Mac that sleeps meanwhile sends it on waking). It counted a hundred 0.1 s polls until 2026-12-23, and each poll starts a program: at macOS's background priority the "10 s" ran 18 to 35 s (openspec AY.104). A watchdog that can't read when the emulator started refuses to arm and the boot fails, since it would leave that emulator running. Not covered: a process that leaves the group, and a harness killed in the instant between spawning the emulator and handing the watchdog its pid (openspec AZ.113).

## Keys

The process environment first (a variable set to nothing counts as unset and still wins over the file), then `.env.dev` in the checkout the CLI was built from ([`env.rs`](../../tools/emu-harness/src/env.rs), [`.env.dev.example`](../../.env.dev.example)). The last uncommented line wins and surrounding double quotes are dropped.

| Key | Holds | Read by |
|---|---|---|
| `HARNESS_EXE` | the harness emulator's binary (`…/<bundle>.app/Contents/MacOS/rpcs3`) | `boot`, `run`, [`build.sh`](../../rpcs3-patches/harness/build.sh) (environment only) |
| `HARNESS_HOME` | the isolated HOME | every command that needs a home |
| `HARNESS_OUT_DIR` | where each session's output dir is made | `boot`, `run` |
| `HARNESS_SAVESTATE` | a state the live tests boot from | NOTHING yet (AZ.8) |
| `HARNESS_FIGURE` | a `.sky` the live tests place, only read | NOTHING yet (AZ.9) |

## Which binary is current

`boot` and `run` print an identity line, also saved as `identity.txt`:

```
harness sha256=<hex> version="<--version>" series=p1,p8,harness,h3 base=<upstream pin> series-commit="<repo commit>"
```

`series` comes from strings in the binary, `base` and `series-commit` from `harness-build.txt` beside the `.app`. The line ends `(no harness-build.txt beside the binary)` or `(the binary doesn't match its harness-build.txt)` when the record is missing or stale. A binary is current when its record's `upstream pin` is the `vendor/rpcs3` gitlink (`git ls-tree HEAD vendor/rpcs3`) and its patch hashes are what `shasum -a 256 rpcs3-patches/0*.patch rpcs3-patches/harness/0*.patch` prints. The harness does NOT check either for you.

On 2026-12-23 AY.90's build matches both: the product series of eleven plus H1 to H3, binary SHA-256 `d137a6b4a42b…`, record beside it in `harness-build.txt` (repo commit `2186f80e4e70…`, source tree `c4fd43e69034…`). It has not been booted. AZ.61's (`cb4d83dd2e72…`) was built from eight product patches, so it is no longer current (and it dies at boot, AY.90). AZ.40's older one (`11809085ed94…`) has no H3 and is refused.

## Hazards

Entries go symptom / cause / fix. None of the emulator behaviour here has been seen on this pin (see the top).

- **A boot hangs soon after another emulator exited.** / A CoreMIDI wait on the Mac, about 30 s on 2.0. / Leave a pause between sessions. Every boot also runs the binary once for `--version` right before the real start, and whether that exit counts isn't known (AZ.8). The harness neither pauses nor says so (the [design](../../openspec/changes/az-emulator-test-harness/design.md) expected both); only the ready wait covers it.
- **`RPCS3 turned the savestate down at frame <n>`.** / RPCS3 refuses some savestates AFTER answering `OK` and logs `Failed to savestate`; the run stays where it was. / Run `savestate` again. The harness does NOT retry (the design said it would, the code is what's here).
- **A savestate or a shutdown never finishes.** / PINE serves one client with a blocking read and RPCS3's stop waits on an idle one. / [`Session`](../../tools/emu-harness/src/session.rs) drops its connection before both, and `read` opens and closes one per call. NOT stopped by types: a `Control` built by hand can `savestate` while its `Session` holds PINE (use `session.control()`), and another process's `savestate` waits on a session that holds it.
- **A dialog from a `--gate-off` boot.** / Without the variable H3 does nothing, and a fatal error opens its box as upstream does. / `--gate-off` is for AZ.8's gate test only (`run` refuses it); never provoke a failure under it.
- **The emulator pauses by itself.** / RPCS3's GDB stub pauses it whenever ANYTHING connects. / Never connect to 2346 (or 2345). The harness probes ports by binding.
- **`doesn't hold H3` / `doesn't hold P8`.** / The [preflight](#what-a-boot-refuses) keeps a dialog or a game window off the desktop. / Use a binary built by [`build.sh`](../../rpcs3-patches/harness/build.sh). Don't work round it.
- **`PAUSE_AT <n> went by without a pause on it`.** / Under the `PS3 Native` frame limit the counter can advance by more than 1 in one flip and jump the target; the emulator drops it and logs `Harness: PAUSE_AT … passed`. The harness config doesn't set the frame limit. / Aim again, further on.
- **`SCREENSHOT` answers `OK` and no file appears.** / Closing the game window clears the screenshot flag, so a shot in flight on another connection replies with nothing written. / One request at a time.
- **`BUTTON_PRESS` answers `OK` and nothing happens.** / A port's pad schedule wins over P6 from its first entry. / `pad-clear`.
- **A schedule has no effect, or `pad-state` answers `no_read`.** / `cellPad` skips it while a system overlay intercepts input or input isn't allowed (`Background input enabled`, on by default, keeps an unfocused window allowed), and a port with no connected pad takes `PAD` and reads nothing. / Keep the home's config as written.
- **After `boot --savestate`, a `LOAD` isn't seen.** / A restored game needs `RECONNECT` and the CLI's `boot` sends none. `run`'s `Boot(savestate:)` sends one; on 2.0 one at the pause wasn't always enough and a second was needed once the game ran. A script has no step for that. / Boot fresh where the portal matters.
- **`<path> is a link; a harness home holds its own`, on a home that worked before.** / RPCS3 may make links of its own in `dev_hdd0`, and a home with any is refused (from the code, not seen: AZ.8). / Read which link it is. A new home in an empty folder boots.
- **A savestate that won't load.** / A state belongs to the build that made it, and a pin bump ends it. / Make it again.
- **The session fails on a slow `SAVESTATE`.** / Under the gate a stop still unfinished after about 10 s (25 s if held) is fatal and the state is lost, where the product would offer to keep waiting. / Try again.
- **The emulator sits paused and never exits.** / A fatal log line on one of RPCS3's named threads ends that thread: no box, no exit. / Read `RPCS3.log`, end the session.
- **A box on the desktop anyway.** / H3 can't stop what macOS shows for a crash no handler sees (a fault inside RPCS3's own SIGSEGV handler, a stack overflow, a code-signing kill), and AppKit may ask to reopen windows on the boot AFTER a kill (the harness would see a boot that stalls). Neither has been seen with RPCS3 here (AZ.90). / After live runs, look in `~/Library/Logs/DiagnosticReports`.
- **A test's stand-in dies and the session reports `AlreadyExited`.** / The stand-in's `nc` inherited the test's stdin (a git hook's holds the refs being pushed) and died of SIGPIPE. Fixed: it reads `/dev/null`, and `launch_spec` gives the emulator a null stdin too. AZ.91 is closed, its Verify run ([its note](../../openspec/changes/az-emulator-test-harness/tasks.md)). / A new stand-in does the same.

## What never goes in the tree

Screenshots, frame captures, savestates, `RPCS3.log`, session output, the home, firmware, dumps, figure files, reference pictures and anything a memory read printed (a hex dump pasted into a note included). Outputs go under `HARNESS_OUT_DIR`, references beside your research, both outside every checkout. The harness refuses a home, output dir or picture path inside a git work tree; the [game-magic guard](../../crates/disc-reader/tests/no_game_bytes.rs) stands behind it.

## Tests

`cargo test -p skylander-emu-harness` (in `cargo test --workspace` too) runs the fakes: a [fake emulator](../../tools/emu-harness/tests/common/fake.rs) for the verbs, a [fake PINE](../../tools/emu-harness/tests/common/pine.rs) and a [shell stand-in](../../tools/emu-harness/tests/common/mod.rs) for the launch. A patch change that moves the wire changes the codec and the fake in the same commit. No live test is written yet: AZ.8 adds them, `#[ignore]`d, one emulator at a time.
