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
pub const LEVEL_214: &[Excused] = &[];

/// The hub stages' allowance.
pub const HUB: &[Excused] = &[];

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
        _ if level.starts_with("level_hub_2_stage_") => HUB,
        _ => &[],
    }
}

/// The row of `allowance` excusing `r`, if one does. A census's member
/// reads and writes ([`guac_script::How::counts`]) need none.
pub fn excuse<'a>(allowance: &'a [Excused], r: &Reach) -> Option<&'a Excused> {
    allowance.iter().find(|e| e.what == r.what)
}

/// The rows of `vm`'s record on `level` that nothing excuses, in the order
/// first reached.
pub fn unexcused<'a>(vm: &'a Vm, level: &str) -> Vec<&'a Reach> {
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
