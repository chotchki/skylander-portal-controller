#!/bin/bash
# Runs harness/build.sh, with both series' real apply scripts, over fixture repos in a temp
# dir: a two-file "upstream", a repo with two product and three harness patches made from it,
# and a fake build-mac.sh, brew, pgrep, sysctl and xcrun. git and shasum are real, and so is
# ditto unless a check asks it to fail.
# Nothing is compiled or launched, and nothing leaves the temp dir. macOS only.
# `cargo test -p skylander-rpcs3-control --test build_mac_script` runs it.
#
# Usage: rpcs3-patches/harness/test-build.sh [path/to/build.sh]   rc 0 when every check holds
set -u
here="$(cd "$(dirname "$0")" && pwd)"
SCRIPT="${1:-$here/build.sh}"
# Under a git hook GIT_DIR names the real repo, and the commits below would land there.
unset $(git rev-parse --local-env-vars)

T="$(mktemp -d "${TMPDIR:-/tmp}/harness-build-test.XXXXXX")" || exit 9
trap 'rm -rf "$T"' EXIT
T="$(cd "$T" && pwd -P)"
R="$T/repo"; U="$T/upstream"; OUT="$T/out-dir"; EXE="$OUT/emu.app/Contents/MacOS/rpcs3"
mkdir -p "$T/fake" "$T/home" "$T/tmp" "$T/prefix/opt"
printf '[user]\n\tname = t\n\temail = t@t\n[commit]\n\tgpgsign = false\n[core]\n\thooksPath = /dev/null\n[protocol "file"]\n\tallow = always\n' > "$T/home/.gitconfig"
export HOME="$T/home" GIT_CONFIG_NOSYSTEM=1

# ---- upstream, and the five patches made from it ------------------------------------
git init -q "$U" || exit 9
printf 'one\ntwo\nthree\n' > "$U/a.txt"
printf 'alpha\r\nbeta\r\ngamma\r\n' > "$U/b.txt"      # CRLF, touched by a harness patch only
printf '/build\n' > "$U/.gitignore"
# A submodule marked as RPCS3 marks its own: `ignore = dirty` hides an edit from plain status.
git init -q "$T/sub" || exit 9
( cd "$T/sub" && echo sub > s.txt && git add . && git commit -qm sub ) || exit 9
( cd "$U" && git submodule --quiet add "$T/sub" 3rdparty/sub \
  && git config -f .gitmodules submodule.3rdparty/sub.ignore dirty \
  && git add . && git commit -qm upstream ) || exit 9
PIN="$(git -C "$U" rev-parse HEAD)"

git clone -q "$U" "$T/maker" || exit 9
mkdir -p "$R/rpcs3-patches/harness" "$R/.ci-local" "$R/vendor/rpcs3"
commit() { ( cd "$T/maker" && git add -A && git commit -qm "$1" ) || exit 9; }
perl -i -pe 's/one/one P1/' "$T/maker/a.txt";   commit "P1: drive the emulated Skylander"
perl -i -pe 's/two/two P2/' "$T/maker/a.txt";   commit "P2: second"
git -C "$T/maker" format-patch -q "$PIN" -o "$R/rpcs3-patches"
perl -i -pe 's/\r\n/\n/' "$T/maker/b.txt";      commit "normalize"
perl -i -pe 's/alpha/alpha H1/' "$T/maker/b.txt";   commit "H1: capture"
perl -i -pe 's/three/three H2/' "$T/maker/a.txt";   commit "H2: pads"
perl -i -pe 's/two P2/two P2 H3/' "$T/maker/a.txt";  commit "H3: no dialogs"
git -C "$T/maker" format-patch -q HEAD~3 -o "$R/rpcs3-patches/harness"

cp "$here/../apply.sh" "$R/rpcs3-patches/apply.sh" || exit 9
cp "$here/apply.sh" "$R/rpcs3-patches/harness/apply.sh" || exit 9
cp "$SCRIPT" "$R/rpcs3-patches/harness/build.sh" || exit 9
printf '[submodule "vendor/rpcs3"]\n\tpath = vendor/rpcs3\n\turl = %s\n' "$U" > "$R/.gitmodules"
cat > "$R/.ci-local/build-mac.sh" <<X
#!/bin/bash
echo "build-mac \$* nsc=\${RPCS3_NO_SYSTEM_CHANGES:-unset} ccache=\${CCACHE_DIR:-unset}" >> "$T/calls"
[ -z "\${STUB_FAILS:-}" ] || exit 1
mkdir -p "\$1/build/bin/rpcs3.app/Contents/MacOS"
rm -f "\$1/build/bin/rpcs3.app/Contents/MacOS/rpcs3"
[ -n "\${STUB_NO_BINARY:-}" ] || { echo "emulator \${STUB_BUILD:-1}" > "\$1/build/bin/rpcs3.app/Contents/MacOS/rpcs3"
  chmod +x "\$1/build/bin/rpcs3.app/Contents/MacOS/rpcs3"; }
