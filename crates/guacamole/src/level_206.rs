//! Level 206 (openspec AS.3191-3195), as [`crate::level_210`] lists 210's:
//! what of the level's own scripts it needs, by placement name.
//!
//! The level is a troll-held castle town over the clouds. Each part runs by
//! its own script:
//! - **The opening** (`206_IGC_Intro`, on [`crate::scripts::INTROS`] and held
//!   for the hero like every intro). It lands the pod with clones of `Flynn`
//!   and `Adv_Girl`, runs the girl off along `Cali Running WP` and sets the
//!   first player down at
//!   `p1_Giant WP`'s first waypoint whatever his size
//!   ([`crate::level_scene::INTRO_P1_ADDED`]); its end sets `IGC_State` 1.
//! - **The balloonist at the start** (`1_Flynn_at_Start_of_Level`,
//!   [`OPENING`]). His first-time set-up marks the locks inactive; once
//!   `IGC_State` reads 1 he walks to the end of `Flynn WP` by the first wall
//!   and stands there a talker. The first-wall scene (`206_IGC_First_Wall`)
//!   waits on a player in its range with him at his last waypoint, plays
//!   once and removes itself.
//! - **The troll house** ([`SETUP_1`], [`WAY`]). Its door by the start takes
//!   a kid into its rooms by the interior rule; `Setup_001_Controller`
//!   there, a player in its range, brings its two trolls on and, both
//!   beaten, takes its set off, the house's spike gate to the bombs with it.

use crate::scripts::Encounter;

/// The archive the story reaches after 210 (openspec AS.3190).
pub const LEVEL: &str = "level_206";

/// The opening's two followers: the scene by the first wall reads the
/// balloonist's place, so neither plays without the other.
pub const OPENING: [&str; 2] = ["1_Flynn_at_Start_of_Level", "206_IGC_First_Wall"];

/// [`OPENING`] on 206 alone.
pub fn opening(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    OPENING.iter().copied().filter(move |_| on)
}

/// The troll house's fight (openspec AS.3202): its controller.
pub const SETUP_1: [&str; 1] = ["Setup_001_Controller"];

/// Setup_001's two trolls, walked.
pub const WAY: Encounter = Encounter {
    level: LEVEL,
    placements: &["Enemy_Troll_Near(1)", "Enemy_Troll_Near(3)"],
    clones: &[],
    steered: &[],
};

/// [`SETUP_1`] on 206 alone.
pub fn first_stretch(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    SETUP_1.iter().copied().filter(move |_| on)
}

/// What Level 206 leaves off the list on purpose, each with its box
/// ([`crate::off_list`], openspec AV.1).
pub const OFF_LIST: &[crate::off_list::Excused] = &[];

#[cfg(test)]
mod tests {
    use super::*;

    /// No list reaches another level: 210's `Setup_001_Controller` shares
    /// its name with 206's.
    #[test]
    fn each_list_is_206s_alone() {
        assert_eq!(opening(LEVEL).collect::<Vec<_>>(), OPENING);
        assert_eq!(first_stretch(LEVEL).collect::<Vec<_>>(), SETUP_1);
        for other in [crate::level_210::LEVEL, "level_214_tutotial_2", "level_201"] {
            assert_eq!(opening(other).count(), 0, "{other}");
            assert_eq!(first_stretch(other).count(), 0, "{other}");
        }
    }
}
