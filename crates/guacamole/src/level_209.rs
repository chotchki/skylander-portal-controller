//! Level 209 (openspec AS.1801, AS.1802, AS.1842, AS.1803), as [`crate::level_208`] lists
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
//!   firing the common turret's shots, the left face or R2 punching, the
//!   right face, L2 or R1 its shockwave once its power is 50 or more.
//!   Losing its
//!   health resets it to its own start with the players still in it. At
//!   its path's end it takes itself off and its shutdown sets each player
//!   down on foot at the exit point
//!   nearest, `_Init_Temp(1)` in the first area.
//! - **Its foes** ([`RIDE_1_FOES`]): the copters over the canyon, two that
//!   hover and shoot at the machine until shot down and two that fly past.
//! - **Its ledges** ([`RIDE_1_LEDGES`], openspec AS.1842). The platforms
//!   on the canyon's ledges (`PWM_Platform.ai`) each carry a turret that
//!   shoots at the machine (800 hp) or a runner (`209_RunAround.ai`, 6 hp,
//!   on the machine's targets); one the machine walks within 50 ft of, or
//!   its fist or shockwave meets, collapses in pieces, shelling what stood
//!   on it, and some launch small copters as it nears. The two generators
//!   (`209_RobotGenerator.ai`) stand among them as platforms; one
//!   collapsing dies in an electric burst and fills the machine's power to
//!   100. The arches and tunnels (`209_Arch.ai`, `209_tunnel.ai`) break
//!   where the fist meets them, throwing their pieces. Each kill, collapse
//!   and break adds to the ride's loot count. The shockwave
//!   (`SmartBombActor`, 50 power) is a sphere grown out of the torso that
//!   kills the small copters, breaks the platforms, arches and tunnels,
//!   destroys the copters' shots and shells the runners it meets.

//! - **The first area on foot** ([`AREA_1`], [`WAY`], openspec AS.1803).
//!   The area's controller (`AreaSetup_1_First`, `209_AreaSetup_1.ai`) stands
//!   at the set-down and wakes as he lands: seeing the first machine gone it
//!   sets the area's gates asleep, sets his restart spot there and plays the
//!   arrival (`209_FirstDamArrival`: a war machine prop lands by the dam,
//!   both players ride it and jump down to `_Init_Temp(1)`'s waypoints),
//!   then lets the gates be and opens Setup_001. Setup_001's controller,
//!   with a player within 125 ft of its lobber, plays the lobber's intro,
//!   walks it along its path and sets it and five Chompies on him; with
//!   all six beaten it takes itself off. Past it the way south stands
//!   behind a timer door whose eyeballs his attacks don't yet reach
//!   (openspec AS.1890). The controller also waits on the area's lock
//!   (`Lock_Template_2`): won, it opens the dam and wakes the second
//!   machine.

use crate::scripts::Encounter;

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
/// runs under its template's name): the copters' shot (`Projectile_Automaton`),
/// the small copters one launches (`Pandoran_Copter_Spawn`) and their
/// rotors (`Enemy_CopterRotor`), and the AI's prop the level's controller
/// spawns at its start (`AI_Prop`).
pub const RIDE_1: [&str; 5] = [
    "PandoranWarMachine_Base(1)",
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

/// The first ride's ledges along the canyon (openspec AS.1842), by name:
/// the platforms, the runners on them, the two generators, the arches and
/// tunnels, and the copter launchers some platforms wake; then the
/// templates they clone (a clone runs under its template's name): the
/// shockwave, the platforms' turrets and the parts a beaten one throws,
/// the platforms' collapsing pieces, the arches' and tunnels' pieces and
/// supports, and the generators' parts.
pub const RIDE_1_LEDGES: [&str; 60] = [
    "Platform_Bridge(1)",
    "Platform_Bridge(2)",
    "Platform_Round(1)",
    "Platform_Round(20)",
    "Platform_Automaton03",
    "Platform_Automaton03(1)",
    "Platform_Automaton03(2)",
    "Platform_Automaton04",
    "PandoranGrunt_PWM",
    "PandoranGrunt_PWM(1)",
    "PandoranGruntSimple_PWM",
    "Energizer(1)",
    "Energizer(2)",
    "Arch_template(1)",
    "Arch_template(2)",
    "Arch_template(3)",
    "Arch_template(4)",
    "Tunnel_01",
    "Tunnel_01(1)",
    "Tunnel_01(2)",
    "CopterSetup_01",
    "CopterSetup_02",
    "CopterSetup_02a",
    "CopterSetup_03",
    "SmartBombActor",
    "Automaton_Turret",
    "Automaton_Head",
    "Automaton_Foot",
    "Automaton_Hand",
    "Automaton_Shingle",
    "Gear",
    "Nut",
    "Spring",
    "Platform_Piece01",
    "Platform_Piece02",
    "Platform_Piece03",
    "Platform_Piece04",
    "Platform_Piece05",
    "Platform_Piece06",
    "Platform_Piece07",
    "Platform_Piece08",
    "Platform_Piece09",
    "Platform_Piece10",
    "Platform_Piece11",
    "Platform_Piece12",
    "Platform_Round_Piece01",
    "Platform_Round_Piece02",
    "Platform_Round_Piece03",
    "Platform_Round_Piece04",
    "Arch_gem",
    "Arch_gemholder",
    "Arch_shelf",
    "Arch_top",
    "Support_Template",
    "Support_brace",
    "Support_shard",
    "Tunnel_shard",
    "Generator_Debris",
    "Generator_Top",
    "Cave_Damage_Controller",
];

/// The first area's controller, Setup_001's controller and the arrival's
/// props by name (openspec AS.1803), listed and never walked: the dam's
/// war machine prop (`209_DamRobot.ai`) and the templates the arrival
/// clones, its flying machine and the machine's body props.
pub const AREA_1: [&str; 6] = [
    "AreaSetup_1_First",
    "Setup_001_Controller",
    "Prop_CS_WarMachine_FirstDam",
    "PandoranWarMachine_DamArrivalIGC",
    "PandoranWarMachine_BodyProp",
    "PandoranWarMachine_BodyProp2",
];

/// [`AREA_1`] on 209 alone.
pub fn area_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    AREA_1.iter().copied().filter(move |_| on)
}

