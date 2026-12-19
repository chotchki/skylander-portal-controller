//! Level 210 (openspec AS.2846-2850), as [`crate::level_209`] lists 209's:
//! what of the level's own scripts it needs, by placement name or by its
//! script's path under the level's folder.
//!
//! The level is a wooden toy village that starts "flat": its houses, trees
//! and lamps cardboard cut-outs, the picture drained of colour. Switch posts
//! swap the world between the flat one and the real one. Each part runs by
//! its own script:
//! - **The opening** (`210_Intro_IGC`, on [`crate::scripts::INTROS`] and held
//!   for the hero like every intro). Woken by the level's definition on a
//!   first visit, it sets the world flat (`Global_World_State` 1), drains the
//!   picture (the viewport's black and white cells, `members::LEVELS`), wakes
//!   the village's people and spawns the flat houses and fences
//!   ([`OPENING_SCRIPTS`]), then lands the pod with Flynn and Cali and walks
//!   the players down its plank. Played or skipped by △ it sets him down by
//!   `_LevelInit` and leaves Flynn and Cali at their start places
//!   ([`OPENING`]). His start stays the level's own: none of the intro start
//!   rules ([`crate::level_scene::start_point`]) names 210's places.
//! - **The first switch post** (`Cutscene_WorldSwapper`, [`POST_SCRIPTS`]).
//!   A talk within its range asks whether to swap; a yes plays its scene,
//!   which swaps its three sets of `SpawnSwapper.ai` things (benches, trees,
//!   birds, planters, the fence, five people) to the real world and sets
//!   `Global_World_State` 0. The other posts (`WorldSwapper.ai`) swap back
//!   and forth the same way.
//! - **Setup_001** ([`SETUP_1`], [`WAY`]). At its trigger south of the post
//!   its controller plays the town attack scene (three trolls and four
//!   Chompies, one villager a clone of `Setup_001_CS_Livingston(1)`), then
//!   sets the seven on him; with them beaten, the jump pad's activator gone
//!   and the world real it plays its exit scene and opens Setup_002 onward.

use crate::scripts::Encounter;

/// The archive the story reaches after 209 (openspec AS.2845).
pub const LEVEL: &str = "level_210_thevillage";

/// Flynn and Cali at the start, by name: Flynn's own script repeats the
/// opening's first-time set-up when the opening didn't run, then stands him
/// as a talker by the start; Cali's (level 214's `Cali.ai`) the opening wakes
/// at its end.
pub const OPENING: [&str; 2] = ["Flynn_Start", "Cali_Start"];

/// The opening's people and flats, by their scripts' paths: Flynn's, the
/// village's walking people and `Livingston.ai`'s, the flat houses and the
/// street's end house the opening clones, the wooden fence's spawner and its
/// planks and braces, and the floating furniture of the flat world.
pub const OPENING_SCRIPTS: [&str; 9] = [
    "Level_210/Scripts/Flynn_at_Start.ai",
    "Level_210/Scripts/Wilikin_Walker.ai",
    "Level_210/Scripts/Livingston.ai",
    "Level_210/Scripts/House.ai",
    "Level_210/Scripts/House_end.ai",
    "Level_210/Scripts/Floating_Bed.ai",
    "GameElement_WoodFence/Scripts/WoodFence_Spawner_210.ai",
    "GameElement_WoodFence/Scripts/Wood_Plank_210.ai",
    "GameElement_WoodFence/Scripts/Brace.ai",
];

/// The village's houses' rooms (openspec AS.2848), by their scripts' paths:
/// the eight houses a kid can walk into on the first stretch (seven on the
/// street, one on the terrace) take him by the interior rule
/// ([`crate::scripts::INTERIOR_SCRIPTS`]) to three rooms whose controllers
/// wake their furniture (`Indestructible.ai`: beds, hutches, stoves, a
/// clock), the Wilikins living there (each family's own script, the orphans,
/// the haunted one) and the rooms' music watcher.
pub const ROOM_SCRIPTS: [&str; 11] = [
    "Destructibles/scripts/Indestructible.ai",
    "Level_210/Scripts/NPC_Chestnut.ai",
    "Level_210/Scripts/NPC_Juniper.ai",
    "Level_210/Scripts/NPC_maple.ai",
    "Level_210/Scripts/NPC_OrphanAcorn.ai",
    "Level_210/Scripts/NPC_OrphanMatron.ai",
    "Level_210/Scripts/NPC_OrphanNut.ai",
    "Level_210/Scripts/NPC_Sequoia.ai",
    "Level_210/Scripts/OtherWilikin.ai",
    "Level_210/Scripts/Wilikin_haunted.ai",
    "Level_210/Scripts/snd_interior_watcher_210.ai",
];

