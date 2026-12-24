#!/usr/bin/env bash
# Apply the harness series (dev-only, openspec AZ) onto an RPCS3 clone that already
# carries the product's series, as rpcs3-patches/apply.sh leaves it. Never part of a
# shipped build.
#
#   rpcs3-patches/harness/apply.sh <rpcs3-clone>
#
# The clone has to sit OUTSIDE every work tree of this repository (vendor/rpcs3 is inside
# one), so the submodule stays on its pin and its build dir stays the product's. HEAD has
# to be the series' last patch with the rest under it, compared by patch-id (a tree patched with an older series
# carries the same subjects). Upstream stores one touched file CRLF, so the touched files
# are normalised to LF in one commit under the series, the product series' own trick
# (rpcs3-patches/README.md, "The CRLF base commit"): a re-export runs `git format-patch`
# from that commit.
set -euo pipefail

# A git hook's GIT_DIR would point every `git -C` below at the wrong repository.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
product="$here/.."

die() {
  echo "error: $*" >&2
  exit 1
}

[[ $# -eq 1 ]] || die "usage: rpcs3-patches/harness/apply.sh <rpcs3-clone>"
[[ -d "$1" ]] || die "'$1' is not a directory."
target="$(cd "$1" && pwd -P)"

# Refused by location first, before git is asked anything about the target. `-ef` compares
# the files themselves, so a symlink or a different letter case can't get past it.
worktrees="$(git -C "$here" worktree list --porcelain | sed -n 's/^worktree //p')"
[[ -n "$worktrees" ]] || die "can't list this repository's work trees."
dir="$target"
while :; do
  while IFS= read -r tree; do
    if [[ "$dir" -ef "$tree" ]]; then
      die "'$target' is inside this repository's work tree '$tree' (vendor/rpcs3 included).
       The harness series only goes on a clone outside the repo."
    fi
  done <<<"$worktrees"
  [[ "$dir" == / ]] && break
  dir="$(dirname "$dir")"
done

[[ -e "$target/.git" ]] || die "'$target' is not the top of a git checkout."

p_patches=("$product"/0*.patch)
h_patches=("$here"/0*.patch)
np=${#p_patches[@]}

# Plumbing and a CR strip, so neither the user's diff settings nor a CRLF checkout of the
# patch files changes the answer.
patch_id_of_file() {
  tr -d '\r' <"$1" | git patch-id --stable | cut -d' ' -f1
}
patch_id_of_commit() {
  git -C "$target" diff-tree -p --root "$1" | git patch-id --stable | cut -d' ' -f1
}

subject="$(git -C "$target" log -1 --format=%s HEAD)"
if [[ "$subject" == H[0-9]*:* ]]; then
  die "'$target' already carries a harness patch on HEAD ($subject)."
fi

for ((i = 0; i < np; i++)); do
  back=$((np - 1 - i))
  want="$(patch_id_of_file "${p_patches[$i]}")"
  got="$(patch_id_of_commit "HEAD~$back" 2>/dev/null || true)"
  if [[ -z "$want" || "$want" != "$got" ]]; then
    die "HEAD of '$target' isn't the product series' $np patches: HEAD~$back doesn't match
       $(basename "${p_patches[$i]}").
       Apply the product series first: rpcs3-patches/apply.sh '$target'"
  fi
done

cd "$target"
if [[ -n "$(git status --porcelain --untracked-files=no --ignore-submodules=all)" ]]; then
  die "'$target' has uncommitted changes."
fi
git config user.email >/dev/null 2>&1 || git config user.email "patch-bot@skylander-portal-controller.local"
git config user.name  >/dev/null 2>&1 || git config user.name  "skylander patch-bot"
base="$(git rev-parse --short HEAD)"

# LF on both sides, on copies of the patch files: this script never rewrites the repo.
scratch="$(mktemp -d)"
trap 'rm -rf "$scratch"' EXIT
for p in "${h_patches[@]}"; do
  tr -d '\r' <"$p" >"$scratch/$(basename "$p")"
done

# Only the files the series touches are staged, never `commit -a` (a dirty 3rdparty
# gitlink would ride along).
touched=()
for f in $(grep -h '^+++ b/' "$scratch"/0*.patch | sed -e 's#^+++ b/##' | sort -u); do
  [[ -f "$f" ]] || continue
  perl -i -pe 's/\r\n/\n/g' "$f"
  touched+=("$f")
done
git add -- "${touched[@]}"
if git diff --cached --quiet -- "${touched[@]}"; then
  echo "harness/apply.sh: touched source already LF, no normalisation commit."
else
  echo "harness/apply.sh: normalised CRLF->LF on:"
  git diff --cached --name-only -- "${touched[@]}" | sed 's/^/    /'
  git commit -qm "normalize CRLF->LF on harness-touched files (pre-am base)" -- "${touched[@]}"
fi

echo "Applying ${#h_patches[@]} harness patch(es) onto $base in $target ..."
git am --3way "$scratch"/0*.patch
echo "OK, $np P + ${#h_patches[@]} H applied; HEAD now $(git rev-parse --short HEAD) (was $base)"
