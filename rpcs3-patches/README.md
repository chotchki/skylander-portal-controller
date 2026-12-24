# RPCS3 patch series (PLAN 16.2)

The controller drives a **patched** RPCS3 over an AF_UNIX IPC channel (Phase 16).
Rather than fork RPCS3, we vendor it untouched and carry a thin, ordered patch
series here. Decision record + rationale: [`docs/research/rpcs3-integration-strategy.md`](../docs/research/rpcs3-integration-strategy.md).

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
  0009-P9-…-gatewa….patch             P9 — ARM64: the SPU dispatcher stubs may return (SPULLVMRecompiler.cpp)
  0010-P10-…-renderer-is-bui….patch   P10 — STATE answers frames=0 until the renderer is built (Skylander.cpp)
  0011-P11-…-RPCS3-froze.patch        P11 — STATE answers frozen for a frozen game (Skylander.cpp)
  apply.sh                            apply the series onto a checkout (git am --3way)
  harness/                            dev-only series on top of the product series and its build, never shipped (below)
  README.md                           this file
```
(The two local SPU-LLVM Giga crash fixes that used to sit between P3 and P4 were merged upstream as RPCS3 #18935 and dropped on the 2026-06-25 pin bump to `09d602fd5`, which left a clean P1-P8; P9 to P11 came on 2026-12-23.)

The submodule **always points at a pristine upstream commit** — it is never
modified in place. The patches live here, in our repo, where the diff is
reviewable. They apply in filename order; **0002 (P2) depends on 0001 (P1)**
(P1 defines the `g_game_window_handle` global that P2 publishes into), **0004 (P4)
builds on 0001 (P1)** — it extends P1's AF_UNIX listener in the same `Skylander.cpp`
with a portal-event push feed — and **0005 (P5) builds on 0001 (P1)** too, adding a
`RECONNECT` command beside it (plus a small additive `sys_usbd` helper). **P3 is
independent** — a `sys_net` errno tweak unrelated to the portal device or window.
**P9 is independent too** (one file, nothing of ours in it); **P10 and P11 are
fixes to P1's own `sky_state_line`**, in that order.

The P-patches are the entire footprint on RPCS3 — all shallow +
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
- **P9** (OpenSpec AY.90) — a workaround for an upstream fault, NOT ours: since
  [`cd6dc03ea`](https://github.com/RPCS3/rpcs3/pull/20231) the ARM64 frame pass puts
  `brk 0x99` behind the calls to `spu_dispatch` and `spu_dispatcher`, and both can
  return, so every Mac boot of Giants died with `SIGTRAP` on an SPU thread. One
  line in `SPULLVMRecompiler.cpp` lists both as calls that may return; all of it is
  inside `ARCH_ARM64` (x86-64 preprocesses to the same code). Issue #20216 is not
  this and isn't ruled out. **Drop it when upstream mends the trap.** No test but a
  boot.
- **P10** (AY.91) — `STATE` and the heartbeat read the renderer's flip counter from
  `starting` on only: `g_fxo` flags the renderer present before constructing it, over
  `0xCC`-filled memory, and the status is still `ready`. Same wire format. Changes the
  Windows build too. Its test is live only
  ([`live_state_boot.rs`](../crates/rpcs3-control/tests/live_state_boot.rs)).
- **P11** (AY.93) — `STATE` answers `frozen` for a game RPCS3 froze on a fatal error;
  `Emu.GetStatus()` folds that into `paused`, so the server's recovery never
  started. Every other status reads as before. Its server and fake tests run in CI;
  a real frozen game hasn't been seen (AY.94).

## The pin

The current pin is the LAST row. Pin history, upstream commits:

| Pinned (date of the bump) | Commit | Window from the pin before | Hand work |
|---|---|---|---|
| 2026-05-29 | `c11979d` (`v0.0.40-528`) | first vendoring | n/a |
| 2026-06-22 | `927e2492e` | 109 commits | none (context only) |
| 2026-06-25 | `09d602fd5` | 4 commits | dropped our 2 SPU-Giga patches, upstream as RPCS3 #18935 |
| 2026-09-20 | `accfecd2d13ec634e96d0edf97777e657f2d9359` (master, `v0.0.42-353`) | 516 commits | 2 hunks: a `sys_usbd` neighbour-function collision, a P1 call-site signature |
| **2026-12-22** | **`717274790b958e4383e6311b86243d21d65ba390`** (upstream head, committed 2026-12-21, `v0.0.44-101`) | **754 commits** | P1's 2 conflicts, a new `0xFF` return, a compile break (below) |

(This file used to say `c11979d` -> `09d602fd5` was 109 commits; 109 is the hop to `927e2492e`, `09d602fd5` is 4 past it.)

The submodule is `vendor/rpcs3` → `https://github.com/RPCS3/rpcs3.git`, and the
patches are generated against the pin **plus the CRLF->LF normalization
[`apply.sh`](apply.sh) applies** (see below). The pin is by **commit**, not
branch: [`.gitmodules`](../.gitmodules) has no `branch =`, so
`git submodule update` never moves it silently. Upstream's head was picked for
the newest game-compat + crash fixes (and, this time, a header fix the Mac build
needs).

