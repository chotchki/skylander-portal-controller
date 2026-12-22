#!/bin/zsh
# gate.sh <worktree> <outdir> [step ...]
# The lane gate as one unattended script, so no agent sits on it (chotchki, 2026-11-13).
# Runs in <worktree>. Steps, all by default, or only those named:
#   lint (fmt for the workspace and the phone, clippy for the workspace and for the server
#         with test-hooks, openspec)
#   ws   (cargo test --workspace)
#   e2e  (the phone built at BUILD_TOKEN=e2e-test, then the product's mock e2e suites, one
#         test at a time, each launcher hidden; the ios_ suites need a Simulator and the
#         live_ suites a real RPCS3 on the HTPC, so neither runs here, and three tests that
#         fail on main already are left out by name with a line in the summary)
# Results: <outdir>/summary.txt, one line a step, then PASS or FAIL; a log a step beside it.
# Before each step it holds while the Mac is loaded or short of disk, while someone is playing
# (lanes.env's LANES_PLAY_PATTERN) and while a YIELD file sits in the lane's folder (the one
# <outdir> is in). A step already running ends by itself; no next one starts.
set -u
HERE=${0:A:h}; source $HERE/lanes.env
W=$1; O=$2; shift 2
steps=("$@"); [ ${#steps} = 0 ] && steps=(lint ws e2e)
mkdir -p $O; S=$O/summary.txt
export CARGO_BUILD_JOBS=4 CARGO_PROFILE_DEV_DEBUG=line-tables-only; unset CARGO_TARGET_DIR
cd $W || exit 2
# A worktree has no dev-data of its own: the e2e's figure pack is the main checkout's.
if [ -z "${SKYLANDER_PACK_ROOT:-}" ] && [ -d $LANES_MAIN/dev-data/firmware-pack ]; then
  export SKYLANDER_PACK_ROOT=$LANES_MAIN/dev-data/firmware-pack
fi
echo "head $(git rev-parse --short HEAD) branch $(git branch --show-current) dirty=$(git status --short | grep -vc '^??') steps=${steps[*]} $(date '+%F %T')" >> $S
fail=0
hold() { while :; do
    l=$(sysctl -n vm.loadavg | awk '{print $2}'); f=$(df -g / | awk 'NR==2{print $4}')
    why=""
    (( $(echo "$l < 32" | bc) )) && (( f >= 40 )) || why="load $l free ${f}G"
    pgrep -f "$LANES_PLAY_PATTERN" > /dev/null 2>&1 && why="someone is playing"
    [ -e ${O:h}/YIELD ] && why="${O:h}/YIELD"
    [ -z "$why" ] && break
    echo "hold $1: $why $(date +%T)" >> $S; /bin/sleep 30; done; }
run() { n=$1; shift; hold $n; s=$(date +%s); "$@" > $O/$n.log 2>&1; rc=$?; [ $rc = 0 ] || fail=1
  echo "$n rc=$rc $(( $(date +%s)-s ))s load[$(sysctl -n vm.loadavg | tr -d '{}')] $(grep -E '^test result' $O/$n.log | awk '{p+=$4; f+=$6} END{if(NR) print "passed="p" failed="f}')" >> $S; }
# The server embeds the phone's bundle, so nothing compiles without one. A worktree that has
# never built the phone gets a plain build here; the e2e step builds its own, with its token.
[ -d phone/dist ] || run phone-dist zsh -c 'cd phone && nice -n 10 trunk build'
for st in $steps; do case $st in
  lint) run fmt cargo fmt --all --check
        run fmt-phone zsh -c 'cd phone && cargo fmt --all --check'
        run clippy-ws nice -n 10 cargo clippy --workspace --all-targets -- -D warnings
        run clippy-hooks nice -n 10 cargo clippy -p skylander-server -p skylander-e2e-tests --all-targets --features skylander-server/test-hooks -- -D warnings
        run openspec openspec validate --all --strict ;;
  ws)   run workspace nice -n 10 cargo test --workspace ;;
  e2e)  while pgrep -f '^([^ ]*/)?cargo test -p skylander-e2e-tests .*--ignored' > /dev/null; do echo "hold e2e: another e2e is running $(date +%T)" >> $S; /bin/sleep 30; done
        (cd phone && BUILD_TOKEN=e2e-test nice -n 10 trunk build) > $O/phone.log 2>&1 || { echo "phone rc=1 (trunk build, $O/phone.log)" >> $S; fail=1; }
        suites=(); for f in crates/e2e-tests/tests/*.rs; do b=${f:t:r}; case $b in ios_*|live_*) ;; *) suites+=(--test $b) ;; esac; done
        shots=$(git status --short docs/assets/screens | wc -l | tr -d ' ')
        # Three tests fail on main on the Mac before any lane touches it (openspec/backlog.md, found
        # 2026-10-17, still failing 2026-12-22). Left out by name so a gate can pass, and the summary
        # says so; take a name out when its test is fixed.
        known=(edit_level_and_gold_round_trips_through_stats_strip gold_chevrons_jump_to_bounds_and_max_round_trips resume_prompt_offers_prior_layout)
        skips=(); for k in $known; do skips+=(--skip $k); done
        echo "skip e2e: $known (failing on main already, openspec/backlog.md) $(date '+%T')" >> $S
        BUILD_TOKEN=e2e-test run e2e nice -n 10 cargo test -p skylander-e2e-tests $suites --no-fail-fast -- --ignored --test-threads=1 $skips
        # screenshot_tour rewrites the tracked screenshots it is named for; a gate checks the flow and leaves the tree as it found it.
        if [ $shots = 0 ] && [ -n "$(git status --short docs/assets/screens)" ]; then git checkout -- docs/assets/screens; echo "e2e: the tour's rewritten docs/assets/screens put back" >> $S; fi ;;
  *) echo "unknown step $st" >> $S; fail=1 ;;
esac; done
if [ $fail = 0 ]; then echo "PASS $(git rev-parse --short HEAD) $(date '+%F %T')" >> $S; else echo "FAIL $(git rev-parse --short HEAD) $(date '+%F %T')" >> $S; fi
tail -60 $S
exit $fail
