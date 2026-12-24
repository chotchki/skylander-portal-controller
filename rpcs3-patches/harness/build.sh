#!/usr/bin/env bash
# Build the harness emulator (dev-only, openspec AZ) on the Mac: RPCS3 at the product's
# pin, the product series, then the harness series, built by .ci-local/build-mac.sh in a clone OUTSIDE
# this repository and installed where HARNESS_EXE points. A second binary beside the
# product's: nothing here reaches a product build, CI lane or release.
#
#   HARNESS_EXE=<dir>/<bundle>.app/Contents/MacOS/rpcs3 rpcs3-patches/harness/build.sh <clone>
#
# <clone> is cloned when missing, from the submodule URL in .gitmodules (vendor/rpcs3 is
# never read or written), and put on the pin, which is read from the vendor/rpcs3 gitlink.
# At the pin it gets both series (rpcs3-patches/apply.sh, then harness/apply.sh); one that
# already carries both builds as it stands; anything else, or a dirty tree, is refused
# rather than reset.
#
# The build leaves Homebrew as it is (RPCS3_NO_SYSTEM_CHANGES defaults to 1 here);
# build-mac.sh's other keys pass through, CCACHE_DIR defaulting to beside the clone.
#
# An existing bundle at HARNESS_EXE is replaced only when it is this script's own install.
#
# The identity goes to stdout and to harness-build.txt beside the installed .app: upstream
# pin, this repo's commit, the source tree, the binary's SHA-256, what it was built
# against and every patch's SHA-256.
set -euo pipefail

# A git hook's GIT_DIR would point every `git -C` below at the wrong repository.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
repo="$(cd "$here/../.." && pwd -P)"
usage="usage: HARNESS_EXE=<dir>/<bundle>.app/Contents/MacOS/rpcs3 rpcs3-patches/harness/build.sh <clone>"

die() {
  echo "error: $*" >&2
  exit 1
}

