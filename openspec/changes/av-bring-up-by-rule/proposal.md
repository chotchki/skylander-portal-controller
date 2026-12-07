# Phase AV - Bring-up by rule: inert made loud, listings derived, tests that hold rules, and the frame's time

## Why

On 2026-12-07 chotchki asked three things: whether the later games' engines are additive over Giants', whether all resource loading can be async, and "as we're closing gaps, are we fixing things systematically or with a bunch of special hacks?" Three read-only studies answered them the same day (their working is outside the tree, `~/workspace/guacamole-research/research-1207/`). He read the answers and said: "Fold in everything you've found so far." This change is that fold. The later games' answer is in [`docs/native/guacamole-design.md`](../../../docs/native/guacamole-design.md) (The six games, the whole-disc census); the other two answers are work, and it is ranked here.

**The fixes are mostly general. The wiring around them is hand work, and the tests have started pushing general fixes back into special cases.** Measured on 2.0 at `5270b36c`:

- **Of the last 150 code commits** (8.2 days, non-test code in `guacamole/src`, `guac-script`, `guac-motion`), 87 fix a rule at its cause for every level, 29 are per-level listings, 6 are special cases keyed on a name or a level in shared code, 2 tune a number and 26 are tooling, tests or back-outs. Behaviour keyed on a name or a level in shared code is under 40 sites in 88,000 non-test lines.
- **The allow lists fail silently.** About 1,300 placement names are written out by hand for seven levels, beside seven more allow lists of the same design. An unlisted placement or template is added inert with one line in a log no app code reads. AS holds 27 boxes whose fault was a thing inert for want of a listing in an area already in play; chotchki found 5 of them at the pad, and 4 made a level impossible to finish, which is what the list exists to prevent. The 28th: every grunt and enemy Giant on level 209 hurt nobody in every build to build-5270b36, because the templates their blows clone were off 209's list (AS.2315). Every walk through those fights passed.
- **The list was meant for one fight.** AH's design scoped the first fight to four Chompies and said what it wakes past its own stays "inert, logged, listed", a stand-in AJ deletes. AJ is still a backlog line; AS grew the list to seven levels.
- **The walks veto general rules.** 24,565 lines of per-level disc tests (155 tests) replay each level from its start. The fights draw on one session generator and the driver chases the nearest foe, so a correct shared rule that changes who is hurt when in area 1 moves every walk after it. In the sample's 8 days, 7 general fixes were narrowed, parked or unlisted to keep walks green (AS.2214 parked as a patch after moving 12 walks, AS.2083 narrowed to one script name after 13, three breakable setups kept off). All six name-keyed cases are in the sample's newer half.
- **Nothing holds a rule across levels.** No test asserts that nothing listed is inert or that a foe that swings can hurt.
- **The cost per level is moving the wrong way.** New shared rules per level fall (82 commits for 201, 21 so far for 209), listings stay at 150 to 280 names a level, and each level adds 3,000 to 9,000 lines of walks and 20 to 30 minutes of gate.

**"All resource loading async" is the wrong goal; the frame's time is lost elsewhere.** Every large read already runs on a task or a thread of its own. Of 1,272 slow frames in six playtest logs, 518 compiled a render pipeline in the frame and carry 121.5 s of the 164.2 s of slow-frame time; Bevy 0.20 compiles pipelines on the render thread on macOS by a `cfg`, so no change to loading moves that. And the largest loss is not a load at all: during a stay in one level the frame time grows (level 205 on 2026-12-04: 6,108 frames a minute down to about 1,900 over 50 minutes, p99 from 16 ms to 50 ms, the Mac's load falling meanwhile), and a level change resets it. No box covered it.

chotchki on the tests, 2026-12-07: "I'm wondering if a more dynamic playtest harness would be easier to adapt. Might be worth its own explore if something that switches modes to say, walk->fight->walk. Or even walk to a location with a time out would require less rework". That explore runs beside this proposal and shapes AV.10 to AV.12.

## What Changes

- **Inert is loud.** The host records every time a listed script clones an unlisted template or wakes, tells or holds in a set an unlisted scripted placement. Every disc test fails on a record that no box excuses, and a capture's note carries the list.
- **Listings come from the level's data.** A closure over the linked program from hand-named roots (an area's controllers and triggers) lists what those can clone, wake, tell and hold; the seven hand-written levels are its check. Who the engine walks comes from a placement's own data, not an encounter table. Whether the lists can go altogether waits on one measurement: every script awake on guacamole's own host, level by level.
- **Tests hold rules, not routes.** A standing rule for every lane: a general rule that moves a walk gets the walk redone, and nothing is narrowed to a name or a level to keep a walk green without an oracle read. Invariant tests that hold on any level. A goal-driven harness (reach a place inside a step budget, fight until a group ends) with one driver for the bench and the TV, and tests that start at an area, not at the level's start. The rules parked or narrowed for walks' sake go back in.
- **The frame's time.** What grows during a stay in a level, found and fixed. The level read timed by phase and fanned out. No pipeline compiled under an intro or a level entry on the Mac. The seven reads still on the frame moved off it. A level's end movie converted ahead of its end.
- **Out:** lazy sim inputs of any kind (collision by region, scripts linked on request, clip lengths arriving late: each makes a step depend on disk speed); a move to Bevy's `AssetServer` without a measurement that asks for it; any later game.

## Capabilities

### New Capabilities

None. Tooling, tests, performance and docs (`skip_specs: true`).

### Modified Capabilities

None.

## Impact

- `crates/guacamole/src/scripts.rs` (the woken list, the listings' wiring), `crates/guac-script` (the whitelist's answers), the level modules, `crates/guacamole/tests/common/` and every per-level disc test.
- The gate's time: the invariant suite adds steps; per-area starts and a shared driver take walks' time away.
- Lanes' standing text (`~/workspace/guac-lanes/bin/standing.txt`, outside the tree) and [`openspec/config.yaml`](../../config.yaml) are where the walk rule is written for a lane to read.
- AS goes on beside this change: a level's boxes stay AS's, and AV's boxes are the method they are built by.
