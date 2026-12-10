//! What a run reached off the whitelist, and what each level excuses
//! (openspec AV.1). The VM keeps the record ([`guac_script::Vm::off_list`]):
//! one row per pair of who reached what and how, counted. A level's
//! allowance names each placement or template it leaves off on purpose,
//! with the reason and the box that owns it; every other row is a fault the
//! disc tests fail on and a capture's note lists.
//!
//! An allowance row matches a reached placement's or template's name
//! exactly. There is no pattern: a kind left off whole is a row a name.

use guac_script::{Reach, Vm};

/// A placement or template a level leaves off the list on purpose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excused {
    /// The placement's or template's name, as the record names it.
    pub what: &'static str,
    /// Why, in a few words.
    pub why: &'static str,
    /// The openspec box that owns it (`AS.1931`).
    pub owner: &'static str,
}

/// Level 214's allowance (its listing lives in `scripts.rs`).
pub const LEVEL_214: &[Excused] = &[
    Excused {
        what: "214_FI_Ship",
        why: "a scene ship",
        owner: "AS.2410",
    },
    Excused {
        what: "214_Intro_Mabu_Actor_BLUE",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "214_Intro_Mabu_Actor_DOCK",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "214_Intro_Mabu_Actor_RED",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "214_Outro_Ship",
        why: "a scene ship",
        owner: "AS.2410",
    },
    Excused {
        what: "Bird_template_Blue(4)",
        why: "an ambient bird an intro wakes",
        owner: "AS.2410",
    },
    Excused {
        what: "Bird_template_Brown(3)",
        why: "an ambient bird an intro wakes",
        owner: "AS.2410",
    },
    Excused {
        what: "Bird_template_Grey(3)",
        why: "an ambient bird an intro wakes",
        owner: "AS.2410",
    },
    Excused {
        what: "Cali_Island_1",
        why: "held by a scene",
        owner: "AS.2415",
    },
    Excused {
        what: "Cali_Island_2",
        why: "held by a scene",
        owner: "AS.2415",
    },
    Excused {
        what: "CardGame_Template(1)",
        why: "the card game template, read not run",
        owner: "AS.364",
    },
    Excused {
        what: "ChainPeg_Titan",
        why: "the Titan chain, read by the level",
        owner: "AS.2415",
    },
    Excused {
        what: "Chain_Pull_Complete",
        why: "held by the intro",
        owner: "AS.2415",
    },
    Excused {
        what: "Collectable_Fairy",
        why: "a fairy, unbuilt collectible",
        owner: "AS.2405",
    },
    Excused {
        what: "Door_Persephone's_Room(2)",
        why: "held by a scene",
        owner: "AS.2415",
    },
    Excused {
        what: "Floating_island(4)",
        why: "a drifting island",
        owner: "AS.2410",
    },
    Excused {
        what: "Flynn_Island_1",
        why: "held by a scene",
        owner: "AS.2415",
    },
    Excused {
        what: "Flynn_Island_2",
        why: "held by a scene",
        owner: "AS.2415",
    },
    Excused {
        what: "Mabu_Workbench",
        why: "held by an interior",
        owner: "AS.2415",
    },
    Excused {
        what: "Mabu_Workbench(1)",
        why: "held by an interior",
        owner: "AS.2415",
    },
    Excused {
        what: "Mabu_Workbench(2)",
        why: "held by an interior",
        owner: "AS.2415",
    },
    Excused {
        what: "Mabu_Workbench(5)",
        why: "held by an interior",
        owner: "AS.2415",
    },
    Excused {
        what: "Mabu_Workbench(3)",
        why: "held by an interior",
        owner: "AS.2415",
    },
    Excused {
        what: "Mabu_Workbench(4)",
        why: "held by an interior",
        owner: "AS.2415",
    },
    Excused {
        what: "MoneyBags",
        why: "held by a scene",
        owner: "AS.2415",
    },
    Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    Excused {
        what: "StoryTabletPickup(1)",
        why: "a story tablet, unbuilt collectible",
        owner: "AS.2405",
    },
    Excused {
        what: "Tether_TIghter",
        why: "held by the intro",
        owner: "AS.2415",
    },
    Excused {
        what: "The_Ship_2",
        why: "a scene ship",
        owner: "AS.2410",
    },
    Excused {
        what: "UpgradeWheelPickup_Health(1)",
        why: "an upgrade wheel, unbuilt collectible",
        owner: "AS.2405",
    },
    Excused {
        what: "Wall_Spawner_Template(1)",
        why: "held by the intro",
        owner: "AS.2415",
    },
    Excused {
        what: "Wall_Spawner_Template(2)",
        why: "held by the intro",
        owner: "AS.2415",
    },
    Excused {
        what: "Windmill_Blades",
        why: "windmill blades",
        owner: "AS.2410",
    },
    Excused {
        what: "Worker_Carry_object(1)",
        why: "a scene worker",
        owner: "AS.2410",
    },
    Excused {
        what: "Worker_hammer",
        why: "a scene worker",
        owner: "AS.2410",
    },
    Excused {
        what: "Worker_hammer(1)",
        why: "a scene worker",
        owner: "AS.2410",
    },
    Excused {
        what: "_SG_Def_104_Hothead(1)",
        why: "held by a scene",
        owner: "AS.2415",
    },
];

