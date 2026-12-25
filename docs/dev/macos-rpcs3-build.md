# Building the patched RPCS3 on macOS (Apple Silicon)

> Status: **proven 2026-05-31.** The patched RPCS3 builds and runs on macOS
> (`rpcs3 --version` → exit 0, IPC patch compiled in). This reframes the old
> "macOS = mock-only, patched mac RPCS3 is an explicit non-goal" stance
> (PLAN 16.8.1 / CLAUDE.md): the Phase-16 AF_UNIX IPC pivot removed the Windows
> lock-in (UI Automation), so the *same* control path works on macOS/Linux.

## TL;DR — the source, then one command

```sh
git submodule update --init vendor/rpcs3   # fetch it, or MOVE it onto the pin
./.ci-local/build-mac.sh
# → vendor/rpcs3/build/bin/rpcs3.app/Contents/MacOS/rpcs3  (ad-hoc signed)
```

Run the first line on a fresh clone AND after any pin bump: the script initialises
only the submodules inside `vendor/rpcs3`, and it calls a tree patched when P1's
subject is among its last commits (the subject doesn't change with the pin), so a
`vendor/rpcs3` left on an old patched tip is built as it is.

Prereqs: Homebrew + Xcode command line tools. The script installs everything
else (unless told not to, below) and is idempotent. It mirrors upstream
`vendor/rpcs3/.ci/build-mac.sh` but uses Homebrew's Qt instead of the fragile
`qt-downloader`, and static-links Homebrew's `llvm@21` (so the vendored
LLVM/opencv/SDL submodules are skipped).

| Env key | Default | Effect |
| --- | --- | --- |
| `RPCS3_NO_SYSTEM_CHANGES` | `0` | `1` skips every `brew install`/`link`/`unlink` and the `ln`, see below. Anything but `0`/`1` stops the script. |
| `RPCS3_BUILD_JOBS` | build tool's own | Compile jobs. |
| `RPCS3_SMOKE_HOME` | fresh temp dir | `HOME` for the final `--headless --version` run (never the real one). |
| `CCACHE_DIR` | `/tmp/ccache_dir` | |

