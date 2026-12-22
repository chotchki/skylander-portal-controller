# Sourced at the END of a lane's or review's env.sh. Puts bin/yield/cargo in front of the real
# one, so every build and disc run waits while chotchki plays a build. Set GUAC_LANE_FOLDER to
# your own folder under ~/workspace/guacamole-research/ before sourcing, so a YIELD file there
# holds you too. A TV run starts no cargo: make the pgrep check by hand before each.
case ":$PATH:" in *":/Users/chotchki/workspace/guac-lanes/bin/yield:"*) ;; *) export PATH="/Users/chotchki/workspace/guac-lanes/bin/yield:$PATH";; esac
