//! What each leg ended in.

use std::fmt;

use guac_motion::seam::Vec3;

use crate::sight::Life;

/// How a reach came.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reach {
    /// Within a fifth over the first plan's length.
    Planned,
    /// True at the leg's first step.
    AlreadyTrue,
    /// Longer than a fifth over the plan.
    Detoured,
}

/// What blocks a straight line first.
#[derive(Debug, Clone, PartialEq)]
pub enum Blocker {
    /// A body by its name, where the line meets it.
    Body(String, Vec3),
    /// A cell on the line with no ground he can stand on within a step.
    NoGround(Vec3),
    /// Ground up a step higher than he walks.
    TooHigh(Vec3),
    /// Nothing on the line, but no way either (the router's reach or cap).
    Unseen,
    /// He stands held: no heading of eight moved him.
    Held(Vec3),
}

/// A group's member as a diagnosis lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub name: String,
    pub behaviour: String,
    pub life: Life,
    pub at: Vec3,
    /// How far under him (negative: over), metres.
    pub under: f32,
    /// Whether the router found a way to it.
    pub way: bool,
}

/// How a leg ended.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Reached {
        how: Reach,
        /// Walked over the first plan's length (1 when already true).
        ratio: f32,
    },
    Died {
        fed: u32,
    },
    NoWay {
        blocker: Blocker,
    },
    GroupStuck {
        members: Vec<Member>,
        /// What the run said when the leg ended, if anything (a panic's
        /// text).
        note: Option<String>,
    },
    Unhittable {
        foe: String,
        swings: u32,
    },
    DriverLost {
        /// The headings (degrees) the stick moved him on.
        free: Vec<f32>,
        /// On a group's leg, its members still in.
        members: Vec<Member>,
    },
    TimedOut,
    Stopped {
        what: String,
    },
    Unmet {
        cond: String,
    },
    /// After a failed leg: never started.
    NotRun,
}

impl Outcome {
    /// The class's name.
    pub fn class(&self) -> &'static str {
        match self {
            Outcome::Reached { .. } => "reached",
            Outcome::Died { .. } => "died",
            Outcome::NoWay { .. } => "no way",
            Outcome::GroupStuck { .. } => "group stuck",
            Outcome::Unhittable { .. } => "unhittable",
            Outcome::DriverLost { .. } => "driver lost",
            Outcome::TimedOut => "timed out",
            Outcome::Stopped { .. } => "stopped",
            Outcome::Unmet { .. } => "unmet",
            Outcome::NotRun => "not run",
        }
    }

    /// A fault of the level's or ours, not the driver's: what a seed sweep
    /// fails on any one seed (openspec AV.23).
    pub fn is_fault(&self) -> bool {
        matches!(
            self,
            Outcome::GroupStuck { .. }
                | Outcome::NoWay { .. }
                | Outcome::Unhittable { .. }
                | Outcome::Stopped { .. }
                | Outcome::Died { .. }
                | Outcome::Unmet { .. }
        )
    }
}

/// One leg's record.
#[derive(Debug, Clone, PartialEq)]
pub struct LegReport {
    pub name: &'static str,
    pub outcome: Outcome,
    /// The step it began and how many it took.
    pub from: u32,
    pub steps: u32,
    /// Feeds in it.
    pub fed: u32,
    /// The first plan's length and what he walked, metres.
    pub planned: f32,
    pub walked: f32,
    /// Health he lost in it (each drop summed, food not counted).
    pub lost: f32,
    /// Plans his solid didn't fit, taken on his knee rays' clearance.
    pub unfitted: u32,
    /// Foes it turned to fight, by name, in order.
    pub fought: Vec<String>,
    /// The limit [`crate::Leg::detour`] set, if any.
    pub detour: Option<f32>,
}

impl LegReport {
    /// Whether this leg failed: any outcome but a reach, and a reach past
    /// its detour limit.
    pub fn failed(&self) -> bool {
        match &self.outcome {
            Outcome::Reached { ratio, .. } => self.detour.is_some_and(|d| *ratio > d),
            _ => true,
        }
    }
}

/// A list's record, leg by leg.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub legs: Vec<LegReport>,
}

impl Report {
    /// The first failed leg.
    pub fn failure(&self) -> Option<&LegReport> {
        self.legs.iter().find(|l| l.failed())
    }

    pub fn passed(&self) -> bool {
        !self.legs.is_empty() && self.failure().is_none()
    }

    /// A leg's record by name.
    pub fn leg(&self, name: &str) -> Option<&LegReport> {
        self.legs.iter().find(|l| l.name == name)
    }
}

fn v(p: Vec3) -> String {
    format!("({:.2}, {:.2}, {:.2})", p.x, p.y, p.z)
}

impl fmt::Display for Blocker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Blocker::Body(n, at) => write!(f, "{n} at {}", v(*at)),
            Blocker::NoGround(at) => write!(f, "no ground at {}", v(*at)),
            Blocker::TooHigh(at) => write!(f, "a step too high at {}", v(*at)),
            Blocker::Unseen => write!(f, "nothing on the straight line (the router's reach)"),
            Blocker::Held(at) => write!(f, "held at {} on eight headings", v(*at)),
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Reached { how, ratio } => {
                write!(f, "reached ({how:?}, walked {ratio:.2} of the plan)")
            }
            Outcome::Died { fed } => write!(f, "died (fed {fed})"),
            Outcome::NoWay { blocker } => write!(f, "no way: {blocker}"),
            Outcome::GroupStuck { members, note } => {
                write!(f, "group stuck:")?;
                for m in members {
                    write!(
                        f,
                        " [{} {} {:?} at {}, {:.1} m under him, way {}]",
                        m.name,
                        m.behaviour,
                        m.life,
                        v(m.at),
                        m.under,
                        m.way
                    )?;
                }
                if let Some(n) = note {
                    write!(f, " ({n})")?;
                }
                Ok(())
            }
            Outcome::Unhittable { foe, swings } => {
                write!(f, "unhittable: {foe} after {swings} swings")
            }
            Outcome::DriverLost { free, members } => {
                write!(f, "driver lost: free on {free:?}")?;
                for m in members {
                    write!(
                        f,
                        " [{} {} {:?} at {}, way {}]",
                        m.name,
                        m.behaviour,
                        m.life,
                        v(m.at),
                        m.way
                    )?;
                }
                Ok(())
            }
            Outcome::TimedOut => write!(f, "timed out still progressing"),
            Outcome::Stopped { what } => write!(f, "stopped: {what}"),
            Outcome::Unmet { cond } => write!(f, "unmet: {cond}"),
            Outcome::NotRun => write!(f, "not run"),
        }
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for l in &self.legs {
            writeln!(
                f,
                "  {:<40} {} | step {} +{} fed {} lost {:.0} plan {:.1} m walked {:.1} m unfitted {} fought {}{}",
                l.name,
                l.outcome,
                l.from,
                l.steps,
                l.fed,
                l.lost,
                l.planned,
                l.walked,
                l.unfitted,
                l.fought.len(),
                if l.failed() { "  <- FAILED" } else { "" }
            )?;
        }
        Ok(())
    }
}
