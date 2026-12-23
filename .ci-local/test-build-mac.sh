#!/bin/bash
# Runs build-mac.sh against a fake brew, cmake, ninja, ln and rpcs3, in a temp dir:
# nothing is installed, linked, compiled or launched. macOS only (the script under
# test is). `cargo test -p skylander-rpcs3-control --test build_mac_script` runs it.
#
# Usage: .ci-local/test-build-mac.sh [path/to/build-mac.sh]   rc 0 when every check holds
set -u
SCRIPT="${1:-$(cd "$(dirname "$0")" && pwd)/build-mac.sh}"
# Under a git hook GIT_DIR names the real repo, and the commit below would land there.
unset $(git rev-parse --local-env-vars)

T="$(mktemp -d "${TMPDIR:-/tmp}/build-mac-test.XXXXXX")" || exit 9
trap 'rm -rf "$T"' EXIT
T="$(cd "$T" && pwd -P)"   # as the script resolves its own path
V="$T/repo/vendor/rpcs3"
APPBIN="$V/build/bin/rpcs3.app/Contents/MacOS"
mkdir -p "$T/repo/.ci-local" "$T/repo/rpcs3-patches" "$V" "$T/fake" "$T/realhome" "$T/tmp" \
  "$T/prefix/bin" "$T/prefix/var/homebrew/linked/ffmpeg"
cp "$SCRIPT" "$T/repo/.ci-local/build-mac.sh" || exit 9
touch "$T/repo/rpcs3-patches/0001.patch" "$V/.gitmodules"
( cd "$V" && git init -q && git add .gitmodules \
  && git -c user.name=t -c user.email=t@t -c commit.gpgsign=false -c core.hooksPath=/dev/null \
       commit -qm "P1: drive the emulated Skylander" ) || exit 9

cat > "$T/fake/brew" <<X
#!/bin/bash
echo "brew \$*" >> "$T/calls"
case "\$1" in --prefix) echo "$T/prefix" ;; list) echo "\$3 1.0" ;; esac
X
cat > "$T/fake/cmake" <<X
#!/bin/bash
echo "cmake \$*" >> "$T/calls"
if [ "\$1" = --build ]; then
  [ -z "\${BUILD_FAILS:-}" ] || exit 1
  mkdir -p "$APPBIN"
  printf '#!/bin/bash\necho "rpcs3 \$* HOME=\$HOME CF=\$CFFIXED_USER_HOME" >> "$T/calls"\necho RPCS3-stub\n' > "$APPBIN/rpcs3"
  chmod +x "$APPBIN/rpcs3"
fi
X
printf '#!/bin/bash\necho "ln $*" >> "%s"\n' "$T/calls" > "$T/fake/ln"
cat > "$T/fake/ninja" <<X
#!/bin/bash
if [ -n "\${LEAK:-}" ]; then echo "    $T/prefix/include/libavcodec/avcodec.h"
else echo "    $V/3rdparty/ffmpeg/include/libavcodec/avcodec.h"; fi
X
chmod +x "$T"/fake/*
cp "$T"/fake/* "$T/prefix/bin/"   # the script puts brew's bin first on PATH

run() {
  : > "$T/calls"
  env -i HOME="$T/realhome" TMPDIR="$T/tmp" PATH="$T/fake:/usr/bin:/bin" "$@" \
    /bin/bash "$T/repo/.ci-local/build-mac.sh" > "$T/out" 2>&1
  rc=$?
}
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi; }
MUT='^(brew (install|link|unlink|upgrade|uninstall|reinstall)|ln )'

run RPCS3_NO_SYSTEM_CHANGES=1 RPCS3_BUILD_JOBS=4 RPCS3_SMOKE_HOME="$T/smoke"
check "switch on: rc 0"                  '[ $rc = 0 ]'
check "switch on: no system change"      '! grep -qE "$MUT" "$T/calls"'
check "switch on: says what differs"     'grep -q "differs: ffmpeg is linked" "$T/out" && grep -q "not linked: fmt" "$T/out"'
check "jobs key reaches the build"       'grep -q "^cmake --build .* --parallel 4$" "$T/calls"'
check "float.h flag in configure"        'grep -q -- "-DCMAKE_CXX_FLAGS= -include float.h " "$T/calls"'
check "vendored ffmpeg -I in configure"  'grep -qF -- " -I\"$V/3rdparty/ffmpeg/include\" " "$T/calls"'
check "ffmpeg headers marked system"     'grep -q -- " --system-header-prefix=libav --system-header-prefix=libsw " "$T/calls"'
check "smoke run: headless, given HOME"  'grep -qF "rpcs3 --headless --version HOME=$T/smoke CF=$T/smoke" "$T/calls"'

run RPCS3_NO_SYSTEM_CHANGES=1
check "default smoke HOME is not real"   'grep -qF "HOME=$T/tmp/rpcs3-smoke." "$T/calls"'
check "default jobs: bare --parallel"    'grep -q "^cmake --build .* --parallel$" "$T/calls"'

# The last run's binary is still in the build folder here.
check "(a binary is left to go stale)"   '[ -x "$APPBIN/rpcs3" ]'
run RPCS3_NO_SYSTEM_CHANGES=1 BUILD_FAILS=1
check "failed rebuild fails the run"     '[ $rc != 0 ] && grep -q "binary not produced" "$T/out" && ! grep -q "^rpcs3 " "$T/calls"'

run
check "default: installs"                'grep -q "^brew install -f --overwrite --quiet cmake ninja nasm ccache llvm@21 .* qttools$" "$T/calls"'
check "default: unlinks"                 'grep -q "^brew unlink protobuf ffmpeg fmt$" "$T/calls"'
check "default: ln"                      'grep -q "^ln -sf .*libvulkan.dylib" "$T/calls"'

run RPCS3_NO_SYSTEM_CHANGES=true
check "typo in switch stops, no change"  '[ $rc != 0 ] && ! grep -qE "$MUT|^cmake" "$T/calls"'
run RPCS3_NO_SYSTEM_CHANGES=1 RPCS3_BUILD_JOBS=abc
check "bad jobs stops before build"      '[ $rc != 0 ] && ! grep -q "^cmake" "$T/calls"'

run RPCS3_NO_SYSTEM_CHANGES=1 LEAK=1
check "brew ffmpeg header fails the run" '[ $rc != 0 ] && grep -q "compiled against Homebrew" "$T/out" && ! grep -q "^rpcs3 " "$T/calls"'
exit $fail
