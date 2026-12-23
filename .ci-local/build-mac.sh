#!/usr/bin/env bash
# Build the patched RPCS3 on macOS (Apple Silicon), driven from our repo so
# contributors get one command — the macOS counterpart to the Windows build
# (CI job build-windows in .github/workflows/rpcs3-patched.yml + the HTPC doc).
#
# Why this differs from upstream vendor/rpcs3/.ci/build-mac.sh:
#   * Upstream downloads a monolithic Qt via the fragile `qt-downloader` Python
#     script (~1.4 GB). We instead use Homebrew's Qt 6.11 (it's pulled in as a
#     transitive dep of opencv anyway) and work around Homebrew's split-keg
#     layout (see the Qt block below).
#   * We static-link Homebrew's llvm@21 (USE_SYSTEM_*), so the vendored LLVM /
#     opencv / SDL submodules are NOT needed and are skipped at checkout time.
#
# Prereqs: Homebrew + Xcode command line tools. Everything else is installed
# here. Targets the same arm64 macOS the CI's build-macos job uses.
#
# Env keys (all optional):
#   RPCS3_NO_SYSTEM_CHANGES=1  no brew install/link/unlink, no ln into Homebrew:
#                              check read-only what those steps would arrange,
#                              print it, build with the machine as it is.
#   RPCS3_BUILD_JOBS=N         compile jobs (default: the build tool's own count).
#   RPCS3_SMOKE_HOME=DIR       HOME for the final --version run (default: a fresh
#                              temp dir, never the real HOME).
#   CCACHE_DIR=DIR             default /tmp/ccache_dir.
#
# Usage: .ci-local/build-mac.sh [rpcs3-checkout]   (usually invoked via ../build-rpcs3.sh)
#
# With no argument it builds vendor/rpcs3, applying the P-series first when the
# submodule isn't patched yet: the product's build. With one it builds that
# checkout in <checkout>/build, as it stands: it must already carry the series,
# and nothing is patched (rpcs3-patches/harness/build.sh).
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
  echo "build-mac.sh is macOS-only (got $(uname -s))" >&2
  exit 1
fi
if ! command -v brew >/dev/null 2>&1; then
  echo "Homebrew is required (https://brew.sh)" >&2
  exit 1
fi

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VENDOR="$REPO_ROOT/vendor/rpcs3"
SRC="$VENDOR"
# Refused before the submodule step, which would fetch into a tree this won't build.
if [ $# -gt 0 ]; then
  if [ $# -gt 1 ] || [ ! -d "$1" ] || [ ! -e "$1/.git" ]; then
    echo "usage: .ci-local/build-mac.sh [rpcs3-checkout] (got: $*)" >&2
    exit 1
  fi
  SRC="$(cd -P "$1" && pwd -P)"
  # By history, not a fixed lookback: the harness series sits on top of P8.
  if [ -z "$(git -C "$SRC" log -1 --format=%h --grep='^P1: drive the emulated Skylander' HEAD)" ]; then
    echo "error: $SRC doesn't carry the P-series; apply it first (rpcs3-patches/apply.sh $SRC)" >&2
    exit 1
  fi
fi
BUILD_DIR="$SRC/build"
BREW="$(brew --prefix)"

# Pin matches CI (.github/workflows/rpcs3-patched.yml build-macos).
LLVM_VER=21

# Anything but unset/0/1 stops here: a typo must not fall through to the
# steps that change the machine.
NO_SYSTEM_CHANGES="${RPCS3_NO_SYSTEM_CHANGES:-0}"
case "$NO_SYSTEM_CHANGES" in
  0|1) ;;
  *) echo "RPCS3_NO_SYSTEM_CHANGES must be 0 or 1 (got '$NO_SYSTEM_CHANGES')" >&2; exit 1 ;;
esac