/// The shopkeeper in the rooms the terrace house and the street's second
/// houses share (`Auric.ai`, the store actor the level's definition names),
/// by name as 205's shop lists its own ([`crate::level_205::SHOP`]); his
/// counter runs by [`ROOM_SCRIPTS`]' furniture.
pub const SHOP: [&str; 1] = ["Auric- Store"];

/// [`OPENING`] on 210 alone: `Cali_Start` and `Flynn_Start` name other
/// levels' own.
pub fn opening(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    OPENING.iter().copied().filter(move |_| on)
}

/// The switch posts and what they swap, by their scripts' paths: the first
/// post's, every later post's, and the swapped things' own.
pub const POST_SCRIPTS: [&str; 3] = [
    "Level_210/Scripts/first_Time_Swapper.ai",
    "Level_210/Scripts/WorldSwapper.ai",
    "Level_210/Scripts/SpawnSwapper.ai",
];

/// The ripple a post's swap clones over the swapped things (its template's
/// script is level 36's, `Test_ghost_world_effect.ai`), the village's
/// manager (`Village_1_Manager.ai`), which the first post tells as it swaps,
/// and the ring every later post's swap clones at the hero who swapped
/// (openspec AS.2930: `WorldSwapper.ai` calls the boss scripts' shared
/// `Switch Bullet - Switch`, whose ring, `112_TitanLife_warpRing.ai`, grows
/// for half a second, fades and removes itself).
pub const POST: [&str; 3] = [
    "Ghost_Effect_Ripple",
    "Village_Manager",
    "112_Hammerfist_warpRing(1)",
];

/// Setup_001's controller, the villager its scene clones from
/// `Setup_001_CS_Livingston(1)`, the mayor it reads through the fight
/// (`NPC_Mayor.ai`) and the jump pad's activator it waits on.
pub const SETUP_1: [&str; 4] = [
    "Setup_001_Controller",
    "Setup_001_CS_Livingston(1)",
    "Wilikin_Mayor",
    "PVP_Jumpad_Activtor",
];

/// Setup_001's foes, walked (openspec AS.2850): the town attack scene's
/// three trolls and four Chompies, which the scene takes off as it ends,
/// then the fight's own: the clones its four Chompy swappers and three troll
/// swappers spawn (`SpawnSwapper.ai`), each under its template's name.
pub const WAY: Encounter = Encounter {
    level: LEVEL,
    placements: &[
        "Enemy_Troll_Near(A)",
        "Enemy_Troll_Near(B)",
        "Enemy_Troll_Near(C)",
        "Enemy_Chompy(D)",
        "Enemy_Chompy(E)",
        "Enemy_Chompy(F)",
        "Enemy_Chompy(G)",
    ],
    clones: &["Enemy_Chompy", "Enemy_Troll_Near(0)"],
    steered: &[],
};

/// The east gate's second key's guard (openspec AS.2856): the gate
/// (`Door_Template_Skylanders_2(1)`, id 2) takes two keys, the terrace's and
/// the one `Key Spawner(5)` puts in house Left_3's room behind a spike gate
/// whose open set is the watcher alone. The watcher (`CardGateWatcher.ai`)
/// removes itself once this card player's `win val` reads 1, a won game.
/// Listed as 205's card players are: a build without `played-card-games`
/// tells a yes the game quit, so the gate stays shut there.
pub const CARD_GATE: [&str; 2] = ["CardGame_Template(1)", "GateWatcher"];

/// Setup_002 past the east gate (openspec AS.2946): its controller, which
/// waits on the gate's `door is open` and wakes its trigger, and the fire
/// Chompy's reveal (`IGC_Fire_Chompy_Reveal_210.ai`), which plays in the
/// flat world once the trigger is awake.
pub const SETUP_2: [&str; 2] = ["Setup_002_Controller", "IGC_Fire_Chompy"];

