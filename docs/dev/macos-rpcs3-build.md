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
script deletes the last run's first).
[`test-build-mac.sh`](../../.ci-local/test-build-mac.sh) runs the script against
fakes, building nothing; `cargo test --workspace` runs it on a Mac.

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
  until CI has built without them (PLAN AY.6).
  The bundle holds no `libomp.dylib` any more. `--version` runs without gotcha
  6's `KMP_DUPLICATE_LIB_OK`; booting a game without it is untested.
- **FFmpeg is a prebuilt** that `cmake` downloads at configure time
  (`RPCS3/ffmpeg-core`, static libs + headers, `libavcodec` 62).
- **Vulkan is MoltenVK** (`USE_SYSTEM_MVK=ON`, loader
  `$(brew --prefix)/lib/libvulkan.dylib` 1.4.370). Upstream also added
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
variant) and `BootDirect`'s IPC spawn path is cross-platform, so
`SKYLANDER_PORTAL_DRIVER=ipc` drives the patched Mac binary the same way it
drives Windows. See "Running the server against the patched Mac binary" below.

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
   "rpcs3 closed unexpectedly" dialog. **Fix: re-sign the whole bundle ad-hoc**
   after the build (`codesign --force --deep --sign - rpcs3.app`); the script
   does this (plus an idempotent `install_name_tool -add_rpath
   @executable_path/../Frameworks` so the bundle's own copies are preferred).
   Distribution (Developer ID) signing is a separate TODO.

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

Proven (the last two at the old pin; at `717274790b` only the build and
`--version` are, 2026-12-22):
- ✅ Patched RPCS3 **builds** (`.ci-local/build-mac.sh` → exit 0).
- ✅ Binary is **patched** (`rpcs3-skylander.sock` present) and **runs**
  (`--version` exit 0). `.app` bundles Qt6 + MoltenVK via `@rpath`.
- ✅ Controller half end-to-end (`ipc_loopback` green) + socket path agreement.

Pending (needs a Skylanders game + firmware, which this Mac lacks):
- ⏳ Full emulator-side `LOAD`/`CLEAR` handshake. The P1 listener only starts in
  the `usb_device_skylander` ctor — i.e. **after a Skylanders game boots** and
  opens the USB peripheral. Without a game the socket never binds, so a live
  `LOAD`/`CLEAR` can't be exercised here. Provable on the HTPC / a Mac with a
  game (mirror `tests/live_ipc.rs`).

## Running the server against the patched Mac binary

The wiring (PLAN 16.11) is done — `SKYLANDER_PORTAL_DRIVER=ipc` on macOS spawns
and supervises the real patched binary over AF_UNIX, exactly like Windows. The
macOS *compiled default* stays `Mock` (Mac doesn't bundle a patched RPCS3 yet),
so IPC is **opt-in via env**. In `.env.dev` (dev-tools build):

```sh
SKYLANDER_PORTAL_DRIVER=ipc
# The patched binary built by .ci-local/build-mac.sh:
RPCS3_EXE=/abs/path/to/vendor/rpcs3/build/bin/rpcs3.app/Contents/MacOS/rpcs3
# RPCS3's data/config root: holds dev_flash (firmware) + config/games.yml.
# May live apart from the exe; defaults to the exe's parent if unset.
RPCS3_CONFIG_DIR=/abs/path/to/your/rpcs3-config-root
# DATA_ROOT defaults to ./data (tracked assets); never point it at ./dev-data
```

Then `cargo run -p skylander-server`. On `/api/launch` the server runs
`rpcs3 --no-gui <EBOOT.BIN>` with `SKYLANDER_IPC_PATH` + `RPCS3_CONFIG_DIR` set,
waits on the IPC `STATE` liveness signal (status=running + frames advancing +
compile complete), then drives load/clear over the socket. `RPCS3_CONFIG_DIR`
gets a trailing separator appended automatically (the 16.9.5a `get_config_dir`
gotcha is cross-platform — RPCS3 normalises `\`→`/` then strips the last
component, so a bare dir would otherwise lose a level and trigger the firmware
"welcome" wizard).

**Out of scope on macOS (PLAN 16.11):** window coordination (z-order /
positioning) is Win32-only, so the borderless `SKYLANDER_BORDERLESS` env is *not*
set on Mac — RPCS3 shows a normal decorated, movable game window that coexists
with the egui launcher as a plain sibling. Portal control over IPC is the
cross-platform value; window choreography stays Windows-only.

## Remaining follow-ons (backlog)

1. **Live test** against a real game (a Mac with a Skylanders title) to close the
   `LOAD`/`CLEAR` gap end-to-end — mirror `crates/rpcs3-control/tests/live_ipc.rs`
   / `live_launch.rs`. The P1 listener only binds after a Skylanders game boots
   and opens the USB peripheral, so a live handshake needs game + firmware.
2. **Distribution polish:** pin one `CMAKE_OSX_DEPLOYMENT_TARGET`, de-dup
   `libomp` in the bundle (drops the `KMP_DUPLICATE_LIB_OK` workaround), and
   Developer-ID `.app` codesigning / notarization.
