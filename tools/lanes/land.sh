#!/bin/zsh
# land.sh <tip> [worktree to sweep]
# One landing as one unattended script (chotchki, 2026-11-13): the pre-checks, the working
# branch fast-forwarded to <tip> in the main checkout, pushed through the pre-push hook with
# SSH keepalives and checked on the remote, then the build trees swept. It builds nothing: a
# release is a v* tag, and a tag is cut only on chotchki's word.
# Prints [land] lines; exits non-zero at the first step that fails, having changed nothing past it.
# A push that doesn't reach the remote (the hook failed, the link dropped) puts the local branch
# back where it was, so the checkout never sits on a tip its own hook refused and a second try
# starts from the same state as the first (2026-12-22: the dry run's first push failed in the
# hook, the branch stayed fast-forwarded and this script's own pre-check then refused the retry).
set -u
HERE=${0:A:h}; source $HERE/lanes.env
cd $LANES_MAIN || exit 2
TIP=$(git rev-parse --verify "$1^{commit}") || exit 2
SW=${2:-}
T8=${TIP[1,8]}; mkdir -p $LANES_ROOT/logs; L=$LANES_ROOT/logs/push-$T8.log
say() { print -- "[land] $*"; }
# A push that changes one of the emulator workflow's own paths starts that workflow, and a new
# run cancels a gated build in flight (its concurrency group cancels in progress): an hour of
# Mac minutes gone. Such a landing waits the build out. If gh can't answer, it goes ahead.
if git diff --name-only HEAD $TIP | grep -qE '^(rpcs3-patches/|vendor/rpcs3$|\.gitmodules$|\.gitattributes$|\.github/workflows/rpcs3-patched\.yml$)'; then
  while [ -n "$(gh run list --workflow rpcs3-patched.yml --event workflow_dispatch --limit 5 --json status --jq '.[] | select(.status != "completed") | .status' 2>/dev/null)" ]; do
    say "hold: a gated emulator build is running and this landing would cancel it $(date +%T)"; /bin/sleep 120; done
fi
[ "$(git branch --show-current)" = "$LANES_BRANCH" ] || { say "the main checkout isn't on $LANES_BRANCH"; exit 3; }
remote=$(git ls-remote $LANES_REMOTE refs/heads/$LANES_BRANCH | cut -f1)
[ "$(git rev-parse HEAD)" = "$remote" ] || { say "$LANES_BRANCH here and on $LANES_REMOTE differ"; exit 3; }
git merge-base --is-ancestor HEAD $TIP || { say "$T8 isn't a fast-forward of $LANES_BRANCH"; exit 3; }
[ "$(git diff --cached --name-only | wc -l | tr -d ' ')" = 0 ] || { say "the main checkout has staged changes"; exit 3; }
odd=$(git diff --name-only HEAD $TIP | grep -vE '\.(rs|md|toml|lock|css|html|sh|py|txt|env|yaml|yml|json|patch|wxs|svg)$')
[ -n "$odd" ] && say "files of an unusual kind in the diff, look before trusting this: $odd"
say "diff: $(git diff --stat HEAD $TIP | tail -1)"
OLD=$(git rev-parse HEAD)
git merge --ff-only $TIP > /dev/null || { say "fast-forward failed"; exit 4; }
GIT_SSH_COMMAND="ssh -o ServerAliveInterval=15 -o ServerAliveCountMax=8" CARGO_BUILD_JOBS=4 nice -n 5 git push $LANES_REMOTE $LANES_BRANCH > $L 2>&1
prc=$?; echo "exit $prc" >> $L
remote=$(git ls-remote $LANES_REMOTE refs/heads/$LANES_BRANCH | cut -f1); echo "$remote refs/heads/$LANES_BRANCH" >> $L
say "pre-push: $(grep -E '^test result' $L | awk '{p+=$4; f+=$6} END{print "passed="p" failed="f}') push exit $prc"
if [ "$remote" != "$TIP" ]; then
  say "$LANES_BRANCH on $LANES_REMOTE is ${remote[1,8]}, not $T8: NOT pushed (log $L)"
  say "  the hook's last step: $(grep -a '\[pre-push\]' $L | tail -1 | sed $'s/\x1b\\[[0-9;]*m//g')"
  grep -a -m 4 -E '^error|^test .* FAILED$|^Diff in|^fatal' $L | cut -c1-200 | sed 's/^/[land]   /'
  # --keep moves the branch and the files the landing changed, and refuses (changing nothing)
  # if one of those files has been edited here since.
  if git reset -q --keep $OLD; then say "$LANES_BRANCH here is back at ${OLD[1,8]}"
  else say "couldn't put $LANES_BRANCH back at ${OLD[1,8]}: it stays fast-forwarded here, and a person has to look"; fi
  exit 5
fi
say "pushed: $LANES_BRANCH on $LANES_REMOTE = $T8 at $(date +%T)"
$HERE/sweep-objects.sh $LANES_MAIN $SW | sed 's/^/[land] /'
say "free $(df -g / | awk 'NR==2{print $4}') GiB, load $(sysctl -n vm.loadavg | tr -d '{}')"
