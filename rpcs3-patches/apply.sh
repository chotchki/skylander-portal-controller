#!/usr/bin/env bash
# Apply the RPCS3 patch series (P1 IPC portal control, P2 window lifecycle,
# P3 offline-connect errno, P4 guest portal-event pushes, P5 save-state portal
# re-attach, P6 gamepad BUTTON_PRESS injection, P7 game-window tiling WINDOW_SET,
# P8 macOS CAMetalLayer CAContext publish for cross-process CALayerHost (SURFACE),
# P9 ARM64 SPU dispatcher stubs may return, P10 frames=0 until the renderer exists,
# P11 STATE says frozen)
# onto a checkout of the pinned
# upstream RPCS3 — the vendored submodule by default.
#
#   rpcs3-patches/apply.sh [path-to-rpcs3-checkout]   # default: vendor/rpcs3
#
# The checkout must sit at the pinned commit (see rpcs3-patches/README.md). Patches
# are applied in filename order via `git am --3way`, leaving one commit per patch on
# top of the pin — i.e. reproducing the dev clone's `spike-patches` branch. Used both
# by the CI lane (.github/workflows/rpcs3-patched.yml) and for local patched builds.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
target="${1:-$here/../vendor/rpcs3}"

if [[ ! -e "$target/.git" ]]; then
  echo "error: '$target' is not a git checkout." >&2
  echo "       Init the submodule first:  git submodule update --init vendor/rpcs3" >&2
  exit 1
fi

cd "$target"
# `git am` needs an author identity; set a throwaway one only if the env has none.
git config user.email >/dev/null 2>&1 || git config user.email "patch-bot@skylander-portal-controller.local"
git config user.name  >/dev/null 2>&1 || git config user.name  "skylander patch-bot"

base="$(git rev-parse --short HEAD)"

# Some RPCS3 sources are stored CRLF (e.g. swapchain_macos.hpp); our format-patch'd
# series is LF, so `git am`'s text match fails on a clean checkout. Normalize BOTH the
# patch files AND the existing series-touched source files to LF before applying (LF
# compiles identically). Source normalization lands in a base commit below the patch
# commits, so the CI's HEAD~<#patches> expected-files check is unaffected. Done
# UNCONDITIONALLY (no CRLF *detection* — `grep`-based detection proved unreliable on
# Windows git-bash) — a no-op on already-LF checkouts (Linux/macOS).

# (a) Patch files -> LF. A Windows autocrlf checkout stores them CRLF, which git am's
#     context match won't reconcile against LF source.
perl -i -pe 's/\r\n/\n/g' "$here"/0*.patch

# (b) Existing series-touched source files -> LF (auto-detected from `+++ b/<file>`).
touched=()
for f in $(grep -h '^+++ b/' "$here"/0*.patch | sed -e 's#^+++ b/##' -e 's/\r$//' | sort -u); do
  [ -f "$f" ] || continue
  perl -i -pe 's/\r\n/\n/g' "$f"
  touched+=("$f")
done

# Stage EVERY series-touched file, and ONLY those. Two constraints meet here and
# both have already been learned the hard way:
#
#   * Not `git commit -a`. That sweeps in whatever else the checkout has dirty — on
#     a dev tree the `3rdparty/*` submodule gitlinks, silently DOWNGRADED into the
#     base commit, surfacing ~1500 targets later as an unrelated-looking upstream
#     compile error (PadHandler.cpp against a stale Fusion API).
#   * Every touched file, not just the ones `git diff` calls changed. Under Windows
#     `autocrlf=true` the clean filter strips CRLF on the way to the index, so a file
#     we just rewrote CRLF->LF reads as UNCHANGED to `git diff` while its stat entry
#     is dirty. Skip it and `git am` aborts with "Your local changes to the following
#     files would be overwritten by merge". `git add` re-stats it and clears that,
#     whether or not the content moved.
#
# So: add them all, then commit only if the index actually moved.
git add -- "${touched[@]}"
if git diff --cached --quiet -- "${touched[@]}"; then
  echo "apply.sh: series-touched source already LF — no normalization commit."
else
  echo "apply.sh: normalized CRLF->LF on:"
  git diff --cached --name-only -- "${touched[@]}" | sed 's/^/    /'
  git commit -qm "normalize CRLF->LF on series-touched files (pre-am base)" -- "${touched[@]}"
fi

count="$(ls "$here"/0*.patch | wc -l | tr -d ' ')"
echo "Applying $count RPCS3 patch(es) onto $base in $target ..."
git am --3way "$here"/0*.patch
echo "OK — $count patch(es) applied; HEAD now $(git rev-parse --short HEAD) (was $base)"
