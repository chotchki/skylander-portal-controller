#!/bin/bash
# Checks check-macos-bundle.sh and .ci-local/relocate-mac-bundle.sh on real binaries:
# tiny programs and libraries compiled into fake bundles in a temp dir, one good and
# one per kind of fault. macOS with the Xcode command line tools; needs no network.
#
#   tools/test-check-macos-bundle.sh      rc 0 when every check holds
#
# Runs in the macOS job of rpcs3-patched.yml, and as `cargo test -p
# skylander-rpcs3-control --test build_mac_script` in the pre-push hook on a Mac and
# in release.yml's macOS job. The Mac lanes of ci.yml are off, so no push runs it.
set -u
TOOLS="$(cd "$(dirname "$0")" && pwd -P)"
CHECK="${CHECK:-$TOOLS/check-macos-bundle.sh}"
RELOCATE="${RELOCATE:-$TOOLS/../.ci-local/relocate-mac-bundle.sh}"
PACKAGE="${PACKAGE:-$TOOLS/build-macos-app.sh}"
T="$(mktemp -d "${TMPDIR:-/tmp}/check-bundle-test.XXXXXX")" || exit 9
trap 'rm -rf "$T"' EXIT
T="$(cd "$T" && pwd -P)"
OWN="@executable_path/../Frameworks"

echo 'int b(void) { return 2; }' > "$T/b.c"
echo 'int b(void); int a(void) { return b(); }' > "$T/a.c"
echo 'int a(void); int main(void) { return a() - 2; }' > "$T/main.c"
# Where Homebrew would be: outside every bundle.
mkdir -p "$T/brew"
cc -dynamiclib -install_name @rpath/libb.dylib -o "$T/brew/libb.dylib" "$T/b.c" || exit 9

# bundle NAME [liba's linker args]: rpcs3 names liba by path, liba names libb by @rpath,
# which only the program's own rpath resolves (OpenCV's shape in the real bundle).
bundle() {
  local c="$T/$1/rpcs3.app/Contents"; shift
  mkdir -p "$c/MacOS" "$c/Frameworks"
  cp "$T/brew/libb.dylib" "$c/Frameworks/"
  cc -dynamiclib -Wl,-headerpad_max_install_names -install_name "$OWN/liba.dylib" "$@" \
    -o "$c/Frameworks/liba.dylib" "$T/a.c" "$T/brew/libb.dylib" || exit 9
  cc -Wl,-headerpad_max_install_names -Wl,-rpath,"$OWN" -o "$c/MacOS/rpcs3" \
    "$T/main.c" "$c/Frameworks/liba.dylib" "$T/brew/libb.dylib" || exit 9
  plutil -create xml1 "$c/Info.plist"
  plutil -insert CFBundleExecutable -string rpcs3 "$c/Info.plist"
  APP="${c%/Contents}"; LIB="$c/Frameworks/liba.dylib"; BIN="$c/MacOS/rpcs3"
}
edit() { install_name_tool "$@" 2>/dev/null && codesign -f -s - "${@: -1}" 2>/dev/null || exit 9; }
check_app() { "$CHECK" "$1" > "$T/out" 2>&1; rc=$?; }
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; sed 's/^/     /' "$T/out"; fail=1; fi; }
# only KIND FILE WHAT: that fault and no other.
only() { [ $rc = 1 ] && [ "$(grep -c ^FAULT "$T/out")" = 1 ] && grep -qxF "FAULT $1: Contents/$2: $3" "$T/out"; }

bundle good
check_app "$APP"
check "good: passes, saw all three"      '[ $rc = 0 ] && grep -qx "rpcs3.app: 3 Mach-O files, 0 fault(s)" "$T/out"'
check "good: and it runs"                '"$BIN"'

# The published fault: no rpath of its own, two that lead to Homebrew.
bundle published
edit -delete_rpath "$OWN" -add_rpath "$T/brew" -add_rpath /opt/homebrew/lib "$BIN"
check_app "$APP"
check "published: runs beside Homebrew"  '"$BIN"'
check "published: otool -L shows nothing" '! otool -L "$BIN" "$LIB" | grep -q "^.$T/brew\|homebrew"'
check "published: both rpaths named"     '[ $rc = 1 ] && grep -qxF "FAULT rpath: Contents/MacOS/rpcs3: $T/brew" "$T/out" && grep -qxF "FAULT rpath: Contents/MacOS/rpcs3: /opt/homebrew/lib" "$T/out"'
check "published: lost library named"    'grep -qxF "FAULT unresolved: Contents/Frameworks/liba.dylib: @rpath/libb.dylib" "$T/out"'
# Not run with Homebrew denied: dyld's abort leaves a crash report in ~/Library/Logs.
sandbox() { sandbox-exec -p "(version 1)(allow default)(deny file-read* (subpath \"$T/brew\"))" "$@" >/dev/null 2>&1; }
check "(the sandbox does hide Homebrew)" 'cat "$T/brew/libb.dylib" >/dev/null && ! sandbox cat "$T/brew/libb.dylib"'

"$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?
check "relocate: rc 0"                   '[ $rrc = 0 ]'
check_app "$APP"
check "relocate: mends it"               '[ $rc = 0 ]'
check "relocate: starts without Homebrew" '[ $rc = 0 ] && sandbox "$BIN"'

