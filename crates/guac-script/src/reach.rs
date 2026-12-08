//! What a running script reached off the whitelist (openspec AV.1): a
//! placement left inert (decision 6) that a listed script still leans on.
//! Inert stays inert; this only says so, one row per pair, counted.
//!
//! The VM records the ways it sees itself ([`How::Cloned`], [`How::Told`],
//! [`How::Found`], [`How::Held`]); the embedder adds the wakes its activity
//! rule reads ([`How::Woken`]) through [`crate::Vm::note_woken`].
//! [`How::Read`] and [`How::Wrote`] are a census's, kept only when
//! [`crate::Config::reach_members`] is on: an engine member read or written on
//! an inert placement reads the same with its script off.

use std::collections::HashMap;

/// The ways counted apart: a row is one pair under one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum How {
    /// It spawned a clone of a template off the list: the clone stands
    /// inert where it was made.
    Cloned,
    /// It took control of it (`control`): the block runs, the placement's
    /// own script never acts on what it wrote.
    Told,
    /// It found a variable on it (`find variable`) that the placement's own
    /// script would keep.
    Found,
    /// It walked, counted or checked a set holding it: a controller's group
    /// whose member never does what its script would (dies, leaves).
    Held,
    /// It wrote a range or buffer that wakes it by the activity rule.
    Woken,
    /// An engine member read on it (a census's only).
    Read,
    /// An engine member written on it (a census's only).
    Wrote,
}

impl How {
    pub fn as_str(self) -> &'static str {
        match self {
            How::Cloned => "cloned",
            How::Told => "told",
            How::Found => "found",
            How::Held => "held",
            How::Woken => "woken",
            How::Read => "read",
            How::Wrote => "wrote",
        }
    }

    /// Whether a run fails on it: every way but a census's member reads and
    /// writes.
    pub fn counts(self) -> bool {
        !matches!(self, How::Read | How::Wrote)
    }
}

/// One pair: who reached what, how, the step it first did and how often.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reach {
    /// The running placement's name (a clone's is its template's); empty
    /// for a call outside any placement.
    pub by: String,
    /// The inert placement's name (a clone's is its template's).
    pub what: String,
    /// Its script's path.
    pub script: String,
    pub how: How,
    /// [`crate::Vm::steps`] when first reached.
    pub step: u64,
    /// Times reached (a clone made, a set walked, ...).
    pub count: u64,
}

impl std::fmt::Display for Reach {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} {} {} ({}) from step {}, {} times",
            if self.by.is_empty() {
                "(outside a placement)"
            } else {
                &self.by
            },
            self.how.as_str(),
            self.what,
            self.script,
            self.step,
            self.count
        )
    }
}

/// The rows, one per (who, what, how).
#[derive(Debug, Clone, Default)]
pub struct OffList {
    rows: Vec<Reach>,
    index: HashMap<(String, String, How), usize>,
}

impl OffList {
    /// Counts the pair, a row made for it the first time; its row's index.
    pub fn note(&mut self, by: &str, what: &str, script: &str, how: How, step: u64) -> usize {
        let key = (by.to_owned(), what.to_owned(), how);
        match self.index.get(&key) {
            Some(&i) => {
                self.rows[i].count += 1;
                i
            }
            None => {
                let i = self.rows.len();
                self.index.insert(key, i);
                self.rows.push(Reach {
                    by: by.to_owned(),
                    what: what.to_owned(),
                    script: script.to_owned(),
                    how,
                    step,
                    count: 1,
                });
                i
            }
        }
    }

    /// Counts row `i` again (a pair [`OffList::note`] made it for).
    pub fn bump(&mut self, i: usize) {
        if let Some(r) = self.rows.get_mut(i) {
            r.count += 1;
        }
    }

    /// The rows in the order first reached.
    pub fn rows(&self) -> &[Reach] {
        &self.rows
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_row_a_pair_counted() {
        let mut l = OffList::default();
        l.note("Lobber", "Arrow", "arrow.ai", How::Cloned, 3);
        l.note("Lobber", "Arrow", "arrow.ai", How::Cloned, 9);
        l.note("Lobber", "Arrow", "arrow.ai", How::Told, 9);
        l.note("Lobber(2)", "Arrow", "arrow.ai", How::Cloned, 10);
        let rows = l.rows();
        assert_eq!(rows.len(), 3);
        assert_eq!((rows[0].step, rows[0].count), (3, 2));
        assert_eq!(rows[1].how, How::Told);
        assert_eq!(rows[2].by, "Lobber(2)");
    }
}