/// The first area's timer door on its way south (openspec AS.1890): the
/// door, its two eyes and the template its countdown clones. Hurt, an eye
/// shuts; both shut within the door's time (6 s, 0.05 s more a miss) open
/// it; the countdown run out, the shut eye opens again.
pub const DOOR_1: [&str; 4] = [
    "Timer_Door_Template(3)",
    "Timer_Eyeball_Template(10)",
    "Timer_Eyeball_Template(11)",
    "Timer_Object",
];

/// [`DOOR_1`] on 209 alone: `Timer_Object` names other levels' own.
pub fn door_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    DOOR_1.iter().copied().filter(move |_| on)
}

/// The first area's foes, walked (openspec AS.1803): Setup_001's lobber and
/// its five Chompies (`Setup_001_Enemies`).
pub const WAY: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_PandoranLobber(1)",
        "Enemy_Chompy(1)",
        "Enemy_Chompy(2)",
        "Enemy_Chompy(3)",
        "Enemy_Chompy(4)",
        "Enemy_Chompy(5)",
    ],
    clones: &[],
    steered: &[],
};

/// [`RIDE_1`], [`RIDE_1_FOES`] and [`RIDE_1_LEDGES`] on 209 alone.
pub fn ride_1(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    RIDE_1
        .iter()
        .chain(&RIDE_1_FOES)
        .chain(&RIDE_1_LEDGES)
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
            RIDE_1.len() + RIDE_1_FOES.len() + RIDE_1_LEDGES.len(),
            "every name"
        );
        assert_eq!(area_1(LEVEL).collect::<Vec<_>>(), AREA_1);
        assert_eq!(door_1(LEVEL).collect::<Vec<_>>(), DOOR_1);
        for other in ["level_208_ice", "level_203_the_machine", "level_201"] {
            assert_eq!(opening(other).count(), 0, "{other}");
            assert_eq!(ride_1(other).count(), 0, "{other}");
            assert_eq!(area_1(other).count(), 0, "{other}");
            assert_eq!(door_1(other).count(), 0, "{other}");
        }
    }

    /// openspec AS.1803: the first area's controller and Setup_001's are on
    /// 209's listing and no other's, and its six foes are walked as 209's
    /// encounter, on 209 alone.
    #[test]
    fn the_first_areas_fight_is_209s_alone() {
        use crate::scripts::{Files, encounters, level_config};
        use guac_script::Mode;
        let files = Files::default();
        let on = level_config(Mode::Play, &files, 5, LEVEL);
        assert!(encounters(LEVEL).any(|e| *e == WAY));
        for name in AREA_1.iter().chain(WAY.placements) {
            assert!(on.whitelist.lists(name, "C:/l/Unlisted.ai"), "{name}");
        }
        for other in ["level_208_ice", "level_214_tutotial_2"] {
            let off = level_config(Mode::Play, &files, 5, other);
            assert!(encounters(other).all(|e| *e != WAY), "{other}");
            assert_eq!(area_1(other).count(), 0, "{other}");
            // Level 214 lists a Setup_001_Controller of its own.
            for name in AREA_1.iter().filter(|n| **n != "Setup_001_Controller") {
                assert!(
                    !off.whitelist.lists(name, "C:/l/Unlisted.ai"),
                    "{name} on {other}"
                );
            }
        }
    }
}
