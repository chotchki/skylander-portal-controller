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
    /// Every behaviour it took this wake, in order, each with the steps it
    /// held it.
    pub took: Vec<(String, u32)>,
}

/// Steps a behaviour is held before the wake counts as settled in it: past
/// a STARTUP's set-up and its delays (201's spike gates hold a 30-step one
/// on every wake before they settle).
pub const SETTLED: u32 = 60;

impl Wake {
    /// The first behaviour it held [`SETTLED`] steps: where its STARTUP left
    /// it, a wake's start being the same each time (it runs again on every
    /// wake).
    pub fn settled(&self) -> Option<&str> {
        self.took
            .iter()
            .find(|t| t.1 >= SETTLED)
            .map(|t| t.0.as_str())
    }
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
    /// The wakes a kid changed it on: settled in one behaviour and left in
    /// another, with a wake after.
    fn changed(&self) -> impl Iterator<Item = (usize, &Wake)> {
        let n = self.wakes.len();
        self.wakes.iter().enumerate().filter(move |(k, w)| {
            k + 1 < n && w.to.is_some() && w.settled().is_some() && w.settled() != w.left.as_deref()
        })
    }

    /// Changed on a wake and woken again since.
    pub fn returned(&self) -> bool {
        self.changed().next().is_some()
    }

    /// A return whose later wake settled where the changed one did: the
    /// sleep took back what the kid did.
    pub fn began_again(&self) -> Option<&Wake> {
        self.changed().find_map(|(k, w)| {
            self.wakes[k + 1..]
                .iter()
                .find(|l| l.settled().is_some() && l.settled() == w.settled())
        })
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
                    w.took
                        .iter()
                        .map(|t| format!("{} x{}", t.0, t.1))
                        .collect::<Vec<_>>()
                        .join(" > ")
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
                    took: behaviour.iter().map(|b| (b.clone(), 1)).collect(),
                }),
                (true, true) => {
                    let last = w.wakes.last_mut().unwrap();
                    if last.began.is_none() {
                        last.began.clone_from(&behaviour);
                    }
                    if let Some(b) = &behaviour {
                        match last.took.last_mut() {
                            Some(t) if &t.0 == b => t.1 += 1,
                            _ => last.took.push((b.clone(), 1)),
                        }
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

    /// With `GUAC_SLEEPERS_OUT` set to a file outside the tree, every
    /// placement that woke more than once, one line each, for a reading by
    /// hand (appended, a title line first).
    pub fn print(&self, title: &str) {
        if let Ok(out) = std::env::var("GUAC_SLEEPERS_OUT") {
            let lines: Vec<String> = self
                .watched
                .values()
                .filter(|w| w.wakes.len() > 1)
                .map(Watched::line)
                .collect();
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&out)
                .unwrap_or_else(|e| panic!("{out}: {e}"));
            writeln!(f, "== {title}\n{}", lines.join("\n"))
                .unwrap_or_else(|e| panic!("{out}: {e}"));
        }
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

/// Scripts that settle again on each wake by their own design, each seen
/// going back by itself inside one wake or doing nothing a kid keeps: a
/// door that opens as he nears and shuts behind him, a camera framing that
/// takes the view as he walks into it, a townsperson who turns to him and
/// back to work, a crane that swings by itself. The eye-timer door isn't
/// one: left open in `timerrestore` it comes back shut by the sleep, not
/// its timer (openspec AS.3630, filed where a test meets it).
pub const BY_DESIGN: [&str; 6] = [
    "Generic_House_door_Script.ai",
    "205_CasinoDoor.ai",
    "Pop_To_Camera_X.ai",
    "205_HammeringSlave.ai",
    "CraneHead.ai",
    "Crane.ai",
];

impl Sleepers {
    /// Every placement that came back as it began, but the scripts in
    /// [`BY_DESIGN`] and those `filed` names (a script and the box that
    /// asks the oracle about it): each one's line, for the test's panic.
    pub fn undone(&self, filed: &[(&str, &str)]) -> Vec<String> {
        self.came_back_as_they_began()
            .into_iter()
            .filter(|p| !BY_DESIGN.iter().any(|d| p.script.ends_with(d)))
            .filter(|p| !filed.iter().any(|(s, _)| p.script.ends_with(s)))
            .map(Watched::line)
            .collect()
    }
}