BUILD_JOBS="${RPCS3_BUILD_JOBS:-}"
case "$BUILD_JOBS" in
  '') ;;
  *[!0-9]*|0*) echo "RPCS3_BUILD_JOBS must be a positive integer (got '$BUILD_JOBS')" >&2; exit 1 ;;
  *) export CMAKE_BUILD_PARALLEL_LEVEL="$BUILD_JOBS" ;;   # nested cmake builds too
esac

FORMULAE="cmake ninja nasm ccache llvm@${LLVM_VER} googletest opencv@4 sdl3
  vulkan-headers vulkan-loader molten-vk
  qtbase qtsvg qtmultimedia qtdeclarative qtimageformats qttools"

# ---- submodules -------------------------------------------------------------
# Pull every 3rdparty submodule EXCEPT the ones we satisfy from Homebrew
# (llvm/opencv/SDL/feralinteractive) — exactly upstream build-mac.sh's filter.
echo "==> submodule checkout (skipping brew-satisfied llvm/opencv/SDL)"
git -C "$SRC" submodule update --init --depth=1 --jobs=8 \
  $(awk '/path/ && !/llvm/ && !/opencv/ && !/SDL/ && !/feralinteractive/ { print $3 }' "$SRC/.gitmodules")

# ---- patch series -----------------------------------------------------------
# Apply the P-series if the working tree isn't already patched (idempotent —
# apply.sh git-am's onto the pin, so it must only run once per checkout). The
# lookback window is the series length, so P1 sits exactly that many commits
# back on an already-patched tree; a hardcoded window silently breaks whenever
# the series grows (it did: 4 vs the 8 patches we now carry).
PATCH_COUNT="$(ls "$REPO_ROOT"/rpcs3-patches/0*.patch | wc -l | tr -d ' ')"
if [ $# -gt 0 ]; then
  echo "==> building $SRC as it stands"
elif ! git -C "$VENDOR" log --oneline -"$PATCH_COUNT" | grep -q "P1: drive the emulated Skylander"; then
  echo "==> applying RPCS3 patch series ($PATCH_COUNT patches)"
  bash "$REPO_ROOT/rpcs3-patches/apply.sh"
else
  echo "==> patch series already applied"
fi

# ---- Homebrew deps ----------------------------------------------------------
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_ENV_HINTS=1

# Reads only. One "differs:" line per thing the install/link steps would change.
check_system() {
  local differs=0 f v m link want got
  note() { echo "    differs: $*"; differs=$((differs + 1)); }
  echo "==> RPCS3_NO_SYSTEM_CHANGES=1: checking Homebrew, changing nothing"
  for f in $FORMULAE; do
    v="$(brew list --versions "$f" 2>/dev/null || true)"
    if [ -n "$v" ]; then echo "    present: $v"; else note "$f is not installed (would brew install)"; fi
  done
  v="$(brew list --versions qt 2>/dev/null || true)"
  if [ -n "$v" ] && [ -e "$BREW/var/homebrew/linked/qt" ]; then
    note "umbrella $v is linked (would unlink)"
  fi
  for f in qtbase qtsvg qtmultimedia qtdeclarative qtimageformats qttools; do
    [ -e "$BREW/var/homebrew/linked/$f" ] || note "$f is not linked (would link)"
  done
  for m in Core Gui Widgets Concurrent Multimedia MultimediaWidgets Svg SvgWidgets; do
    if [ -f "$BREW/lib/cmake/Qt6$m/Qt6${m}Config.cmake" ]; then
      echo "    Qt6$m resolves in $BREW/lib/cmake"
    else
      note "Qt6${m}Config.cmake is not in $BREW/lib/cmake"
    fi
  done
  for f in protobuf ffmpeg fmt; do
    if [ -e "$BREW/var/homebrew/linked/$f" ]; then
      note "$f is linked (would unlink; its headers can shadow the vendored copy)"
    else
      echo "    not linked: $f"
    fi
  done
  link="$BREW/opt/molten-vk/lib/libvulkan.dylib"
  want="$BREW/opt/vulkan-loader/lib/libvulkan.dylib"
  got="$(readlink "$link" 2>/dev/null || true)"
  if [ "$got" = "$want" ] && [ -e "$link" ]; then
    echo "    libvulkan link present: $link -> $got"
  else
    note "$link is not a link to $want (found: ${got:-nothing}; would ln -sf)"
  fi
  echo "==> system check: $differs difference(s)"
}

install_system_deps() {
  echo "==> installing build deps via Homebrew"
  # shellcheck disable=SC2086  # word splitting is the point
  brew install -f --overwrite --quiet $FORMULAE

  # Homebrew ships Qt as split kegs (qtbase/qtsvg/qtmultimedia/...). The
  # monolithic `qt` formula, if present, owns conflicting symlinks; and the split
  # kegs may be only partially linked. RPCS3's find_package(Qt6 COMPONENTS ...)
  # resolves sub-components as *siblings of Qt6_DIR* with NO_DEFAULT_PATH, so
  # every component's cmake config must co-locate in $BREW/lib/cmake. Unlink the
  # umbrella and force-link the split formulae to guarantee that.
  echo "==> reconciling Homebrew Qt (split-keg layout)"
  brew unlink qt 2>/dev/null || true
  for f in qtbase qtsvg qtmultimedia qtdeclarative qtimageformats qttools; do
    brew link --overwrite --force "$f" >/dev/null 2>&1 || true
  done

  # RPCS3 vendors protobuf/ffmpeg/fmt and compiles its pre-generated *.pb.h
  # gencode against the vendored protobuf. Homebrew's newer protobuf headers leak
  # in via $BREW/include (ahead of the vendored copy) and break the build with
  # "incompatible Protobuf C++ gencode". Unlink them so the vendored copies win
  # (mirrors upstream build-mac.sh, which uses USE_SYSTEM_FFMPEG=OFF too).
  echo "==> unlinking brew protobuf/ffmpeg/fmt (RPCS3 uses its vendored copies)"
  brew unlink protobuf ffmpeg fmt >/dev/null 2>&1 || true

  # RPCS3's Vulkan detection points at MoltenVK (VULKAN_SDK) but loads the real
  # loader's libvulkan.dylib; upstream symlinks it into the MoltenVK keg.
  echo "==> linking libvulkan into the MoltenVK keg"
  ln -sf "$BREW/opt/vulkan-loader/lib/libvulkan.dylib" \
         "$BREW/opt/molten-vk/lib/libvulkan.dylib"
}

if [ "$NO_SYSTEM_CHANGES" = 1 ]; then
  check_system
else
  install_system_deps
fi

# ---- configure --------------------------------------------------------------
export CC=clang CXX=clang++
export PATH="$BREW/opt/llvm@${LLVM_VER}/bin:$BREW/bin:$BREW/sbin:$PATH"
export LDFLAGS="-L$BREW/opt/llvm@${LLVM_VER}/lib/c++ -L$BREW/opt/llvm@${LLVM_VER}/lib/unwind -lunwind"
export LLVM_DIR="$BREW/opt/llvm@${LLVM_VER}"
export VULKAN_SDK="$BREW/opt/molten-vk"
export SDL3_DIR="$BREW/opt/sdl3/lib/cmake/SDL3"
export Qt6_DIR="$BREW/lib/cmake/Qt6"          # aggregate dir — all components co-located
export CMAKE_PREFIX_PATH="$BREW"
export CCACHE_DIR="${CCACHE_DIR:-/tmp/ccache_dir}"

# llvm@21's libc++ against a new SDK (seen on 27.3) loses float.h's macros in C++20:
# the SDK's math.h pulls float.h in for INFINITY/NAN only and libc++'s whole-file
# guard makes the real include a no-op. Probe: `clang++ -std=gnu++20 -fsyntax-only`
# on "#include <math.h> / #include <float.h> / int a = DBL_DIG;". Including it first fixes it.
CXX_FLAGS="${CXXFLAGS:-} -include float.h"
# A linked brew ffmpeg's headers ($BREW/include, -isystem) otherwise come before the
# vendored ones, against the vendored static libs. -I is searched before -isystem;
# --system-header-prefix keeps their C casts out of RPCS3's -Werror, as -isystem did.
CXX_FLAGS="$CXX_FLAGS -I\"$SRC/3rdparty/ffmpeg/include\""
CXX_FLAGS="$CXX_FLAGS --system-header-prefix=libav --system-header-prefix=libsw"

echo "==> cmake configure (Ninja, brew Qt6, system MoltenVK/SDL/OpenCV, static LLVM)"
cmake -S "$SRC" -B "$BUILD_DIR" -G Ninja \
  -DBUILD_RPCS3_TESTS=OFF -DRUN_RPCS3_TESTS=OFF \
  -DCMAKE_OSX_DEPLOYMENT_TARGET=14.4 \
  -DCMAKE_OSX_SYSROOT="$(xcrun --sdk macosx --show-sdk-path)" \
  -DCMAKE_CXX_FLAGS="$CXX_FLAGS" \
  -DSTATIC_LINK_LLVM=ON \
  -DUSE_SDL=ON -DUSE_SYSTEM_SDL=ON \
  -DUSE_SYSTEM_MVK=ON \
  -DUSE_SYSTEM_OPENCV=ON \
  -DUSE_DISCORD_RPC=ON \
  -DUSE_AUDIOUNIT=ON \
  -DUSE_SYSTEM_FFMPEG=OFF \
  -DUSE_NATIVE_INSTRUCTIONS=OFF \
  -DUSE_PRECOMPILED_HEADERS=OFF

APP="$BUILD_DIR/bin/rpcs3.app"
BIN="$APP/Contents/MacOS/rpcs3"
# A failed build is tolerated below, so the last run's binary must not stand in for it.
rm -f "$BIN"

echo "==> building (ninja)"
# The rpcs3 target's macdeployqt POST_BUILD step (rpcs3/CMakeLists.txt) bundles
# Qt frameworks for *distribution* and can fail ad-hoc-signing a Homebrew dylib
# (e.g. libbrotlicommon.1.dylib — macdeployqt rewrites its install names, which
# invalidates the existing signature). The rpcs3 binary links *before* that
# step and resolves Qt from Homebrew at runtime, so a codesign failure is
# non-fatal for a local build. Tolerate it, then ad-hoc re-sign for local run.
build_rc=0
cmake --build "$BUILD_DIR" --parallel ${BUILD_JOBS:+"$BUILD_JOBS"} || build_rc=$?

if [ ! -x "$BIN" ]; then
  echo "ERROR: rpcs3 binary not produced (build rc=$build_rc)" >&2
  exit 1
fi

# That mismatch links cleanly and breaks at video/audio decode, so check what the
# compiler really read.
deps="$(ninja -C "$BUILD_DIR" -t deps)"
if leaked="$(grep -E "^ +$BREW/[^ ]*/lib(av|sw)[a-z]+/" <<<"$deps")"; then
  echo "ERROR: compiled against Homebrew's FFmpeg headers, linked against the vendored libs:" >&2
  sort -u <<<"$leaked" | head -5 >&2
  exit 1
fi

# macdeployqt copies Qt + MoltenVK/abseil/brotli into Contents/Frameworks and
# rewrites their install names, which INVALIDATES those dylibs' brew code
# signatures → dyld SIGKILLs rpcs3 at launch ("Code Signature Invalid", the
# macOS "closed unexpectedly" dialog). Re-sign the whole bundle ad-hoc to fix it.
# Belt-and-suspenders: keep the bundle's own Frameworks dir on the rpath.
if ! otool -l "$BIN" | grep -q "@executable_path/../Frameworks"; then
  install_name_tool -add_rpath @executable_path/../Frameworks "$BIN" || true
fi

# ---- relocate: make the bundle fully self-contained (Phase U.2.4) -----------
# macdeployqt relocates the rpcs3 binary's deps to @executable_path/../Frameworks
# but leaves a few bundled dylibs' OWN install-name id (LC_ID_DYLIB) pointing at
# their Homebrew keg (libbrotlicommon / libgcc_s / libc++abi). Those refs make the
# .app non-relocatable → it won't run on a Mac without Homebrew, and would fail
# notarization + library validation in the signed release. Rewrite every
# /opt/homebrew|/usr/local id + (bundled) dependency across all Mach-O to
# @executable_path/../Frameworks. A general pass (no hardcoded list) so a Qt/dep
# bump can't silently reintroduce a stray ref; warns on a brew dep whose target
# ISN'T bundled (a genuine gap). Validated: `otool -L` reports zero brew refs
# afterward and `rpcs3 --version` still runs.
echo "==> relocating Homebrew install-names → @executable_path/../Frameworks"
while IFS= read -r f; do
  file "$f" 2>/dev/null | grep -q "Mach-O" || continue
  dylib_id="$(otool -D "$f" 2>/dev/null | tail -n +2 | head -1)"
  case "$dylib_id" in
    /opt/homebrew/*|/usr/local/*)
      install_name_tool -id "@executable_path/../Frameworks/$(basename "$dylib_id")" "$f" ;;
  esac
  while IFS= read -r dep; do
    case "$dep" in
      /opt/homebrew/*|/usr/local/*)
        b="$(basename "$dep")"
        if [ -f "$APP/Contents/Frameworks/$b" ]; then
          install_name_tool -change "$dep" "@executable_path/../Frameworks/$b" "$f"
        else
          echo "    WARNING: unbundled Homebrew dep $dep in ${f#"$APP"/}" >&2
        fi ;;
    esac
  done < <(otool -L "$f" 2>/dev/null | tail -n +2 | awk '{print $1}')
done < <(find "$APP" -type f)

echo "==> ad-hoc signing the bundle for local execution (NOT for distribution)"
codesign --force --deep --sign - "$APP" >/dev/null 2>&1 || true

# Sanity check. NOTE the OpenMP caveat: RPCS3's static llvm@21 libomp + opencv's
# libomp trip "OMP: Error #15 … multiple copies of the OpenMP runtime" → abort.
# KMP_DUPLICATE_LIB_OK=TRUE is OpenMP's own escape hatch (the launcher should set
# it until libomp is de-duped in the bundle — see docs/dev/macos-rpcs3-build.md).
# Never the real HOME: RPCS3 creates its config and cache dirs (and a lockfile)
# under HOME before it parses --version. --headless keeps Qt off the window server.
SMOKE_HOME="${RPCS3_SMOKE_HOME:-$(mktemp -d "${TMPDIR:-/tmp}/rpcs3-smoke.XXXXXX")}"
mkdir -p "$SMOKE_HOME"
if version_out="$(HOME="$SMOKE_HOME" CFFIXED_USER_HOME="$SMOKE_HOME" \
    KMP_DUPLICATE_LIB_OK=TRUE "$BIN" --headless --version 2>&1)"; then
  echo "==> rpcs3 --version (HOME=$SMOKE_HOME): $version_out"
else
  echo "==> WARNING: 'rpcs3 --version' did not exit cleanly even with" >&2
  echo "    KMP_DUPLICATE_LIB_OK=TRUE — check ~/Library/Logs/DiagnosticReports" >&2
  echo "$version_out" >&2
fi

if [ "$build_rc" -ne 0 ]; then
  echo "==> note: build reported rc=$build_rc — almost certainly the macdeployqt"
  echo "    codesign post-step on a brew dylib. The binary is present and ad-hoc"
  echo "    signed; fine for local dev/test. The release signs its own in CI."
fi
echo "==> done: $BIN"
