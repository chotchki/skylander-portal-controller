//! What a driver sees of a run, each step.

use guac_motion::route::Fit;
use guac_motion::seam::{BodyId, PhysicsSeam, Vec3};

/// The hero now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeroNow {
    pub pivot: Vec3,
    /// His health as his scripts hold it; none before he's in.
    pub health: Option<f32>,
}

/// Whether a thing is in the world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Life {
    /// Taken off, or never run.
    Gone,
    Asleep,
    /// In the world with no script running it: inert (an unlisted
    /// placement's state, openspec AV.1). Never fought, never woken.
    Inert,
    Awake,
}

/// A placement or a creature by name.
#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    /// Its handle in the run: ties break by it, lower first.
    pub handle: u64,
    pub at: Vec3,
    pub life: Life,
    /// Its script's behaviour now, lower case; empty with none.
    pub behaviour: String,
    /// Its health as its scripts hold it, if they do.
    pub hp: Option<f32>,
    /// Its body in the seam now, if it has one.
    pub body: Option<BodyId>,
    /// Its solid's half size across the ground (x, z) and up, if it has one.
    pub half: Option<Vec3>,
}

/// What holds the stick from the player.
#[derive(Debug, Clone, PartialEq)]
pub enum Scene {
    Play,
    /// A cutscene up, by name.
    Cutscene(String),
    /// A scene holds the pads with no cutscene named.
    Held,
}

/// A run as the driver sees it. Every answer is the run's state now; the
/// driver asks nothing that changes it.
pub trait Sight {
    /// Steps since the run began.
    fn step(&self) -> u32;
    fn hero(&self) -> Option<HeroNow>;
    /// The world's collision as the run has it now.
    fn seam(&self) -> &dyn PhysicsSeam;
    /// Bodies a way ignores: his own, and walkers that move (a way round a
    /// foe that walks is no way).
    fn exclude(&self) -> Vec<BodyId>;
    /// His solid, if a way's cells have to fit it.
    fn fit(&self) -> Option<Fit>;
    fn thing(&self, name: &str) -> Option<Thing>;
    /// A level set's members by name, as the scripts read it now; none for
    /// no such set.
    fn group(&self, set: &str) -> Option<Vec<String>>;
    /// A placement's integer local.
    fn local(&self, name: &str, var: &str) -> Option<i32>;
    fn scene(&self) -> Scene;
    /// A body's name for a report: what holds it.
    fn body_name(&self, body: BodyId) -> String;
    /// How many script stops the run has had, and the `i`th's text.
    fn stops(&self) -> usize;
    fn stop(&self, i: usize) -> String;
}
