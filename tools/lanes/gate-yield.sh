#!/bin/zsh
# gate-yield.sh <gate.sh pid> <gate folder>: holds a running gate between its steps while
# someone plays on this Mac (lanes.env's LANES_PLAY_PATTERN). gate.sh has no playing check of
# its own and can't be edited under a run, so this stops the gate's own shell (SIGSTOP, by pid,
# after reading that the pid is still that gate): the suite already running ends by itself and
# no next step starts. When nothing has matched for a minute the shell goes on (SIGCONT). Ends
# when the gate ends.
HERE=${0:A:h}; source $HERE/lanes.env
p=$1; O=$2; L=$O/yield.log; held=0; quiet=0
# A gate started with step names carries them after its folder (2026-12-09: a one-step rerun ended this watcher at once).
mine() { ps -o command= -p $p 2>/dev/null | grep -qE "gate.sh .* $O( .*)?\$"; }
while mine; do
  if pgrep -f "$LANES_PLAY_PATTERN" >/dev/null 2>&1; then
    quiet=0
    if [ $held = 0 ]; then mine && kill -STOP $p && held=1 && echo "held $(date '+%F %T')" >> $L; fi
  else
    quiet=$((quiet+1))
    if [ $held = 1 ] && [ $quiet -ge 3 ]; then mine && kill -CONT $p && held=0 && echo "going on $(date '+%F %T')" >> $L; fi
  fi
  /bin/sleep 20
done
echo "gate gone $(date '+%F %T')" >> $L
