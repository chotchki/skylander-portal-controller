//! `oracle chain` (openspec AS.3325): a chapter walked milestone by milestone.
//!
//! A chain is a list of legs, each an `oracle goto` route that ends with
//! `save: true`. The first leg boots the start state; every later leg boots the
//! state the leg before it saved. A leg that doesn't end saved (stuck, over its
//! budget, a boot that never paused) is tried again from the same state, its
//! output dir renamed `.failed-<k>`, up to its `attempts`. Each saved state is
//! copied to `<out>/states/<NN>-<name>/`, so a later chain (or a held boot) can
//! start from any milestone. A step over what won't play is a route's `Poke`
//! (a placement's script number written at the pause): the chain records it
//! with the leg like any other step, in the leg's own `record.json`.
//!
//! The order of legs, retries and state handover is here, pure; the runner
//! that boots RPCS3 is the binary's (one `oracle goto` child per attempt, a gap
//! after each exit).

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn three() -> u32 {
    3
}

/// One milestone: a route from the last state to the next.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leg {
    /// The milestone's name: letters, digits, '_' and '.'; it names the leg's
    /// output dir and its state's.
    pub name: String,
    /// The route, a `goto` RON whose run saves where it ends.
    pub route: PathBuf,
    /// Boots tried before the chain stops (3).
    #[serde(default = "three")]
    pub attempts: u32,
}

/// A chain's legs, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChainPlan {
    pub legs: Vec<Leg>,
}

fn label_ok(label: &str) -> bool {
    !label.is_empty()
        && label
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

impl ChainPlan {
    /// Parsed and refused where a name couldn't be a dir (it names the leg's
    /// output and its state) or a leg could never run.
    pub fn from_ron(text: &str) -> Result<Self> {
        let plan: ChainPlan = ron::from_str(text).context("parsing the chain")?;
        if plan.legs.is_empty() {
            bail!("a chain needs at least one leg");
        }
        let mut seen = std::collections::BTreeSet::new();
        for leg in &plan.legs {
            if !label_ok(&leg.name) {
                bail!("leg name {:?}: letters, digits, '_' and '.' only", leg.name);
            }
            if !seen.insert(leg.name.as_str()) {
                bail!("leg name {:?} twice", leg.name);
            }
            if leg.attempts == 0 {
                bail!("leg {:?}: attempts must be at least 1", leg.name);
            }
        }
        Ok(plan)
    }
}

/// How one boot of a leg ended.
#[derive(Debug, Clone, PartialEq)]
pub enum LegEnd {
    /// Ended saved: the state file the run wrote.
    Saved(PathBuf),
    /// Ended without a state, and why.
    Unsaved(String),
}

/// What boots a leg: the binary's spawns `oracle goto`; the tests' is a fake.
pub trait LegRunner {
    /// One boot of `leg` from `state`, its output in `out` (a fresh dir).
    fn run(&mut self, leg: &Leg, state: &Path, out: &Path) -> Result<LegEnd>;
    /// Called after every boot, before the next one starts (the oracle's
    /// 30 s gap after an RPCS3 exits).
    fn gap(&mut self) {}
}

/// A leg as the chain ran it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Walked {
    pub name: String,
    /// Boots it took, the saving one included.
    pub boots: u32,
    /// Why each failed boot didn't save, in order.
    pub failures: Vec<String>,
    /// The state the leg booted.
    pub from: PathBuf,
    /// Its saved state, copied under `<out>/states/`.
    pub state: PathBuf,
}

/// The leg's dir under `out`: `<NN>-<name>`, NN its 1-based place.
pub fn leg_dir(index: usize, leg: &Leg) -> String {
    format!("{:02}-{}", index + 1, leg.name)
}

/// Walks `plan` from `start`, writing under `out`. Stops at the first leg that
/// doesn't save in its attempts, with the legs walked so far in
/// `<out>/chain.json` either way.
pub fn run(
    plan: &ChainPlan,
    start: &Path,
    out: &Path,
    runner: &mut impl LegRunner,
) -> Result<Vec<Walked>> {
    std::fs::create_dir_all(out.join("states"))?;
    let mut state = start.to_path_buf();
    let mut walked = Vec::new();
    let result = (|| -> Result<()> {
        for (i, leg) in plan.legs.iter().enumerate() {
            let dir = leg_dir(i, leg);
            let mut failures = Vec::new();
            let mut saved = None;
            for k in 1..=leg.attempts {
                let leg_out = out.join(&dir);
                if leg_out.exists() {
                    std::fs::rename(&leg_out, out.join(format!("{dir}.failed-{}", k - 1)))?;
                }
                let end = runner.run(leg, &state, &leg_out);
                runner.gap();
                match end? {
                    LegEnd::Saved(file) => {
                        saved = Some(file);
                        break;
                    }
                    LegEnd::Unsaved(why) => failures.push(why),
                }
            }
            let Some(file) = saved else {
                bail!(
                    "leg {dir} didn't save in {} boot(s): {}",
                    leg.attempts,
                    failures.join("; ")
                );
            };
            let keep = out.join("states").join(&dir);
            std::fs::create_dir_all(&keep)?;
            let name = file
                .file_name()
                .with_context(|| format!("state {} has no file name", file.display()))?;
            let copy = keep.join(name);
            std::fs::copy(&file, &copy)
                .with_context(|| format!("copying {} to {}", file.display(), copy.display()))?;
            walked.push(Walked {
                name: leg.name.clone(),
                boots: failures.len() as u32 + 1,
                failures,
                from: state.clone(),
                state: copy.clone(),
            });
            state = copy;
        }
        Ok(())
    })();
    std::fs::write(
        out.join("chain.json"),
        serde_json::to_string_pretty(&walked)?,
    )?;
    result.map(|()| walked)
}

