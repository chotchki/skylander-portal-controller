#!/bin/zsh
# land.sh <tip> [worktree to sweep]
# One landing as one unattended script (chotchki, 2026-11-13): the pre-checks, the working
# branch fast-forwarded to <tip> in the main checkout, pushed through the pre-push hook with
# SSH keepalives and checked on the remote, then the build trees swept. It builds nothing: a
# release is a v* tag, and a tag is cut only on chotchki's word.
# Prints [land] lines; exits non-zero at the first step that fails, having changed nothing past it.
set -u
HERE=${0:A:h}; source $HERE/lanes.env
cd $LANES_MAIN || exit 2
TIP=$(git rev-parse --verify "$1^{commit}") || exit 2
SW=${2:-}
T8=${TIP[1,8]}; mkdir -p $LANES_ROOT/logs; L=$LANES_ROOT/logs/push-$T8.log
say() { print -- "[land] $*"; }
[ "$(git branch --show-current)" = "$LANES_BRANCH" ] || { say "the main checkout isn't on $LANES_BRANCH"; exit 3; }
remote=$(git ls-remote $LANES_REMOTE refs/heads/$LANES_BRANCH | cut -f1)
[ "$(git rev-parse HEAD)" = "$remote" ] || { say "$LANES_BRANCH here and on $LANES_REMOTE differ"; exit 3; }
git merge-base --is-ancestor HEAD $TIP || { say "$T8 isn't a fast-forward of $LANES_BRANCH"; exit 3; }
[ "$(git diff --cached --name-only | wc -l | tr -d ' ')" = 0 ] || { say "the main checkout has staged changes"; exit 3; }
odd=$(git diff --name-only HEAD $TIP | grep -vE '\.(rs|md|toml|lock|css|html|sh|py|txt|env|yaml|yml|json|patch|wxs|svg)$')
[ -n "$odd" ] && say "files of an unusual kind in the diff, look before trusting this: $odd"
say "diff: $(git diff --stat HEAD $TIP | tail -1)"
git merge --ff-only $TIP > /dev/null || { say "fast-forward failed"; exit 4; }
GIT_SSH_COMMAND="ssh -o ServerAliveInterval=15 -o ServerAliveCountMax=8" CARGO_BUILD_JOBS=4 nice -n 5 git push $LANES_REMOTE $LANES_BRANCH > $L 2>&1
prc=$?; echo "exit $prc" >> $L
remote=$(git ls-remote $LANES_REMOTE refs/heads/$LANES_BRANCH | cut -f1); echo "$remote refs/heads/$LANES_BRANCH" >> $L
say "pre-push: $(grep -E '^test result' $L | awk '{p+=$4; f+=$6} END{print "passed="p" failed="f}') push exit $prc"
[ "$remote" = "$TIP" ] || { say "$LANES_BRANCH on $LANES_REMOTE is $remote, not $T8: NOT pushed (log $L). $LANES_BRANCH is fast-forwarded locally."; exit 5; }
say "pushed: $LANES_BRANCH on $LANES_REMOTE = $T8 at $(date +%T)"
$HERE/sweep-objects.sh $LANES_MAIN $SW | sed 's/^/[land] /'
say "free $(df -g / | awk 'NR==2{print $4}') GiB, load $(sysctl -n vm.loadavg | tr -d '{}')"
