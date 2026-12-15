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

/// The levels built past their opening that no script takes a kid to yet:
/// each runs by `GUAC_LEVEL` and the disc tests with its listing held to
/// its allowance ([`crate::off_list::checks`]) and its jump pads listed,
/// while a script asking for it still gets the refusal. Level 206 moves to
/// [`PLAYED`] once 210 can be finished on the TV (openspec AS.3200).
pub const BUILT: &[&str] = &[crate::level_206::LEVEL];

/// Whether `level` is on [`PLAYED`] or [`BUILT`]: its listing runs as a
/// landed level's does.
pub fn built(level: &str) -> bool {
    plays(level) || BUILT.iter().any(|p| p.eq_ignore_ascii_case(level))
}

/// Whether a script may take a kid to `level` (the disc's name, any case).
pub fn plays(level: &str) -> bool {
    PLAYED.iter().any(|p| p.eq_ignore_ascii_case(level))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// openspec AS.3200: level 206 is built and runs as a landed level's
    /// listing does, but no script takes a kid there yet; no level is on
    /// both lists.
    #[test]
    fn level_206_is_built_and_still_refused() {
        assert!(built("level_206"));
        assert!(built("Level_206"));
        assert!(!plays("level_206"));
        assert!(built("level_201"));
        assert!(!built("level_212"));
        for level in BUILT {
            assert!(!plays(level), "{level}");
        }
    }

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
