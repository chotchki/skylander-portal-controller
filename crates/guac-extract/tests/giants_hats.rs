//! The hats on the real Giants dump (openspec AS.2103): the part read into
//! a throwaway identity dir, in the release build's format. Checked: every
//! one of the 96 archives read, each holding its script entry and at least
//! one model with every texture its materials name in the extract, the one
//! refusal hat 087's model (a part under a transform node, the props
//! reader's known limit: openspec AS.2600). Printed: the run's time, files and bytes with the load average,
//! and per hat its models. Ignored by default: it reads `GUAC_GIANTS_DUMP`
//! and writes under `GUAC_EXTRACT_DIR` (removed after), from the
//! environment or the workspace's `.env.dev`:
//!
//! `cargo test -p guac-extract --profile disc --test giants_hats -- --ignored --nocapture`

use std::path::{Path, PathBuf};
use std::time::Instant;

use guac_extract::hats::{self, HatRecord, PART, RECORD, model_path};
use guac_extract::intros::IrFormat;
use guac_extract::known::KNOWN_DUMPS;
use guac_extract::stages::{ScriptStage, hat_part};
use guac_extract::{DirState, ExtractRoot, open};
use guac_ir::level::LevelMaterial;
use guac_ir::spawn::SpawnModels;

fn env_or_dotenv(key: &str) -> Option<String> {
    if let Ok(value) = std::env::var(key) {
        return Some(value);
    }
    let dotenv = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.env.dev");
    let text = std::fs::read_to_string(dotenv).ok()?;
    text.lines().find_map(|line| {
        let (k, v) = line.trim().split_once('=')?;
        (k.trim() == key).then(|| v.trim().trim_matches('"').to_owned())
    })
}

fn load_average() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned())
        .unwrap_or_default()
}

const IR: IrFormat = IrFormat::Postcard;

fn textures(p: &guac_ir::level::Prop) -> Vec<String> {
    p.materials
        .iter()
        .flat_map(|m| match m {
            LevelMaterial::Multi2(m) => m.textures.iter().map(|t| t.texture.clone()).collect(),
            LevelMaterial::Effect(e) => e
                .textures
                .iter()
                .map(|t| t.texture.clone())
                .collect::<Vec<_>>(),
        })
        .collect()
}

#[test]
#[ignore = "reads GUAC_GIANTS_DUMP; run on the Mac"]
fn every_hat_on_the_disc_extracts_with_its_entry_and_model() {
    let dump = PathBuf::from(env_or_dotenv("GUAC_GIANTS_DUMP").expect("set GUAC_GIANTS_DUMP"));
    let base = PathBuf::from(env_or_dotenv("GUAC_EXTRACT_DIR").expect("set GUAC_EXTRACT_DIR"));
    std::fs::create_dir_all(&base).unwrap();
    let tmp = tempfile::Builder::new()
        .prefix("as2103-hats-")
        .tempdir_in(&base)
        .unwrap();
    let root = ExtractRoot::checked(tmp.path().join("extract")).unwrap();
    let mut opened = open(&dump, &root, KNOWN_DUMPS, &|_| {}).expect("the known dump");
    assert_eq!(opened.state, DirState::Fresh);
    let usr = dump.join("PS3_GAME/USRDIR");
    let usr = if usr.is_dir() { usr } else { dump.clone() };
    let on_disc = hats::archives()
        .iter()
        .filter(|a| usr.join(a).is_file())
        .count();
    println!("hat archives on the disc: {on_disc}");
    assert_eq!(on_disc, hats::COUNT);
    let dir_path = opened.dir.path().to_path_buf();

    println!("load average before the part: {}", load_average());
    let started = Instant::now();
    let mut st = ScriptStage::default();
    hat_part(&mut opened.dir, &usr, IR, &mut st).unwrap();
    let h = st.hats.clone();
    println!(
        "  read: {} hats, {} models, {} textures; {:?} in {:.2} s; load average {}",
        h.hats,
        h.models,
        h.textures,
        h.files,
        started.elapsed().as_secs_f64(),
        load_average()
    );
    assert!(st.failed.is_empty(), "{:?}", st.failed);
    assert!(h.read && h.missing.is_empty(), "{:?}", h.missing);
    assert_eq!(h.hats, hats::COUNT);
    // Hat 087's model holds a part under a transform node, which the props
    // reader refuses (openspec AS.2600): its box reveals nothing.
    let refused: Vec<&str> = h.refused.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(refused.len(), 1, "{:?}", h.refused);
    assert!(
        refused[0].starts_with(&hats::archive(87)),
        "{:?}",
        h.refused
    );
    assert_eq!(h.models, hats::COUNT - 1);
    let record: HatRecord =
        serde_json::from_slice(&std::fs::read(dir_path.join(RECORD)).unwrap()).unwrap();
    assert_eq!(record.hats.len(), hats::COUNT);
    for (n, line) in record.hats.iter().enumerate() {
        assert_eq!(line.archive, hats::archive(n));
        assert!(!line.scripts.is_empty(), "{}: no script", line.archive);
        assert!(
            dir_path
                .join(guac_extract::scripts::script_path(&line.archive))
                .is_file()
        );
        let models: SpawnModels = IR
            .decode(&opened.dir, &model_path(IR, &line.archive))
            .unwrap_or_else(|e| panic!("{}: {e}", line.archive));
        let refused = n == 87;
        assert_eq!(
            models.props.is_empty(),
            refused,
            "{}: {:?}",
            line.archive,
            models.refused
        );
        for p in &models.props {
            for t in textures(p) {
                assert!(dir_path.join(&t).is_file(), "{}'s {t}", line.archive);
            }
        }
        println!(
            "  {}: models {:?}, nodes {}, textures {}",
            line.archive,
            line.models
                .iter()
                .map(|m| m.rsplit('/').next().unwrap_or(m))
                .collect::<Vec<_>>(),
            line.nodes.len(),
            line.textures
        );
    }
    assert!(opened.dir.manifest().parts.contains_key(PART));
    println!("load average at the end: {}", load_average());
}
