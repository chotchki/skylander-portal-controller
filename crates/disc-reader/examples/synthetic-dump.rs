//! Makes the tests' synthetic dump for trying the CLI by hand:
//! `cargo run -p skylander-disc-reader --example synthetic-dump -- <new-folder>`
//! writes `<new-folder>/dump/`.

use std::path::Path;
use std::process::ExitCode;

#[path = "../tests/common/mod.rs"]
mod common;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(into), None) = (args.next(), args.next()) else {
        eprintln!("usage: synthetic-dump <new-folder>");
        return ExitCode::from(2);
    };
    let into = Path::new(&into);
    if into.join("dump").exists() {
        eprintln!("synthetic-dump: {} already holds a dump", into.display());
        return ExitCode::FAILURE;
    }
    println!("{}", common::make_dump(into, "01.00").display());
    ExitCode::SUCCESS
}
