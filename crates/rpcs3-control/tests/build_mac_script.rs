//! Runs the Mac build scripts' checks: `.ci-local/test-build-mac.sh` (the
//! emulator's build: the no-system-change switch, the header flags, the tree
//! argument) and `rpcs3-patches/harness/test-build.sh` (the dev-only harness
//! build: its refusals, the series order, the identity file). Both run against
//! fakes, so neither builds nor launches anything.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

fn run_checks(script: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(script);
    let out = Command::new(&path).output().expect("run the checks");
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn build_mac_script_holds_against_fakes() {
    run_checks(".ci-local/test-build-mac.sh");
}

#[test]
fn harness_build_script_holds_against_fakes() {
    run_checks("rpcs3-patches/harness/test-build.sh");
}
