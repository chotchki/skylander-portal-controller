#!/bin/zsh
# drive.sh <slug> <worktree> <lane-model> <lane-effort> <review: none|narrow|full> <lane-prompt-file> [gate steps, quoted]
# Gate steps default to all; a lane that commits only docs and boxes can take "lint".
# One lane from its prompt to the working branch, unattended (chotchki, 2026-11-13): the lane
# as a headless run, the gate as a script, a review by risk, the gate again if the review moved
# the tip, then a short orchestrator run that reads the reports and either lands it (land.sh
# and a paragraph in the notes file) or stops and says why. Status lines go to
# $LANES_RESEARCH/<slug>/DRIVE.txt; the last is LANDED, HELD or FAILED.
set -u
HERE=${0:A:h}; source $HERE/lanes.env
SLUG=$1; W=$2; LM=$3; LE=$4; REVIEW=$5; PROMPT=$6; GSTEPS=${7:-}
R=$LANES_RESEARCH/$SLUG; mkdir -p $R; D=$R/DRIVE.txt
log() { print -- "$(date '+%F %T') $*" | tee -a $D; }
last() { ls -d $R/headless/*-$1 2>/dev/null | tail -1; }
tip() { git -C $W rev-parse --short=8 HEAD; }

log "lane start: $LM $LE, worktree $W at $(tip), landing on $LANES_BRANCH"
$HERE/agent.sh $SLUG lane $LM $LE $PROMPT > $R/.agent.out 2>&1; rc=$?
LD=$(last lane); log "lane end rc=$rc tip $(tip): $(head -1 $LD/cost.txt)"
[ $rc = 0 ] || { log "FAILED: the lane's run didn't end clean ($LD)"; exit 1; }
[ "$(git -C $W status --short | grep -vc '^??')" = 0 ] || { log "HELD: the lane left $W dirty"; exit 1; }

# A NOGATE file in the lane's folder ends the driver before gate-1: the session reviews first and gates the
# review's tip itself. Without it the session had to stop gate-1 mid-build, and a rustc stopped mid-build left
# a debug incremental cache that failed a later link (2026-11-30).
[ -e $R/NOGATE ] && { log "HELD before gate-1: $R/NOGATE (the session reviews, then gates)"; exit 0; }
$HERE/gate.sh $W $R/gate-1 ${=GSTEPS} > /dev/null 2>&1; g=$?
log "gate-1 $(tail -1 $R/gate-1/summary.txt)"
GATE=$R/gate-1
# A HOLD file in the lane's folder stops here: the session reviews and lands by hand
# (a lane that changes behaviour other parts of the product share).
[ -e $R/HOLD ] && { log "HELD: $R/HOLD asks for the session's own review before any landing"; exit 0; }

if [ "$REVIEW" != none ]; then
  t0=$(tip)
  { cat $HERE/review-$REVIEW.txt
    print -- "\nWORKTREE: $W, branch $(git -C $W branch --show-current), tip $t0, to land on $LANES_BRANCH. Your slug: ${SLUG}-review. The lane's slug: $SLUG."
    print -- "\nTHE GATE on the lane's tip ($GATE/summary.txt; a log a step beside it):\n"; cat $GATE/summary.txt
    print -- "\nTHE LANE'S PROMPT:\n"; cat $PROMPT
    print -- "\nTHE LANE'S REPORT, as handed over:\n"; cat $LD/REPORT.md
  } > $R/review-prompt.txt
  eff=medium; [ "$REVIEW" = full ] && eff=high
  $HERE/agent.sh ${SLUG}-review lane-reviewer opus $eff $R/review-prompt.txt > $R/.review.out 2>&1; rc=$?
  RD=$(ls -d $LANES_RESEARCH/${SLUG}-review/headless/*-lane-reviewer 2>/dev/null | tail -1)
  log "review ($REVIEW) end rc=$rc tip $(tip): $(head -1 $RD/cost.txt)"
  [ $rc = 0 ] || { log "FAILED: the review's run didn't end clean ($RD)"; exit 1; }
  if [ "$(tip)" != "$t0" ]; then
    $HERE/gate.sh $W $R/gate-2 ${=GSTEPS} > /dev/null 2>&1; g=$?
    log "gate-2 $(tail -1 $R/gate-2/summary.txt)"; GATE=$R/gate-2
  fi
else RD=""; fi

{ cat $HERE/orchestrate.txt
  print -- "\nLANE: $SLUG, worktree $W, tip $(tip), review: $REVIEW. THE SCRIPTS: $HERE. THE BRANCH: $LANES_BRANCH on $LANES_REMOTE. THE LANE'S FOLDER: $R. THE NOTES FILE: $LANES_NOTES."
  print -- "\nTHE LAST GATE ($GATE/summary.txt):\n"; tail -45 $GATE/summary.txt
  print -- "\nTHE LANE'S REPORT ($LD/REPORT.md):\n"; cat $LD/REPORT.md
  [ -n "$RD" ] && { print -- "\nTHE REVIEW'S REPORT ($RD/REPORT.md):\n"; cat $RD/REPORT.md; }
  print -- "\nCOSTS:\n$(cat $LD/cost.txt)"; [ -n "$RD" ] && cat $RD/cost.txt
} > $R/orchestrate-prompt.txt
$HERE/agent.sh ${SLUG} - fable medium $R/orchestrate-prompt.txt > $R/.orch.out 2>&1; rc=$?
OD=$(last plain); log "orchestrator end rc=$rc: $(head -1 $OD/cost.txt)"
# (2026-12-22: this was `grep | tail -1 || echo`, and tail's exit status hid the fallback.)
v=$(grep -E '^(LANDED|HELD|FAILED)' $OD/REPORT.md 2>/dev/null | tail -1)
log "${v:-HELD: the orchestrator gave no verdict line ($OD/REPORT.md)}"