X
git init -q "$R" || exit 9
( cd "$R" && git add .gitmodules rpcs3-patches .ci-local \
  && git update-index --add --cacheinfo "160000,$PIN,vendor/rpcs3" \
  && git commit -qm repo && git worktree add -q "$T/second" -b second ) || exit 9

printf '#!/bin/bash\n[ "$1" = --prefix ] && echo "%s"\n' "$T/prefix" > "$T/fake/brew"
printf '#!/bin/bash\n[ -n "${PGREP_HIT:-}" ] && echo 4242\n' > "$T/fake/pgrep"
printf '#!/bin/bash\necho "{ 1.00 2.00 3.00 }"\n' > "$T/fake/sysctl"
printf '#!/bin/bash\necho 99.1\n' > "$T/fake/xcrun"
cat > "$T/fake/ditto" <<'X'
#!/bin/bash
/usr/bin/ditto "$@" || exit 1
[ -z "${DITTO_FAILS:-}" ] || exit 1
[ -z "${DITTO_CORRUPTS:-}" ] || echo junk >> "$2/Contents/MacOS/rpcs3"
X
chmod +x "$T"/fake/*
for k in molten-vk:1.1.1 vulkan-loader:1.2.2 llvm@21:21.0.1 qtbase:6.9.9; do
  mkdir -p "$T/prefix/Cellar/${k%:*}/${k#*:}"
  ln -s "../Cellar/${k%:*}/${k#*:}" "$T/prefix/opt/${k%:*}"
done

# run <clone> <HARNESS_EXE> [KEY=value...]
run() {
  local clone="$1" exe="$2"; shift 2
  : > "$T/calls"
  env -i HOME="$T/home" GIT_CONFIG_NOSYSTEM=1 TMPDIR="$T/tmp" PATH="$T/fake:/usr/bin:/bin" \
    HARNESS_EXE="$exe" "$@" /bin/bash "$R/rpcs3-patches/harness/build.sh" "$clone" > "$T/out" 2>&1
  rc=$?
}
fail=0
check() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; sed 's/^/     | /' "$T/out"; fail=1; fi; }
# Refused, with the reason, before any clone, folder or build.
refused() { check "$1" "[ \$rc != 0 ] && grep -qF -- \"$2\" \"\$T/out\" && [ ! -s \"\$T/calls\" ] && [ ! -e \"$3\" ]"; }

# ---- refusals -------------------------------------------------------------------
run "$R/scratch" "$EXE";          refused "clone inside the repo"              "inside this repository's work tree" "$R/scratch"
run "$R/vendor/rpcs3" "$EXE";     refused "clone at vendor/rpcs3"              "inside this repository's work tree" "$R/vendor/rpcs3/.git"
run "$T/second/scratch" "$EXE";   refused "clone inside another work tree"     "inside this repository's work tree" "$T/second/scratch"
ln -s "$R" "$T/link"
run "$T/link/scratch" "$EXE";     refused "clone through a link into the repo" "inside this repository's work tree" "$R/scratch"
run "$T/c" "$R/b/emu.app/Contents/MacOS/rpcs3"
refused "install inside this repo" "inside the git work tree" "$R/b"
git init -q "$T/elsewhere"
run "$T/c" "$T/elsewhere/deep/emu.app/Contents/MacOS/rpcs3"
refused "install inside some other repo" "inside the git work tree" "$T/elsewhere/deep"
run "$T/c" "$T/elsewhere/.git/emu.app/Contents/MacOS/rpcs3"
refused "install inside a .git folder" "inside the git work tree" "$T/elsewhere/.git/emu.app"
run "$T/c" "$T/c/out/emu.app/Contents/MacOS/rpcs3"
refused "install inside the clone to be" "inside the clone" "$T/c"
run "$T/c" "$T/C/out/emu.app/Contents/MacOS/rpcs3"
refused "install inside it by another case" "inside the clone" "$T/c"
run "$OUT/emu.app/clone" "$EXE"
refused "clone inside the install target" "inside the install target" "$OUT"
for bad in "$OUT/emu/Contents/MacOS/rpcs3" "$OUT/emu.app/Contents/MacOS/RPCS3x" \
           "$OUT/emu.app" "$OUT/.app/Contents/MacOS/rpcs3"; do
  run "$T/c" "$bad"; refused "HARNESS_EXE ${bad#"$OUT"/} is refused" "must name <bundle>.app" "$T/c"
done
run "$T/c" "";                    refused "HARNESS_EXE unset"                  "usage:" "$T/c"
run "$T/c" "$T/nowhere/../x.app/Contents/MacOS/rpcs3"
refused "dot-dot below a missing folder" "below a folder that doesn't exist" "$T/c"
mkdir -p "$T/notours/emu.app/Contents"
run "$T/c" "$T/notours/emu.app/Contents/MacOS/rpcs3"
refused "a bundle that isn't an emulator" "refusing to replace it" "$T/c"
# The product's emulator, or a stock RPCS3.app: the right shape, and not ours.
mkdir -p "$T/product/RPCS3.app/Contents/MacOS"
echo product > "$T/product/RPCS3.app/Contents/MacOS/rpcs3"
theirs() { refused "$1" "refusing to replace it" "$T/c"
  check "$1: left as it was" 'grep -qx product "$T/product/RPCS3.app/Contents/MacOS/rpcs3"'; }
run "$T/c" "$T/product/RPCS3.app/Contents/MacOS/rpcs3"
theirs "an emulator this script didn't install"
printf 'binary        %s\nsha256        %064d\n' "$T/product/RPCS3.app/Contents/MacOS/rpcs3" 0 > "$T/product/harness-build.txt"
run "$T/c" "$T/product/RPCS3.app/Contents/MacOS/rpcs3"
theirs "an emulator beside another build's identity"
ln -s "$T/product/RPCS3.app" "$T/product/link.app"
run "$T/c" "$T/product/link.app/Contents/MacOS/rpcs3"
refused "a bundle that is a link" "is a link" "$T/c"

# ---- a fresh clone ----------------------------------------------------------------
C="$T/work/clone"
run "$C" "$EXE"
check "fresh: rc 0"                     '[ $rc = 0 ]'
check "fresh: cloned from .gitmodules"  '[ "$(git -C "$C" remote get-url origin)" = "$U" ]'
subjects="$(git -C "$C" log --reverse --format=%s "$PIN..HEAD" | cut -c1-3 | tr '\n' ' ')"
check "fresh: P series, then harness"   '[ "$subjects" = "P1: P2: nor H1: H2: H3: " ]'
check "fresh: builds the clone"         'grep -qF "build-mac $C " "$T/calls"'
check "fresh: no system changes"        'grep -q " nsc=1 " "$T/calls"'
check "fresh: ccache beside the clone"  'grep -qF "ccache=$T/work/ccache" "$T/calls"'
check "fresh: installed"                'cmp -s "$EXE" "$C/build/bin/rpcs3.app/Contents/MacOS/rpcs3"'
check "fresh: vendor/rpcs3 untouched"   '[ -z "$(ls -A "$R/vendor/rpcs3")" ]'

I="$OUT/harness-build.txt"
want() { grep -qxE -- "$1" "$I"; }
sha="$(shasum -a 256 "$EXE" | awk '{print $1}')"
check "identity: printed too"           'grep -qF "sha256        $sha" "$T/out" && grep -qF "identity written to $I" "$T/out"'
check "identity: binary and its sha"    'want "binary        $EXE" && want "sha256        $sha"'
check "identity: pin"                   'want "upstream pin  $PIN"'
check "identity: repo commit, clean"    'want "repo commit   $(git -C "$R" rev-parse HEAD)"'
check "identity: source tree"           'want "source tree   $(git -C "$C" rev-parse "HEAD^{tree}")"'
check "identity: built against"         'want "MoltenVK      1.1.1" && want "Vulkan loader 1.2.2" && want "LLVM          21.0.1" && want "Qt            6.9.9" && want "SDK           99.1"'
check "identity: time and load"         'want "build         [0-9]+ s; load average \{ 1.00 2.00 3.00 \} -> \{ 1.00 2.00 3.00 \}"'
n=0
for p in "$R"/rpcs3-patches/0*.patch "$R"/rpcs3-patches/harness/0*.patch; do
  want "  $(shasum -a 256 "$p" | awk '{print $1}')  ${p#"$R"/}" && n=$((n + 1))
done
check "identity: all five patches"      '[ $n = 5 ]'

# The harness apply script on a clone that carries it: all three went on, once.
head="$(git -C "$C" rev-parse HEAD)"
if bash "$R/rpcs3-patches/harness/apply.sh" "$C" >"$T/out" 2>&1; then rc=0; else rc=1; fi
check "applied twice: refused, untouched" '[ $rc != 0 ] && grep -qF "already carries a harness patch" "$T/out" && [ "$(git -C "$C" rev-parse HEAD)" = "$head" ]'

# ---- the same clone again -----------------------------------------------------------
run "$C" "$EXE" STUB_BUILD=2 RPCS3_NO_SYSTEM_CHANGES=0 CCACHE_DIR="$T/cc"
check "carried: rc 0, as it stands"     '[ $rc = 0 ] && grep -qF "already carries both" "$T/out" && [ "$(git -C "$C" rev-parse HEAD)" = "$head" ]'
check "carried: the new build installed" 'grep -qx "emulator 2" "$EXE"'
check "carried: keys pass through"      'grep -qF "nsc=0 ccache=$T/cc" "$T/calls"'

# ---- installs that mustn't happen -----------------------------------------------
kept() { check "$1" "[ \$rc != 0 ] && grep -qF -- \"$2\" \"\$T/out\" && grep -qx 'emulator 2' \"\$EXE\" && [ -f \"\$I\" ] && ! grep -q 'identity written' \"\$T/out\""; }
run "$C" "$EXE" STUB_NO_BINARY=1;  kept "no binary: the old install stays"      "left no binary"
run "$C" "$EXE" STUB_FAILS=1;      kept "failed build: the old install stays"   ""
run "$C" "$EXE" DITTO_FAILS=1;     kept "failed copy: the old install stays"    ""
run "$C" "$EXE" DITTO_CORRUPTS=1;  kept "bad copy: the old install stays"       "doesn't match the built one"
run "$C" "$EXE" PGREP_HIT=1;       kept "running emulator: not replaced"        "is running (pid 4242)"

# ---- clones that are refused, and left as they were ---------------------------------
# refused_clone <name> <reason>
refused_clone() {
  local before after
  before="$(git -C "$C" rev-parse HEAD; git -C "$C" status --porcelain; cat "$C/a.txt")"
  run "$C" "$EXE"
  after="$(git -C "$C" rev-parse HEAD; git -C "$C" status --porcelain; cat "$C/a.txt")"
  check "$1" "[ \$rc != 0 ] && grep -qF -- \"$2\" \"\$T/out\" && [ ! -s \"\$T/calls\" ] && [ \"\$before\" = \"\$after\" ]"
}
echo edit >> "$C/a.txt";                  refused_clone "dirty: a changed file"  "uncommitted changes"
git -C "$C" add a.txt;                    refused_clone "dirty: a staged file"   "uncommitted changes"
git -C "$C" reset -q --hard "$head"
echo new > "$C/new.cpp";                  refused_clone "dirty: an untracked file" "uncommitted changes"
git config --global status.showUntrackedFiles no
refused_clone "dirty: an untracked file git is told to hide" "uncommitted changes"
git config --global --unset status.showUntrackedFiles
rm "$C/new.cpp"
git -C "$C" submodule --quiet update --init || exit 9
echo edit >> "$C/3rdparty/sub/s.txt";     refused_clone "dirty: an edit in a submodule" "uncommitted changes"
git -C "$C/3rdparty/sub" checkout -q s.txt
echo new > "$C/3rdparty/sub/new.h";       refused_clone "dirty: an untracked file in a submodule" "uncommitted changes"
rm "$C/3rdparty/sub/new.h"
git -C "$C" checkout -q --detach "$head~1"
refused_clone "the product series alone"  "neither the pin"
git -C "$C" checkout -q --detach "$head"
git -C "$C" commit -q --allow-empty -m extra
refused_clone "a commit on top"           "neither the pin"
git -C "$C" checkout -q --detach "$head"
echo edit >> "$C/a.txt"; git -C "$C" commit -q --amend -am "H3: no dialogs"
refused_clone "same subjects, other text" "neither the pin"
git -C "$C" checkout -q --detach "$head"
echo edit >> "$C/a.txt"
git -C "$C" commit -qam "normalize CRLF->LF on harness-touched files (pre-am base)"
refused_clone "a change under the line-ending subject" "neither the pin"

# A second clone at the pin, made by hand, gets both series.
git clone -q "$U" "$T/byhand"
run "$T/byhand" "$EXE" GIT_DIR="$T/elsewhere/.git"
check "a clone at the pin gets both, a git hook's GIT_DIR or not" '[ $rc = 0 ] && [ "$(git -C "$T/byhand" log -1 --format=%s)" = "H3: no dialogs" ]'

git -C "$C" checkout -q --detach "$head"
echo '# edited since the commit' >> "$R/.ci-local/build-mac.sh"
run "$C" "$EXE"
check "identity: a modified repo says so" '[ $rc = 0 ] && grep -qF "modified since)" "$I"'
exit $fail
