//! The test driver's core (openspec AV.10, design decision 8): a list of
//! legs a hero plays through by himself, each ending in an outcome that
//! names what happened. Pure: no Bevy, no I/O, no disc. A run (the disc
//! tests' bench, AV.22; the TV build's fixed step later, AV.12) shows the
//! driver what it needs through [`Sight`], asks [`Driver::step`] once a game
//! step and does what the [`Step`] says.
//!
//! This is the driver's contract, in our own words, written before the
//! code.
//!
//! # Why
//!
//! The level walks it replaces typed places, faces and step counts between
//! a few pieces that already reacted to the world, so a corrected rule that
//! moved a foe by a metre moved the walk, and a walk that failed said only
//! that it failed: a lane then probed by hand whether a kid was held or the
//! walk was lost. A list here names goals (a place, a group's end, a thing
//! pressed until its state changes, a block pushed by its face) and the
//! driver finds its own way to each, so what moves under a rule change is
//! the way, not the test, and every failure says what kind it is.
//!
//! # A list
//!
//! A [`Leg`] is a [`Goal`], a step cap, conditions that must hold by the
//! leg's end ([`Leg::must`]) and conditions that must hold the whole leg
//! through ([`Leg::holds`]). The legs run in order; the first that fails
//! ends the list, the rest reported not run. The driver never skips a leg,
//! never sets the hero down anywhere (no teleport), never writes game state:
//! everything it does goes through the pad. The one exception is the health
//! policy's food ([`Health::Fed`]), which it asks of the run as [`Step::Feed`]
//! and counts.
//!
//! # Walk, fight, walk
//!
//! A leg that walks (to a place, to a block's face, to a thing to press)
//! turns to a fight by itself when a foe engages: a member of one of the
//! policy's sets ([`Policy::foes`]) awake within [`Policy::engage`] of him.
//! It fights the nearest (ties by handle, lower first) until none is near,
//! then walks on from where the fight left him, routing afresh. A group's
//! leg ([`Goal::EndGroup`]) fights its own members wherever they are within
//! [`Policy::chase`]. A cutscene or a held scene lets the stick go and stops
//! every clock but the cap.
//!
//! The fight is a kid's plain one, no dodging (a driver that dodged well
//! would hide a fight getting harder): run at the foe on the route, swing
//! every [`Policy::swing_every`] steps within [`Policy::swing_within`], and
//! step back out for 30 steps after 240 pressed into it.
//!
//! # Ways
//!
//! Ways come from `guac_motion::route` on [`Policy::grid`] (a hero's,
//! [`guac_motion::route::Grid::HERO`], by default) with the hero's own solid
//! fitting at every cell ([`Sight::fit`]), replanned every 90 steps, when
//! the target has moved 3 m, and when he has stood pressed 60 steps. The
//! driver walks at the first cell of the way over 1.5 m off. With no way at
//! all it does not charge the straight line (that is how a walk falls in a
//! pit): it stands, plans twice more 90 steps apart, and ends the leg as no
//! way, naming what blocks the straight line first.
//!
//! # Outcomes
//!
//! Every leg ends in one [`Outcome`]:
//!
//! - reached: as planned, already true at its start, or detoured, with the
//!   ratio of what he walked to the first plan's length; a leg given
//!   [`Leg::detour`] fails a ratio over it, the guard against a way round
//!   an invisible wall;
//! - died: his health out under [`Health::AsIs`], or the food past its
//!   limit under [`Health::Fed`];
//! - no way: the router finds none, with the first thing on the straight
//!   line that blocks it (a body by name, a cell with no ground, a step too
//!   high), or no heading of eight moves him;
//! - group stuck: a group's members still in, each with its state, life and
//!   place, none of which he can reach or wake;
//! - unhittable: a foe in reach he swung at that never lost health, or a
//!   thing pressed that never changed;
//! - driver lost: a way exists and he is free on the headings named, but
//!   the driver got nowhere: the driver's fault, not the level's;
//! - timed out: the cap ran out while he was still making progress;
//! - stopped: a script stopped (the run's own count rose), or the run
//!   panicked in a step, its text kept;
//! - unmet: a [`Leg::must`] false at the end, or a [`Leg::holds`] broken,
//!   named.
//!
//! # Stalls
//!
//! A leg that makes no progress for [`Policy::stall`] steps is diagnosed as
//! the lanes did it by hand: the group's members still in are listed with
//! their states; a way is asked of the router and, with none, the first
//! blocked edge of the straight line is named; with one, the stick is held
//! on each of eight headings for 30 steps from where he stands and the
//! headings that moved him are kept. Progress is any of: nearer the leg's
//! target than ever before by half a metre, a member of the leg's group
//! hurt or gone, a pushed block moved, a condition of the goal changed.
//!
//! # Time and chance
//!
//! The driver counts steps ([`Sight::step`]), never wall time. It draws no
//! random number: the run's own generator, seeded by the run, is the only
//! chance, so one list on one seed is one run (chotchki, 2026-12-07: a
//! seeded generator keeps playback deterministic). Ties break by handle.
//! It keeps no hash map it iterates.

#![forbid(unsafe_code)]

mod driver;
mod goal;
mod report;
mod sight;

pub use driver::{Driver, PadOut, Step};
pub use goal::{Axis, Cond, Goal, Leg, Place};
pub use report::{Blocker, LegReport, Member, Outcome, Reach, Report};
pub use sight::{HeroNow, Life, Scene, Sight, Thing};

pub use guac_motion::route::{Fit, Grid};
pub use guac_motion::seam::Vec3;

/// The hero's health, said once for a whole list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Health {
    /// Fed back to `to` of his full health whenever he falls under `under`
    /// of it (both fractions), each feed counted per leg; past `most` feeds
    /// in a leg he counts as died. A fight's stand-in for a kid's food and
    /// dodging, which the driver doesn't do.
    Fed { under: f32, to: f32, most: u32 },
    /// Never fed: a test that means a kid can win it unfed.
    AsIs,
}

/// How the driver plays a list, said once.
#[derive(Debug, Clone, PartialEq)]
pub struct Policy {
    pub health: Health,
    /// The sets whose members he fights when they engage on any leg.
    pub foes: Vec<String>,
    /// How near (across the ground) an awake foe engages him, metres.
    pub engage: f32,
    /// How far a group's leg chases its members, across the ground and up
    /// or down, metres.
    pub chase: f32,
    pub chase_height: f32,
    /// Steps with no progress before a leg is diagnosed.
    pub stall: u32,
    /// The router's grid.
    pub grid: Grid,
    /// The button a swing is (0 the bottom face), how often and how near.
    pub swing: usize,
    pub swing_every: u32,
    pub swing_within: f32,
    /// How near a place is reached, metres, unless the goal says.
    pub within: f32,
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            health: Health::AsIs,
            foes: Vec::new(),
            engage: 12.0,
            chase: 40.0,
            chase_height: 12.0,
            stall: 600,
            grid: Grid::HERO,
            swing: 0,
            swing_every: 20,
            swing_within: 5.0,
            within: 1.0,
        }
    }
}

#[cfg(test)]
mod tests;
