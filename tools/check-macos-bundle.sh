#!/bin/bash
# Fails when a Mac .app can't start on a Mac without Homebrew: when dyld would have
# to leave the bundle for anything but the system's own libraries. Reads load
# commands only, runs nothing in the bundle.
#
#   tools/check-macos-bundle.sh path/to/Some.app
#
# One FAULT line per offender, over every Mach-O in the bundle:
#   rpath        an LC_RPATH that is absolute or climbs out of the bundle
#   dependency   a library named by a path outside the bundle, /usr/lib and /System
#   install-id   a library whose own id is such a path (whatever links it copies it)
#   unresolved   an @rpath, @loader_path or @executable_path library that isn't there
#   vulkan       a Vulkan loader with no driver manifest in Contents/Resources/vulkan/icd.d,
#                or a manifest whose library_path isn't a relative path to a Mach-O in the
#                bundle. A driver is opened by hand, so no load command names it, and the
#                loader would find Homebrew's on the Mac that built it (OpenSpec AY.100).
# rc 0 clean, 1 faults, 2 couldn't check (no .app, no main executable, no otool,
# a file it can't read).
#
# `otool -L` shows the second and third only. The emulators in v1.9.19 to v1.10.0
# passed a check built on it and had the first and the last (OpenSpec AY.99).
#
# An @rpath is tried through the file's own rpaths, then the main executable's.
# dyld also tries the libraries in between, so this is the stricter of the two.
# An .app inside the bundle is checked as a bundle of its own. What a program
# opens by hand (Vulkan drivers, plugins found by scanning) isn't in any load
# command and isn't seen here, Vulkan drivers aside (the `vulkan` fault).
set -euo pipefail

[ $# = 1 ] && [ -d "$1" ] || { echo "usage: $0 path/to/Some.app" >&2; exit 2; }
SELF="$(cd "$(dirname "$0")" && pwd -P)/$(basename "$0")"
APP="$(cd "$1" && pwd -P)"
command -v otool >/dev/null || { echo "error: no otool (Xcode command line tools)" >&2; exit 2; }

exe_name="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleExecutable' "$APP/Contents/Info.plist" 2>/dev/null)" \
  || { echo "error: $APP has no Info.plist naming its executable" >&2; exit 2; }
MAIN="$APP/Contents/MacOS/$exe_name"
[ -f "$MAIN" ] || { echo "error: main executable missing: $MAIN" >&2; exit 2; }

is_macho() { case "$(file -b "$1")" in *Mach-O*) return 0 ;; *) return 1 ;; esac; }
is_macho "$MAIN" || { echo "error: main executable isn't a Mach-O: $MAIN" >&2; exit 2; }

# "rpath P", "dep P" or "id P" per load command. Every architecture of a fat file.
load_commands() {
  local raw
  raw="$(otool -arch all -l "$1")" || { echo "error: otool can't read $1" >&2; exit 2; }
  awk '
    $1 == "cmd" { cmd = $2; next }
    cmd == "LC_RPATH" && $1 == "path"  { emit("rpath", "path") }
    cmd == "LC_ID_DYLIB" && $1 == "name" { emit("id", "name"); next }
    cmd ~ /_DYLIB$/ && $1 == "name" { emit("dep", "name") }
    function emit(kind, key) {
      sub("^ *" key " ", ""); sub(/ \(offset [0-9]+\)$/, ""); print kind, $0
    }' <<<"$raw" | sort -u
}