## Build a patched RPCS3 locally

```bash
git submodule update --init --recursive vendor/rpcs3   # full build needs 3rdparty
rpcs3-patches/apply.sh                                  # → normalization + 11 commits on the pin
# Windows: build per docs/dev/rpcs3-fork-htpc-bringup.md (sln + msbuild Release|x64)
# macOS:   ./.ci-local/build-mac.sh  (applies the series itself when it isn't there)
```

The two recipes: [the HTPC doc](../docs/dev/rpcs3-fork-htpc-bringup.md) and
[the Mac doc](../docs/dev/macos-rpcs3-build.md) ([`build-mac.sh`](../.ci-local/build-mac.sh)).
The apply script uses `git am --3way`, so a clean tree ends TWELVE commits ahead
of the pin: the normalization, then P1 to P11. To undo and return to pristine:
`git submodule update vendor/rpcs3` (or `git am --abort` first if an apply is in
progress).

The dev clone at `D:\workspace\rpcs3` (branch `spike-patches`) was the editable
home on the HTPC. The `717274790b` bump didn't use it (a scratch clone on the
Mac), so don't assume it's on the current pin.

## Rebase onto a newer upstream commit (bumping the pin)

As the `accfecd2d` → `717274790b` bump went (2026-12-22, OpenSpec AY). Work in a
scratch clone OUTSIDE the repo until step 6, never in `vendor/rpcs3`. Read
[Traps](#traps) first. `REPO` is this repo, `OLD` the current pin (full SHA).

**1. Clone, measure the window, pick the pin.**

```bash
git clone --filter=blob:none https://github.com/RPCS3/rpcs3.git rpcs3-scratch && cd rpcs3-scratch
OLD=$(git -C "$REPO" ls-tree HEAD vendor/rpcs3 | awk '{print $3}')
NEW=$(git rev-parse origin/master)                 # or an older candidate; the FULL SHA (step 7 refuses less)
git merge-base --is-ancestor "$OLD" "$NEW"; echo $? # 0 = plain window; else upstream rewrote history:
TWIN=$(git log "$NEW" --format='%H %T' | awk -v t="$(git rev-parse "$OLD^{tree}")" '$2==t{print $1}')
#   (no rewrite: TWIN=$OLD)
git rev-list --count "$TWIN..$NEW"                 # the window
FILES=$(grep -h '^diff --git' "$REPO"/rpcs3-patches/0*.patch | awk '{sub("^a/","",$3); print $3}' | LC_ALL=C sort -u)
git diff --numstat "$TWIN" "$NEW" -- $FILES        # which of our files moved (bash; in zsh use ${=FILES})
git log --oneline "$TWIN..$NEW" -- $FILES
git diff "$TWIN" "$NEW" -- .github/workflows/rpcs3.yml .ci/   # what step 8 has to copy
```

Then, before settling on `NEW`:
- Confirm that fixes we rely on are in it. Ancestry says NO after a rewrite, so
  compare `git show <sha> | git patch-id --stable` against the candidate's twin
  (the Mac shader-mode boot fixes `c938d3e049`, `d08d568d5e` are in
  `717274790b` as `1bfc2c4af6`, `4c2afb24c6`).
- Read upstream's GitHub Actions check runs for the commit (the commit-status API
  holds none), and READ the log of any failed one:
  `gh api repos/RPCS3/rpcs3/commits/$NEW/check-runs --jq '.check_runs[] | [.name,.conclusion,.html_url] | @tsv'`.
