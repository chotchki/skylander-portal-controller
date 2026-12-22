#!/bin/zsh
# land.sh <tip> <build-worktree> "<what the build holds, one line>"
# One landing as one unattended script (chotchki, 2026-11-13): the pre-checks, 2.0
# fast-forwarded to <tip>, pushed through the pre-push hook with SSH keepalives and
# checked on the remote, then a release build with test-hooks in <build-worktree>
# (which must sit at <tip>), its phone on the same token, smoke-checked, and the trees swept.
# Prints a summary; exits non-zero at the first step that fails, having changed nothing past it.
set -u
TIP=$(git -C /Users/chotchki/workspace/skylander-portal-controller rev-parse --verify "$1^{commit}") || exit 2
BW=$2; WHAT=$3
MAIN=/Users/chotchki/workspace/skylander-portal-controller; R=~/workspace/guacamole-research
T8=${TIP[1,8]}; T7=${TIP[1,7]}; B=$R/build-$T7; L=~/workspace/guac-lanes/logs/push-$T8.log
cd $MAIN
say() { print -- "[land] $*"; }
[ "$(git branch --show-current)" = 2.0 ] || { say "main checkout isn't on 2.0"; exit 3; }
git fetch origin 2.0 -q
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/2.0)" ] || { say "2.0 and origin/2.0 differ"; exit 3; }
git merge-base --is-ancestor HEAD $TIP || { say "$T8 isn't a fast-forward of 2.0"; exit 3; }
[ "$(git -C $BW rev-parse HEAD)" = "$TIP" ] || { say "$BW isn't at $T8"; exit 3; }
[ "$(git -C $BW status --short | grep -vc '^??')" = 0 ] || { say "$BW is dirty"; exit 3; }
odd=$(git diff --name-only HEAD $TIP | grep -vE '\.(rs|md|wesl|toml|lock|ron|css|html|sh|yaml|yml|json)$')
[ -n "$odd" ] && say "files of an unusual kind in the diff, look before trusting this: $odd"
say "diff: $(git diff --stat HEAD $TIP | tail -1)"
git merge --ff-only $TIP > /dev/null || { say "fast-forward failed"; exit 4; }
GIT_SSH_COMMAND="ssh -o ServerAliveInterval=15 -o ServerAliveCountMax=8" CARGO_BUILD_JOBS=4 nice -n 5 git push origin 2.0 > $L 2>&1
prc=$?; echo "exit $prc" >> $L
remote=$(git ls-remote origin refs/heads/2.0 | cut -f1); echo "$remote refs/heads/2.0" >> $L
say "pre-push: $(grep -E '^test result' $L | awk '{p+=$4; f+=$6} END{print "passed="p" failed="f}') push exit $prc"
[ "$remote" = "$TIP" ] || { say "origin/2.0 is $remote, not $T8: NOT pushed (log $L). 2.0 is fast-forwarded locally."; exit 5; }
say "pushed: origin/2.0 = $T8 at $(date +%T)"
mkdir -p $B/logs $B/check $B/check-shots
export BUILD_TOKEN=build-$T7 CARGO_BUILD_JOBS=4
print -- "$T8: $WHAT" > $B/what.txt
cd $BW
uptime >> $B/logs/build.load
(cd phone && nice -n 10 trunk build --release) > $B/logs/phone.log 2>&1 || { say "phone build failed ($B/logs/phone.log)"; exit 6; }
nice -n 10 cargo build --release -p guacamole --features test-hooks,played-card-games,played-lock-puzzles > $B/logs/guacamole.log 2>&1 || { say "build failed ($B/logs/guacamole.log)"; exit 6; }
cp target/release/guacamole $B/guacamole
cd $B/check; print 'BIND_PORT=18785\nWINDOW_MODE=desktop' > .env.dev
GUAC_MUTE=1 GUAC_TEST_POSTED_PADS_ONLY=1 GUAC_SHOT_DIR=$B/check-shots $B/guacamole > run.log 2>&1 &
pid=$!
for i in {1..60}; do curl -sf http://127.0.0.1:18785/api/version > version.json && break; /bin/sleep 1; done
curl -sf http://127.0.0.1:18785/ > index.html
wasm=$(grep -o '/[^"]*_bg\.wasm' index.html | head -1)
curl -sf "http://127.0.0.1:18785$wasm" > served.wasm
kill $pid 2>/dev/null
srv=$(grep -c "build-$T7" version.json); ph=$(grep -c "build-$T7" served.wasm)
[ "$srv" -ge 1 ] && [ "$ph" -ge 1 ] || { say "token smoke check failed: server $srv phone $ph"; exit 7; }
say "build: $B/guacamole ready $(date '+%F %H:%M'), server and phone on build-$T7"
~/workspace/guac-lanes/sweep-objects.sh $MAIN $BW | sed 's/^/[land] /'
say "free $(df -g / | awk 'NR==2{print $4}') GiB, load $(sysctl -n vm.loadavg | tr -d '{}')"