/// The hub stages' allowance.
pub const HUB: &[Excused] = &[
    Excused {
        what: "CS_Dreadbeard",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "Copter_NPC",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "Boulder_01",
        why: "a background boulder",
        owner: "AS.2410",
    },
    Excused {
        what: "CS_Brock",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "CS_Cali",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "CS_Flynn",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "CS_GiantRobot",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "CS_Persephone",
        why: "scene double",
        owner: "AS.2212",
    },
    Excused {
        what: "DamageSmoke",
        why: "a scene effect",
        owner: "AS.2410",
    },
    Excused {
        what: "DarkCloud",
        why: "a scene effect",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Green",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Green(1)",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Green(2)",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Red",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Red(1)",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Yellow",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Yellow(1)",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Yellow(2)",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Lantern_Yellow(3)",
        why: "ship lanterns",
        owner: "AS.2410",
    },
    Excused {
        what: "Pipe_00",
        why: "a ship pipe, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Pipe_01",
        why: "a ship pipe, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Pipe_02",
        why: "a ship pipe, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Pipe_03",
        why: "a ship pipe, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Pipe_04",
        why: "a ship pipe, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Pipe_05",
        why: "a ship pipe, unread",
        owner: "AV.33",
    },
    Excused {
        what: "PuzzleLock",
        why: "played with the lock feature",
        owner: "AS.1690",
    },
    Excused {
        what: "Spyro_LevelInitializer",
        why: "the level initializer, unread",
        owner: "AS.2411",
    },
    Excused {
        what: "Vent_Cover_00",
        why: "a ship vent, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Vent_Cover_01",
        why: "a ship vent, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Vent_Cover_02",
        why: "a ship vent, unread",
        owner: "AV.33",
    },
    Excused {
        what: "Wilikin_Baby",
        why: "a Wilikin the hub makes, unread",
        owner: "AV.33",
    },
];

/// The allowance of the level whose archive is `level`; none for a level
/// with no table (every reach there is a fault).
pub fn allowance(level: &str) -> &'static [Excused] {
    match level {
        _ if guac_extract::levels::FIRST_RUN.contains(&level) => crate::chapter_1::OFF_LIST,
        "level_214_tutotial_2" => LEVEL_214,
        "level_201" => crate::level_201::OFF_LIST,
        crate::level_203::LEVEL => crate::level_203::OFF_LIST,
        crate::level_205::LEVEL => crate::level_205::OFF_LIST,
        crate::level_208::LEVEL => crate::level_208::OFF_LIST,
        crate::level_209::LEVEL => crate::level_209::OFF_LIST,
        crate::level_210::LEVEL => crate::level_210::OFF_LIST,
        _ if level.starts_with("level_hub_2_stage_") => HUB,
        _ => &[],
    }
}

/// The row of `allowance` excusing `r`, if one does. A census's member
/// reads and writes ([`guac_script::How::counts`]) need none.
pub fn excuse<'a>(allowance: &'a [Excused], r: &Reach) -> Option<&'a Excused> {
    allowance.iter().find(|e| e.what == r.what)
}

