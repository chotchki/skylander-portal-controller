#!/bin/bash
# Makes a macdeployqt'd .app load its libraries from its own Contents/Frameworks and
# from nowhere else, then re-signs it ad-hoc (every edit here breaks a signature,
# and arm64 kills a process whose signature is broken). Changes the bundle in place.
#
#   .ci-local/relocate-mac-bundle.sh path/to/rpcs3.app
#
# A bundle with a Vulkan loader also gets its driver, MoltenVK, from
# MOLTENVK_PREFIX (default: Homebrew's molten-vk keg): the loader opens a driver by
# hand, so macdeployqt never copies one, and without it a game finds no GPU on a Mac
# without Homebrew (OpenSpec AY.100). Upstream's .ci/deploy-mac.sh lays it out the
# same way.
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

if compgen -G "$APP/Contents/Frameworks/libvulkan.dylib" >/dev/null ||
   compgen -G "$APP/Contents/Frameworks/libvulkan.[0-9]*.dylib" >/dev/null; then
  mvk="${MOLTENVK_PREFIX:-$(brew --prefix molten-vk)}"
  lib="$mvk/lib/libMoltenVK.dylib"
  manifest="$mvk/etc/vulkan/icd.d/MoltenVK_icd.json"
  [ -f "$lib" ] && [ -f "$manifest" ] ||
    { echo "error: no Vulkan driver to bundle: need $lib and $manifest (brew install molten-vk)" >&2; exit 1; }
  icd="$APP/Contents/Resources/vulkan/icd.d"
  mkdir -p "$icd"
  # Removed first: the keg's files are read-only, and so is a copy of one.
  rm -f "$APP/Contents/Frameworks/libMoltenVK.dylib" "$icd/MoltenVK_icd.json"
  cp "$lib" "$APP/Contents/Frameworks/libMoltenVK.dylib"
  cp "$manifest" "$icd/MoltenVK_icd.json"
  chmod u+w "$APP/Contents/Frameworks/libMoltenVK.dylib" "$icd/MoltenVK_icd.json"
  # A relative library_path counts from the manifest's own folder.
  plutil -replace ICD.library_path -string ../../../Frameworks/libMoltenVK.dylib "$icd/MoltenVK_icd.json"
fi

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