/// A `goto` output dir's end, from its `record.json`: saved when the outcome
/// is `Done` and a state was written.
pub fn goto_end(out: &Path) -> Result<LegEnd> {
    let path = out.join("record.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Ok(LegEnd::Unsaved(format!("no {}", path.display())));
    };
    let record: serde_json::Value =
        serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
    let outcome = &record["outcome"];
    if outcome != "Done" {
        return Ok(LegEnd::Unsaved(format!("outcome {outcome}")));
    }
    match record["saved"]["file"].as_str() {
        Some(file) => Ok(LegEnd::Saved(out.join(file))),
        None => Ok(LegEnd::Unsaved(format!(
            "done but not saved: {}",
            record["save_error"]
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saves on every boot except the ones listed (leg name, attempt).
    struct Fake {
        fail: Vec<(String, u32)>,
        boots: Vec<(String, PathBuf)>,
        gaps: u32,
    }

    impl LegRunner for Fake {
        fn run(&mut self, leg: &Leg, state: &Path, out: &Path) -> Result<LegEnd> {
            self.boots.push((leg.name.clone(), state.to_path_buf()));
            let attempt = self.boots.iter().filter(|(n, _)| *n == leg.name).count() as u32;
            std::fs::create_dir_all(out)?;
            if self.fail.contains(&(leg.name.clone(), attempt)) {
                return Ok(LegEnd::Unsaved(format!("stuck {attempt}")));
            }
            let file = out.join("G_1.SAVESTAT.zst");
            std::fs::write(&file, format!("{} {attempt}", leg.name))?;
            Ok(LegEnd::Saved(file))
        }
        fn gap(&mut self) {
            self.gaps += 1;
        }
    }

    fn plan(text: &str) -> ChainPlan {
        ChainPlan::from_ron(text).unwrap()
    }

    const TWO: &str =
        r#"(legs: [(name: "room", route: "a.ron"), (name: "key", route: "b.ron", attempts: 2)])"#;

    #[test]
    fn each_leg_boots_the_state_the_one_before_saved() {
        let dir = tempfile::tempdir().unwrap();
        let start = dir.path().join("start.zst");
        let mut fake = Fake {
            fail: vec![],
            boots: vec![],
            gaps: 0,
        };
        let walked = run(&plan(TWO), &start, &dir.path().join("out"), &mut fake).unwrap();
        let out = dir.path().join("out");
        assert_eq!(fake.boots[0].1, start);
        assert_eq!(fake.boots[1].1, out.join("states/01-room/G_1.SAVESTAT.zst"));
        assert_eq!(walked[1].state, out.join("states/02-key/G_1.SAVESTAT.zst"));
        assert_eq!(std::fs::read_to_string(&walked[1].state).unwrap(), "key 1");
        assert_eq!(fake.gaps, 2);
        assert!(out.join("chain.json").exists());
    }

    #[test]
    fn a_leg_that_doesnt_save_is_booted_again_from_the_same_state() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let mut fake = Fake {
            fail: vec![("key".into(), 1)],
            boots: vec![],
            gaps: 0,
        };
        let walked = run(&plan(TWO), Path::new("s0"), &out, &mut fake).unwrap();
        assert_eq!(fake.boots.len(), 3);
        assert_eq!(fake.boots[1].1, fake.boots[2].1);
        assert_eq!(walked[1].boots, 2);
        assert_eq!(walked[1].failures, vec!["stuck 1".to_owned()]);
        assert!(out.join("02-key.failed-1").is_dir());
        assert_eq!(std::fs::read_to_string(&walked[1].state).unwrap(), "key 2");
    }

    #[test]
    fn the_chain_stops_at_a_leg_out_of_attempts() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("out");
        let mut fake = Fake {
            fail: vec![("key".into(), 1), ("key".into(), 2)],
            boots: vec![],
            gaps: 0,
        };
        let err = run(&plan(TWO), Path::new("s0"), &out, &mut fake).unwrap_err();
        assert!(format!("{err}").contains("02-key didn't save in 2 boot(s)"));
        assert_eq!(fake.boots.len(), 3);
        let json = std::fs::read_to_string(out.join("chain.json")).unwrap();
        assert!(json.contains("\"room\""));
        assert!(!json.contains("\"key\""), "{json}");
    }

    #[test]
    fn a_plan_is_checked() {
        assert_eq!(plan(TWO).legs[0].attempts, 3);
        for bad in [
            r#"(legs: [])"#,
            r#"(legs: [(name: "a b", route: "a.ron")])"#,
            r#"(legs: [(name: "a", route: "a.ron"), (name: "a", route: "b.ron")])"#,
            r#"(legs: [(name: "a", route: "a.ron", attempts: 0)])"#,
        ] {
            assert!(ChainPlan::from_ron(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_goto_record_saved_only_when_done_with_a_state() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert!(matches!(goto_end(d).unwrap(), LegEnd::Unsaved(_)));
        std::fs::write(
            d.join("record.json"),
            r#"{"outcome": "Done", "saved": {"file": "S.zst"}}"#,
        )
        .unwrap();
        assert_eq!(goto_end(d).unwrap(), LegEnd::Saved(d.join("S.zst")));
        std::fs::write(
            d.join("record.json"),
            r#"{"outcome": "Done", "saved": null, "save_error": "refused"}"#,
        )
        .unwrap();
        assert!(matches!(goto_end(d).unwrap(), LegEnd::Unsaved(_)));
        std::fs::write(
            d.join("record.json"),
            r#"{"outcome": {"Stuck": {}}, "saved": {"file": "S.zst"}}"#,
        )
        .unwrap();
        assert!(matches!(goto_end(d).unwrap(), LegEnd::Unsaved(_)));
    }
}