A build step that fails is tolerated only when this run linked the binary (the
script deletes the last run's first) and the finished bundle needs nothing outside
itself ([below](#the-bundle-has-to-stand-alone)).
[`test-build-mac.sh`](../../.ci-local/test-build-mac.sh) runs the script against
fakes, building nothing; `cargo test --workspace` runs it on a Mac.

## The bundle has to stand alone

A Mac with Homebrew hides a broken bundle: dyld follows an rpath into
`/opt/homebrew` and the emulator starts. Every emulator published before
2026-12-23 was like that and starts on no Mac without the same Homebrew packages
(AY.99 in the [pin bump's tasks](../../openspec/changes/ay-rpcs3-pin-bump/tasks.md)).

- [`relocate-mac-bundle.sh`](../../.ci-local/relocate-mac-bundle.sh) fixes what
  `macdeployqt` leaves (gotcha 5).
- [`check-macos-bundle.sh`](../../tools/check-macos-bundle.sh) fails on any rpath,
  dependency or install id that leads outside the bundle, and on any library the
  bundle's own rpaths don't find. It runs in the build script, in
  [`rpcs3-patched.yml`](../../.github/workflows/rpcs3-patched.yml) before the
  tarball and in [`build-macos-app.sh`](../../tools/build-macos-app.sh) before the
  signing. `otool -L` can't replace it, it doesn't print rpaths.
- [`test-check-macos-bundle.sh`](../../tools/test-check-macos-bundle.sh) tests both
  on tiny compiled bundles.

To see it at runtime, take Homebrew away (`DYLD_PRINT_LIBRARIES=1` after `env`
lists what was loaded, from where):

```sh
sandbox-exec -p '(version 1)(allow default)(deny file-read* (subpath "/opt/homebrew") (subpath "/usr/local"))' \
  /usr/bin/env HOME="$(mktemp -d)" KMP_DUPLICATE_LIB_OK=TRUE \
  path/to/rpcs3.app/Contents/MacOS/rpcs3 --headless --version
```

### The Vulkan driver

A driver is opened by hand, so no load command names it and `macdeployqt` never
copies one: every bundle before 2026-12-23 had the loader and no MoltenVK, and ran
only where Homebrew had it. With no driver RPCS3 falls back to its `Null` renderer
and a game sits in `starting` with `frames=0` and no error in its log (seen on the
harness build, AY.100).

- [`relocate-mac-bundle.sh`](../../.ci-local/relocate-mac-bundle.sh) copies
  `libMoltenVK.dylib` from the `molten-vk` keg (`MOLTENVK_PREFIX` overrides it)
  into `Contents/Frameworks`, and its manifest into
  `Contents/Resources/vulkan/icd.d` naming the library relative to the manifest,
  as upstream's `.ci/deploy-mac.sh` does.
- The check fails a bundle with a loader and no manifest, and a manifest whose
  `library_path` isn't a relative path to a Mach-O inside the bundle.
- The loader reads the bundle's manifests first and THEN the system's, Homebrew's
  among them, so on a Mac with `molten-vk` it loaded both MoltenVKs (and the
  Objective-C runtime warns about the same classes twice). The product's launch
  sets `VK_LOADER_SEARCH_ONLY_IN_BUNDLE=1` for a bundle that has a manifest
  ([`process_unix.rs`](../../crates/rpcs3-control/src/process_unix.rs)). A run of
  the binary by hand doesn't get it.
- The bundle carries no licence text for MoltenVK (Apache-2.0), nor for any other
  library in it (AY.120).

## Building another tree

```sh
./.ci-local/build-mac.sh ~/somewhere/rpcs3   # → ~/somewhere/rpcs3/build/bin/rpcs3.app
```

[`build-mac.sh`](../../.ci-local/build-mac.sh) builds a checkout it is pointed at
as it stands: the P-series has to be in its history already, and nothing is
patched. With no argument it is the product's build of `vendor/rpcs3`, as above.
The dev-only harness emulator is built this way, by
[`rpcs3-patches/harness/build.sh`](../../rpcs3-patches/harness/build.sh) (see the
[patch README](../../rpcs3-patches/README.md#the-harness-series-dev-only-openspec-az)).

## Building without changing the Mac

On a machine someone is using, the install steps are not free (the `unlink`
takes the `ffmpeg` command off the `PATH`):

```sh
RPCS3_NO_SYSTEM_CHANGES=1 RPCS3_BUILD_JOBS=4 ./.ci-local/build-mac.sh
```

The script then only reads: which formulae are installed, whether each Qt6
component resolves under `$(brew --prefix)/lib/cmake`, whether
protobuf/ffmpeg/fmt are linked, whether the MoltenVK `libvulkan` link exists. It
prints one `differs:` line per thing the skipped steps would have changed and
builds anyway. It installs nothing, so a missing formula has to be installed by
hand.

Measured 2026-12-22 (pin `717274790b`, 4 jobs, `llvm@21` 21.1.8, SDK 27.3, Qt
6.12.1): 638 s from a fresh clone with an empty ccache (load 4.7 at the start,
11.3 at the end), one difference (`ffmpeg` linked, which the `-I` in gotcha 3
covers).

## What changed for a Mac builder at pin `717274790b`

- **OpenCV is gone upstream.** `-DUSE_SYSTEM_OPENCV=ON` is now reported as an
  unused variable. The script still passes it and installs `opencv@4`, kept
  until CI has built without them (nothing has yet: OpenSpec AY.132).
  The bundle holds no `libomp.dylib` any more. `--version` runs without gotcha
  6's `KMP_DUPLICATE_LIB_OK`; booting a game without it is untested.
- **FFmpeg is a prebuilt** that `cmake` downloads at configure time
  (`RPCS3/ffmpeg-core`, static libs + headers, `libavcodec` 62).
- **Vulkan is MoltenVK** (`USE_SYSTEM_MVK=ON`, loader
  `$(brew --prefix)/lib/libvulkan.dylib` 1.4.370). The bundle carries both
  ([the Vulkan driver](#the-vulkan-driver)). Upstream also added
  KosmicKrisp for arm64 Macs, which this script doesn't build.
- **Deployment target** stays 14.4 here, upstream's own Mac script says 15.0.

## Why "how bad is it" turned out **not bad**

The control layer was already cross-platform before any of this:

| Layer | State on macOS |
| --- | --- |
| `IpcPortalDriver` (AF_UNIX, the portal control transport) | **Already cross-platform + proven green** — `cargo test -p skylander-rpcs3-control --test ipc_loopback` passes (real driver ↔ real socket). |
| P1 patch (emulator-side AF_UNIX listener) | Portable POSIX sockets behind `#ifdef _WIN32`; socket path/env (`SKYLANDER_IPC_PATH`, `/tmp/rpcs3-skylander.sock`) **matches the Rust `default_socket_path()` exactly**. |
| P2 patch (borderless window + handle) | Qt-portable; the only Windows-specific bit (`SetWindowPos` z-order) is `#ifdef _WIN32`. |
| Building the patched binary | The actual work — pure environment plumbing, now captured in `.ci-local/build-mac.sh`. |

The remaining code gap *was* the **process lifecycle** (`RpcsProcess`), which
was Windows-only and `bail!`'d on non-Windows. **Closed 2026-06-01 (PLAN
16.11):** `UnixRpcsProcess` is now wired into the `RpcsProcess` enum (the `Unix`
variant) and `BootDirect`'s IPC spawn path is cross-platform, so the IPC driver
(the Mac's default) drives the patched Mac binary as it does the Windows one. See
"Running the server against the patched Mac binary" below.

## The build gotchas (all handled by the script)

These cost real iteration; the script encodes the fixes:

1. **Submodules (~2.4 GB).** A full recursive checkout also pulls RPCS3's
   vendored LLVM (~1.9 GB) which we **don't need** (we static-link brew
   `llvm@21`). The script pulls only the needed submodules (upstream's
   `awk … !/llvm/ && !/opencv/ && !/SDL/` filter).

2. **Homebrew Qt is split kegs.** RPCS3's `find_package(Qt6 COMPONENTS …)`
   resolves sub-components as *siblings of `Qt6_DIR`* with `NO_DEFAULT_PATH`, so
   every component's cmake config must co-locate. Fix: `brew unlink qt` (the
   monolithic umbrella) + `brew link --overwrite --force` each split formula
   (`qtbase qtsvg qtmultimedia qtdeclarative qtimageformats qttools`), then point
   `Qt6_DIR` at the **aggregate** `$(brew --prefix)/lib/cmake/Qt6`. Symptom if
   wrong: `cmake` configures but the *generate* step fails with
   `Qt6::Multimedia … target was not found`.

3. **Vendored vs brew protobuf/ffmpeg/fmt.** RPCS3 compiles pre-generated
   `*.pb.h` gencode (protobuf **33.4**) against its vendored protobuf. Homebrew's
   protobuf (35.0) leaks via `$(brew --prefix)/include` ahead of the vendored
   copy → `error: "Protobuf C++ gencode is built with an incompatible version"`.
   Fix: `brew unlink protobuf ffmpeg fmt` so the vendored copies win
   (`USE_SYSTEM_FFMPEG=OFF`). **Configure with these already unlinked** — a stale
   `build/CMakeCache.txt` that baked `/opt/homebrew/bin/protoc` re-triggers it.

   **A linked brew `ffmpeg` mismatches silently.** `/opt/homebrew/include` is
   searched before the vendored headers, so RPCS3 compiles against
   `libavcodec` 63, links the vendored 62, and the build exits 0. The script puts
   `-I3rdparty/ffmpeg/include` in the C++ flags (searched before any
   `-isystem`), marks those headers system with `--system-header-prefix=libav` /
   `libsw` (else their C casts hit `-Werror=old-style-cast`), and fails the run
   if `ninja -t deps` shows a Homebrew FFmpeg header. Homebrew's `png.h` shadows
   the vendored libpng the same way, left alone: both are 1.6.59.

4. **MoltenVK Vulkan loader.** cmake's Vulkan check wants
   `$VULKAN_SDK/lib/libvulkan.dylib`; the script symlinks the real loader into
   the MoltenVK keg (upstream does the same).

5. **macdeployqt leaves an invalid signature → `SIGKILL (Code Signature
   Invalid)` at launch.** The `rpcs3` target's `macdeployqt` POST_BUILD step
   (rpcs3/CMakeLists.txt) copies Qt + MoltenVK/abseil/brotli into
   `Contents/Frameworks` and rewrites their install names, which **invalidates
   those dylibs' existing (brew) code signatures**. dyld then SIGKILLs the
   process while mapping a tampered page (crash report: `EXC_BAD_ACCESS …
   SIGKILL (Code Signature Invalid)`, `namespace CODESIGNING`) — this is the
   "rpcs3 closed unexpectedly" dialog. **Fix, after the build:**
   [`relocate-mac-bundle.sh`](../../.ci-local/relocate-mac-bundle.sh) rewrites each
   Homebrew install id and bundled dependency (`/opt/homebrew` or `/usr/local`) to
   `@executable_path/../Frameworks`, deletes every rpath in the bundle, gives
   `rpcs3` that folder as its only one, then re-signs the whole bundle ad-hoc, last
   because `install_name_tool` breaks signatures. A dependency that isn't in the
   bundle prints a `WARNING` and fails the check that follows. (Until 2026-12-23
   the script added the rpath only if a grep didn't find that path anywhere in
   `otool -l`, where every relocated dependency has it, so it could skip the add.)

   Ad-hoc is for local runs, the release does the Developer ID signing.
   [`release.yml`](../../.github/workflows/release.yml) downloads the published
   emulator (`rpcs3-patched-<pin>`, the pin read from the `vendor/rpcs3`
   gitlink) and
   [`build-macos-app.sh`](../../tools/build-macos-app.sh) nests it at
   `Contents/Resources/rpcs3/RPCS3.app` and signs it inside-out (hardened
   runtime, JIT entitlements on `rpcs3`), then the launcher. The workflow
   notarizes and staples the `.dmg`. The `.app` inside isn't stapled itself and
   the `.tar.gz` beside it is unsigned and holds no emulator, so it runs the mock.

6. **Duplicate OpenMP runtime → `OMP: Error #15` abort.** With the signature
   fixed, `rpcs3 --version` first aborted (exit 134): `multiple copies of the
   OpenMP runtime have been linked` — RPCS3's static `llvm@21` OpenMP + the
   bundle's `libomp.dylib`. **Fix (verified): `KMP_DUPLICATE_LIB_OK=TRUE` in the
   launch env → `rpcs3 --version` exits 0** (`RPCS3 0.0.40-local_build Alpha`).
   `UnixRpcsProcess::spawn` sets it on macOS so the spawned emulator inherits it;
   the clean fix is to de-duplicate `libomp` in the bundle (distribution polish).
   This is an upstream-RPCS3-macOS runtime quirk, **not** part of the IPC control
   work — it gated a clean launch, not the build or the architecture.
   At `717274790b` the bundle holds no `libomp.dylib` (see "What changed"); the
   script still sets the key.

7. **`float.h` goes empty (`llvm@21`, SDK 27.3, C++20).** C++20 turns clang's
   `modules` feature on, the SDK's `math.h` then includes `float.h` for
   `INFINITY`/`NAN` only, and libc++ 21's `float.h` has a whole-file guard, so
   the later real include does nothing (`DBL_DIG` undeclared in protobuf,
   pugixml, SoundTouch and OpenAL). Probe with
   `$(brew --prefix)/opt/llvm@21/bin/clang++ -std=gnu++20 -fsyntax-only` on
   `#include <math.h>`, `#include <float.h>`, `int a = DBL_DIG;`. The script adds
   `-include float.h` to the C++ flags, which names no SDK.

## Known non-blocking warning: deployment target

Link warnings: `object file (…libLLVM…) was built for newer 'macOS' version
(27.0) than being linked (14.4)`, and the same for Homebrew's dylibs (1345
`ld: warning` lines on 2026-12-22).

- The binary is stamped `minos 14.4`. Whether it runs on 14.4 is **untested**:
  only this Mac has run it. CI's runner has its own Homebrew bottles.

## What's proven vs pending (on this Mac)

**At today's pin (`717274790b`) the build boots Giants because of P9** (the
[patch series](../../rpcs3-patches/README.md)). Without it every boot dies with
`SIGTRAP` in SPU LLVM code before the first frame: upstream's
[#20231](https://github.com/RPCS3/rpcs3/pull/20231) (`cd6dc03ea`) made the ARM64
frame pass put a trap behind two calls that do return.

Proven at `717274790b` with P1 to P11 (2026-12-23, M3 Max, MoltenVK; numbers in
AY.5 and AY.90 of the
[pin bump's tasks](../../openspec/changes/ay-rpcs3-pin-bump/tasks.md)):
- ✅ Patched RPCS3 **builds** (`.ci-local/build-mac.sh` → exit 0), the bundle
  passes its check, and `--headless --version` runs with Homebrew out of reach.
- ✅ Giants **boots to playable** from an empty cache and a warm one, ~60 fps
  warm, `Safe`, `Mega` and `Giga` block sizes, ten minutes with no crash.
- ✅ `live_launch` and `live_ipc` pass, `LOAD` and `CLEAR` reach the game, P8
  publishes a surface.
- ✅ Controller half (`ipc_loopback` green, against a fake emulator).

Proven at older pins only, on an M3 Max:
- ✅ `927e2492e`: live with a game, ~60fps, and the 2× surface (2560×1440)
  through a cold boot, no crash ([`PLAN_ARCHIVE.md`](../../PLAN_ARCHIVE.md),
  Phases 16 and S).
- ✅ `09d602fd5` (the pin in the tree at both commits, neither message names it):
  the signed launcher showed the signed emulator's surface under the hardened
  runtime (`1aa187bf`, 2026-06-26), and Swap Force booted to playable over IPC
  (`609b7ab8`, 2026-06-28).

The published `717274790b` tarball (the one the next release bundles) starts and
boots Giants to playable with Homebrew denied (2026-12-24, AY.101): the whole
`live_launch` run, 54.7 fps over 60 s from an empty cache, the bundle's MoltenVK
the only one loaded.

`accfecd2d`, which v1.10.0 bundles, has never reached a playable
game. The published binary was tried on 2026-12-23: as downloaded it doesn't start
(its OpenCV is looked up in Homebrew, not in the bundle, AY.99), and with its own
libraries put in reach it died at 18 s on a Metal assertion in the default shader
mode (AY.90).

Pending:
- ⏳ A launcher hosting the P8 surface at today's pin (the surface was published
  with nobody attached).
- ⏳ Gameplay: no run gave the game input, and upstream's
  [#20216](https://github.com/RPCS3/rpcs3/issues/20216) (a crash right after
  loading into play) isn't ruled out.
- ✅ Giants boots to playable with `/opt/homebrew` and `/usr/local` denied, on the
  bundle's own MoltenVK (AY.100).
- ⏳ A game boot without `KMP_DUPLICATE_LIB_OK` (gotcha 6).
- ⏳ The signed `.dmg` end to end on a CLEAN Mac (install, wizard, Giants): no run
  is recorded (U.7 in [`PLAN_ARCHIVE.md`](../../PLAN_ARCHIVE.md) is unticked).

## Running the server against the patched Mac binary

**IPC is the Mac's default.** A dev `cargo run` with no
`SKYLANDER_PORTAL_DRIVER` in `.env.dev` spawns and supervises the patched binary
over AF_UNIX, as on Windows ([`config.rs`](../../crates/server/src/config.rs));
`mock` is the demo override. Dev builds read that key from `.env.dev` only, one
exported in the shell is ignored.

The shipped app carries the emulator and picks at every launch: the mock when
demo mode was chosen in setup (`demo_chosen` in `config.json`) or the environment
variable `SKYLANDER_PORTAL_DRIVER=mock` is set, else IPC when
`Contents/Resources/rpcs3/RPCS3.app` is there, else the mock. The `driver_kind` in
`config.json` doesn't count, and nor does a saved `config_dir` under IPC: the
emulator's one folder (below) is used. (Before v1.9.19, 2026-06, the Mac defaulted to the mock and
shipped no emulator.)

In `.env.dev`:

```sh
# The patched binary built by .ci-local/build-mac.sh:
RPCS3_EXE=/abs/path/to/vendor/rpcs3/build/bin/rpcs3.app/Contents/MacOS/rpcs3
# Where the SERVER reads games.yml and writes config.yml. Name the folder the
# emulator uses (below), spelled out: no ~, no $HOME, no quotes.
RPCS3_CONFIG_DIR=/Users/<you>/Library/Application Support/rpcs3
# DATA_ROOT defaults to ./data (tracked assets); never point it at ./dev-data
```

**The Mac emulator ignores `RPCS3_CONFIG_DIR`.** Upstream reads it on Windows
only (`fs::get_config_dir`, `Utilities/File.cpp`, at `717274790b`) and no patch
changes that, so the Mac build uses `$HOME/Library/Application Support/rpcs3/`
(unless a `portable/` folder sits beside `rpcs3.app`). The server does obey the
key, and left unset it looks beside the executable, where there's no
`games.yml`. So this run uses your real RPCS3 folder, and the server sets three
`Net` keys in its `config.yml` at startup
([`rpcs3_config.rs`](../../crates/server/src/rpcs3_config.rs)).

Then `cargo run -p skylander-server`. On `/api/launch` the server runs
`rpcs3 --no-gui <EBOOT.BIN>` with `SKYLANDER_IPC_PATH`,
`SKYLANDER_BORDERLESS=1`, `RPCS3_CONFIG_DIR` (with a trailing separator, which
only Windows needs), `KMP_DUPLICATE_LIB_OK=TRUE` and, for a bundle that holds its
own Vulkan driver, `VK_LOADER_SEARCH_ONLY_IN_BUNDLE=1` set
([`process_unix.rs`](../../crates/rpcs3-control/src/process_unix.rs)), waits on
the IPC `STATE` liveness signal (status=running + frames advancing + compile
complete), then drives load/clear over the socket.

The emulator leads a process group of its own, and dropping its handle (a launch
that fails or times out, a replaced process) SIGKILLs that group, as the Job
Object does on Windows. A terminal's Ctrl-C no longer reaches it directly: the
server passes SIGINT, SIGTERM, SIGHUP and SIGQUIT on. The launcher window
closing and SHUT DOWN end it too (`end_emulators`, openspec AX.101). A quit that
drops nothing (Cmd-Q, a logout's quit: AppKit ends the process with `exit()`)
kills it from an `atexit` hook, and a main-thread panic from the panic hook
(openspec AX.121).

Nothing runs in a server that is SIGKILLed (Force Quit) or aborts, and a signal
is passed on once with no SIGKILL behind it. For those each launch is written
down under the runtime root (`emulators/<pid>.emulator`: the emulator's and the
launcher's pid and start time, and the emulator's executable) and the next start
of the same install ends it. It signals only a process whose pid, start time and
executable all match (the group that process leads), before the config is read or
setup opens, never while the launcher that
wrote the record still runs, and it never looks for one by name. **Until that
next start the emulator keeps running**, with no window of its own and its sound
on, and nothing watches it; Activity Monitor or a logout ends it.

## The game window on macOS

**The game draws inside the launcher window**, there's no second window.
`SKYLANDER_BORDERLESS=1` makes P8 render into a `CAMetalLayer`, publish it as a
`CAContext` id over IPC and never show RPCS3's own window. The launcher hosts
that layer with `CALayerHost`
([`compositor.rs`](../../crates/server/src/compositor.rs)), in TV and Desktop
modes both. The surface is 1280×720, or 2560×1440 with the 2× render setting
(`RENDER_2X=1` in a dev `.env.dev`, read at launcher boot). (Until 2026-06-24
the Mac showed a normal RPCS3 window beside the launcher.)

## Remaining follow-ons

1. **Distribution polish:** the build targets macOS 14.4 while the launcher's
   `Info.plist` says 11.0, the `KMP_DUPLICATE_LIB_OK` workaround can go if a game
   boots without it, and the `.app` could be stapled itself (a TODO in
   [`build-macos-app.sh`](../../tools/build-macos-app.sh)).
