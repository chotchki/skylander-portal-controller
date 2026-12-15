//! Every scripted placement of a level's file as the run holds it this step
//! (openspec AS.2955): its state and behaviour, read the same way on the TV
//! (`POST /api/_test/tv/watch` with the name [`EVERY`]) and on the bench, so
//! a level stood at one step on both from the same start can be diffed row
//! by row ([`diff`]). A row the two disagree on is something a kid meets on
//! the TV that no disc test sees.

use guac_script::Vm;
use serde::Serialize;

use crate::scripts::{RUNNING, ScriptWorld};

/// The watch's name for every scripted placement of the level's file.
pub const EVERY: &str = "*";

/// A scripted placement of the level's file as one step leaves it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlacementRow {
    /// Its name, with `#n` after the first when the file places the name
    /// more than once (in object order).
    pub name: String,
    /// `gone` (taken off), `unlisted` (a running placement the VM holds
    /// none for), `template` (a file template, held for clones), `awake` or
    /// `asleep` by its actor.
    pub state: &'static str,
    /// The behaviour its script is in, lowercased; none before its first
    /// tick or with no placement on the VM.
    pub behaviour: Option<String>,
}

/// Every scripted placement of the file linked as `level`, in object order.
pub fn rows(vm: &Vm, world: &ScriptWorld, level: u16) -> Vec<PlacementRow> {
    let mut placed: Vec<_> = world
        .handles()
        .iter()
        .filter(|(o, _)| o.unit == level)
        .filter_map(|(o, h)| {
            let p = world.template(*o)?;
            p.script.as_ref()?;
            Some((*o, *h, p))
        })
        .collect();
    placed.sort_unstable_by_key(|(o, ..)| *o);
    let mut seen: std::collections::HashMap<&str, u32> = Default::default();
    placed
        .into_iter()
        .map(|(_, h, p)| {
            let n = seen.entry(p.name.as_str()).or_default();
            *n += 1;
            let name = match *n {
                1 => p.name.clone(),
                k => format!("{}#{k}", p.name),
            };
            let id = vm.placement_of(h);
            let actor = world.actor(h);
            let state = match (actor, id) {
                (Some(a), _) if a.removed => "gone",
                (_, Some(id)) if vm.removed(id) => "gone",
                _ if p.activity_state != RUNNING => "template",
                (_, None) => "unlisted",
                (Some(a), Some(_)) if a.active => "awake",
                _ => "asleep",
            };
            PlacementRow {
                name,
                state,
                behaviour: id
                    .and_then(|id| vm.behaviour(id))
                    .map(str::to_ascii_lowercase),
            }
        })
        .collect()
}

/// The rows two reads disagree on, by name: each with its row in `a` and
/// in `b` (none where that read has no row by the name).
pub fn diff<'a>(
    a: &'a [PlacementRow],
    b: &'a [PlacementRow],
) -> Vec<(&'a str, Option<&'a PlacementRow>, Option<&'a PlacementRow>)> {
    let by = |rows: &'a [PlacementRow]| {
        rows.iter()
            .map(|r| (r.name.as_str(), r))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let (ma, mb) = (by(a), by(b));
    let mut names: Vec<&str> = ma.keys().chain(mb.keys()).copied().collect();
    names.sort_unstable();
    names.dedup();
    names
        .into_iter()
        .filter_map(|n| {
            let (x, y) = (ma.get(n).copied(), mb.get(n).copied());
            (x != y).then_some((n, x, y))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, state: &'static str, b: Option<&str>) -> PlacementRow {
        PlacementRow {
            name: name.into(),
            state,
            behaviour: b.map(str::to_owned),
        }
    }

    /// Two reads differ only where a row by the same name differs or one
    /// read lacks it.
    #[test]
    fn a_diff_names_the_rows_that_differ_and_those_one_side_lacks() {
        let a = [
            row("door", "asleep", None),
            row("gate", "awake", Some("main")),
            row("only_a", "awake", None),
        ];
        let b = [
            row("door", "awake", Some("wait for player")),
            row("gate", "awake", Some("main")),
            row("only_b", "gone", None),
        ];
        let d = diff(&a, &b);
        let names: Vec<&str> = d.iter().map(|(n, ..)| *n).collect();
        assert_eq!(names, ["door", "only_a", "only_b"]);
        assert_eq!(d[0].1.unwrap().state, "asleep");
        assert_eq!(
            d[0].2.unwrap().behaviour.as_deref(),
            Some("wait for player")
        );
        assert!(d[1].2.is_none() && d[2].1.is_none());
        assert!(diff(&a, &a).is_empty());
    }
}