- Check it compiles HERE, not just upstream: at least a syntax-only pass over
  `Emu/RSX/VK` and the SPU recompilers, a `.cpp` at a time from the clone's root
  (macOS; it fails `vkutils/device.cpp` at `253dc1f6cf` and passes it at
  `717274790b`):

  ```bash
  git checkout --detach "$NEW"
  git submodule update --init --depth=1 3rdparty/GPUOpen/VulkanMemoryAllocator \
    3rdparty/glslang/glslang 3rdparty/stblib/stb 3rdparty/wolfssl/wolfssl 3rdparty/asmjit/asmjit
  L=$(brew --prefix)/opt/llvm@21; T=3rdparty
  $L/bin/clang++ -std=c++23 -fsyntax-only -DHAVE_VULKAN -DLLVM_AVAILABLE \
    -include rpcs3/stdafx.h -I. -Irpcs3 -I$T -I$T/GPUOpen/VulkanMemoryAllocator/include \
    -I$T/GPUOpen/include -I$T/glslang/glslang -I$T/stblib/stb -I$T/wolfssl/wolfssl \
    -I$T/wolfssl/extra/win32 -I$T/asmjit/asmjit/src -I$T/asmjit/asmjit \
    -isystem $L/include -I$(brew --prefix)/include rpcs3/Emu/RSX/VK/vkutils/device.cpp
  ```

- Read upstream's new commits on the files we patch, and the emulator's figure
  creator (`rpcs3qt/skylander_dialog.cpp`): this window brought a whole upstream
  portal server.

**P9 to P11 at the next bump.** DROP P9 if upstream has mended
`cd6dc03ea`'s ARM64 trap (boot the Mac build without it to know). FOLD P10 and
P11 into P1: both edit a function P1 adds, so they're fixups of P1
(`git commit --fixup` against it, then the autosquash line of step 3). The tree that
was booted is the eleven as they stand, so they weren't folded when they landed.