# Collapses . and .. by name, as the path may not exist.
normal() {
  awk -v p="$1" 'BEGIN { n = split(p, s, "/"); d = 0
    for (i = 1; i <= n; i++) {
      if (s[i] == "" || s[i] == ".") continue
      if (s[i] == "..") { if (d) d--; continue }
      o[++d] = s[i] }
    for (i = 1; i <= d; i++) printf "/%s", o[i]
    print "" }'
}
inside() { case "$1" in "$APP"/*) return 0 ;; *) return 1 ;; esac; }
is_system() {
  case "$(normal "$1")" in /usr/lib/*|/System/*) return 0 ;; *) return 1 ;; esac
}
# expand PATH LOADER_DIR EXECUTABLE_DIR: the two @ prefixes that name a folder.
expand() {
  case "$1" in
    @loader_path|@loader_path/*) echo "$2${1#@loader_path}" ;;
    @executable_path|@executable_path/*) echo "$3${1#@executable_path}" ;;
    *) echo "$1" ;;
  esac
}
# There, and still in the bundle once its links are followed.
bundled() { [ -f "$1" ] && inside "$(realpath "$1")"; }

faults=0
fault() { echo "FAULT $1: ${f#"$APP"/}: $2"; faults=$((faults + 1)); }

main_commands="$(load_commands "$MAIN")"
files=0
while IFS= read -r -d '' f; do
  [ -r "$f" ] || { echo "error: can't read $f" >&2; exit 2; }
  is_macho "$f" || continue
  files=$((files + 1))
  dir="$(dirname "$f")"
  exe_dir="$(dirname "$MAIN")"
  commands="$(load_commands "$f")"
  # A second program in the bundle is its own main executable, so the main one's
  # rpaths don't reach it, not even from the same folder.
  library=1
  case "$(file -b "$f")" in *executable*) library=0; exe_dir="$dir" ;; esac
  rpaths=()
  while IFS= read -r line; do
    case "$line" in "rpath "*) rpaths+=("$(expand "${line#rpath }" "$dir" "$exe_dir")") ;; esac
  done <<<"$commands"
  if [ $library = 1 ]; then
    while IFS= read -r line; do
      case "$line" in "rpath "*) rpaths+=("$(expand "${line#rpath }" "$exe_dir" "$exe_dir")") ;; esac
    done <<<"$main_commands"
  fi

  while IFS= read -r line; do
    what="${line#* }"
    case "$line" in
      "rpath "*)
        inside "$(normal "$(expand "$what" "$dir" "$exe_dir")")/" || fault rpath "$what" ;;
      "id "*)
        case "$what" in /*) is_system "$what" || fault install-id "$what" ;; esac ;;
      "dep @rpath/"*)
        found=0
        for r in ${rpaths[@]+"${rpaths[@]}"}; do
          if bundled "$r/${what#@rpath/}"; then found=1; break; fi
        done
        [ $found = 1 ] || fault unresolved "$what" ;;
      "dep @"*)
        bundled "$(expand "$what" "$dir" "$exe_dir")" || fault unresolved "$what" ;;
      "dep "*)
        is_system "$what" || fault dependency "$what" ;;
    esac
  done <<<"$commands"
done < <(find "$APP" -mindepth 1 -name '*.app' -prune -o -type f -print0)

# The loader reads the bundle's manifests first, then system folders: a bundle that
# relies on the latter only works where Homebrew put a driver.
icd="$APP/Contents/Resources/vulkan/icd.d"
manifests=()
for m in "$icd"/*.json; do [ -e "$m" ] || [ -L "$m" ] || continue; manifests+=("$m"); done
loader=0
for l in "$APP"/Contents/Frameworks/libvulkan.dylib "$APP"/Contents/Frameworks/libvulkan.[0-9]*.dylib; do
  if [ -e "$l" ]; then loader=1; f="$l"; fi
done
if [ $loader = 1 ] && [ ${#manifests[@]} = 0 ]; then
  fault vulkan "a loader and no driver manifest in Contents/Resources/vulkan/icd.d"
fi
for f in ${manifests[@]+"${manifests[@]}"}; do
  if ! bundled "$f"; then fault vulkan "manifest missing or outside the bundle"; continue; fi
  [ -r "$f" ] || { echo "error: can't read $f" >&2; exit 2; }
  lib="$(plutil -extract ICD.library_path raw -o - "$f" 2>/dev/null)" \
    || { fault vulkan "no ICD.library_path (or not JSON)"; continue; }
  case "$lib" in
    /*) fault vulkan "library_path is absolute: $lib" ;;
    */*)
      if ! bundled "$(dirname "$f")/$lib"; then
        fault vulkan "library_path names nothing in the bundle: $lib"
      elif ! is_macho "$(dirname "$f")/$lib"; then
        fault vulkan "library_path isn't a Mach-O: $lib"
      fi ;;
    *) fault vulkan "library_path is a bare name, looked for on the system: $lib" ;;
  esac
done

echo "$(basename "$APP"): $files Mach-O files, $faults fault(s)"
rc=0
[ $faults = 0 ] || rc=1

# `*.app` again: the walk above left them out.
while IFS= read -r -d '' nested; do
  nested_rc=0
  /bin/bash "$SELF" "$nested" || nested_rc=$?
  [ $nested_rc -le $rc ] || rc=$nested_rc
done < <(find "$APP" -mindepth 1 -type d -name '*.app' -prune -print0)
exit $rc
