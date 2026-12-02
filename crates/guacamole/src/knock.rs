//! A hit's knock on a hero, known by the hit (openspec AS.1562): the VM
//! reads each [`KNOCK_MACRO`] call off its frame as its use block closes
//! ([`guac_script::Vm::watch_call`], [`crate::scripts::init_chain`]), and
//! after the scripts' walk [`note_knocks`] marks the hero it set going with
//! the knock's time ([`guac_motion::hero::Hero::knocked`]). Nothing the
//! scripts do changes; what reads the mark is his separation over nothing
//! (stand-in ledger: `fall-reset`).

use guac_script::{CallRecord, Handle, Recorded, Value, Vm};

use crate::scripts::WorldHost;

/// The combat manager's knock: it displaces its target's velocity along
/// the hit's heading and returns the knock's time.
pub const KNOCK_MACRO: &str = "Combat - Knockback";

/// The hero a knock's record set going and the knock's seconds: its
/// `target creature description`'s `creature` and its `return knock time`.
/// A knock its target's resistance turned away (a Giant bitten) ends before
/// it sets a time or writes a velocity and returns 0: it names none (the
/// as-knock-back review: 450 of the 1,405 knocks its lane's `giants_*` runs
/// marked were these).
pub fn knocked_of(call: &CallRecord) -> Option<(Handle, f32)> {
    if call.def != KNOCK_MACRO {
        return None;
    }
    let target = call.vars.iter().find_map(|(n, r)| match r {
        Recorded::Fields(f) if n == "target creature description" => {
            f.iter().find(|(k, _)| k == "creature").map(|(_, v)| *v)
        }
        _ => None,
    })?;
    let Value::Entity(h) = target else {
        return None;
    };
    let seconds = call.vars.iter().find_map(|(n, r)| match r {
        Recorded::Value(v) if n == "return knock time" => v.as_f32(),
        _ => None,
    })?;
    (seconds > 0.0).then_some((h, seconds))
}

/// After the scripts' walk: each hero a knock closed on since the last call
/// set going this step, with a time ([`knocked_of`]) and his walk written,
/// is marked knocked for its time.
pub fn note_knocks(vm: &Vm, host: &mut WorldHost<'_, '_>) {
    let since = host.world.knocks_read.replace(vm.steps());
    for call in vm.watched_calls() {
        if since.is_some_and(|s| call.step <= s) {
            continue;
        }
        let Some((h, seconds)) = knocked_of(call) else {
            continue;
        };
        if !host.world.walk_written.contains(&h) {
            continue;
        }
        if let Some(hero) = host.engine.hero(h) {
            hero.knocked(seconds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(def: &str, creature: Value, time: Value) -> CallRecord {
        CallRecord {
            def: def.to_owned(),
            placement: 1,
            step: 3,
            vars: vec![
                ("return knock time".to_owned(), Recorded::Value(time)),
                (
                    "target creature description".to_owned(),
                    Recorded::Fields(vec![("creature".to_owned(), creature)]),
                ),
            ],
        }
    }

    /// AS.1562: a knock's record names the hero and its time; another
    /// macro's, one with no creature, or one with no time, names none.
    #[test]
    fn a_knock_names_its_hero_and_time() {
        let r = record(KNOCK_MACRO, Value::Entity(7), Value::Float(0.25));
        assert_eq!(knocked_of(&r), Some((7, 0.25)));
        let other = record(
            "Combat - Hurt Creature",
            Value::Entity(7),
            Value::Float(0.25),
        );
        assert_eq!(knocked_of(&other), None);
        let none = record(KNOCK_MACRO, Value::Null, Value::Float(0.25));
        assert_eq!(knocked_of(&none), None);
        // Turned away by his resistance: no time, no knock.
        let resisted = record(KNOCK_MACRO, Value::Entity(7), Value::Float(0.0));
        assert_eq!(knocked_of(&resisted), None);
    }
}
