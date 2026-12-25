#!/bin/zsh
# gate.sh <worktree> <outdir> [step ...]
# The lane gate as one unattended script, so no agent sits on it (chotchki, 2026-11-13).
# Runs in <worktree>. Steps, all by default, or only those named:
#   lint (fmt for the workspace and the phone, clippy for the workspace and for the server
#         with test-hooks, check and clippy on the release feature set, the same three
#         clippy lines again for Windows through win-clippy.sh, openspec)
#   ws   (cargo test --workspace, then the phone crate's own unit tests on the host: it is
#         outside the workspace)
#   e2e  (the phone built at BUILD_TOKEN=e2e-test, then the product's mock e2e suites, one
#         test at a time, each launcher hidden; the ios_ suites need a Simulator and the
#         live_ suites a real RPCS3 on the HTPC, so neither runs here)
# Results: <outdir>/summary.txt, one line a step, then PASS or FAIL; a log a step beside it.
# Before each step it holds while the Mac is loaded or short of disk, while it is on battery,
# while someone is playing (lanes.env's LANES_PLAY_PATTERN) and while a YIELD file sits in the
# lane's folder (the one <outdir> is in). A step already running ends by itself; no next one starts.
# A hold is two lines in the summary, one as it starts and one as it ends.
# A step that fails after the Mac slept inside it (pmset's log) is run ONCE more, any step: each
# can run twice. Only the last run decides; the first one's log is kept as <step>.slept.log.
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
# wait_while <step> <probe>: the probe calls `because <kind> <words>` for each reason to wait.
# The summary gets the reasons as the hold starts and every kind it saw as it ends, not a line a
# round: five hours on battery made 600 lines, and the driver pastes the file into a prompt.
because() { now+=("$2"); (( ${kinds[(Ie)$1]} )) || { kinds+=($1); seen+=("$2"); }; }
wait_while() { local n=$1 probe=$2 t0=""; local -a now kinds seen
  while :; do
    now=(); $probe; (( ${#now} )) || break
    [ -n "$t0" ] || { t0=$(date +%s); echo "hold $n: ${(j:; :)now} $(date +%T)" >> $S; }
    /bin/sleep ${LANES_HOLD_SECS:-30}; done
  [ -z "$t0" ] || echo "hold $n: over after $(( $(date +%s)-t0 ))s, saw: ${(j:; :)seen} $(date +%T)" >> $S; }
busy() { local l f
    l=$(sysctl -n vm.loadavg | awk '{print $2}'); f=$(df -g / | awk 'NR==2{print $4}')
    (( $(echo "$l < 32" | bc) )) || because load "load $l"
    (( f >= 40 )) || because disk "free ${f}G"
    pgrep -f "$LANES_PLAY_PATTERN" > /dev/null 2>&1 && because playing "someone is playing"
    # On battery the Mac idle-sleeps mid-step and a suite fails for no fault of the branch.
    [ -z "${LANES_ON_BATTERY:-}" ] && pmset -g batt 2>/dev/null | grep -q "Battery Power" && because battery "on battery (LANES_ON_BATTERY=1 runs anyway)"
    [ -e ${O:h}/YIELD ] && because yield "${O:h}/YIELD"; }
other_gate() { shlock -f $LANES_ROOT/e2e.lock -p $$ || because lock "another gate's e2e holds the lock"; }
other_suite() { pgrep -f '^([^ ]*/)?cargo test -p skylander-e2e-tests .*--ignored' > /dev/null && because suite "another e2e is running"; }
# slept <from> <to> (epoch seconds): the date and time of the first "Entering Sleep state" line in
# pmset's log between them, or fails. ("Entering DarkWake state" is a lid closing while the Mac
# still runs.) The log is long and slow to print, so only a failed step asks.
slept() { local d c z e
  pmset -g log 2>/dev/null | LC_ALL=C awk -v a="$(/bin/date -r $1 +%F)" -v b="$(/bin/date -r $2 +%F)" \
      '$1 >= a && $1 <= b && $4 == "Sleep" && /Entering Sleep state/ {print $1, $2, $3}' |
    while read -r d c z; do
      e=$(/bin/date -j -f '%F %T %z' "$d $c $z" +%s) || continue
      (( e >= $1 && e <= $2 )) && { print -- "$d $c"; return 0; }
    done
  return 1; }
attempt() { s=$(date +%s); "$@" > $O/$n.log 2>&1; rc=$?; t=$(date +%s); }
result() { echo "rc=$rc $(( t-s ))s load[$(sysctl -n vm.loadavg | tr -d '{}')] $(grep -E '^test result' $O/$n.log | awk '{p+=$4; f+=$6} END{if(NR) print "passed="p" failed="f}')"; }
run() { n=$1; shift; wait_while $n busy; attempt "$@"
  again=""
  if [ $rc != 0 ] && z=$(slept $s $t); then
    echo "$n first run: $(result)" >> $S
    echo "$n SLEPT INSIDE that run (the Mac entered sleep $z): running it ONCE more, and only the second run counts" >> $S
    mv $O/$n.log $O/$n.slept.log
    local first_end=$t
    wait_while $n busy; [ $n = e2e ] && wait_while $n other_suite
    attempt "$@"
    again=" (second run)"
    # From past the first run's end: the log stamps whole seconds, and the two runs can share one.
    [ $rc != 0 ] && z=$(slept $(( s > first_end ? s : first_end+1 )) $t) && again=" (second run: it failed and slept inside too, $z; not run a third time)"
  fi
  [ $rc = 0 ] || fail=1
  echo "$n $(result)$again" >> $S; }
# The server embeds the phone's bundle, so nothing compiles without one. A worktree that has
# never built the phone gets a plain build here; the e2e step builds its own, with its token.
[ -d phone/dist ] || run phone-dist zsh -c 'cd phone && nice -n 10 trunk build'
for st in $steps; do case $st in
  lint) run fmt cargo fmt --all --check
        run fmt-phone zsh -c 'cd phone && cargo fmt --all --check'
        run clippy-ws nice -n 10 cargo clippy --workspace --all-targets -- -D warnings
        run clippy-hooks nice -n 10 cargo clippy -p skylander-server -p skylander-e2e-tests --all-targets --features skylander-server/test-hooks -- -D warnings
        run check-release nice -n 10 cargo check -p skylander-server --no-default-features --features sky-stats,mock-driver-runtime
        run clippy-release nice -n 10 cargo clippy -p skylander-server --no-default-features --features sky-stats,mock-driver-runtime -- -D warnings
        # Windows, type-checked and linted from the Mac: a check, never a run (CI's Windows job is the run).
        if $HERE/win-clippy.sh --have; then
          run win-clippy-ws nice -n 10 $HERE/win-clippy.sh --workspace --all-targets
          run win-clippy-hooks nice -n 10 $HERE/win-clippy.sh -p skylander-server -p skylander-e2e-tests --all-targets --features skylander-server/test-hooks
          run win-clippy-release nice -n 10 $HERE/win-clippy.sh -p skylander-server --no-default-features --features sky-stats,mock-driver-runtime
        else echo "win-clippy SKIPPED: $($HERE/win-clippy.sh --why)" >> $S; fi
        run openspec openspec validate --all --strict ;;
  ws)   run workspace nice -n 10 cargo test --workspace
        run phone-tests zsh -c 'cd phone && nice -n 10 cargo test' ;;
  e2e)  # One gate's e2e at a time. The pgrep alone let two gates through together: both waited on a
        # third, both saw it end and both started (2026-12-23, twice). shlock takes the lock in one
        # step and takes over a dead holder's; the pgrep stays for a lane running a suite by hand.
        wait_while e2e other_gate
        wait_while e2e other_suite
        (cd phone && BUILD_TOKEN=e2e-test nice -n 10 trunk build) > $O/phone.log 2>&1 || { echo "phone rc=1 (trunk build, $O/phone.log)" >> $S; fail=1; }
        suites=(); for f in crates/e2e-tests/tests/*.rs; do b=${f:t:r}; case $b in ios_*|live_*) ;; *) suites+=(--test $b) ;; esac; done
        shots=$(git status --short docs/assets/screens | wc -l | tr -d ' ')
        BUILD_TOKEN=e2e-test run e2e nice -n 10 cargo test -p skylander-e2e-tests $suites --no-fail-fast -- --ignored --test-threads=1
        # screenshot_tour rewrites the tracked screenshots it is named for; a gate checks the flow and leaves the tree as it found it.
        if [ $shots = 0 ] && [ -n "$(git status --short docs/assets/screens)" ]; then git checkout -- docs/assets/screens; echo "e2e: the tour's rewritten docs/assets/screens put back" >> $S; fi
        rm -f $LANES_ROOT/e2e.lock ;;
  *) echo "unknown step $st" >> $S; fail=1 ;;
esac; done
if [ $fail = 0 ]; then echo "PASS $(git rev-parse --short HEAD) $(date '+%F %T')" >> $S; else echo "FAIL $(git rev-parse --short HEAD) $(date '+%F %T')" >> $S; fi
tail -60 $S
exit $fail
