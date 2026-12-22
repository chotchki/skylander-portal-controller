#!/usr/bin/env python3
"""Build a Guacamole lane's Workflow script from a JSON spec.

The implementation steps run on Sonnet with .claude/agents/guac-lane.md's rules inlined; the review
runs on Opus with guac-reviewer.md's. Every string goes into the script through json.dumps, so a
backtick or ${ in a prompt can't break the script, and each step's report is handed on by
concatenation, never a placeholder. Until a session restarts and registers the agent types by name,
this is how the lanes use them.

Usage: mklane.py spec.json out.js
Spec: {"name", "description", "worktree", "branch", "base", "blocks", "trailer", "review_trailer",
       "steps": [{"label", "phase", "task", "model" and "trailer" (optional, over lane_model and trailer)}, ...],
       "review": "<what the review checks>",
       "lane_model": "sonnet" (default), "review_model": "opus" (default)}
"""
import json, re, sys

AGENTS = '/Users/chotchki/workspace/skylander-portal-controller/.claude/agents'


def body(name):
    text = open(f'{AGENTS}/{name}.md').read()
    return re.sub(r'\A---\n.*?\n---\n', '', text, count=1, flags=re.S).strip()


def main(spec_path, out_path):
    spec = json.load(open(spec_path))
    phases = [s['phase'] for s in spec['steps']] + ['Review']
    seen, uniq = set(), []
    for p in phases:
        if p not in seen:
            seen.add(p)
            uniq.append(p)
    def ctx(trailer):
        return (
            f"YOUR LANE: work ONLY in {spec['worktree']} on branch {spec['branch']} "
            f"(from 2.0 at {spec['base']}). YOUR ID BLOCKS: {spec['blocks']}. "
            f"Commit messages end in exactly:\n{trailer}"
        )
    j = json.dumps
    out = []
    out.append('export const meta = {')
    out.append(f"  name: {j(spec['name'])},")
    out.append(f"  description: {j(spec['description'])},")
    out.append('  phases: [' + ', '.join('{ title: ' + j(p) + ' }' for p in uniq) + '],')
    out.append('}')
    out.append(f'const LANE = {j(body("guac-lane"))}')
    out.append(f'const REVIEWER = {j(body("guac-reviewer"))}')
    out.append(f"const CTX = {j(ctx(spec['trailer']))}")
    out.append(f"const REVIEW_CTX = {j(ctx(spec['review_trailer']))}")
    out.append(f"const LANE_MODEL = {j(spec.get('lane_model', 'sonnet'))}")
    out.append(f"const REVIEW_MODEL = {j(spec.get('review_model', 'opus'))}")
    out.append('const reports = []')
    for s in spec['steps']:
        out.append(
            'reports.push({ label: ' + j(s['label']) + ', report: await agent('
            + 'LANE + "\\n\\n" + ' + (j(ctx(s['trailer'])) if 'trailer' in s else 'CTX')
            + ' + "\\n\\n" + ' + j(s['task'])
            + ' + (reports.length ? "\\n\\nEarlier steps in this lane (their reports):\\n" + '
            + 'reports.map(r => "--- " + r.label + " ---\\n" + r.report).join("\\n") : ""), '
            + '{ label: ' + j(s['label']) + ', phase: ' + j(s['phase']) + ', model: '
            + (j(s['model']) if 'model' in s else 'LANE_MODEL') + ' }) })'
        )
    out.append(
        'const review = await agent(REVIEWER + "\\n\\n" + REVIEW_CTX + "\\n\\n" + '
        + j("Adversarially review branch " + spec['branch'] + " in " + spec['worktree']
            + " (git -C " + spec['worktree'] + " diff " + spec['base'] + "...HEAD). " + spec['review'])
        + ' + "\\n\\nThe lane\'s reports:\\n" + reports.map(r => "--- " + r.label + " ---\\n" + r.report).join("\\n"), '
        + "{ label: 'review', phase: 'Review', model: REVIEW_MODEL })"
    )
    out.append('return { reports, review }')
    open(out_path, 'w').write('\n'.join(out) + '\n')
    print('wrote', out_path, 'steps', len(spec['steps']))


if __name__ == '__main__':
    main(sys.argv[1], sys.argv[2])