# A step that fails stops it: a bundle half done must not look finished.
mkdir -p "$T/no_add" "$T/no_sign"
printf '#!/bin/bash\n[ "$1" != -add_rpath ] || exit 1\nexec /usr/bin/install_name_tool "$@"\n' > "$T/no_add/install_name_tool"
printf '#!/bin/bash\n[ "$1" = --verify ] || exit 1\nexec /usr/bin/codesign "$@"\n' > "$T/no_sign/codesign"
chmod +x "$T/no_add/install_name_tool" "$T/no_sign/codesign"
bundle half
for step in no_add no_sign; do
  PATH="$T/$step:$PATH" "$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?
  check "relocate: stops ($step)"        '[ $rrc != 0 ]'
done

bundle no_rpath;       edit -delete_rpath "$OWN" "$BIN";                       check_app "$APP"
check "no rpath at all"                  'grep -qxF "FAULT unresolved: Contents/Frameworks/liba.dylib: @rpath/libb.dylib" "$T/out" && [ $rc = 1 ]'
bundle abs_rpath;      edit -add_rpath /opt/homebrew/lib "$LIB";               check_app "$APP"
check "absolute rpath on a library"      'only rpath Frameworks/liba.dylib /opt/homebrew/lib'
"$RELOCATE" "$APP" > "$T/out" 2>&1; check_app "$APP"
check "relocate: libraries' rpaths too"  '[ $rc = 0 ]'
bundle brew_names;     edit -id /opt/homebrew/lib/liba.dylib "$LIB"
edit -change "$OWN/liba.dylib" /opt/homebrew/lib/liba.dylib "$BIN"
"$RELOCATE" "$APP" > "$T/out" 2>&1; check_app "$APP"
check "relocate: ids and dependencies too" '[ $rc = 0 ]'
bundle climbs;         edit -add_rpath @loader_path/../../../lib "$LIB";       check_app "$APP"
check "rpath that climbs out"            'only rpath Frameworks/liba.dylib @loader_path/../../../lib'
bundle in_bundle;      edit -add_rpath @loader_path/../lib "$LIB";             check_app "$APP"
check "rpath inside, folder missing: fine" '[ $rc = 0 ]'
bundle abs_dep;        edit -change "$OWN/liba.dylib" /usr/local/lib/liba.dylib "$BIN"; check_app "$APP"
check "absolute dependency"              'only dependency MacOS/rpcs3 /usr/local/lib/liba.dylib'
bundle dressed_dep;    edit -change "$OWN/liba.dylib" /usr/lib/../local/lib/liba.dylib "$BIN"; check_app "$APP"
check "absolute dependency, dressed as the system's" 'only dependency MacOS/rpcs3 /usr/lib/../local/lib/liba.dylib'
bundle weak_dep;       cc -Wl,-headerpad_max_install_names -Wl,-rpath,"$OWN" -Wl,-weak_library,"$LIB" -o "$BIN" "$T/main.c" "$T/brew/libb.dylib"
edit -change "$OWN/liba.dylib" /opt/homebrew/lib/liba.dylib "$BIN"; check_app "$APP"
check "absolute dependency, weakly linked" 'only dependency MacOS/rpcs3 /opt/homebrew/lib/liba.dylib'
bundle abs_id;         edit -id /opt/homebrew/lib/liba.dylib "$LIB";           check_app "$APP"
check "absolute install id"              'only install-id Frameworks/liba.dylib /opt/homebrew/lib/liba.dylib'
bundle no_lib;         rm "$LIB";                                              check_app "$APP"
check "bundled library missing"          'only unresolved MacOS/rpcs3 $OWN/liba.dylib'
bundle helper;         cc -o "$APP/Contents/MacOS/helper" "$T/main.c" "$LIB" "$T/brew/libb.dylib"; check_app "$APP"
check "second program beside the main one" '[ $rc = 1 ] && grep -qF "unresolved: Contents/MacOS/helper: @rpath/libb.dylib" "$T/out"'
bundle link_out;       ln -sf "$T/brew/libb.dylib" "$APP/Contents/Frameworks/libb.dylib"; check_app "$APP"
check "library that is a link out"       '[ $rc = 1 ] && grep -qF "unresolved: Contents/Frameworks/liba.dylib: @rpath/libb.dylib" "$T/out"'

# A bundle in a bundle, as the release ships it.
bundle inner; edit -delete_rpath "$OWN" "$BIN"; IN="$APP"
bundle outer; mkdir -p "$APP/Contents/Resources/rpcs3"; cp -R "$IN" "$APP/Contents/Resources/rpcs3/RPCS3.app"
check_app "$APP"
check "nested bundle is checked"         '[ $rc = 1 ] && grep -qx "rpcs3.app: 3 Mach-O files, 0 fault(s)" "$T/out" && grep -q "^FAULT unresolved" "$T/out"'

# The packaging script stops before it signs or writes a dmg.
BIN=/usr/bin/true OUT_DIR="$T/dist" VERSION=0 SIGN_IDENTITY= RPCS3_APP_SRC="$IN" "$PACKAGE" > "$T/out" 2>&1; rc=$?
check "packaging refuses it, no dmg"     '[ $rc != 0 ] && grep -q "^FAULT unresolved: Contents/Frameworks/liba.dylib" "$T/out" && ! ls "$T"/dist/*.dmg >/dev/null 2>&1'

# Nothing to check is not a pass.
bundle script; printf '#!/bin/sh\n' > "$BIN";                                  check_app "$APP"
check "main executable not a Mach-O: rc 2" '[ $rc = 2 ]'
bundle gone; rm "$BIN";                                                        check_app "$APP"
check "main executable missing: rc 2"    '[ $rc = 2 ]'
bundle locked; chmod 000 "$LIB";                                              check_app "$APP"
check "a library it can't read: rc 2"    '[ $rc = 2 ]'
check_app "$T/nowhere.app"
check "no such app: rc 2"                '[ $rc = 2 ]'
exit $fail
