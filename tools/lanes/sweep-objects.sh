#!/bin/sh
# Delete Mac debug-info object files (target/*/deps/*.rcgu.o) older than a day
# from each build tree named, skipping any tree a cargo or rustc is building in.
# Incremental builds name compile units afresh, so these pile up forever; the
# binaries and dependencies stay fresh without them (checked 2026-11-01).
# Each crate's incremental state untouched for a day goes with them: lane-a's
# links failed on 2026-11-02 after a sweep left a day-old incremental state
# pointing at objects it had deleted, so the two age out together.
# Usage: sweep-objects.sh <tree> [<tree> ...]   (a tree is a checkout root)
for tree in "$@"; do
  busy=$(for p in $(pgrep -x cargo; pgrep -x rustc); do
    lsof -a -p "$p" -d cwd -Fn 2>/dev/null | sed -n 's/^n//p'
  done | grep -c "^$tree")
  if [ "$busy" -gt 0 ]; then
    echo "skip $tree: building"
    continue
  fi
  before=$(df -g / | awk 'NR==2{print $4}')
  find "$tree"/target/*/deps -name '*.rcgu.o' -mtime +1 -delete 2>/dev/null
  find "$tree"/target/*/incremental -mindepth 1 -maxdepth 1 -type d -mtime +1 \
    -exec rm -rf {} + 2>/dev/null
  after=$(df -g / | awk 'NR==2{print $4}')
  echo "swept $tree: free ${before}G -> ${after}G"
done
