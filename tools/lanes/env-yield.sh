# Sourced (zsh) at the END of a lane's or review's env.sh. Puts yield/cargo in front of the
# real one, so every build and test run waits while someone plays on this Mac. Set LANE_FOLDER
# to your own folder under the research root before sourcing, so a YIELD file there holds you
# too. A run that starts no cargo makes the check by hand: pgrep -f "$LANES_PLAY_PATTERN".
HERE=${${(%):-%x}:A:h}; source $HERE/lanes.env
export LANES_REAL_CARGO=${LANES_REAL_CARGO:-$(whence -p cargo)}
case ":$PATH:" in *":$HERE/yield:"*) ;; *) export PATH="$HERE/yield:$PATH";; esac
