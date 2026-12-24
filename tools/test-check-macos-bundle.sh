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
# A molten-vk keg, so no test depends on the machine's Homebrew: read-only files, a
# library with its Homebrew id, a manifest that names it by a path out of the keg's etc.
K="$T/brew/molten-vk"; mkdir -p "$K/lib" "$K/etc/vulkan/icd.d"
cc -dynamiclib -install_name /opt/homebrew/opt/molten-vk/lib/libMoltenVK.dylib \
  -o "$K/lib/libMoltenVK.dylib" "$T/b.c" || exit 9
cat > "$K/etc/vulkan/icd.d/MoltenVK_icd.json" <<'EOF'
{"file_format_version":"1.0.0","ICD":{"library_path":"../../../lib/libMoltenVK.dylib","api_version":"1.4.0","is_portability_driver":true}}
EOF
chmod a-w "$K/lib/libMoltenVK.dylib" "$K/etc/vulkan/icd.d/MoltenVK_icd.json"
export MOLTENVK_PREFIX="$K"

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

# A Vulkan loader brings a driver with it (OpenSpec AY.100).
ICD=Contents/Resources/vulkan/icd.d/MoltenVK_icd.json
MVK=Contents/Frameworks/libMoltenVK.dylib
loader_bundle() {
  bundle "$1"
  cc -dynamiclib -install_name "$OWN/libvulkan.1.dylib" -o "$APP/Contents/Frameworks/libvulkan.1.dylib" "$T/b.c" || exit 9
}
# manifest LIBRARY_PATH: a driver's manifest and library, as the relocate pass leaves them.
manifest() {
  mkdir -p "$APP/${ICD%/*}"
  cp "$K/lib/libMoltenVK.dylib" "$APP/$MVK"; chmod u+w "$APP/$MVK"
  install_name_tool -id "$OWN/libMoltenVK.dylib" "$APP/$MVK" 2>/dev/null
  printf '{"file_format_version":"1.0.0","ICD":{"library_path":"%s"}}' "$1" > "$APP/$ICD"
}
vk() { only vulkan "${ICD#Contents/}" "$1"; }
loader_bundle vk_good; manifest ../../../Frameworks/libMoltenVK.dylib;         check_app "$APP"
check "loader and driver: passes"        '[ $rc = 0 ]'
loader_bundle vk_none;                                                         check_app "$APP"
check "loader, no driver"                'only vulkan Frameworks/libvulkan.1.dylib "a loader and no driver manifest in Contents/Resources/vulkan/icd.d"'
loader_bundle vk_gone; manifest ../../../Frameworks/libMoltenVK.dylib; rm "$APP/$MVK"; check_app "$APP"
check "manifest names a missing library" 'vk "library_path names nothing in the bundle: ../../../Frameworks/libMoltenVK.dylib"'
loader_bundle vk_leaves; manifest ../../../../../../brew/molten-vk/lib/libMoltenVK.dylib; check_app "$APP"
check "manifest path leaves the bundle"  'vk "library_path names nothing in the bundle: ../../../../../../brew/molten-vk/lib/libMoltenVK.dylib"'
check "(and it does reach a real file)"  '[ -f "$APP/${ICD%/*}/../../../../../../brew/molten-vk/lib/libMoltenVK.dylib" ]'
loader_bundle vk_abs; manifest "$K/lib/libMoltenVK.dylib";                     check_app "$APP"
check "manifest path absolute"           'vk "library_path is absolute: $K/lib/libMoltenVK.dylib"'
loader_bundle vk_bare; manifest libMoltenVK.dylib;                             check_app "$APP"
check "manifest path a bare name"        'vk "library_path is a bare name, looked for on the system: libMoltenVK.dylib"'
loader_bundle vk_text; manifest ../../../Info.plist;                           check_app "$APP"
check "manifest names a non-library"     'vk "library_path isn'\''t a Mach-O: ../../../Info.plist"'
loader_bundle vk_link; manifest ../../../Frameworks/libMoltenVK.dylib; ln -sf "$K/lib/libMoltenVK.dylib" "$APP/$MVK"; check_app "$APP"
check "driver that is a link out"        'vk "library_path names nothing in the bundle: ../../../Frameworks/libMoltenVK.dylib"'
loader_bundle vk_junk; manifest x; echo junk > "$APP/$ICD";                    check_app "$APP"
check "manifest that isn't JSON"         'vk "no ICD.library_path (or not JSON)"'
loader_bundle vk_mlink; manifest ../../../Frameworks/libMoltenVK.dylib
ln -sf "$K/etc/vulkan/icd.d/MoltenVK_icd.json" "$APP/$ICD";                    check_app "$APP"
check "manifest that is a link out"      'vk "manifest missing or outside the bundle"'
ln -sf "$T/nowhere.json" "$APP/$ICD";                                          check_app "$APP"
check "manifest link to nothing"         'vk "manifest missing or outside the bundle"'
loader_bundle vk_two; manifest /elsewhere/lib.dylib; mv "$APP/$ICD" "${APP}/${ICD%/*}/Z_icd.json"
manifest ../../../Frameworks/libMoltenVK.dylib;                                check_app "$APP"
check "a second manifest is read too"    'only vulkan Resources/vulkan/icd.d/Z_icd.json "library_path is absolute: /elsewhere/lib.dylib"'
# The loader under its unversioned name.
bare_loader() { loader_bundle "$1"; mv "$APP/Contents/Frameworks/libvulkan.1.dylib" "$APP/Contents/Frameworks/libvulkan.dylib"; }
bare_loader vk_bare_none;                                                      check_app "$APP"
check "libvulkan.dylib is a loader too"  'only vulkan Frameworks/libvulkan.dylib "a loader and no driver manifest in Contents/Resources/vulkan/icd.d"'
bare_loader vk_bare_reloc; "$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?;          check_app "$APP"
check "relocate: libvulkan.dylib too"    '[ $rrc = 0 ] && [ $rc = 0 ] && [ -f "$APP/$MVK" ]'

loader_bundle vk_reloc; "$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?
check "relocate: rc 0 with a loader"     '[ $rrc = 0 ]'
check_app "$APP"
check "relocate: brings the driver"      '[ $rc = 0 ] && cmp -s <(otool -D "$APP/$MVK" | tail -1) <(echo "$OWN/libMoltenVK.dylib")'
check "relocate: manifest names it from the bundle" '[ "$(plutil -extract ICD.library_path raw -o - "$APP/$ICD")" = ../../../Frameworks/libMoltenVK.dylib ] && [ "$(plutil -extract ICD.is_portability_driver raw -o - "$APP/$ICD")" = true ]'
check "relocate: signed, both sealed"    'codesign --verify --deep --strict "$APP" && grep -q "Resources/vulkan/icd.d/MoltenVK_icd.json" "$APP/Contents/_CodeSignature/CodeResources"'
"$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?
check "relocate: twice over is fine"     '[ $rrc = 0 ]'
loader_bundle vk_nokeg; MOLTENVK_PREFIX="$T/nowhere" "$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?
check "relocate: stops without a driver to take" '[ $rrc != 0 ] && grep -q "^error: no Vulkan driver to bundle" "$T/out"'
bundle vk_noloader; MOLTENVK_PREFIX="$T/nowhere" "$RELOCATE" "$APP" > "$T/out" 2>&1; rrc=$?
check "relocate: no loader, no driver"   '[ $rrc = 0 ] && [ ! -e "$APP/$MVK" ]'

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
