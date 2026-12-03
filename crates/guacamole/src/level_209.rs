//! Level 209 (openspec AS.1801, AS.1802), as [`crate::level_208`] lists
//! 208's: what of the level's own scripts it needs, by placement name.
//!
//! The level opens in a war machine and rides it up a dry canyon to its
//! first area; on foot the canyon floor is closed. Each part runs by its
//! own script:
//! - **The level's controller** (`Level_Controller`, Level_025's
//!   `LavaWalk_Controller.ai`). At its start it picks the restart point; on
//!   a fresh start it wakes the opening's controller. Every tick it drives
//!   the war machine's HUD for whichever machine is `Active_Robot`: its
//!   power meter, its loot counter, the hint lines.
//! - **The opening** (`OpeningIGC_Controller`, on [`crate::scripts::INTROS`]
//!   and held for the hero like every intro, and `IGC_Robot`). The scene
//!   flies a war machine in on its rockets, lands it in the canyon, sets
//!   both players at `_Init_Temp`'s two waypoints and hangs them on its
//!   nodes 1 and 2, pans to the far end of the level and to the first area
//!   and hands back; its controller then resets the flying machine and
//!   takes itself off. Its start had already woken the first war machine.
//! - **The first ride** (`PandoranWarMachine_Base(1)`,
//!   `Pandoran_War_Machine_Script.ai`). It builds its torso, arms, fist box,
//!   aim mark and firing point on itself and takes the players in as a
//!   turret of the war machine's type: they ride hidden on its torso, under
//!   designer control and unhurt. Its turret's calibration waits for the
//!   pointer on the circle (the left stick, as level 214's turrets'); then
//!   it walks its 13 waypoints by itself, the right stick turning (x) and
//!   tilting (y) its torso and the camera behind it, the bottom face
//!   firing, the left face or R2 punching, the right face, L2 or R1 its
//!   shockwave once its power is up. Losing its health resets it to its own
//!   start with the players still in it. At its path's end it takes itself
//!   off and its shutdown sets each player down on foot at the exit point
//!   nearest, `_Init_Temp(1)` in the first area.
//! - **Its foes** ([`RIDE_1_FOES`]): the copters over the canyon, two that
//!   hover and shoot at the machine until shot down and two that fly past.

/// The archive the story reaches after 208 (openspec AS.1800).
pub const LEVEL: &str = "level_209_giantrobot";

/// The level's controller and the opening's flying machine, by name; the
/// opening's controller is the level's intro ([`crate::scripts::INTROS`]).
pub const OPENING: [&str; 2] = ["Level_Controller", "IGC_Robot"];

/// [`OPENING`] on 209 alone: `Level_Controller` names another level's own.
pub fn opening(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    OPENING.iter().copied().filter(move |_| on)
}

/// The first war machine, and the templates it and its foes clone (a clone
/// runs under its template's name): its bullet (`Projectile_Turret`), its
/// shockwave (`SmartBombActor`), the copters' shot (`Projectile_Automaton`),
/// the small copters one launches (`Pandoran_Copter_Spawn`) and their
/// rotors (`Enemy_CopterRotor`), and the AI's prop the level's controller
/// spawns at its start (`AI_Prop`).
pub const RIDE_1: [&str; 7] = [
    "PandoranWarMachine_Base(1)",
    "Projectile_Turret",
    "SmartBombActor",
    "Projectile_Automaton",
    "Pandoran_Copter_Spawn",
    "Enemy_CopterRotor",
    "AI_Prop",
];

/// The first ride's copters: (13) and (15) hover and shoot at the machine
/// within 450 ft until shot down; (14) and (1) take off as it passes and
/// fly their paths off.
pub const RIDE_1_FOES: [&str; 4] = [
    "Enemy_Copter(13)",
    "Enemy_Copter(14)",
    "Enemy_Copter(15)",
    "Enemy_Copter(1)",
];

/// [`RIDE_1`] and [`RIDE_1_FOES`] on 209 alone.
pub fn ride_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    RIDE_1
        .iter()
        .chain(&RIDE_1_FOES)
        .copied()
        .filter(move |_| on)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No list reaches another level: `Level_Controller` and `AI_Prop` name
    /// other levels' own placements.
    #[test]
    fn each_list_is_209s_alone() {
        assert_eq!(opening(LEVEL).collect::<Vec<_>>(), OPENING);
        assert_eq!(
            ride_1(LEVEL).count(),
            RIDE_1.len() + RIDE_1_FOES.len(),
            "every name"
        );
        for other in ["level_208_ice", "level_203_the_machine", "level_201"] {
            assert_eq!(opening(other).count(), 0, "{other}");
            assert_eq!(ride_1(other).count(), 0, "{other}");
        }
    }
}
