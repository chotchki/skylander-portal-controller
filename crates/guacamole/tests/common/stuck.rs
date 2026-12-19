//! Foes stuck on nothing (openspec AS.3510's state on the landed levels):
//! a creature awake and alive that holds one behaviour past [`BOUND`]
//! steps with no clip playing on it the whole while. Level 206's riveter
//! is the case that names it: his charge clip refused while its copy
//! played, his state then waiting on the time remaining of nothing. A foe
//! standing idle plays its idle clip, so a looping idle never counts; a
//! script that waits on its own timer with no clip does, and is read by
//! hand. One a clip has never played on waits on its own trigger and isn't
//! counted, nor are the scripts in [`WAITS_ON_ITS_TRIGGER`].

use std::collections::BTreeMap;

/// Scripts that hold one behaviour with no clip by design though a clip has
/// played on them: a spawner holds `battle` while it spawns, a closet only a Giant
/// breaks holds `wait to open` until he does (214's stands, 2026-12-19).
pub const WAITS_ON_ITS_TRIGGER: [&str; 2] = [
    "S2_Enemy_ChompySpawner.ai",
    "MonsterCloset_TitanDestructible.ai",
];

use guac_script::Handle;

use super::{Run, is_death};

/// Steps one behaviour is held with no clip on him before he counts: 20 s,
/// past any attack's wind-up and cool-down the landed levels' foes take.
pub const BOUND: u32 = 1200;

/// One creature's count.
#[derive(Debug, Clone)]
struct Held {
    behaviour: String,
    since: u32,
    /// The last step a clip played on him.
    clip: u32,
}

/// A creature that counted: where, as what, from which step.
#[derive(Debug, Clone, PartialEq)]
pub struct Stuck {
    pub name: String,
    pub script: String,
    pub behaviour: String,
    pub from: u32,
    pub at: [f32; 3],
}

/// Every creature of a run, watched step by step.
#[derive(Debug, Default)]
pub struct StuckFoes {
    held: BTreeMap<Handle, Held>,
    /// The creatures a clip has played on: a spawner or a closet that never
    /// plays one waits on its own trigger, not on a clip.
    played: std::collections::BTreeSet<Handle>,
    pub stuck: BTreeMap<Handle, Stuck>,
    /// The ones that held a behaviour past [`BOUND`] with no clip ever
    /// played on them: a spawner or a closet waiting on its trigger, or a
    /// foe frozen before his first clip. Printed for a reading, not
    /// counted.
    pub silent: BTreeMap<Handle, Stuck>,
}

impl StuckFoes {
    pub fn record(&mut self, run: &Run) {
        let step = run.steps;
        let mut on: std::collections::BTreeSet<Handle> = Default::default();
        for s in run.world.sequences() {
            if s.plays() {
                on.insert(s.actor);
            }
        }
        for h in run.world.creatures() {
            let Some(a) = run.world.actor(h) else {
                continue;
            };
            let id = run.vm.placement_of(h);
            let gone = a.removed || id.is_some_and(|i| run.vm.removed(i));
            let asleep = !a.active || id.is_some_and(|i| run.vm.asleep(i));
            let behaviour = id
                .and_then(|i| run.vm.behaviour(i))
                .unwrap_or("")
                .to_ascii_lowercase();
            if gone || asleep || behaviour.is_empty() || is_death(&behaviour) {
                self.held.remove(&h);
                continue;
            }
            let held = self.held.entry(h).or_insert_with(|| Held {
                behaviour: behaviour.clone(),
                since: step,
                clip: step,
            });
            if held.behaviour != behaviour {
                *held = Held {
                    behaviour: behaviour.clone(),
                    since: step,
                    clip: step,
                };
            }
            if on.contains(&h) {
                held.clip = step;
                self.played.insert(h);
            }
            let from = held.since.max(held.clip);
            if step.saturating_sub(from) >= BOUND
                && !self.stuck.contains_key(&h)
                && !self.silent.contains_key(&h)
            {
                let script = run
                    .files
                    .placed
                    .iter()
                    .find(|p| run.handles.get(&p.obj) == Some(&h))
                    .and_then(|p| p.script.clone())
                    .unwrap_or_else(|| "a clone".to_owned());
                if WAITS_ON_ITS_TRIGGER.iter().any(|w| script.ends_with(w)) {
                    continue;
                }
                let into = if self.played.contains(&h) {
                    &mut self.stuck
                } else {
                    &mut self.silent
                };
                into.insert(
                    h,
                    Stuck {
                        name: run.world.name(h),
                        script,
                        behaviour,
                        from,
                        at: a.position.to_array(),
                    },
                );
            }
        }
    }

    pub fn lines(&self) -> Vec<String> {
        Self::listed(&self.stuck)
    }

    /// [`Self::silent`]'s lines.
    pub fn silent_lines(&self) -> Vec<String> {
        Self::listed(&self.silent)
    }

    fn listed(of: &BTreeMap<Handle, Stuck>) -> Vec<String> {
        of.values()
            .map(|s| {
                format!(
                    "{} ({}) in `{}` from step {} at ({:.1}, {:.1}, {:.1})",
                    s.name, s.script, s.behaviour, s.from, s.at[0], s.at[1], s.at[2]
                )
            })
            .collect()
    }
}
