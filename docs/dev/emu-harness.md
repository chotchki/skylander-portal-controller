# The emulator harness

Dev-only tooling that lets a test start the patched emulator hidden, in a HOME of its own, hold it at a frame, press pad buttons on exact frames, place a figure with the product's own `LOAD`, take a screenshot, read memory while paused and compare pictures. It exists so a change to what the product puts INTO the emulator can be checked without a person at the TV. Mac only (the Rust side is Unix code and an empty crate on Windows). OpenSpec `az-emulator-test-harness`; this doc owns it.

**It has met a real emulator since 2026-12-23**: the [live tests](#tests) (AZ.8) boot Giants on AY.90's build. `run`, a session script, `LOAD` and `CLEAR` ran live on 2026-12-25 ([BD.3](../../openspec/changes/bd-sharper-picture/tasks.md)), by hand, and a script held a chapter 1 level with its hero the same day (AZ.140): no live test places a figure yet ([AZ.9](../../openspec/changes/az-emulator-test-harness/tasks.md)). NOT run live: a guest memory read (`read`) and `RSXCAP`. For those, read "does" as what the code and the patches say.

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

It prints the [identity line](#which-binary-is-current) then `booted pid <n>; output in <dir>; close stdin (Ctrl-D) or Ctrl-C to end` and holds. The wait for the socket caps at 900 s and gives up after 180 s with no growth in `RPCS3.log` (`--ready-secs`, `--stall-secs`). The socket opens in 3 to 4 s as a rule (over 10 s in 5 of 245 boots, 25 s the longest, at a load near 30), a fresh home's too: the game's modules compile AFTER it. `state` counts them in `progr=` and `seg=` with `frames=0`, and the first game frame came about 2 minutes in on a cold home, 9 to 28 s in on a warm one.

**5. A screenshot**, from a second shell with the same home:

```bash
target/debug/emu-harness screenshot
```

It prints `<path> flip=<n>`. The socket opens before the renderer, so `emulator refused SCREENSHOT: no_renderer` right after a boot means try again. So does `SCREENSHOT before the game's first frame (flip=0)`, which is RPCS3 showing its own progress screen while it compiles.

**6. Aim a pause.** `pause-at` and `pad-load` take a flip AHEAD of the counter, and `state` reads it:

```bash
target/debug/emu-harness state
```

It prints `status=<s> frames=<n> progr=<done>/<total> seg=<done>/<total>`, the product's `STATE`. A running game's counter moves on between your two commands, so aim well past `<n>`; paused, it holds. `pause-at` answers `no_renderer` until the renderer is up.

**7. End.** Ctrl-D (or Ctrl-C) in the first shell. It prints `ended (Graceful); the real RPCS3 folders: <n> entries, unchanged`. The session's dir under `HARNESS_OUT_DIR` (`<title id>-<time>-<pid>-<n>/`) holds `identity.txt`, the shot, `RPCS3.log` and `real-folders.txt`.

## Verbs

One line a request on P1's socket, one line back: `OK…` or `ERR <reason>`. `<flip>` is the display engine's counter, the one `STATE` reports as `frames=`. All eight below are behind the gate (a build without the series answers them the same way, `ERR unknown_cmd`). The codec is [`verbs.rs`](../../tools/emu-harness/src/verbs.rs), the C++ the patches.

| Request | Does | `ERR` reasons |
|---|---|---|
| `PAUSE_AT <flip>` | pauses on that flip (1 to 19 digits, not 0). A target the counter jumps over is dropped | `bad_flip`, `no_renderer`, `past` |
| `RESUME` | resumes, `OK` once it ran. On a `frozen` emulator it answers `OK` and nothing moves (AZ.122) | `not_paused` |
| `SCREENSHOT` | writes a PNG under the home's `screenshots/`, `OK flip=<n>`. Paused, it re-presents the named frame. `flip=0` is an `OK` with no file (AZ.121) | `busy`, `no_renderer`, `timeout` (no present in 5 s) |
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
| `boot [--savestate <file>] [--scale <n>] [--anisotropy <n>] [--video "<key>=<value>"]… [--ready-secs <n>] [--stall-secs <n>] [--hash-contents] [--gate-off]` | boots and holds until stdin closes or Ctrl-C, then checks the real folders. A state comes up paused (`resume` starts it). `--scale`, `--anisotropy` and `--video` set [the picture](#resolution-scale-and-anisotropy) for this boot only. `--gate-off` leaves `SKYLANDER_HARNESS` unset: every H1/H2 verb is refused and H3 is OFF, so a fatal error opens a DIALOG on the desktop | a scale outside 25 to 800; an anisotropy other than 0, 1, 2, 4, 6, 8, 10, 12 or 16; a `--video` key the harness doesn't list, given twice, or with a value outside its range; the [preflight](#what-a-boot-refuses) |
| `run <script.ron> [--ready-secs <n>] [--stall-secs <n>] [--hash-contents]` | loads and checks the script, boots, plays it, ends | `--gate-off` (the script's waits, pads and shots would be refused, and a fatal error's dialog would open on an unattended run: use `boot --gate-off`); a script that doesn't load (file and line); the preflight; a failing step ends the session and is reported as `step <n> failed` |
| `state` | the product's `STATE`, gate on or off: `status=<s> frames=<n> progr=<done>/<total> seg=<done>/<total>`. `frames` is the flip `pause-at` and `pad-load` aim ahead of | no session |
| `pause-at <flip>` | `PAUSE_AT` (then `RESUME` when it was paused), waits for the pause: `paused: frames=<n>` | no session; the verb's `ERR`s; `PAUSE_AT <n> went by without a pause on it` |
| `resume` | `RESUME` | no session; `not_paused` |
| `screenshot` | `SCREENSHOT`, waits for the whole PNG, copies it into the session's dir | no session; the verb's `ERR`s; `SCREENSHOT before the game's first frame`; `no new Screenshot under …` after 120 s |
| `savestate` | `SAVESTATE`, waits for the file and the reboot's pause, sends `RECONNECT`. Turned down, it asks again up to 10 times; a paused run goes one flip on before each | no session; `not_running`; `RPCS3 reports frozen at frame <n>: nothing to save`; `RPCS3 turned the savestate down 10 times, last at frame <n>: …`; `the state is written (…), but its reboot failed` |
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
- No pad was read on a flip a run was paused on, and the next one held two reads; every other flip looked at had one. A press of a single flip that a pause lands on goes unread, so hold it for several.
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
| `Boot()`, `Boot(savestate: "<file>", scale: 200, anisotropy: 16, video: ["<key>=<value>"], reconnect: false)`, each optional | the first step, once. A state comes up paused and gets `RECONNECT`, which takes the figure off the portal; `reconnect: false` sends none and the level runs on with its hero ([Hazards](#hazards)) | the file exists; the scale, anisotropy and `video` as `boot` takes them; `reconnect` only beside a `savestate` |
| `WaitFrame(frame: n)` | runs to flip `n` and pauses there | `n` isn't 0 |
| `Pads(script: "<file>")` | loads at the pause with offset 0 on the next frame, runs to the frame after its last step | a pause before it; the pad script parses; the script before it ended at rest |
| `Load(figure: "<file>")` | `LOAD`s a COPY into slot 0 (always slot 0) | the file exists |
| `Clear(slot: n)` | `CLEAR` | `n` is 0 to 7 |
| `Screenshot(name: "<n>")` | a shot, kept as `<n>.png` in the session's dir | letters, digits, `-`, `_`; no two alike, case aside |
| `Compare(shot: "<n>", reference: "<png>", bound: b, masks: [...])` | FLIP of the shot against the reference, fails over `b` | a shot by that name earlier; `b` 0 to 1; the reference exists, outside every work tree |

Paths are relative to the script's folder, and everything above is checked before anything boots. So a `Compare` can't be written until its reference exists: run once without it, look at the shot, copy it out as the reference.

## The home, and why it exists

chotchki's real RPCS3 folders (`~/Library/Application Support/rpcs3`, `~/Library/Caches/rpcs3`) are READ-ONLY to the harness. RPCS3 on the Mac keeps everything under `$HOME`, so a `HOME` of its own keeps every write away from them (a savestate load wipes hdd0 and hdd1, too).

- `home init` makes: a marker (`.emu-harness-home`), a copy of `dev_flash`, empty `dev_hdd0` and `dev_hdd1`, and the config. The config is rewritten before EVERY boot, so a hand edit doesn't last: null audio, never fullscreen, `Start Paused` savestates, PINE on, the GDB stub on 2346, pads 0 and 1 on the keyboard handler, no welcome dialog or update check ([`template.rs`](../../tools/emu-harness/src/template.rs)). A boot's picture settings (scale, anisotropy, `--video`) are the one thing that varies; one not asked for isn't written, so RPCS3's default (100, the game's own filter) holds and nothing carries over to the next boot.
- The check: before the spawn, `boot` lists every entry under the two real folders, and the dump when it sits outside them, with size and mtime (`--hash-contents` adds SHA-256, over tens of GiB). Links are followed. It compares at the session's end and after a failed boot, and no flag skips it.
- **A failure** (`the real RPCS3 folders (or the dump) changed during the session:`, then `added`/`removed`/`changed` lines) means something under them moved while the session ran. The harness can't tell who: your own RPCS3 or the installed controller running meanwhile fails it too. Read the names before blaming the run, and don't run either beside a session.
- LIMIT: a harness process killed with SIGKILL has its emulator stopped by a watchdog, and NOTHING compares that run.

## Resolution Scale and anisotropy

`boot --scale 200 --anisotropy 16 --video "Minimum Scalable Dimension=512"`, or the same in a script's `Boot`. The first two become `Resolution Scale` (percent, 25 to 800) and `Anisotropic Filter Override` in the config's `Video` section. RPCS3 takes any anisotropy from 0 to 16 but acts only on 1, 2, 4, 6, 8, 10, 12 and 16 (0 is the game's own), so the harness refuses the rest. `RPCS3.log` prints the config a run really had; the home's file isn't rewritten by RPCS3.

- **`--video` takes four keys of RPCS3's `Video` section by its own spelling**: `Minimum Scalable Dimension` (1 to 1024), `Shader Precision` (`Low`, `High` or `Ultra`), `Disable MSL Fast Math` and `Disable Blit Engine Upscaling` (`true` or `false`). Another is one line in `VIDEO_KEYS` ([`template.rs`](../../tools/emu-harness/src/template.rs)).
- **At a scale over 100, set `Minimum Scalable Dimension` to 512 for Giants.** Without it the glow round the marker arrow is a grid of dots (openspec BD.30). A render target whose longer side is at or under the number stays at the game's size: 511 changes nothing, 512 leaves the 512x270 glow targets alone. By reading, 540 or more would scale the 960x540 scene's fragment positions wrongly and 960 would stop the scene scaling.
- A `screenshot` is the scaled picture: 1280x720 at 100, 2560x1440 at 200, 5120x2880 at 400. The size alone says nothing about sharpness, so look at an edge of the 3D scene.
- **To compare settings, boot ONE state at each** and shoot it at flip 2, not later: at flip 33 two boots of one setting were up to 0.020 apart. Two boots of one setting were identical there on the title and two chapter 1 scenes and 37 pixels apart on a third. A state made at 100 loaded at 200, 300 and 400. Fresh boots don't compare: the same flip of two boots at 100 was 0.062 apart by FLIP, more than some settings are.
- `compare` refuses pictures of different sizes. Enlarge the smaller or average the larger down first, outside the tree.
- **Before timing anything, check the GPU as well as the load.** Another lane's hidden e2e held the GPU near 96% at a load of 5. Log each second, too: beside other work the game stops for up to a second or two and a scene that runs at 60 reads 40 to 59, and it can hang for good ([Hazards](#hazards), openspec BD.34 and BD.50). `ioreg -r -c IOAccelerator` prints `Device Utilization %`. RPCS3 stops at 60 flips a second here, so a 60 doesn't say how much is left.

## When the harness dies

A session that ends or is dropped stops its emulator itself. An interrupt or a kill runs no destructor, so a watchdog process ([`session.rs`](../../tools/emu-harness/src/session.rs)) sees the harness's pipe close and sends the emulator's process group SIGTERM, then SIGKILL after 10 s BY THE CLOCK (10 to 11 s after the death, plus one poll; a Mac that sleeps meanwhile sends it on waking). It counted a hundred 0.1 s polls until 2026-12-23, and each poll starts a program: at macOS's background priority the "10 s" ran 18 to 35 s (openspec AY.104). A watchdog that can't read when the emulator started refuses to arm and the boot fails, since it would leave that emulator running. Not covered: a process that leaves the group, and a harness killed in the instant between spawning the emulator and handing the watchdog its pid (openspec AZ.113).

## Keys

The process environment first (a variable set to nothing counts as unset and still wins over the file), then `.env.dev` in the checkout the CLI was built from ([`env.rs`](../../tools/emu-harness/src/env.rs), [`.env.dev.example`](../../.env.dev.example)). The last uncommented line wins and surrounding double quotes are dropped.

| Key | Holds | Read by |
|---|---|---|
| `HARNESS_EXE` | the harness emulator's binary (`…/<bundle>.app/Contents/MacOS/rpcs3`) | `boot`, `run`, [`build.sh`](../../rpcs3-patches/harness/build.sh) (environment only) |
| `HARNESS_HOME` | the isolated HOME | every command that needs a home |
| `HARNESS_OUT_DIR` | where each session's output dir is made | `boot`, `run` |
| `HARNESS_TITLE` | a 1280x720 `screenshot` of the game's title screen, which the live tests know the title by | the live tests |
| `HARNESS_SAVESTATE` | a state for a test to boot from | NOTHING (AZ.8's tests make their own) |
| `HARNESS_FIGURE` | a `.sky` the live tests place, only read | NOTHING yet (AZ.9) |

## Which binary is current

`boot` and `run` print an identity line, also saved as `identity.txt`:

```
harness sha256=<hex> version="<--version>" series=p1,p8,harness,h3 base=<upstream pin> series-commit="<repo commit>"
```

`series` comes from strings in the binary, `base` and `series-commit` from `harness-build.txt` beside the `.app`. The line ends `(no harness-build.txt beside the binary)` or `(the binary doesn't match its harness-build.txt)` when the record is missing or stale. A binary is current when its record's `upstream pin` is the `vendor/rpcs3` gitlink (`git ls-tree HEAD vendor/rpcs3`) and its patch hashes are what `shasum -a 256 rpcs3-patches/0*.patch rpcs3-patches/harness/0*.patch` prints. The harness does NOT check either for you.

On 2026-12-23 AY.90's build matches both: the product series of eleven plus H1 to H3, binary SHA-256 `d137a6b4a42b…`, record beside it in `harness-build.txt` (repo commit `2186f80e4e70…`, source tree `c4fd43e69034…`). It is the one AZ.8's live tests ran on. AZ.61's (`cb4d83dd2e72…`) was built from eight product patches, so it is no longer current (and it dies at boot, AY.90). AZ.40's older one (`11809085ed94…`) has no H3 and is refused.

## Hazards

Entries go symptom / cause / fix. SEEN and NOT SEEN are what AZ.8's live runs met on this pin (2026-12-23, [its notes](../../openspec/changes/az-emulator-test-harness/tasks.md)); an entry with neither comes from the code.

- **A boot hangs soon after another emulator exited.** / A CoreMIDI wait on the Mac, about 30 s on 2.0. / NOT SEEN: 8 boots straight after another's exit, each with its own `--version` run in between, had their sockets in 3.2 to 3.4 s. So the harness doesn't pause between sessions; if it comes back, the ready wait is what covers it.
- **A boot, or a wait soon after it, fails with `the emulator exited`, and stderr has `error creating OS-X MIDI client object` and `RPCS3 has abnormally terminated`.** SEEN in 3 of 253 healthy boots, twice after the socket had opened / macOS refused RPCS3 a MIDI client, and rtmidi ends the whole process on that (AZ.123). H3 keeps the box away; a `--gate-off` boot has no H3. / Boot again.
- **`state` reads `starting`, `frames=0`, `progr=0/0` and nothing moves.** SEEN once, 106 s to the first frame / RPCS3 was compiling its shader interpreter, which `STATE` doesn't show (`MTLCompilerService` busy in `top` does). It takes seconds while macOS keeps the shaders; another RPCS3 build on the same Mac seems to have cost it them (AZ.125). / Wait. The harness gives an emulator that answers `starting` 300 s. One that has died ends the wait at once from the session that started it, and after the stall from another process.
- **`RPCS3 turned the savestate down 10 times`.** / RPCS3 refuses some savestates AFTER answering `OK` and logs `Failed to savestate` (SEEN: `failed to lock SPU threads execution`, only at a pause); the run stays where it was. Asked again at the same pause it refused both times, a flip or more further on it saved, so the harness goes on a flip and asks again (SEEN to work live, saved after 1 refusal): the state can be some flips past the pause asked for. / Resume, pause somewhere else, save there.
- **`RPCS3 reports frozen at frame 0` from a savestate's boot, or `…but its reboot failed`.** SEEN / RPCS3 now and then kills the guest's main thread as it restores a good state (`lv2_lwmutex::try_own()` in `RPCS3.log`, or on stderr alone): 6 of 68 `--savestate` boots in AZ.8's runs, all of one file's, 2 of 69 in BD's, of two files, 3 of 75 in BD.30's, and 1 of 67 of a save's own reboots. The number after `frame` varies. / End the session and boot the same file again: it loaded on the next try each time (AZ.120). Boot fresh where a test has to pass.
- **A state's first picture isn't the frame it was saved on.** SEEN / `Start Paused` holds a loaded state two flips in, and the counter starts over there at `frames=2`. / Compare with the save's own reboot, which stops at the same place with the same pixels. Flips after it play close to alike, not alike.
- **A savestate or a shutdown never finishes.** NOT SEEN (a live test ends a session with PINE connected) / PINE serves one client with a blocking read and RPCS3's stop waits on an idle one. / [`Session`](../../tools/emu-harness/src/session.rs) drops its connection before both, and `read` opens and closes one per call. NOT stopped by types: a `Control` built by hand can `savestate` while its `Session` holds PINE (use `session.control()`), and another process's `savestate` waits on a session that holds it.
- **A dialog from a `--gate-off` boot.** / Without the variable H3 does nothing, and a fatal error opens its box as upstream does. / `--gate-off` is for AZ.8's gate test only (`run` refuses it); never provoke a failure under it.
- **The emulator pauses by itself.** / RPCS3's GDB stub pauses it whenever ANYTHING connects. / Never connect to 2346 (or 2345). The harness probes ports by binding.
- **`doesn't hold H3` / `doesn't hold P8`.** / The [preflight](#what-a-boot-refuses) keeps a dialog or a game window off the desktop. / Use a binary built by [`build.sh`](../../rpcs3-patches/harness/build.sh). Don't work round it.
- **`PAUSE_AT <n> went by without a pause on it`.** NOT SEEN / Under the `PS3 Native` frame limit the counter can advance by more than 1 in one flip and jump the target; the emulator drops it and logs `Harness: PAUSE_AT … passed`. The harness config doesn't set the frame limit. / Aim again, further on.
- **`SCREENSHOT` answers `OK` and no file appears.** / SEEN with `flip=0` (step 5 of [a first run](#a-first-run); AZ.121). Closing the game window clears the screenshot flag too, so a shot in flight on another connection replies with nothing written (not seen). / Wait for a frame; one request at a time.
- **`BUTTON_PRESS` answers `OK` and nothing happens.** / A port's pad schedule wins over P6 from its first entry. / `pad-clear`.
- **A schedule has no effect, or `pad-state` answers `no_read`.** / SEEN for single flips ([pad scripts](#pad-scripts)). For a whole schedule: `cellPad` skips it while a system overlay intercepts input or input isn't allowed (`Background input enabled`, on by default, keeps an unfocused window allowed), and a port with no connected pad takes `PAD` and reads nothing. / Keep the home's config as written.
- **The picture stands still for good while `state` reads `running` and `frames` doesn't move.** SEEN 5 times in 60 minutes of Giants beside other work, at scale 100 and 200, never in 56 quieter minutes; one was a fresh boot, one came at a load of 3.6 (openspec BD.50) / The game waits on something inside that nothing answers; `RPCS3.log` shows only its statistics. A `WaitFrame` or a `run` then fails on its limit. / End the session and boot again. A long soak belongs on a quiet Mac.
- **After `boot --savestate`, a `LOAD` isn't seen.** / A restored game needs `RECONNECT` and the CLI's `boot` sends none. `run`'s `Boot(savestate:)` sends one; on 2.0 one at the pause wasn't always enough and a second was needed once the game ran. A script has no step for that. / Boot fresh where the portal matters.
- **A state saved with a figure placed goes to the "put a Skylander on the portal" screen.** SEEN / A state booted by a new process holds no figure (`STATUS` reads every slot empty). Without `RECONNECT` the game doesn't notice and the level runs on with its hero, for minutes; with it the game sees the empty portal and waits. A `savestate`'s own reboot keeps the figure: the game replays its arrival and carries on. / `boot --savestate` (it sends none) or a script's `Boot(savestate: …, reconnect: false)` to hold such a scene. Or let the `RECONNECT` go and `Load` the figure again: the level came back with its hero, after his arrival. Both ran live to flip 2400 (AZ.140).
- **`<path> is a link; a harness home holds its own`, on a home that worked before.** / RPCS3 may make links of its own in `dev_hdd0`, and a home with any is refused. NOT SEEN: a fresh home booted to Giants' title still passes the check. / Read which link it is. A new home in an empty folder boots.
- **A savestate that won't load.** / A state belongs to the build that made it, and a pin bump ends it. / Make it again.
- **The session fails on a slow `SAVESTATE`.** NOT SEEN / Under the gate a stop still unfinished after about 10 s (25 s if held) is fatal and the state is lost, where the product would offer to keep waiting. / Try again.
- **The emulator sits paused and never exits.** / A fatal log line on one of RPCS3's named threads ends that thread: no box, no exit. SEEN on the guest's main thread (the frozen restore above), where `STATE` reads `frozen` and every wait of the harness fails at once. / Read `RPCS3.log`, end the session.
- **`emulator refused SCREENSHOT: timeout` on a run that was fine.** SEEN once / The Mac went to sleep under the verb: the emulator's 5 s count the sleep, the harness's own waits don't. A Mac on battery with its screen locked sleeps whatever is running. / Run on AC power, or under `caffeinate -i` started while the Mac is awake.
- **A box on the desktop anyway.** / H3 can't stop what macOS shows for a crash no handler sees (a fault inside RPCS3's own SIGSEGV handler, a stack overflow, a code-signing kill), and AppKit may ask to reopen windows on the boot AFTER a kill (the harness would see a boot that stalls). Neither has been seen with RPCS3 here (AZ.90). / After live runs, look in `~/Library/Logs/DiagnosticReports`.
- **A test's stand-in dies and the session reports `AlreadyExited`.** / The stand-in's `nc` inherited the test's stdin (a git hook's holds the refs being pushed) and died of SIGPIPE. Fixed: it reads `/dev/null`, and `launch_spec` gives the emulator a null stdin too. AZ.91 is closed, its Verify run ([its note](../../openspec/changes/az-emulator-test-harness/tasks.md)). / A new stand-in does the same.

## What never goes in the tree

Screenshots, frame captures, savestates, `RPCS3.log`, session output, the home, firmware, dumps, figure files, reference pictures and anything a memory read printed (a hex dump pasted into a note included). Outputs go under `HARNESS_OUT_DIR`, references beside your research, both outside every checkout. The harness refuses a home, output dir or picture path inside a git work tree; the [game-magic guard](../../crates/disc-reader/tests/no_game_bytes.rs) stands behind it.

## Tests

`cargo test -p skylander-emu-harness` (in `cargo test --workspace` too) runs the fakes: a [fake emulator](../../tools/emu-harness/tests/common/fake.rs) for the verbs, a [fake PINE](../../tools/emu-harness/tests/common/pine.rs) and a [shell stand-in](../../tools/emu-harness/tests/common/mod.rs) for the launch. A patch change that moves the wire changes the codec and the fake in the same commit. 

The live tests ([`live.rs`](../../tools/emu-harness/tests/live.rs), AZ.8 and BD.1) are `#[ignore]`d and need `HARNESS_EXE`, `HARNESS_HOME`, `HARNESS_OUT_DIR` and `HARNESS_TITLE`. A missing key makes each say `SKIPPED, nothing was run` and PASS, so read the output:

```bash
cargo test -p skylander-emu-harness --test live -- --ignored --test-threads=1 --nocapture
```

- One emulator on the Mac at a time: a lock stops a second run, and each test waits up to 30 minutes for an `rpcs3` it didn't start.
- They boot Giants: the title's logo box and the flips it comes up in are its own. The home has to have been to the title once before the gate test, which runs last and refuses a home with no compiled modules.
- `the_resolution_scale_sets_the_size_of_the_titles_held_frame` (BD.1) boots to the title at 100 and at 200 and checks the held frame is 1280x720, then 2560x1440.
- To make `HARNESS_TITLE`: `boot`, `pause-at` a flip where the title is up (it came up between 1,400 and 1,600), `screenshot`, look at it, copy it beside your research.
- `a_savestate_loads_in_a_later_session…` boots the same file again, up to 4 times, when it meets AZ.120's frozen restore and nothing else, and prints `KNOWN FAILURE (AZ.120)`.
- `a_fatal_error_ends_the_emulator…` makes the emulator fail on purpose, with the gate ON. When AZ.123's abort gets there before the made-up state does, it prints `KNOWN FAILURE (AZ.123)` and boots again, up to 6 times.
- `without_the_variable…` runs with H3 off, so AZ.123's abort there would put RPCS3's box on the screen (about one run in a hundred, not seen). `--skip without_the_variable` leaves it out while someone is using the Mac.
