//! Runs `.ci-local/test-build-mac.sh`: the emulator's Mac build script against
//! fakes, so its no-system-change switch and its header flags can't rot. Builds
//! and launches nothing.

#![cfg(target_os = "macos")]

use std::path::Path;
use std::process::Command;

#[test]
fn build_mac_script_holds_against_fakes() {
    let harness = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.ci-local/test-build-mac.sh");
    let out = Command::new(&harness).output().expect("run the harness");
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
