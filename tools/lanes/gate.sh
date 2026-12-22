#!/bin/zsh
# gate.sh <worktree> <outdir> [step ...]
# The lane gate as one unattended script, so no agent sits on it (chotchki, 2026-11-13).
# Runs in <worktree> with the disc keys from the main checkout's .env.dev and an extract
# clone of its own under <outdir>/extract (made if missing, removed on a pass).
# Steps, all by default, or only those named:
#   lint (fmt, clippy x4, openspec)  ws (cargo test --workspace)  e2e (guacamole e2e)
#   motion (guac-motion --include-ignored)  script (guac-script's three disc suites)
#   disc (every crates/guacamole/tests/giants_*.rs alone, giants_walkers last)
#   disc:<suite>[,<suite>...] (only those suites)
#   xdisc (the other crates' disc tests: guac-formats, guac-extract, guac-interface and
#     guac-server, every #[ignore]d test of their tests/ folders; chotchki, 2026-11-16,
#     after a green gate was found never to have run a lane's new guac-extract disc test)
#     except guac-extract's bink_convert_discs while GUAC_BINK_CONVERT_OUT is unset: a skip line says so
#   gpu (guacamole's *_gpu_lane tests, offscreen with no window, and the #[ignore]d unit
#     tests in its lib and binary; in the dev profile, which the ws step already built)
#   xdisc and gpu run last: a guac-extract test may write under the gate's extract clone,
#   and nothing after them reads it.
# Results: <outdir>/summary.txt, one line a step, then PASS or FAIL; a log a step beside it.
set -u
W=$1; O=$2; shift 2
steps=("$@"); [ ${#steps} = 0 ] && steps=(lint ws e2e motion script disc xdisc gpu)
MAIN=/Users/chotchki/workspace/skylander-portal-controller
mkdir -p $O; S=$O/summary.txt
export CARGO_BUILD_JOBS=4 CARGO_PROFILE_DEV_DEBUG=line-tables-only; unset CARGO_TARGET_DIR
cd $W || exit 2
for k in GUAC_GIANTS_DUMP GUAC_EXTRACT_DIR GUAC_CAPTURE_DIR GUAC_AC13_CAPTURE_DIR GUAC_AC21_CAPTURE_DIR; do
  v="$(grep -E "^${k}=" $MAIN/.env.dev | head -1 | cut -d= -f2-)"; [ -n "$v" ] && export "$k=$v"
done
export GUAC_DUMP_DIRS="$(dirname "$GUAC_GIANTS_DUMP")" GUAC_FFMPEG=/opt/homebrew/bin/ffmpeg GUAC_FFPROBE=/opt/homebrew/bin/ffprobe
if [ ! -d $O/extract ]; then mkdir -p $O/extract && cp -c -R "$GUAC_EXTRACT_DIR"/BLUS30968-01.00-* $O/extract/; fi
export GUAC_EXTRACT_DIR=$O/extract
echo "head $(git rev-parse --short HEAD) branch $(git branch --show-current) dirty=$(git status --short | grep -vc '^??') steps=${steps[*]} $(date '+%F %T')" >> $S
fail=0
# A tree that has the lock puzzle's feature is also checked with all three switches on (2026-12-02).
ALL3=test-hooks,played-card-games,played-lock-puzzles
locks=false; grep -q '^played-lock-puzzles' crates/guacamole/Cargo.toml && locks=true
hold() { while :; do
    l=$(sysctl -n vm.loadavg | awk '{print $2}'); f=$(df -g / | awk 'NR==2{print $4}')
    (( $(echo "$l < 32" | bc) )) && (( f >= 40 )) && break
    echo "hold $1: load $l free ${f}G $(date +%T)" >> $S; /bin/sleep 30; done; }
run() { n=$1; shift; hold $n; s=$(date +%s); "$@" > $O/$n.log 2>&1; rc=$?; [ $rc = 0 ] || fail=1
  echo "$n rc=$rc $(( $(date +%s)-s ))s load[$(sysctl -n vm.loadavg | tr -d '{}')] $(grep -E '^test result' $O/$n.log | awk '{p+=$4; f+=$6} END{if(NR) print "passed="p" failed="f}')" >> $S; }
disc() { for s in "$@"; do run disc-$s nice -n 10 cargo test -p guacamole --profile disc --test $s -- --ignored --nocapture --test-threads=4; done; }
for st in $steps; do case $st in
  lint) run fmt cargo fmt --all --check
        run clippy-ws nice -n 10 cargo clippy --workspace --all-targets -- -D warnings
        run clippy-hooks nice -n 10 cargo clippy -p guacamole --all-targets --features test-hooks -- -D warnings
        run clippy-nodef nice -n 10 cargo clippy -p guacamole --all-targets --no-default-features -- -D warnings
        run clippy-cards nice -n 10 cargo clippy -p guacamole --all-targets --features test-hooks,played-card-games -- -D warnings
        $locks && run clippy-locks nice -n 10 cargo clippy -p guacamole --all-targets --features $ALL3 -- -D warnings
        run openspec openspec validate --all --strict ;;
  ws)   run workspace nice -n 10 .githooks/ram-tmpdir.sh cargo test --workspace
        run bin-cards nice -n 10 .githooks/ram-tmpdir.sh cargo test -p guacamole --bin guacamole --features test-hooks,played-card-games
        $locks && run bin-locks nice -n 10 .githooks/ram-tmpdir.sh cargo test -p guacamole --bin guacamole --features $ALL3 ;;
  e2e)  while pgrep -f '^([^ ]*bash [^ ]*ram-tmpdir\.sh |[^ ]*/)?cargo test -p skylander-e2e-tests .*--ignored' > /dev/null; do echo "hold e2e: another e2e is running $(date +%T)" >> $S; /bin/sleep 30; done
        (cd phone && BUILD_TOKEN=e2e-test nice -n 10 trunk build) > $O/phone.log 2>&1
        E2E_APP=guacamole BUILD_TOKEN=e2e-test run e2e nice -n 10 .githooks/ram-tmpdir.sh cargo test -p skylander-e2e-tests --no-fail-fast -- --ignored --test-threads=1 --skip ios_ ;;
  motion) run motion nice -n 10 cargo test -p guac-motion -- --include-ignored ;;
  script) for s in giants_toys giants_lookups giants_levels; do
          run script-$s nice -n 10 cargo test -p guac-script --profile disc --test $s -- --ignored; done ;;
  disc) all=($(ls crates/guacamole/tests/giants_*.rs | xargs -n1 basename | sed 's/\.rs$//' | grep -v '^giants_walkers$'))
        [ -f crates/guacamole/tests/giants_walkers.rs ] && all+=(giants_walkers)
        disc $all
        # The lock puzzle's switch is off in the default build: its suite and the hub's once more with all three on.
        if $locks; then for s in giants_lock_puzzle giants_hub; do
          run disc3-$s nice -n 10 cargo test -p guacamole --profile disc --features $ALL3 --test $s -- --ignored --nocapture --test-threads=4; done; fi ;;
  disc:*) disc ${(s:,:)${st#disc:}} ;;
  xdisc) for c in guac-formats guac-extract guac-interface guac-server; do
          # The Bink converter's disc tests (openspec AW.16) need GUAC_BINK_CONVERT_OUT and the Bink
          # references (a librempeg build, RAD's tools under CrossOver), which this gate's environment
          # doesn't hold: without the key they are left out by name and the summary says so (2026-12-13,
          # after a gate on a tip that never touched guac-bink failed on ten of them for the unset key).
          tsel=(--test '*')
          if [ $c = guac-extract ] && [ -z "${GUAC_BINK_CONVERT_OUT:-}" ] && ! grep -qE '^GUAC_BINK_CONVERT_OUT=' $MAIN/.env.dev; then
            tsel=(); for f in crates/guac-extract/tests/*.rs; do b=${f:t:r}; [ $b = bink_convert_discs ] || tsel+=(--test $b); done
            echo "skip xdisc-guac-extract bink_convert_discs: GUAC_BINK_CONVERT_OUT unset, the Bink references are not in this gate's environment $(date '+%T')" >> $S
          fi
          run xdisc-$c nice -n 10 cargo test -p $c --profile disc $tsel --no-fail-fast -- --ignored; done ;;
  gpu)  run gpu-lanes nice -n 10 cargo test -p guacamole --test '*_gpu_lane' --no-fail-fast -- --ignored
        run unit-ignored nice -n 10 cargo test -p guacamole --lib --bin guacamole --no-fail-fast -- --ignored ;;
  *) echo "unknown step $st" >> $S; fail=1 ;;
esac; done
if [ $fail = 0 ]; then echo "PASS $(git rev-parse --short HEAD) $(date '+%F %T')" >> $S; else echo "FAIL $(git rev-parse --short HEAD) $(date '+%F %T')" >> $S; fi
[ $fail = 0 ] && rm -rf $O/extract
tail -60 $S
exit $fail