/// Setup_002's foes, walked: the fire Chompy its reveal shows, then the
/// clones its swappers spawn, the Tree Rex's ranged attack's clone
/// (`TreeRex_special_homing_actor`) steered, as 209's.
pub const WAY_2: Encounter = Encounter {
    level: LEVEL,
    placements: &["Enemy_Chompy_Fire(1)"],
    clones: &["Enemy_Chompy_Fire", "Enemy_TreeRex"],
    steered: &["TreeRex_special_homing_actor"],
};

/// Setup_003's second group, walked (openspec AS.3140): in the flat world
/// its spawner swapper (`Chompy_Spawner_Swapper(1)`) spawns the Chompy
/// spawner on wheels, its template's name, beside the Tree Rex and fire
/// Chompies [`WAY_2`] walks. Unlisted, it stood with no behaviour and its
/// swapper, one of `Setup_003_Swappers`, never left, so Setup_003 never
/// ended.
pub const WAY_3: Encounter = Encounter {
    level: LEVEL,
    placements: &[],
    clones: &["Enemy_ChompySpawner_Mobile(4)"],
    steered: &[],
};

/// What the TV leaves off 210 until the way past the crushers is built
/// (openspec AS.3580): [`WAY_3`]. With it listed Setup_003 ends, its spike
/// gate opens and the lift takes a kid down one way, through the crushers
/// and off a drop onto Setup_004's floor, where nothing is listed (AS.3535)
/// and nothing gets him out but a quit. Left off, Setup_003 waits on its
/// second group and the gate stays shut, where 2.0 held him and he can walk
/// back. The bench keeps it, so the lists past it stay driven. Goes when
/// AS.3535 lands.
pub const HELD_OFF_TV: [&Encounter; 1] = [&WAY_3];

/// Whether the TV leaves `e` off `level` ([`HELD_OFF_TV`]).
pub fn held_off_tv(level: &str, e: &Encounter) -> bool {
    level == LEVEL && HELD_OFF_TV.iter().any(|h| *h == e)
}

/// `config` without [`HELD_OFF_TV`]'s names on 210; another level's as it
/// was. The TV's listing only ([`crate::scripts::tv_config`]).
pub fn hold_off_tv(mut config: guac_script::Config, level: &str) -> guac_script::Config {
    if level != LEVEL {
        return config;
    }
    if let guac_script::Whitelist::Only { placements, .. } = &mut config.whitelist {
        let held: Vec<&str> = HELD_OFF_TV
            .iter()
            .flat_map(|e| e.placements.iter().chain(e.clones).chain(e.steered))
            .copied()
            .collect();
        placements.retain(|p| !held.contains(&p.as_str()));
    }
    config
}

/// Setup_003 past Setup_002 (openspec AS.2948): its controller, which has
/// no scene: its first trigger wakes its first Chompies, its second wakes
/// its second group and sends a Tree Rex's swapper to its place, and it
/// ends once every one of its swappers is gone.
pub const SETUP_3: [&str; 1] = ["Setup_003_Controller"];

/// [`POST`], [`SETUP_1`], [`SHOP`], [`CARD_GATE`], [`SETUP_2`] and
/// [`SETUP_3`] on 210 alone.
pub fn first_stretch(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    POST.iter()
        .chain(&SETUP_1)
        .chain(&SHOP)
        .chain(&CARD_GATE)
        .chain(&SETUP_2)
        .chain(&SETUP_3)
        .copied()
        .filter(move |_| on)
}