**2. Replay the series.** Use [`apply.sh`](apply.sh), never a bare `git am` (see
[the CRLF base commit](#the-crlf-base-commit)).

```bash
git checkout -b rebased "$NEW"
"$REPO"/rpcs3-patches/apply.sh "$PWD"
# conflict: resolve, `git add <files>`, `git am --continue`
```

This time it stopped ONCE, at P1, with two conflicts in `Skylander.cpp` (both
"two insertions at one spot", keep both sides): upstream's `skylander_crc16`
against P1's `g_game_window_handle`, and upstream's `get_figure_info` against P1's
accessors and listener. P1's `LOAD` also needed the new `0xFF` answer (traps).
P2 to P8 then followed with no conflict. P4 to P8 "fail" one patch at a time on a
forecast only because P1's hunks are missing under them.

**3. Compile it, even when the rebase was clean.** Textual merges don't
typecheck (`int_flip_index` went private with no conflict).

```bash
RPCS3_NO_SYSTEM_CHANGES=1 RPCS3_BUILD_JOBS=4 "$REPO"/.ci-local/build-mac.sh "$PWD"   # macOS
```

(This bump compiled the 13 touched translation units first, since the full build
couldn't then: see the `float.h` trap.) A compile fix goes INTO its patch:
`git commit --fixup <that patch's commit>`, then
`git rebase -i --autosquash "$(git log --format=%H --grep='^normalize CRLF' -1)"`.

**4. Compare old and new, patch by patch.**

```bash
git checkout -b old "$TWIN" && "$REPO"/rpcs3-patches/apply.sh "$PWD"   # the repo still holds the OLD series
git range-diff "$TWIN..old" "$NEW..rebased"; git checkout rebased
```

**5. The wire contract.** Read the new `sky_ipc_handle` (the IPC block in
`Skylander.cpp`) beside the fake's arms in
[`ipc_loopback.rs`](../crates/rpcs3-control/tests/ipc_loopback.rs): every verb,
field and error string plus every upstream return value or accessor P1 leans on.
A change moves the fake and the driver in the same commit, then
`cargo test -p skylander-rpcs3-control`. This bump changed nothing on the wire
(one new source of `ERR portal_full`).

**6. Re-export, from the NORMALIZATION commit** (`HEAD~<patches>` after a full
apply). Exporting from `$NEW` emits it as one patch more.

```bash
BASE=$(git rev-parse "HEAD~$(ls "$REPO"/rpcs3-patches/0*.patch | wc -l | tr -d ' ')")  # count BEFORE the rm below
rm "$REPO"/rpcs3-patches/0*.patch
git format-patch "$BASE..HEAD" -o "$REPO"/rpcs3-patches/
grep -c $'\r' "$REPO"/rpcs3-patches/0*.patch    # every count 0
```

**7. Commit the series, then move the gitlink, staged ALONE and BY HAND.** A
plain `git add vendor/rpcs3` records whatever the submodule sits on, which may be
a PATCHED tip: that breaks the pristine pin (and CI, which reads the pin from the
gitlink). The index write needs no initialised submodule.

```bash
cd "$REPO"
git add -A rpcs3-patches && git commit             # -A: a renamed patch's old file goes too
git update-index --cacheinfo 160000,"$NEW",vendor/rpcs3 && git commit
```

Then prove it from nothing: a fresh clone of the branch,
`git submodule update --init vendor/rpcs3`, `git -C vendor/rpcs3 status` (clean),
[`rpcs3-patches/apply.sh`](apply.sh) (rc 0, no 3-way fallback) and
`git -C vendor/rpcs3 rev-parse 'HEAD^{tree}'` equals the scratch clone's
`git rev-parse 'rebased^{tree}'`.

**8. Follow the pin in CI.** In
[`rpcs3-patched.yml`](../.github/workflows/rpcs3-patched.yml):
- the apply-clean allowlist, only if the patched FILE SET changed (it didn't);
- the Windows job's env block, a hardcoded copy of upstream's `Windows_Build`
  env (`git show "$NEW":.github/workflows/rpcs3.yml | sed -n '/^  Windows_Build:/,/steps:/p'`
  in the scratch clone). This bump moved Qt 6.11.2 → 6.12.1 and LLVM 22.1.8 →
  23.1.6;
- everything else upstream changed in its Windows and Mac jobs (step 1's diff):
  give each a verdict. The guard step checks only the versions and hashes, and
  `SKIP_RPCS3_TEST` had to be copied by eye.

**9. The harness series: rebase it too, or say it is parked.** It sits on top of
the last product patch ([below](#the-harness-series-dev-only-openspec-az)); apply with
[`harness/apply.sh`](harness/apply.sh) on a scratch clone that has the product series, build
with [`harness/build.sh`](harness/build.sh) (it reads the pin from the gitlink),
re-export as that section says. This bump rebased nothing there: the series was
written on `717274790b`.

**10. Move the docs.** The pin table above; a dated note in
[the decision record](../docs/research/rpcs3-integration-strategy.md) and
[the HTPC doc](../docs/dev/rpcs3-fork-htpc-bringup.md); the
[Mac doc](../docs/dev/macos-rpcs3-build.md) if the build changed. Then
`git grep -n <old pin's short SHA>`.

**11. Build the binaries, THEN point the release at them.** Pushing the series or
the gitlink to `main` starts only the apply-clean job. The full build is a manual
dispatch, on the maintainer's word:

```bash
gh workflow run rpcs3-patched.yml -f full_build=true            # -f targets=windows|macos retries one leg
```

Push nothing under the workflow's paths until it ends. It publishes the
`rpcs3-patched-<pin>` prerelease (9-character pin) with both artifacts. Only then
change the TWO hardcoded `rpcs3-patched-<pin>` downloads (and the comment naming
it) in [`release.yml`](../.github/workflows/release.yml). NO `v*` tag in between.

**12. Run it.** Live checks on the Mac
([`live_launch.rs`](../crates/rpcs3-control/tests/live_launch.rs),
[`live_ipc.rs`](../crates/rpcs3-control/tests/live_ipc.rs)) and a person on the
HTPC, then a prerelease before a release. On `717274790b` these are OpenSpec
AY.5 to AY.8 and AY.10.

**13. Report how the new figure table differs from
[the catalogue](../data/catalogue.json).** From the repo root, with a pack:
`cargo run -p skylander-catalogue -- --pack <pack> --table <scratch clone>/rpcs3/rpcs3qt/skylander_dialog.cpp --report <file>`.
Run it again on the old pin's copy of that source (`git show "$OLD":<path>` in the
clone) and diff the two reports. It rewrites the catalogue from the pack too, so
`git diff data/catalogue.json` stays empty unless the pack changed.

## Traps

Each as: what you see / why / what to do.

- **The Mac build passes every check and dies at boot** (`SIGTRAP`, SPU thread,
  `brk 0x99` in the `.ips`). / Upstream's `cd6dc03ea`, see P9 above. / Boot a game
  before calling a pin good: `--version`, the fake server and the bundle check
  can't see it.
- **The old pin isn't an ancestor of upstream's head** (the literal
  `OLD..NEW` count says 1338 where the window is 754). / Upstream REWROTE
  `master` from `62d32ab45` (2026-06-06) up; only `origin/master-snapshot` still
  holds `accfecd2d`. / Find its twin by tree (step 1) and count from the twin
  (`e382867515`; the 584 trees up to it match one for one).
- **A fix you know we carry says "not an ancestor".** / Same rewrite: it's there
  under a new hash. / Compare `patch-id`s.
- **Upstream's CI passed and it doesn't compile here.** / `253dc1f6cf`, passing on
  both platforms upstream, fails in `vkutils/device.cpp`: Homebrew's unpinned
  `vulkan-headers` (1.4.370) dropped `VK_KHR_PORTABILITY_SUBSET_EXTENSION_NAME`.
  / Compile locally before picking; `291ceaf04` fixed it upstream.
- **Upstream's Mac Apple Silicon check fails.** / At this bump the two logs read
  died building KosmicKrisp's Mesa before RPCS3 was configured (unpinned Mesa,
  Xcode's `bison`), and [`build-mac.sh`](../.ci-local/build-mac.sh) doesn't build
  KosmicKrisp. / Read the log before ruling a commit out.
- **Upstream now has its own Skylanders portal IPC server**
  (`Emu/Io/SkylanderPortalIPC.cpp`, `733c3dd75`). / Off unless `sky_ipc.yml`
  turns it on; `rpcs3.skylanders.sock` under `TMPDIR` (TCP 127.0.0.1:28013 on
  Windows); `load`/`remove`/`status`/`clear`, one command a connection; NO
  heartbeat, state, window, surface, button or portal-event verb. / P1 still
  carries ours; leave theirs off (its default). Both can run at once and share
  only `g_skyportal`: with theirs on, another client can fill or clear slots
  behind the controller, and pointing `SKYLANDER_IPC_PATH` at their socket makes
  each unlink the other's. **Open
  question for chotchki (not answered):** should a later bump lean on upstream's
  server, and how much of P1 would that replace?
- **The series applies and doesn't compile.** / Upstream made `int_flip_index`
  private, which no patch context touches. / `STATE`/`HB` read
  `display_ctrl().get_flip_index()` now. Always compile (step 3).
- **`load_skylander` returns `0xFF`** where it used to assert. / Upstream's
  slot-request rework (`733c3dd75`). / P1's `LOAD` answers `ERR portal_full`.
  No test reaches it: the portal has to fill between two lines of `LOAD`.
- **The game window can be replaced mid-game** (read from source, NOT run). /
  Upstream swaps the renderer live (`6424ab6bb`) and closes and reopens the window
  when the backend type changes (`f3921f04f`). / P7's hook clears and is set
  again and P2 republishes a new Vulkan window's handle. Two gaps: a switch to
  OpenGL leaves `WINDOW` answering the dead handle, and after a lost Vulkan
  device P8 hands its one published layer to a second surface, untried. Nothing
  fixes either yet; AY.5's Mac run is where to watch.
- **Mac build: `DBL_DIG` undeclared** in protobuf, pugixml, SoundTouch, OpenAL. /
  `llvm@21`'s libc++ against the 27.3 SDK in C++20: the SDK's `math.h` pulls
  `float.h` in for `INFINITY`/`NAN` only and libc++'s whole-file guard makes the
  real include a no-op. / [`build-mac.sh`](../.ci-local/build-mac.sh) adds
  `-include float.h` ([gotcha 7](../docs/dev/macos-rpcs3-build.md#the-build-gotchas-all-handled-by-the-script)).
  Whether CI's runner meets it is untried.
- **Mac build exits 0 and the binary is WRONG** (video/audio decode). / A linked
  Homebrew `ffmpeg`'s headers (`libavcodec` 63) come before the vendored ones,
  against the vendored static libs (62). / The script now puts the vendored
  headers first and FAILS if `ninja -t deps` names a Homebrew FFmpeg header.
  Homebrew's `png.h` shadows libpng the same way, left alone (both 1.6.59).
- **A failed Mac rebuild reported success with yesterday's binary.** / The script
  tolerates a failing post-link step, and the old binary was still there. / Fixed:
  it deletes the binary before building
  ([`test-build-mac.sh`](../.ci-local/test-build-mac.sh) checks it).
- **The Mac bundle passes "no Homebrew" and starts only beside Homebrew.** / That
  check grepped `otool -L`, which prints dependencies, not rpaths. /
  [`check-macos-bundle.sh`](../tools/check-macos-bundle.sh) reads both.
- **The main checkout's submodule stays on the OLD patched commits** after the
  gitlink move lands, and [`build-mac.sh`](../.ci-local/build-mac.sh) says "already
  applied" and builds the old emulator. / A fast-forward doesn't move a
  submodule, and the script looks for P1's SUBJECT, which didn't change. /
  `git submodule update vendor/rpcs3`, then build.
- **The Windows build dies on a dependency** (`accfecd2d`: about half an hour in,
  in `JITLLVM.cpp`). / The env block is a COPY of upstream's and rots. / Step 8;
  the guard step now fails in seconds (run by hand at this bump, it failed on the
  three stale pins).
- **`git am` says "does not apply" on P8**, or the re-export has one patch
  too many. / One upstream file is CRLF. / Use the apply script, export from the
  normalization commit ([below](#the-crlf-base-commit)).
- **A push during the gated build kills it.** / The workflow's `concurrency`
  cancels in-progress runs, and any push touching its paths (ANYTHING under
  `rpcs3-patches/`, this file and `harness/` included; the gitlink, `.gitmodules`,
  `.gitattributes`, the workflow) starts a run. / Keep
  those paths quiet until it ends.
- **A release ships the OLD emulator, silently.** /
  [`release.yml`](../.github/workflows/release.yml) downloads
  `rpcs3-patched-<pin>` BY NAME, and the old name still exists. / No `v*` tag
  between the pin move and the published binaries with the download names updated
  (step 11). Old savestates also don't load on a new build: the release note has
  to say so (AY.7's will).

Closed, from earlier bumps: the macOS `lipo` failure came from upstream's
`.ci/optimize-mac.sh`, which [`build-mac.sh`](../.ci-local/build-mac.sh) stopped
calling in `172bd0a2`; and "the seams rarely churn, expect the replay to be free"
didn't hold here (P1 needed hands and a compile fix).

### The CRLF base commit

One upstream file in the series set — `rpcs3/Emu/RSX/VK/vkutils/swapchain_macos.hpp` —
is stored CRLF. `git am` strips CR from a patch body before applying (that is
`--no-keep-cr`, the default), so a CRLF source file can never match an LF patch
context and P8 fails with "patch does not apply" on a pristine checkout. [`apply.sh`](apply.sh)
fixes this the only way that is stable across Windows git-bash and Unix: it normalizes
BOTH sides to LF unconditionally, landing the source normalization in one commit
*below* the patch commits. LF compiles identically, and CI's
`HEAD~<#patches>` expected-files check is unaffected because the normalization sits
under that window.

The corollary, and the thing to remember when re-exporting: **the series is generated
against that normalization commit, not against the bare pin.** `git format-patch $PIN`
would emit one patch more. Use `HEAD~<patches>` (step 6).

(Before the 2026-09-20 bump the committed patch files still carried CRLF themselves,
so every local [`apply.sh`](apply.sh) run rewrote them in place and left `rpcs3-patches/` dirty.
They are now pure LF — byte-identical to what `git am` actually consumes, so that
normalization step is a true no-op.)

## Tests

These C++ patches are tested **from Rust** (no C++ test infra added — keeps the
patch shallow). Two layers pin both sides of the IPC contract:

- **Wire contract (CI, no RPCS3):** [`crates/rpcs3-control/src/ipc/proto.rs`](../crates/rpcs3-control/src/ipc/proto.rs) (codec
  unit tests) + [`crates/rpcs3-control/tests/ipc_loopback.rs`](../crates/rpcs3-control/tests/ipc_loopback.rs) (the real
  `IpcPortalDriver` against an in-process fake P1 server).
- **Real emulator (HTPC, `#[ignore]`d):** [`crates/rpcs3-control/tests/live_ipc.rs`](../crates/rpcs3-control/tests/live_ipc.rs)
  drives the patched binary over the socket (listener up, `g_skyportal`
  load/clear, STATE frame counter advancing, window handle published) and
  [`live_state_boot.rs`](../crates/rpcs3-control/tests/live_state_boot.rs) polls
  `STATE` from the socket's first accept through a boot (P10).

**If a patch changes wire behaviour, update the fake server in [`ipc_loopback.rs`](../crates/rpcs3-control/tests/ipc_loopback.rs)
to match** — it doubles as the executable spec the live binary must satisfy.

**P3 has no dedicated test.** It flips a single guest-visible errno on the
offline `connect()` path, and the bug it fixes is gated on a real game's retry
policy — a unit test would only re-assert the constant. It's validated by the
controller's live freeze-repro (the freeze it cures). Called out here per the
project's "no silent caps" rule rather than faking coverage.

## The harness series (dev-only, OpenSpec AZ)

[`harness/`](harness/) is a second series that goes ON TOP of the product series: verbs a test uses to hold the emulator still, look at its screen and feed it input. **[`docs/dev/emu-harness.md`](../docs/dev/emu-harness.md) owns the harness** (the verbs, the CLI, a first run, the hazards); this section is the series itself. It never ships: everything that builds a product emulator ([`apply.sh`](apply.sh), [`rpcs3-patched.yml`](../.github/workflows/rpcs3-patched.yml), [`build-mac.sh`](../.ci-local/build-mac.sh)) globs the top-level `0*.patch` only, and [`release.yml`](../.github/workflows/release.yml) applies nothing, it downloads what that workflow published.

- **H1** ([`0001`](harness/0001-H1-dev-only-capture-and-control-verbs-over-the-P1-so.patch)): `PAUSE_AT`, `RESUME`, `SCREENSHOT`, `SAVESTATE`, `RSXCAP` on P1's socket (2.0's O3 reworked), behind `SKYLANDER_HARNESS=1`.
- **H2** ([`0002`](harness/0002-H2-dev-only-frame-locked-pads-over-the-P1-socket-SKY.patch)): `PAD`, `PAD_CLEAR`, `PAD_STATE` on pads 0 and 1 (2.0's O4 reworked), same gate.
- **H3** ([`0003`](harness/0003-H3-dev-only-no-dialogs-under-SKYLANDER_HARNESS-1.patch)): same gate, no dialog on a fatal error or at startup. The harness refuses a binary without it.
- **Apply order** (the build script does this itself), on a clone outside the repo:

  ```bash
  rpcs3-patches/apply.sh         ~/somewhere/rpcs3   # the product series
  rpcs3-patches/harness/apply.sh ~/somewhere/rpcs3   # H1, H2, H3
  ```

  The harness script refuses a target inside any work tree of this repo (`vendor/rpcs3` included), and a HEAD that isn't the product series' last patch with the rest under it (compared by patch-id, so an older series under the same subjects is refused too).
- **Where it is built:** on the Mac, in a clone outside the repo, never in `vendor/rpcs3` and by no CI lane, with [`harness/build.sh`](harness/build.sh):

  ```bash
  HARNESS_EXE=~/somewhere/install/rpcs3.app/Contents/MacOS/rpcs3 \
    rpcs3-patches/harness/build.sh ~/somewhere/rpcs3
  ```

  It clones (from the URL in [`.gitmodules`](../.gitmodules)), pins, applies both series, builds with [`build-mac.sh`](../.ci-local/build-mac.sh) and installs the `.app` with its identity file beside it. [`harness/test-build.sh`](harness/test-build.sh) checks its refusals against fakes, building nothing.
- **Re-exporting:** `git format-patch` into `harness/` from the commit under H1, the series' own CRLF->LF one (one file H1 touches is CRLF upstream).
- **Wire contract:** the codec in [`verbs.rs`](../tools/emu-harness/src/verbs.rs) and the fake in [`verbs_loopback.rs`](../tools/emu-harness/tests/verbs_loopback.rs), under the same rule as the loopback ([Tests](#tests)).

## License

These patches are a derivative work of RPCS3 and are therefore **GPL-2.0** (RPCS3's
license). The whole repository is GPL-2.0 to match — see `/LICENSE`.
