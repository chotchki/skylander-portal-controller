//! Walk away and back (openspec AS.3566): what a placement the hero left
//! holds when he comes back. Every scripted placement but a creature is
//! watched step by step; each stretch it's awake is a wake, kept as the
//! behaviour it first ticked in and the one it was left in. A placement
//! that a kid changed (its first wake left it in another behaviour than it
//! began in) and that slept and woke again is a return: it comes back
//! changed, or it comes back as it began (shut again, armed again, its
//! talk ready again). [`Sleepers::came_back_as_they_began`] names the
//! second kind; the test reads each against the script.

use std::collections::BTreeMap;

use guac_script::Handle;

use super::Run;

/// From the step it woke to the step it slept or went (`None` while it's
/// still awake), and what it did between.
#[derive(Debug, Clone, PartialEq)]
pub struct Wake {
    pub from: u32,
    pub to: Option<u32>,
    /// The behaviour it ticked in at the wake's first step a behaviour
    /// read, lowercased.
    pub began: Option<String>,
    /// The behaviour it was in at the last awake step.
    pub left: Option<String>,
    /// Every behaviour it took this wake, in order, without repeats.
    pub took: Vec<String>,
}

/// A placement and its wakes.
#[derive(Debug, Clone)]
pub struct Watched {
    pub name: String,
    pub script: String,
    pub range: f32,
    pub wakes: Vec<Wake>,
    pub removed: Option<u32>,
}

impl Watched {
    /// Changed on its first wake and woken again since.
    pub fn returned(&self) -> bool {
        let Some(first) = self.wakes.first() else {
            return false;
        };
        self.wakes.len() > 1 && first.to.is_some() && first.began != first.left
    }

    /// A return whose later wake began as the first did, though the first
    /// left it otherwise: the sleep took back what the kid did.
    pub fn began_again(&self) -> Option<&Wake> {
        if !self.returned() {
            return None;
        }
        let first = &self.wakes[0];
        self.wakes[1..]
            .iter()
            .find(|w| w.began.is_some() && w.began == first.began)
    }

    pub fn line(&self) -> String {
        let wakes: Vec<String> = self
            .wakes
            .iter()
            .map(|w| {
                format!(
                    "{}-{} [{}]",
                    w.from,
                    w.to.map_or("on".to_owned(), |t| t.to_string()),
                    w.took.join(" > ")
                )
            })
            .collect();
        format!(
            "{} ({}, range {:.0} ft){}: {}",
            self.name,
            self.script,
            self.range,
            self.removed
                .map_or(String::new(), |s| format!(", removed at {s}")),
            wakes.join("; ")
        )
    }
}

/// The level's non-creature scripted placements, watched.
#[derive(Debug, Default)]
pub struct Sleepers {
    pub watched: BTreeMap<Handle, Watched>,
}

impl Sleepers {
    /// Every placement of the level's file with a script and a range, but
    /// the creatures.
    pub fn of(run: &Run) -> Self {
        let creatures = run.world.creatures();
        let mut watched = BTreeMap::new();
        for p in &run.files.placed {
            let Some(script) = p.script.as_deref() else {
                continue;
            };
            let Some(&h) = run.handles.get(&p.obj) else {
                continue;
            };
            if creatures.contains(&h) || run.vm.placement_of(h).is_none() {
                continue;
            }
            let Some(a) = run.world.actor(h) else {
                continue;
            };
            if !a.managed {
                continue;
            }
            watched.insert(
                h,
                Watched {
                    name: p.name.clone(),
                    script: script.to_owned(),
                    range: a.range,
                    wakes: Vec::new(),
                    removed: None,
                },
            );
        }
        Self { watched }
    }

    /// This step's wakes, sleeps and behaviours.
    pub fn record(&mut self, run: &Run) {
        let step = run.steps;
        for (&h, w) in &mut self.watched {
            let Some(id) = run.vm.placement_of(h) else {
                continue;
            };
            let removed = run.vm.removed(id) || run.world.actor(h).is_none_or(|a| a.removed);
            if removed {
                if w.removed.is_none() {
                    w.removed = Some(step);
                    if let Some(last) = w.wakes.last_mut()
                        && last.to.is_none()
                    {
                        last.to = Some(step);
                    }
                }
                continue;
            }
            let awake = run.world.actor(h).is_some_and(|a| a.active) && !run.vm.asleep(id);
            let behaviour = run.vm.behaviour(id).map(str::to_ascii_lowercase);
            let open = w.wakes.last().is_some_and(|l| l.to.is_none());
            match (awake, open) {
                (true, false) => w.wakes.push(Wake {
                    from: step,
                    to: None,
                    began: behaviour.clone(),
                    left: behaviour.clone(),
                    took: behaviour.iter().cloned().collect(),
                }),
                (true, true) => {
                    let last = w.wakes.last_mut().unwrap();
                    if last.began.is_none() {
                        last.began.clone_from(&behaviour);
                    }
                    if let Some(b) = &behaviour
                        && last.took.last() != Some(b)
                    {
                        last.took.push(b.clone());
                    }
                    last.left = behaviour;
                }
                (false, true) => w.wakes.last_mut().unwrap().to = Some(step),
                (false, false) => {}
            }
        }
    }

    /// The returns: changed on the first wake, woken again.
    pub fn returns(&self) -> Vec<&Watched> {
        self.watched.values().filter(|w| w.returned()).collect()
    }

    /// The ones a test reads against its script: what the kid did, undone
    /// by his walking away.
    pub fn came_back_as_they_began(&self) -> Vec<&Watched> {
        self.watched
            .values()
            .filter(|w| w.began_again().is_some())
            .collect()
    }

    pub fn print(&self, title: &str) {
        let returns = self.returns();
        println!(
            "{title}: {} watched, {} returned",
            self.watched.len(),
            returns.len()
        );
        for w in returns {
            let flag = if w.began_again().is_some() {
                "BEGAN AGAIN "
            } else {
                ""
            };
            println!("  {flag}{}", w.line());
        }
    }
}
