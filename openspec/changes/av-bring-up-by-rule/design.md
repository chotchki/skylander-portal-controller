# Design

## Context

AS brought six of sixteen story levels into play with per-level modules: lists of the placements whose scripts run, tables of who the engine walks, and a disc test file per level that replays it from its start. That method got levels in front of chotchki's kids fast, and the audit of 2026-12-07 found its fixes mostly general. It also found the two places the method now costs more than it gives: lists that fail without a sound, and walks that move whenever a shared rule is corrected. This change keeps the method's good half (the original's scripts on the VM, fixes in the host and never in the data, the stand-in ledger, mutation checks at review) and replaces those two.

## Goals / Non-Goals

**Goals**

- A thing that is inert for want of a listing is a failing test the day it is reached, not a find at the pad weeks later.
- A new level's listing is roots named by hand and the rest derived.
- A corrected shared rule costs a rerun, not a week of redone walks or a narrowing.
- A long stay in a level holds its frame time.

**Non-Goals**

- Dropping the allow lists now. `Whitelist::All` on the TV waits on AV.4's number.
- Parity work on any one level; that stays AS.
- Async loading as an end in itself (decision 6).

## Decisions

1. **Loud before derived.** AV.1 lands first and alone. It is small (one host list, one assertion in the shared bench), it needs no design, and the backlog it lights up is the measure of how wrong the hand lists are. Deriving the lists (AV.5) is checked against the same assertion.
2. **Roots by hand, reach by closure.** A level module keeps its prose and names an area's controllers and triggers. What those can clone, wake, tell or hold in a set is computed from the linked program (the reach `on_screen.rs` already computes for another purpose). The closure must contain every name the seven hand-written levels list; what it adds is either a found fault or an exclusion that names its box. The 8 boxes where a thing was worse listed than unlisted (AS.128's crowd among them) are the exclusions' first rows.
3. **A walk never vetoes a rule.** A lane that finds a general rule moves a walk redoes the walk and says what moved and why. Narrowing a rule to a name or a level needs an oracle read that says the narrow form is the original's. The cases already narrowed or parked (AV.13) are undone under the same rule.
4. **Tests assert what a kid needs, per area.** An area's test starts at that area (its list's start; decision 8 says why not from a saved state) and says "this group ends", "this door opens", "he reaches this place inside this many steps". A route that differs is a note. A hold, a death the health policy doesn't allow and a budget run out are failures, each named as what it is. The harness must not route round a real fault: a place he can't reach and a fight nobody can win stay failures (decision 8 says how).
5. **One driver.** The fight driver is copied into four test files and the Mac's runs use a python driver written per lane, which twice failed to finish 209's fight for want of a route. One goal list drives the bench and, through the test endpoints, the TV.
6. **Sim inputs whole, render async, nothing read on the frame.** Collision, placements, the linked program, clip lengths, the sound book and the interface model arrive whole before the run installs (AS.401 is what late looks like). Textures, meshes, audio bytes and video catch up behind the draw. That is the code's shape already; AV.16 to AV.19 finish it. `AssetServer` (AV.20) waits on evidence.
7. **Pipelines at entry are chotchki's call** (AV.17), as AE.25's were: compile every known level's keys under the getting-ready screen (a longer cold start, paid once a cache), or hold the hero's intro until the level's keys are in (a longer header at each cold entry). The session recommends the first.
8. **The driver: goals, classified outcomes, seeds** (the explore's report, 2026-12-07). The walks were already half dynamic: the fight driver chases the nearest foe over a flood route. What broke under a rule change sat around it: a fixed place, face or duration between the dynamic pieces (the cannon twice, a stairs pad, a 70-step lean), asserts that ride the dice (13 walks on 203 failed on one recorded health number, through five nested walk functions), no health policy, and a yes or no outcome that left a lane to probe by hand whether a kid was held. So the harness is chotchki's two shapes, one on the other (a walk to a place inside a step cap, and a list that switches from walk to fight and back by itself), with three things added. Outcomes are classified and a stall is diagnosed by the runner (AV.10), so a real hold stays a failure with a better message: two of AS.2150's six moved walks were real holds, and the driver never puts, writes state or skips a leg. Seeds are the acceptance test (AV.23): the same seed is the same run, a fault on any one seed fails, and a miss of the driver's own stands only beside a named box. And the core is one pure crate stepped by the bench and by the TV build in-process (AV.12). Saved states are not built: nothing can snapshot the VM, and a state a `put` fakes is one no walk reaches; a driven run's dice are cut at area marks instead (AV.11).

## Risks / Trade-offs

- **AV.1 will fail tests that pass today.** That is its purpose; each failure is listed, fixed or excused by a box, and the count is reported.
- **A derived list wakes more than a hand list.** More scripts awake costs frame time (AS.128) and shows unbuilt systems. The exclusions and AV.4's census bound it.
- **Redoing the harness while levels land.** Converted tests and old walks live side by side until an area's new test has caught, by mutation, what its old walk caught; then the old walk goes.
- **A goal-driven driver can hide a fault by walking round it.** Decision 4's failures and the invariant suite (AV.9) are the guard.

## Migration Plan

AV.1, then AV.4 and AV.5 beside AS's lanes. The harness in the report's stages: AV.10, AV.22, then AV.12 and AV.24. Each per-level test file converts an area at a time. AS's lane prompts carry decision 3 from the day this lands.

## Open Questions

- Whether `Whitelist::All` with a deny list is reachable before the story's end (AV.4 answers).
- What grows during a stay in a level (AV.15): answered 2026-12-09, the clones taken off kept in every scan and their TV entities drawn on, and every sequence ever started walked by every pose; fixed, a residual tenth of the slope left (AV.150).
- chotchki's call on AV.17.