/// Setup_003's bomb wall (openspec AS.2948), by its scripts' paths: the
/// stone wall across the way to its first Chompies (`Stonewall_210.ai`,
/// unkillable, broken only by a rolling bomb or the rolling cage), the bomb
/// spawners, the rolling bombs (the flat world's) and cage (the real
/// world's) and the bombs' burn marks, the magnets that pull a
/// bomb, the zones that end one and the camera's turn once one is taken.
pub const BOMB_SCRIPTS: [&str; 10] = [
    "Level_210/Scripts/Stonewall_210.ai",
    "Includes/GameElement_StoneWall/Scripts/StoneWall_Piece.ai",
    "Level_040/scripts/Bomb_Spawner.ai",
    "Level_210/Scripts/Bomb_Spawner.ai",
    "Level_210/Scripts/Rolling_Bomb.ai",
    "Level_210/Scripts/210_Rolling_Ball.ai",
    "Level_210/Scripts/210_RollingBomb_Burnmark.ai",
    "Level_210/Scripts/Bomb_Magnet.ai",
    "Level_210/Scripts/Bomb_Destroy_Zone.ai",
    "Level_210/Scripts/Rotate_Post_Bomb.ai",
];

/// The level's zone switches, by their scripts' paths (openspec AS.2948):
/// the opening takes the water tower's zone (`Zone_2_WaterTower`, the bomb
/// puzzle's spawner, magnets and zones among it) off, and the switch past
/// Setup_002 (`Turn_on_Zone_2`, (107.8, -15.5, -226.9)) puts it back; the
/// one by Setup_003's first trigger lets the first village's zone go, the
/// lower area's switch puts that zone back, and the first village's own
/// puts it back and takes the tower and crushers off.
pub const ZONE_SCRIPTS: [&str; 4] = [
    "Level_210/Scripts/Turn_on_zone_2.ai",
    "Level_210/Scripts/Turn_Off_Zone_1.ai",
    "Level_210/Scripts/Turn_on_zone_3.ai",
    "Level_210/Scripts/Turn_on_Zone_1.ai",
];

/// What the water tower's zone wakes on the way to the bombs (openspec
/// AS.2948), by its scripts' paths: the guide's hints the first village's
/// switch wakes (`Passive_Hints.ai`) and the lift down to the crushers'
/// pit with its other world's dead lift, the pair its swapper clones
/// (`Elevator.ai`, `Elevator_Wall.ai`).
pub const TOWER_SCRIPTS: [&str; 3] = [
    "Level_210/Scripts/Passive_Hints.ai",
    "Level_210/Scripts/Elevator.ai",
    "Level_210/Scripts/Elevator_Wall.ai",
];

/// The crushers' pit below the lift (openspec AS.2949), by its scripts'
/// paths: the switch in the lift's shaft that puts their zone back
/// (`Tuirn_on_Zone_3_Actvate_Crushers`), the controller that starts the
/// crusher tops in the real world, the tops (each drops, hurts a hero under
/// it and sets him back at the current reset point), the inactive tops'
/// trackers, the pit under the lift and the reset points along the way that
/// move the current one.
pub const CRUSHER_SCRIPTS: [&str; 7] = [
    "Level_210/Scripts/Pop_to_Camera_4_Activate_Crusthers.ai",
    "Level_210/Scripts/CrusherController.ai",
    "Level_210/Scripts/210_CrusherTop.ai",
    "Level_210/Scripts/Inactive_Crusher_tracker.ai",
    "Level_210/Scripts/ElevatorPit.ai",
    "Level_210/Scripts/210_Reset_Point_On.ai",
    "Level_210/Scripts/210_Reset_Point_Off.ai",
];

/// [`OPENING_SCRIPTS`], [`ROOM_SCRIPTS`], [`POST_SCRIPTS`],
/// [`BOMB_SCRIPTS`], [`ZONE_SCRIPTS`] and [`TOWER_SCRIPTS`] on 210 alone.
pub fn own_scripts(level: &str) -> impl Iterator<Item = &'static str> {
    let on = level == LEVEL;
    OPENING_SCRIPTS
        .iter()
        .chain(&ROOM_SCRIPTS)
        .chain(&POST_SCRIPTS)
        .chain(&BOMB_SCRIPTS)
        .chain(&ZONE_SCRIPTS)
        .chain(&TOWER_SCRIPTS)
        .chain(&CRUSHER_SCRIPTS)
        .copied()
        .filter(move |_| on)
}