/// Whether a run on `level` is held to its allowance: a level the TV plays
/// ([`crate::played_levels`]). A probe over a level that isn't built has no
/// listing to be loud about; its record is kept, nothing fails on it.
pub fn checks(level: &str) -> bool {
    crate::played_levels::plays(level)
}

/// The rows of `vm`'s record on `level` that nothing excuses, in the order
/// first reached; none on a level [`checks`] passes over.
pub fn unexcused<'a>(vm: &'a Vm, level: &str) -> Vec<&'a Reach> {
    if !checks(level) {
        return Vec::new();
    }
    let allowance = allowance(level);
    vm.off_list()
        .rows()
        .iter()
        .filter(|r| r.how.counts() && excuse(allowance, r).is_none())
        .collect()
}

/// Each row of the record as a line: what reached what, and the box that
/// excuses it or that nothing does.
pub fn lines(vm: &Vm, level: &str) -> Vec<String> {
    let allowance = allowance(level);
    vm.off_list()
        .rows()
        .iter()
        .filter(|r| r.how.counts())
        .map(|r| match excuse(allowance, r) {
            Some(e) => format!("{r}: excused, {} ({})", e.owner, e.why),
            None => format!("{r}: NOT EXCUSED"),
        })
        .collect()
}

/// Every allowance table's rows, each level's: for the tables' own checks.
pub fn every_table() -> Vec<(&'static str, &'static [Excused])> {
    vec![
        ("level_213_tutotial", crate::chapter_1::OFF_LIST),
        ("level_214_tutotial_2", LEVEL_214),
        ("level_201", crate::level_201::OFF_LIST),
        (crate::level_203::LEVEL, crate::level_203::OFF_LIST),
        (crate::level_205::LEVEL, crate::level_205::OFF_LIST),
        (crate::level_208::LEVEL, crate::level_208::OFF_LIST),
        (crate::level_209::LEVEL, crate::level_209::OFF_LIST),
        (crate::level_210::LEVEL, crate::level_210::OFF_LIST),
        ("level_hub_2_stage_1", HUB),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every row names a thing, a reason and a box, once a table.
    #[test]
    fn every_excuse_names_its_box_and_why() {
        for (level, table) in every_table() {
            for (i, e) in table.iter().enumerate() {
                assert!(!e.what.is_empty(), "{level} row {i}");
                assert!(!e.why.trim().is_empty(), "{level}: {}", e.what);
                let n = e.owner.strip_prefix("AS.").or(e.owner.strip_prefix("AV."));
                assert!(
                    n.is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())),
                    "{level}: {} names no box ({})",
                    e.what,
                    e.owner
                );
                assert!(
                    !e.what.contains('*') && !e.what.contains('?'),
                    "{level}: {} is a pattern",
                    e.what
                );
                assert!(
                    table[..i].iter().all(|o| o.what != e.what),
                    "{level}: {} twice",
                    e.what
                );
            }
        }
    }

    /// Every level with a table is one the TV plays and is checked; a
    /// level it doesn't play (202, a probe's) isn't.
    #[test]
    fn the_played_levels_are_checked_and_no_other() {
        for (level, _) in every_table() {
            assert!(checks(level), "{level}");
        }
        for level in crate::played_levels::PLAYED {
            assert!(checks(level), "{level}");
        }
        assert!(!checks("level_202_arkeyancopter"));
        assert!(!checks("level_210"));
    }

    #[test]
    fn a_row_excuses_its_own_name_only() {
        let table = [Excused {
            what: "Timer_Object",
            why: "a door's countdown",
            owner: "AS.1931",
        }];
        let reach = |what: &str| Reach {
            by: "EyE_Timer_Door_Template(1)".into(),
            what: what.into(),
            script: "Timer.ai".into(),
            how: guac_script::How::Cloned,
            step: 1,
            count: 1,
        };
        assert!(excuse(&table, &reach("Timer_Object")).is_some());
        assert!(excuse(&table, &reach("Timer_Object(2)")).is_none());
    }
}
