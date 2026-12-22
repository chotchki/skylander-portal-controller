#!/bin/zsh
# agent.sh <slug> <agent> <model> <effort> <prompt-file> [max-usd]
# One lane, review or orchestrator step as a headless Claude Code run (chotchki, 2026-11-13:
# bypass permissions for these runs only). <agent> is guac-lane, guac-reviewer or - for none.
# Runs from the main checkout, where the agent definitions and CLAUDE.md are. Writes, under
# ~/workspace/guacamole-research/<slug>/headless/<stamp>-<agent>/: prompt.txt (as sent),
# out.json (the CLI's result), REPORT.md (the run's final message), cost.txt (cost, turns,
# time, tokens by model). Prints that folder and the cost line. Exit 0 only on a clean result.
set -u
SLUG=$1; AGENT=$2; MODEL=$3; EFFORT=$4; PROMPT=$5; MAXUSD=${6:-}
MAIN=/Users/chotchki/workspace/skylander-portal-controller
A=$AGENT; [ "$A" = "-" ] && A=plain
D=~/workspace/guacamole-research/$SLUG/headless/$(date +%m%d-%H%M%S)-$A
mkdir -p $D
{ cat $PROMPT; cat <<'EOF'

---
**You are running headless, as one unattended process.** Nobody reads anything you write until your last message, and nobody can answer a question: where you'd ask, decide, and say in your report what you decided and why. Your process ends when you end your turn, and everything of yours still running is lost with it, so never end a turn while a command, a TV run or a build of yours is still going: start long work in the background with its output in a log, wait on it with Monitor and an until-loop on its done marker, and go on when it's finished. Your final message is your whole report; write it once, at the end, complete.
EOF
} > $D/prompt.txt
args=(-p --model $MODEL --effort $EFFORT --permission-mode bypassPermissions --output-format json)
[ "$AGENT" != "-" ] && args+=(--agent $AGENT)
[ -n "$MAXUSD" ] && args+=(--max-budget-usd $MAXUSD)
cd $MAIN
s=$(date +%s)
claude $args < $D/prompt.txt > $D/out.json 2> $D/stderr.log
rc=$?
python3 - $D $rc $(( $(date +%s)-s )) <<'EOF'
import json,sys
d,rc,wall=sys.argv[1],int(sys.argv[2]),int(sys.argv[3])
try: o=json.load(open(d+'/out.json'))
except Exception as e:
    open(d+'/cost.txt','w').write(f"no result: cli exit {rc}, {wall} s wall, out.json unreadable ({e})\n"); print(open(d+'/cost.txt').read()); sys.exit(1)
if isinstance(o,list): o=[x for x in o if isinstance(x,dict) and x.get('type')=='result'][-1]
open(d+'/REPORT.md','w').write(str(o.get('result',''))+'\n')
mu=o.get('modelUsage') or {}
per='; '.join(f"{m}: in {u.get('inputTokens',0)} out {u.get('outputTokens',0)} cache-read {u.get('cacheReadInputTokens',0)} cache-write {u.get('cacheCreationInputTokens',0)} ${u.get('costUSD',0):.2f}" for m,u in mu.items())
line=(f"cost ${o.get('total_cost_usd',0):.2f} turns {o.get('num_turns')} wall {wall} s api {int((o.get('duration_api_ms') or 0)/1000)} s "
      f"error={o.get('is_error')} subtype={o.get('subtype')} cli_exit={rc} session {o.get('session_id')}\n{per}\n")
open(d+'/cost.txt','w').write(line); print(d); print(line,end='')
sys.exit(0 if rc==0 and not o.get('is_error') else 1)
EOF
