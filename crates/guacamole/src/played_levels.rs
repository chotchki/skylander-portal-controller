//! The levels the TV plays (openspec AS.1874; stand-in ledger:
//! `unbuilt-door`): those whose own scripts are listed and run to an end, one
//! line a level beside its listing. A script's `Change Level` asking for any
//! other is refused ([`crate::level_switch`]): the TV says the level isn't
//! playable yet and the hero stays where he is, where loading it would leave
//! him in a level where nothing of its own runs. `GUAC_LEVEL` and the dev
//! entry load any level still, which is how the next one gets built.

/// The disc's names of the levels the TV plays. A level that lands adds its
/// line here.
pub const PLAYED: &[&str] = &[
    "level_213_tutotial",
    "level_214_tutotial_2",
    "level_201",
    crate::level_205::LEVEL,
    crate::level_208::LEVEL,
    crate::level_209::LEVEL,
    crate::level_210::LEVEL,
    crate::level_203::LEVEL,
    "level_hub_2_stage_1",
    "level_hub_2_stage_2",
    "level_hub_2_stage_3",
    "level_hub_2_stage_4",
];

/// Whether a script may take a kid to `level` (the disc's name, any case).
pub fn plays(level: &str) -> bool {
    PLAYED.iter().any(|p| p.eq_ignore_ascii_case(level))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// openspec AS.1874: the landed story levels and the hub's stages play;
    /// the level Flynn sends a kid to after 203, and a level by a name the
    /// disc doesn't hold, don't.
    #[test]
    fn a_script_takes_a_kid_only_to_a_level_the_tv_plays() {
        for level in [
            "level_213_tutotial",
            "level_214_tutotial_2",
            "level_201",
            "level_205_piratecards",
            "level_208_ice",
            "level_209_giantrobot",
            "level_203_the_machine",
            "level_hub_2_stage_1",
            "level_hub_2_stage_4",
            "Level_201",
        ] {
            assert!(plays(level), "{level}");
        }
        for level in [
            "level_200",
            "level_212",
            "level_202_arkeyancopter",
            "level_x",
            "",
        ] {
            assert!(!plays(level), "{level}");
        }
    }
}