/// What Level 210 leaves off the list on purpose, each with its box
/// ([`crate::off_list`], openspec AV.1).
pub const OFF_LIST: &[crate::off_list::Excused] = &[
    crate::off_list::Excused {
        what: "Bird_template_Blue",
        why: "an ambient bird a swap clones",
        owner: "AS.2849",
    },
    crate::off_list::Excused {
        what: "Bird_template_Red",
        why: "an ambient bird a swap clones",
        owner: "AS.2849",
    },
    crate::off_list::Excused {
        what: "CardGame_Template(2)",
        why: "a card player in a house, not on 210's list",
        owner: "AS.2853",
    },
    crate::off_list::Excused {
        what: "Lock_Template(1)",
        why: "a lock in a house, not played on 210",
        owner: "AS.2853",
    },
    crate::off_list::Excused {
        what: "Switch Bullet Overseer",
        why: "a post's swap clones it: for 4 s it recolours the boss arena's bullets, none outside it",
        owner: "AS.2852",
    },
    crate::off_list::Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    crate::off_list::Excused {
        what: "combat watcher (village)",
        why: "a sound watcher",
        owner: "AS.2409",
    },
    crate::off_list::Excused {
        what: "interior_amb_override",
        why: "a sound override",
        owner: "AS.2849",
    },
    crate::off_list::Excused {
        what: "Double_Cave_ONEOFF",
        why: "the cave behind the line's wall: its own controller, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Wilikin_Willow_Cave",
        why: "the cave's villager, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "UpgradeWheelPickup_Loot(2)",
        why: "the cave's upgrade pickup, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Bullet Emitter(1)",
        why: "one of the cave's six bullet emitters, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Bullet Emitter(2)",
        why: "one of the cave's six bullet emitters, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Bullet Emitter(3)",
        why: "one of the cave's six bullet emitters, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Bullet Emitter(4)",
        why: "one of the cave's six bullet emitters, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Bullet Emitter(5)",
        why: "one of the cave's six bullet emitters, unread",
        owner: "AS.3352",
    },
    crate::off_list::Excused {
        what: "Bullet Emitter(6)",
        why: "one of the cave's six bullet emitters, unread",
        owner: "AS.3352",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// AS.3580: the TV's listing leaves `WAY_3`'s clone off 210 alone, and
    /// only that.
    #[test]
    fn the_tv_holds_way_3_off_210_alone() {
        let listed = |level: &str| {
            let mut config = crate::scripts::fight_config(guac_script::Mode::Play);
            if let guac_script::Whitelist::Only { placements, .. } = &mut config.whitelist {
                placements.clear();
                placements.extend(
                    ["Enemy_ChompySpawner_Mobile(4)", "Setup_003_Controller"].map(String::from),
                );
            }
            match hold_off_tv(config, level).whitelist {
                guac_script::Whitelist::Only { placements, .. } => placements,
                guac_script::Whitelist::All => panic!("listing all"),
            }
        };
        assert_eq!(listed(LEVEL), ["Setup_003_Controller"]);
        assert_eq!(listed("level_206_castle").len(), 2);
        assert!(held_off_tv(LEVEL, &WAY_3));
        assert!(!held_off_tv(LEVEL, &WAY_2));
        assert!(!held_off_tv("level_206_castle", &WAY_3));
    }

    /// No list reaches another level: `Flynn_Start`, `Cali_Start` and
    /// `Brace.ai` name other levels' own.
    #[test]
    fn each_list_is_210s_alone() {
        assert_eq!(opening(LEVEL).collect::<Vec<_>>(), OPENING);
        assert_eq!(
            first_stretch(LEVEL).count(),
            POST.len()
                + SETUP_1.len()
                + SHOP.len()
                + CARD_GATE.len()
                + SETUP_2.len()
                + SETUP_3.len()
        );
        assert_eq!(
            own_scripts(LEVEL).count(),
            OPENING_SCRIPTS.len()
                + ROOM_SCRIPTS.len()
                + POST_SCRIPTS.len()
                + BOMB_SCRIPTS.len()
                + ZONE_SCRIPTS.len()
                + TOWER_SCRIPTS.len()
                + CRUSHER_SCRIPTS.len()
        );
        for other in ["level_209_giantrobot", "level_214_tutotial_2", "level_201"] {
            assert_eq!(opening(other).count(), 0, "{other}");
            assert_eq!(first_stretch(other).count(), 0, "{other}");
            assert_eq!(own_scripts(other).count(), 0, "{other}");
        }
    }
}
