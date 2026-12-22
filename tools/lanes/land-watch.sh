#!/bin/zsh
# Watch one landing: log the front app and any build-* game every 5 s while
# land.sh for <sha8> runs, then remove the YIELD files and print the result.
# Usage: land-watch.sh <sha8> <lane slug> [folder holding a YIELD file]...
# Waits on land.sh's own pid, found once by an anchored match, so a shell whose
# command line only quotes the pattern can never keep the loop alive
# (2026-11-27: two waiting shells that both quoted the pattern matched each
# other under pgrep -f and held a lane 6.5 h; pgrep skips only its own ancestors).
sha=$1; slug=$2; shift 2
R=$HOME/workspace/guacamole-research
W=$R/$slug/land-watch.txt
pid=$(pgrep -f "^/bin/zsh bin/land.sh ${sha}" | head -1)
: > $W
if [ -n "$pid" ]; then
  while kill -0 $pid 2>/dev/null; do
    echo "$(lsappinfo info -only name $(lsappinfo front) | head -1) game=$(pgrep -f 'guacamole-research/build-[0-9a-f]*/guacamole$' | tr '\n' ' ')" >> $W
    /bin/sleep 5
  done
else
  echo "land-watch: no land.sh for ${sha} found"
fi
for d in "$@"; do
  [ -e "$d/YIELD" ] && /bin/rm -f "$d/YIELD"
  ls "$d/YIELD" 2>&1
done
date
cut -c1-220 $R/$slug/land.out
echo ---
wc -l < $W
sort $W | uniq -c
git -C $HOME/workspace/skylander-portal-controller ls-remote origin refs/heads/2.0
df -g / | tail -1