# The physical path of $1, which may not exist yet: the deepest existing folder resolved,
# the rest appended. What doesn't exist can't be resolved, so it may hold no `.` or `..`.
resolve() {
  local p="$1" rest=""
  [[ "$p" == /* ]] || p="$PWD/$p"
  p="${p%/}"
  while [[ ! -d "$p" ]]; do
    [[ ! -L "$p" ]] || die "'$p' is a link that leads to no folder."
    case "${p##*/}" in .|..) die "'$1' has '.' or '..' below a folder that doesn't exist." ;; esac
    rest="/${p##*/}$rest"
    p="${p%/*}"
    [[ -n "$p" ]] || p=/
  done
  p="$(cd -P "$p" && pwd -P)"
  echo "${p%/}$rest"
}

lower() { printf '%s' "$1" | tr '[:upper:]' '[:lower:]'; }

# ---- the refusals, all before anything is cloned, made or compiled -------------
[[ $# -eq 1 && -n "$1" && -n "${HARNESS_EXE:-}" ]] || die "$usage"

co="$(resolve "$1")"
worktrees="$(git -C "$repo" worktree list --porcelain | sed -n 's/^worktree //p')"
[[ -n "$worktrees" ]] || die "can't list this repository's work trees."
dir="$co"
while :; do
  while IFS= read -r tree; do
    # -ef compares the files themselves: a symlink or another letter case can't get past.
    if [[ "$dir" -ef "$tree" ]]; then
      die "the clone path '$co' is inside this repository's work tree '$tree'.
       The harness builds in a clone outside the repo."
    fi
  done <<<"$worktrees"
  [[ "$dir" == / ]] && break
  dir="$(dirname "$dir")"
done

app="${HARNESS_EXE%/Contents/MacOS/rpcs3}"
[[ "$app" != "$HARNESS_EXE" && "$app" == *?.app && "${app##*/}" != .app ]] ||
  die "HARNESS_EXE must name <bundle>.app/Contents/MacOS/rpcs3 (got $HARNESS_EXE)"
[[ ! -L "$app" ]] || die "'$app' is a link; HARNESS_EXE must name the bundle itself."
app="$(resolve "$app")"
# No emulator inside a work tree: not this repo's, not the clone's, not anyone's.
dir="$app"
while :; do
  [[ ! -e "$dir/.git" ]] ||
    die "the install target '$app' is inside the git work tree '$dir'; put it outside every one."
  [[ "$dir" == / ]] && break
  dir="$(dirname "$dir")"
done
# The clone isn't there to be found on the first run.
case "$(lower "$app")/" in
  "$(lower "$co")"/*) die "the install target '$app' is inside the clone '$co'." ;;
esac
case "$(lower "$co")/" in
  "$(lower "$app")"/*) die "the clone '$co' is inside the install target '$app'." ;;
esac
out_dir="$(dirname "$app")"
identity="$out_dir/harness-build.txt"
# Only this script's own install is ever replaced: the product's emulator and a stock
# RPCS3.app have the same shape, and the SHA-256 in the identity beside it is what tells them apart.
if [[ -e "$app" ]]; then
  recorded="$(sed -n 's/^sha256  *//p' "$identity" 2>/dev/null || true)"
  there="$(shasum -a 256 "$app/Contents/MacOS/rpcs3" 2>/dev/null | awk '{print $1}' || true)"
  [[ -n "$there" && "$there" == "$recorded" ]] ||
    die "'$app' exists and isn't the build a harness-build.txt beside it records; refusing to replace it."
fi

# ---- the clone -----------------------------------------------------------------
pin="$(git -C "$repo" ls-tree HEAD vendor/rpcs3 | awk '{print $3}')"
[[ -n "$pin" ]] || die "no vendor/rpcs3 gitlink at $repo HEAD."

if [[ ! -e "$co/.git" ]]; then
  upstream="$(git config -f "$repo/.gitmodules" submodule.vendor/rpcs3.url)" ||
    die "no URL for vendor/rpcs3 in $repo/.gitmodules."
  echo "==> cloning $upstream into $co"
  git clone --no-checkout "$upstream" "$co"
  git -C "$co" cat-file -e "$pin^{commit}" 2>/dev/null || git -C "$co" fetch origin "$pin"
  git -C "$co" checkout -q --detach "$pin"
fi

# Asked for in full: a user's status.showUntrackedFiles=no, or the `ignore = dirty` RPCS3
# sets on its submodules, would hide a change the compiler still reads.
changes="$(git -C "$co" status --porcelain --untracked-files=normal --ignore-submodules=none)" ||
  die "can't read the state of $co."
[[ -z "$changes" ]] ||
  die "$co has uncommitted changes; the harness builds only what the two series make:
$(head -5 <<<"$changes")"

# True when the commits on the pin are the product series then the harness one, by patch-id. The
# apply scripts' line-ending commits are passed over only when they change nothing else.
carries_both() {
  local c p got="" want=""
  git -C "$co" merge-base --is-ancestor "$pin" HEAD 2>/dev/null || return 1
  for c in $(git -C "$co" rev-list --reverse "$pin..HEAD"); do
    if [[ "$(git -C "$co" log -1 --format=%s "$c")" == "normalize CRLF->LF on "* ]] &&
      git -C "$co" diff --quiet --ignore-cr-at-eol "$c^" "$c"; then
      continue
    fi
    got="$got $(git -C "$co" diff-tree -p "$c" | git patch-id --stable | cut -d' ' -f1)"
  done
  for p in "$repo"/rpcs3-patches/0*.patch "$here"/0*.patch; do
    want="$want $(tr -d '\r' <"$p" | git patch-id --stable | cut -d' ' -f1)"
  done
  [[ "$got" == "$want" ]]
}

if [[ "$(git -C "$co" rev-parse HEAD)" == "$pin" ]]; then
  bash "$repo/rpcs3-patches/apply.sh" "$co"
  bash "$here/apply.sh" "$co"
elif carries_both; then
  echo "==> $co already carries both series"
else
  die "$co HEAD is neither the pin ($pin) nor the pin plus both series.
       Nothing was changed. To start over: git -C '$co' checkout --detach $pin"
fi

# ---- build ---------------------------------------------------------------------
export RPCS3_NO_SYSTEM_CHANGES="${RPCS3_NO_SYSTEM_CHANGES:-1}"
export CCACHE_DIR="${CCACHE_DIR:-$(dirname "$co")/ccache}"
# Read before the build: what builds is what was here when it started.
commit="$(git -C "$repo" rev-parse HEAD)"
[[ -z "$(git -C "$repo" status --porcelain -- rpcs3-patches .ci-local)" ]] ||
  commit="$commit (rpcs3-patches/ or .ci-local/ modified since)"
tree="$(git -C "$co" rev-parse 'HEAD^{tree}')"
patches="$(for p in "$repo"/rpcs3-patches/0*.patch "$here"/0*.patch; do
  echo "  $(shasum -a 256 "$p" | awk '{print $1}')  ${p#"$repo"/}"
done)"

load_before="$(sysctl -n vm.loadavg)"
start="$(date +%s)"
bash "$repo/.ci-local/build-mac.sh" "$co"
seconds=$(($(date +%s) - start))
load_after="$(sysctl -n vm.loadavg)"

built="$co/build/bin/rpcs3.app"
[[ -x "$built/Contents/MacOS/rpcs3" ]] || die "the build left no binary at $built."

# ---- install + identity ----------------------------------------------------------
# Replacing a bundle under a running emulator swaps its frameworks out from under it.
if running="$(pgrep -f -- "$app/Contents/MacOS/rpcs3")"; then
  die "rpcs3 from $app is running (pid $(echo $running)); stop it, then run this again."
fi
brew_prefix="$(brew --prefix)"
keg() { basename "$(readlink "$brew_prefix/opt/$1" || echo unknown)"; }
mkdir -p "$out_dir"
# Copied and checked beside the target first, so a copy that fails leaves the last install
# and its identity as they were.
staged="$app.new"
rm -rf "$staged"
ditto "$built" "$staged"
sha="$(shasum -a 256 "$staged/Contents/MacOS/rpcs3" | awk '{print $1}')"
[[ "$sha" == "$(shasum -a 256 "$built/Contents/MacOS/rpcs3" | awk '{print $1}')" ]] ||
  die "the copied binary doesn't match the built one."
rm -f "$identity"
rm -rf "$app"
mv "$staged" "$app"

{
  echo "harness build (openspec AZ.40), $(date -u +%Y-%m-%dT%H:%M:%SZ)"
  echo "binary        $app/Contents/MacOS/rpcs3"
  echo "sha256        $sha"
  echo "upstream pin  $pin"
  echo "repo commit   $commit"
  echo "source tree   $tree"
  echo "MoltenVK      $(keg molten-vk)"
  echo "Vulkan loader $(keg vulkan-loader)"
  echo "LLVM          $(keg llvm@21)"
  echo "Qt            $(keg qtbase)"
  echo "SDK           $(xcrun --sdk macosx --show-sdk-version)"
  echo "build         ${seconds} s; load average $load_before -> $load_after"
  echo "patches:"
  echo "$patches"
} | tee "$identity"
echo "==> identity written to $identity"
