#!/bin/bash
# Makes a macdeployqt'd .app load its libraries from its own Contents/Frameworks and
# from nowhere else, then re-signs it ad-hoc (every edit here breaks a signature,
# and arm64 kills a process whose signature is broken). Changes the bundle in place.
#
#   .ci-local/relocate-mac-bundle.sh path/to/rpcs3.app
#
# What macdeployqt leaves behind:
#   * a few dylibs' own ids, and now and then a dependency, still name their Homebrew
#     keg: rewritten to @executable_path/../Frameworks.
#   * rpaths into Homebrew, on the program and on the dylibs. OpenCV, brotli and webp
#     name each other by @rpath, so those were looked for in Homebrew while the
#     bundled copies sat unused. Every rpath goes, and the program gets the one that
#     finds everything.
#
# A Homebrew library that isn't in the bundle is only warned about here: whether the
# result can start is tools/check-macos-bundle.sh's call, and callers run it next.
set -euo pipefail

[ $# = 1 ] && [ -d "$1" ] || { echo "usage: $0 path/to/rpcs3.app" >&2; exit 2; }
APP="$1"
OWN="@executable_path/../Frameworks"
BIN="$APP/Contents/MacOS/$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP/Contents/Info.plist")"

first_rpath() {
  local commands
  commands="$(otool -l "$1")"
  awk '$1 == "cmd" { cmd = $2 }
       cmd == "LC_RPATH" && $1 == "path" && !n++ {
         sub(/^ *path /, ""); sub(/ \(offset [0-9]+\)$/, ""); print }' <<<"$commands"
}

while IFS= read -r -d '' f; do
  case "$(file -b "$f")" in *Mach-O*) ;; *) continue ;; esac
  id="$(otool -D "$f" | tail -n +2 | head -1)"
  case "$id" in
    /opt/homebrew/*|/usr/local/*) install_name_tool -id "$OWN/$(basename "$id")" "$f" ;;
  esac
  deps="$(otool -L "$f" | tail -n +2 | awk '{print $1}')"
  while IFS= read -r dep; do
    case "$dep" in
      /opt/homebrew/*|/usr/local/*)
        b="$(basename "$dep")"
        if [ "$dep" = "$id" ]; then :   # otool -L lists a dylib's id first
        elif [ -f "$APP/Contents/Frameworks/$b" ]; then
          install_name_tool -change "$dep" "$OWN/$b" "$f"
        else
          echo "    WARNING: unbundled Homebrew dep $dep in ${f#"$APP"/}" >&2
        fi ;;
    esac
  done <<<"$deps"
  # One at a time, re-read each time: a file can hold the same rpath twice.
  while rpath="$(first_rpath "$f")"; [ -n "$rpath" ]; do
    install_name_tool -delete_rpath "$rpath" "$f"
  done
done < <(find "$APP" -type f -print0)
install_name_tool -add_rpath "$OWN" "$BIN"

codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"
