//! `skylander-catalogue`: write `data/catalogue.json` from a pack and report
//! how it differs from the emulator's figure table.
//!
//! ```text
//! cargo run -p skylander-catalogue -- --pack <pack> --table <skylander_dialog.cpp> \
//!     [--out data/catalogue.json] [--images data/images] [--report <file>]
//! ```
//!
//! `--pack` defaults to `SKYLANDER_PACK_ROOT`. Without `--table` it only writes.

use std::path::PathBuf;

use anyhow::{Context, Result, bail};

fn main() -> Result<()> {
    let mut pack = std::env::var_os("SKYLANDER_PACK_ROOT").map(PathBuf::from);
    let mut out = PathBuf::from("data/catalogue.json");
    let mut images = PathBuf::from("data/images");
    let mut table = None;
    let mut report = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(flag) = args.next() {
        let value = PathBuf::from(
            args.next()
                .with_context(|| format!("{flag:?} needs a value"))?,
        );
        match flag.to_str() {
            Some("--pack") => pack = Some(value),
            Some("--out") => out = value,
            Some("--images") => images = value,
            Some("--table") => table = Some(value),
            Some("--report") => report = Some(value),
            _ => bail!("unknown argument {flag:?}"),
        }
    }
    let pack = pack.context("give --pack or set SKYLANDER_PACK_ROOT")?;
    // Read before anything is written, so a bad table path changes nothing.
    let table = table
        .map(|path| {
            let source =
                std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
            skylander_catalogue::parse_table(&source)
        })
        .transpose()?;

    let (entries, repeats) = skylander_catalogue::build(&skylander_catalogue::sightings(&pack)?);
    std::fs::write(&out, skylander_catalogue::render(&entries)?)
        .with_context(|| out.display().to_string())?;
    println!("wrote {} entries to {}", entries.len(), out.display());

    let Some(table) = table else {
        return Ok(());
    };
    let images = skylander_catalogue::image_ids(&images)?;
    let mut text = skylander_catalogue::report(&entries, &table, Some(&images));
    text.push_str(&format!(
        "\n## Toys the pack files more than once: {}\n",
        repeats.len()
    ));
    for line in repeats {
        text.push_str(&format!("{line}\n"));
    }
    print!("{text}");
    if let Some(path) = report {
        std::fs::write(&path, text).with_context(|| path.display().to_string())?;
    }
    Ok(())
}
