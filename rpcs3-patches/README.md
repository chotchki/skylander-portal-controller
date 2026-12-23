# RPCS3 patch series (PLAN 16.2)

The controller drives a **patched** RPCS3 over an AF_UNIX IPC channel (Phase 16).
Rather than fork RPCS3, we vendor it untouched and carry a thin, ordered patch
series here. Decision record + rationale: `docs/research/rpcs3-integration-strategy.md`.

## Layout

```
vendor/rpcs3/                         git submodule → RPCS3/rpcs3, pinned (pristine upstream)
rpcs3-patches/
  0001-P1-…-AF_UN….patch              P1 — IPC portal control (Skylander.cpp + .h)
  0002-P2-…-window-hand….patch        P2 — borderless window + native handle (gs_frame.cpp)
  0003-P3-…-ENETUNREACH.patch         P3 — offline public-IP connect → ENETUNREACH (sys_net)
  0004-P4-…-PE-events.patch           P4 — push guest portal-events (PE) over IPC (Skylander.cpp)
  0005-P5-…-RECONNECT.patch           P5 — re-attach the portal after a save-state resume (Skylander.cpp + sys_usbd)
  0006-P6-…-BUTTON_PRESS.patch        P6 — inject gamepad buttons over IPC (Skylander.cpp + pad_thread)
  0007-P7-…-WINDOW_SET.patch          P7 — tile the game window over IPC (gs_frame.cpp + Skylander.cpp)
  0008-P8-…-SURFACE.patch             P8 — macOS surface-embed: publish CAMetalLayer via CAContext (CALayerHost)
  apply.sh                            apply the series onto a checkout (git am --3way)
  harness/                            dev-only series on top of P1-P8 and its build, never shipped (below)
  README.md                           this file
```
(The two local SPU-LLVM Giga crash fixes that used to sit between P3 and P4 were merged upstream as RPCS3 #18935 and dropped on the 2026-06-24 pin bump to `09d602fd5` — the series is now a clean P1-P8.)

Bump history for the curious: `c11979d` -> `09d602fd5` (109 commits) -> `accfecd2d`
(**516 commits**, 2026-09-20). That last one is the widest window we have replayed and
only two hunks needed hands — a neighbour-function collision in `sys_usbd` and one
call-site signature change in P1. The seams are holding.

The submodule **always points at a pristine upstream commit** — it is never
modified in place. The patches live here, in our repo, where the diff is
reviewable. They apply in filename order; **0002 (P2) depends on 0001 (P1)**
(P1 defines the `g_game_window_handle` global that P2 publishes into), **0004 (P4)
builds on 0001 (P1)** — it extends P1's AF_UNIX listener in the same `Skylander.cpp`
with a portal-event push feed — and **0005 (P5) builds on 0001 (P1)** too, adding a
`RECONNECT` command beside it (plus a small additive `sys_usbd` helper). **P3 is
independent** — a `sys_net` errno tweak unrelated to the portal device or window.

The P-patches are the entire *controller* footprint on RPCS3 — all shallow +
additive on rarely-churning seams (the patch-depth thesis in the decision doc).
What each does:

- **P1** — a self-contained AF_UNIX listener on the emulated Skylander USB device
  (`Emu/Io/Skylander.cpp`) exposing `LOAD/CLEAR/STATUS/STATE/WINDOW/PING` + a 1 Hz
  heartbeat, plus 3 read-only slot accessors on `sky_portal` (`Skylander.h`). No
  new `.cpp`, no `rpcs3.vcxproj` edit.
- **P2** — env-gated (`SKYLANDER_BORDERLESS`) borderless + no-focus-steal flags in
  `gs_frame`'s ctor, and publishes the native `winId()` for the IPC `WINDOW` command.
- **P3** (PLAN 16.10) — a one-line behaviour fix in
  `Emu/Cell/lv2/sys_net/lv2_socket_native.cpp`: when networking is *Disconnected*,
  a public-IP `connect()` returns `SYS_NET_ENETUNREACH` ("network unreachable",
  which games treat as permanent → disable online and play on) instead of
  upstream's `SYS_NET_EADDRNOTAVAIL`, which Skylanders: Spyro's Adventure busy-
  retries into a CPU-pinning freeze. Inert under the controller's shipped
  *Connected* config (where connects succeed, so the branch isn't taken); a fix
  for the offline path. No automated test — see Tests below.
- **P4** (PLAN 15.12) — extends P1's listener in `Emu/Io/Skylander.cpp` with a
  *portal-event push* (`PE cmd=<name>`): the device mirrors what the guest game
  asks of the portal (`activate` / `query` / `write` / `status` presence-poll / …)
  to the IPC peer, drained beside the 1 Hz heartbeat. Lets the controller see
  when the game reaches/polls/reads the portal — used by the play-through
  recorder and to diagnose whether a save-state-resumed game re-reads a *late*
  LOAD. Per-command rate-limited so a steady `status` pulse isn't starved; tested
  from Rust via the loopback (`PE`-skip in `roundtrip` + a `watch_events` tail).
- **P5** (PLAN 15.12) — adds an IPC `RECONNECT` command that re-attaches the emulated
  portal after a **save-state resume**. On resume RPCS3 rebuilds the USB handler + its
  (empty) LDD registry, but the resumed game keeps its stale pipe handles and never
  re-registers its LDD, so the portal never connects and its `sys_usbd_transfer_data`s
  fail `CELL_EINVAL` (the game shows "reconnect the Portal of Power"). `RECONNECT`
  re-registers the LDD (re-connecting the device) then hot-plug-cycles it (DETACH+ATTACH)
  so the guest re-enumerates with fresh handles — `usb_handler_thread::reconnect_device`
  + a `register_ldd_and_connect` free function in `sys_usbd.cpp`/`.h`, called from
  `Skylander.cpp`. Live-verified: a figure LOADed after RECONNECT appears in-game on a
  resumed save state. Driver side: `Command::Reconnect` + `IpcPortalDriver::reconnect`,
  loopback-tested (`reconnect_roundtrips_ok`).
- **P6** (PLAN 15) — extends P1's listener with a `BUTTON_PRESS <button> <ms>` command
  that injects a gamepad button on port 0 via `pad_thread` (hold then release). Lets the
  play-through recorder drive classifier-led menu nav over the same socket — no
  focus-steal, unlike synthesised keystrokes. Loopback-tested (codec + round-trip).
- **P7** (PLAN 16/20) — adds `WINDOW_SET <x> <y> <w> <h>`: the controller tiles the game
  window instead of letting it go fullscreen. A function-pointer hook in `gs_frame`
  marshals the move/resize onto the GUI thread (no Qt types leak into emucore). The
  cross-platform replacement for the Win32 `SetWindowPos` fit. Loopback-tested.
- **P8** (PLAN 16 / macOS surface-embed) — the macOS analogue of P2's window publish:
  instead of a second top-level window, the emulator hands its render layer to the
  launcher. A dedicated off-view `CAMetalLayer` is published through a private `CAContext`;
  the launcher hosts it INSIDE its own egui window via `CALayerHost` (CARemoteLayer SPI).
  `gs_frame::show()` is suppressed and `client_width/height` are pinned to 720p (or 1440p
  under `SKYLANDER_SURFACE_2X` — the opt-in 2× render pass, PLAN S) under
  `SKYLANDER_BORDERLESS` so swapchain == present == the published layer (the game fills it,
  one clean resample on the launcher). The `SURFACE` IPC reply carries the contextId +
  the surface size. macOS-only; inert elsewhere. Loopback-tested (`SURFACE` round-trip)
  + live-validated on an M3 Max (Skylanders Giants composites in the launcher pane).

## The pin

| | |
|---|---|
| Submodule | `vendor/rpcs3` → `https://github.com/RPCS3/rpcs3.git` |
| Pinned commit | `accfecd2d13ec634e96d0edf97777e657f2d9359` (master, 2026-09-20, `v0.0.42-353`) |
| Patches generated against | that commit **plus the CRLF->LF normalization `apply.sh` applies** (see below) |

Pin is by **commit**, not branch — `.gitmodules` has no `branch =`, so
`git submodule update` never silently moves it. Latest-master was chosen for
newest game-compat + crash fixes; rebasing is cheap because the patches are
shallow + additive.

## Build a patched RPCS3 locally

```bash
git submodule update --init --recursive vendor/rpcs3   # full build needs 3rdparty
rpcs3-patches/apply.sh                                  # → 8 commits on top of the pin
# then build per docs/dev/rpcs3-fork-htpc-bringup.md (Windows: sln + msbuild Release|x64)
```

`apply.sh` uses `git am --3way`, so a clean tree ends eight commits ahead of the pin.
To undo and return to pristine: `git -C vendor/rpcs3 checkout <pinned-commit>` (or
`git am --abort` if an apply is in progress).

The **editable home** of these patches is the dev clone at `D:\workspace\rpcs3`,
branch `spike-patches` (= pin + the eight commits). Edit there, then re-export (below).

## Rebase onto a newer upstream commit (bumping the pin)

When upstream moves and we want newer fixes:

```bash
cd vendor/rpcs3
git fetch origin
NEW=<new-commit-sha>

# 1. Try to replay the series onto the new base. Use apply.sh, NOT a bare `git am` —
#    it lays down the CRLF->LF normalization commit the series is generated against
#    (see "The CRLF base commit" below). A bare `git am` fails on P8.
git checkout "$NEW"
../../rpcs3-patches/apply.sh .
#    └─ clean? great. Conflicts? resolve each hunk, `git add`, `git am --continue`.
#       (The seams rarely churn; expect this to be free or near-free.)

# 2. Re-export the (possibly conflict-resolved) series back into the repo. Export
#    from the NORMALIZATION commit (HEAD~8 after a clean apply), not from $NEW —
#    exporting from $NEW would emit the normalization as a 9th patch.
BASE=$(git rev-parse HEAD~8)
rm ../../rpcs3-patches/0*.patch
git format-patch "$BASE" -o ../../rpcs3-patches/

# 3. Record the new pin: move the submodule gitlink + update the docs. Stage the
#    gitlink EXPLICITLY — a plain `git add vendor/rpcs3` records whatever the
#    submodule worktree is sitting on, which after step 1 is the PATCHED tip. That
#    breaks the pristine-pin invariant (and CI, which reads the pin from the gitlink).
cd ../..
git update-index --cacheinfo 160000,"$NEW",vendor/rpcs3
git add rpcs3-patches/
#    update the pin in: this file, docs/research/rpcs3-integration-strategy.md,
#    docs/dev/rpcs3-fork-htpc-bringup.md, the TWO hardcoded `rpcs3-patched-<pin>`
#    download tags in .github/workflows/release.yml, and the memory note.
#
# 3b. Sync the Windows build's DEPENDENCY pins. `rpcs3-patched.yml`'s build-windows
#    env block (QT_VER / QT_DATE / LLVM_VER / VULKAN_* / CCACHE_SHA) is a hardcoded
#    copy of upstream's Windows_Build env, and it picks which prebuilt drops
#    `.ci/setup-windows.sh` fetches. It rots on every bump that moves them:
#      git show "$NEW":.github/workflows/rpcs3.yml | sed -n '/^  Windows_Build:/,/steps:/p'
#    A guard step in that job now diffs the two and fails in seconds, so you will be
#    told rather than finding out half an hour into a compile — but updating them
#    here first saves the round trip.

# 4. Rebuild + smoke-test (tools/rpcs3-ipc/) before committing the bump.
```

CI verifies step 1 (apply-clean) on every change to this directory or the pin —
see `.github/workflows/rpcs3-patched.yml`. That lane is the guard against silent
patch-rot when the pin moves; the full patched build (Windows + macOS) is a
manual, gated lane in the same workflow.

### The CRLF base commit

One upstream file in the series set — `rpcs3/Emu/RSX/VK/vkutils/swapchain_macos.hpp` —
is stored CRLF. `git am` strips CR from a patch body before applying (that is
`--no-keep-cr`, the default), so a CRLF source file can never match an LF patch
context and P8 fails with "patch does not apply" on a pristine checkout. `apply.sh`
fixes this the only way that is stable across Windows git-bash and Unix: it normalizes
BOTH sides to LF unconditionally, landing the source normalization in one commit
*below* the eight patch commits. LF compiles identically, and CI's
`HEAD~<#patches>` expected-files check is unaffected because the normalization sits
under that window.

The corollary, and the thing to remember when re-exporting: **the series is generated
against that normalization commit, not against the bare pin.** `git format-patch $PIN`
would emit nine patches. Use `HEAD~8`.

(Before the 2026-09-20 bump the committed patch files still carried CRLF themselves,
so every local `apply.sh` run rewrote them in place and left `rpcs3-patches/` dirty.
They are now pure LF — byte-identical to what `git am` actually consumes, so that
normalization step is a true no-op.)

## Tests

These C++ patches are tested **from Rust** (no C++ test infra added — keeps the
patch shallow). Two layers pin both sides of the IPC contract:

- **Wire contract (CI, no RPCS3):** `crates/rpcs3-control/src/ipc/proto.rs` (codec
  unit tests) + `crates/rpcs3-control/tests/ipc_loopback.rs` (the real
  `IpcPortalDriver` against an in-process fake P1 server).
- **Real emulator (HTPC, `#[ignore]`d):** `crates/rpcs3-control/tests/live_ipc.rs`
  drives the patched binary over the socket (listener up, `g_skyportal`
  load/clear, STATE frame counter advancing, window handle published).

**If a patch changes wire behaviour, update the fake server in `ipc_loopback.rs`
to match** — it doubles as the executable spec the live binary must satisfy.

**P3 has no dedicated test.** It flips a single guest-visible errno on the
offline `connect()` path, and the bug it fixes is gated on a real game's retry
policy — a unit test would only re-assert the constant. It's validated by the
controller's live freeze-repro (the freeze it cures). Called out here per the
project's "no silent caps" rule rather than faking coverage.

## The harness series (dev-only, OpenSpec AZ)

[`harness/`](harness/) is a second series that goes ON TOP of P1-P8: verbs a test uses to hold the emulator still, look at its screen and feed it input. It never ships. Everything that builds a product emulator ([`apply.sh`](apply.sh), [`rpcs3-patched.yml`](../.github/workflows/rpcs3-patched.yml), [`build-mac.sh`](../.ci-local/build-mac.sh)) globs the top-level `0*.patch` only, and [`release.yml`](../.github/workflows/release.yml) downloads what that workflow published.

- **H1** ([`0001`](harness/0001-H1-dev-only-capture-and-control-verbs-over-the-P1-so.patch)): `PAUSE_AT <flip>`, `RESUME`, `SCREENSHOT`, `SAVESTATE`, `RSXCAP` on P1's socket, 2.0's O3 reworked (the patch's message says how). Every one answers P1's `ERR unknown_cmd` unless `SKYLANDER_HARNESS=1` is in the emulator's environment.
- **H2** ([`0002`](harness/0002-H2-dev-only-frame-locked-pads-over-the-P1-socket-SKY.patch)): `PAD`, `PAD_CLEAR`, `PAD_STATE`, frame-locked input on pads 0 and 1 with readback, 2.0's O4 reworked, behind the same variable. A schedule wins over P6's `BUTTON_PRESS`: from a port's first entry until `PAD_CLEAR` the guest doesn't see P6 on that port (P6 still answers `OK`).
- **H3** ([`0003`](harness/0003-H3-dev-only-no-dialogs-under-SKYLANDER_HARNESS-1.patch)): under the same variable a fatal error goes to stderr and `RPCS3.log` and the process exits, with no dialog, no second `rpcs3 --error` process and no `abort` (that brings up macOS's crash box); the startup, unresponsive-stop and confirm boxes are off too. The patch message lists what it doesn't cover. `emu-harness boot` refuses a binary without it.
- **Build** (macOS, one command, [`harness/build.sh`](harness/build.sh)):

  ```bash
  HARNESS_EXE=~/somewhere/install/rpcs3.app/Contents/MacOS/rpcs3 \
    rpcs3-patches/harness/build.sh ~/somewhere/rpcs3
  ```

  It clones into the path given (from the URL in [`.gitmodules`](../.gitmodules), never touching `vendor/rpcs3`), puts the clone on the pin, applies both series, builds it there with [`build-mac.sh`](../.ci-local/build-mac.sh) (Homebrew left as it is) and installs the `.app` at `HARNESS_EXE` with its identity file beside it (pin, repo commit, source tree, binary and patch SHA-256s, toolchain versions). Refused: a clone path inside any work tree of this repo, an install target inside ANY git work tree, an install over a bundle this script didn't put there (the product's emulator, a stock `RPCS3.app`), a clone that's dirty (submodules included) or holds anything but the pin or the pin plus both series (nothing is reset). [`harness/test-build.sh`](harness/test-build.sh) checks all of that against fakes, building nothing.
- **Apply order** (the build script does this itself): the product's [`apply.sh`](apply.sh) on a clone outside the repo, then [`harness/apply.sh`](harness/apply.sh) on the same clone:

  ```bash
  rpcs3-patches/apply.sh         ~/somewhere/rpcs3   # P1-P8
  rpcs3-patches/harness/apply.sh ~/somewhere/rpcs3   # H1-H3
  ```

  The harness script refuses a target inside any work tree of this repo (`vendor/rpcs3` included), and a HEAD that isn't P8 with P1-P7 under it (compared by patch-id, so an older series under the same subjects is refused too).
- **Re-exporting:** `git format-patch` into `harness/` from the commit under H1, the series' own CRLF->LF one (one file H1 touches is CRLF upstream).
- **Wire contract:** the codec in [`verbs.rs`](../tools/emu-harness/src/verbs.rs) and the fake in [`verbs_loopback.rs`](../tools/emu-harness/tests/verbs_loopback.rs), under the same rule as the loopback ([Tests](#tests)).

### Pad scripts

A test writes its presses as a RON file ([`pad.rs`](../tools/emu-harness/src/pad.rs), 2.0's format), a step a line: from a frame offset on, what port 0, port 1 or both hold.

```ron
(
    steps: [
        (at: 0, pads: {0: (left: (x: 128, y: 0)), 1: ()}),
        (at: 60, pads: {0: (buttons: [South], left: (x: 128, y: 0))}),
        (at: 64, pads: {0: ()}),
    ],
)
```

- Buttons go by position: `South East North West` (face), `LeftTrigger RightTrigger` (L1, R1), `LeftTrigger2 RightTrigger2` (L2, R2), `Select Start`, `LeftThumb RightThumb` (L3, R3), `DPadUp DPadDown DPadLeft DPadRight`. A pad's printed name (`Cross`) and the PS button are refused.
- Sticks are a DualShock 3's bytes: 128 centred, x 0 full left, y 0 full up. `()` is a pad at rest.
- `Client::load_script(script, base)` puts offset 0 on frame `base`: `PAD_CLEAR`, then port 0's `PAD` lines in offset order, then port 1's. Load at a pause, `base` ahead of the counter. An offset that overflows sends nothing, and a refusal part way clears both ports.
  The clear takes the paused flip too (its reads come after the resume), so a second script loaded at a pause lets go there of what the first one held.
- From the command line, against the session `emu-harness boot` is holding: `pad-load <script.ron> <frame>` (it clears both ports first, never appends), `pad-clear`, `pad-state <port> [<frame>]`.
- A script that doesn't parse or breaks a rule is refused with its line number (for a comma or bracket left out at a line's end, the line of the next token).
- No committed script walks a real game's menus: those live beside the live test that needs them.

## License

These patches are a derivative work of RPCS3 and are therefore **GPL-2.0** (RPCS3's
license). The whole repository is GPL-2.0 to match — see `/LICENSE`.
