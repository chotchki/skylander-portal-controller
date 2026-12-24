//! Live test of `STATE` through a boot of the patched RPCS3: the renderer is
//! built while the status is `ready`, and reading its flip counter then answers
//! garbage (P10 reads it from `starting` on). No fake can show this.
//!
//! Set RPCS3_EXE, RPCS3_EBOOT and RPCS3_CONFIG_DIR as for `live_launch`, then:
//!   cargo test -p skylander-rpcs3-control --test live_state_boot -- --ignored --nocapture
//! A warm cache and a cold one both work. Missing files skip cleanly.

#![cfg(any(windows, unix))]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use skylander_rpcs3_control::RpcsProcess;
use skylander_rpcs3_control::ipc::{IpcPortalDriver, default_socket_path};

/// No new status, frame count or compile progress for this long ends the test.
const STALL: Duration = Duration::from_secs(120);

#[test]
#[ignore = "live: boots the patched RPCS3 no-GUI; set RPCS3_EXE + RPCS3_EBOOT + RPCS3_CONFIG_DIR"]
fn state_has_no_frames_until_the_renderer_is_built() {
    let exe = PathBuf::from(std::env::var_os("RPCS3_EXE").unwrap_or_default());
    let eboot = PathBuf::from(std::env::var_os("RPCS3_EBOOT").unwrap_or_default());
    if !exe.is_file() || !eboot.is_file() {
        eprintln!("skip: RPCS3_EXE or RPCS3_EBOOT missing");
        return;
    }
    let ipc_path = default_socket_path();
    let _ = std::fs::remove_file(&ipc_path);
    let config_dir = std::env::var_os("RPCS3_CONFIG_DIR").map(PathBuf::from);
    let mut proc = RpcsProcess::launch_no_gui(&exe, &eboot, &ipc_path, config_dir.as_deref())
        .expect("launch_no_gui");
    let driver = IpcPortalDriver::with_path(&ipc_path);

    // Back to back from the socket's first accept until the game has drawn for 2 s.
    let (mut answers, mut ready) = (0u64, 0u64);
    let mut broken: Vec<String> = Vec::new();
    let (mut last, mut high) = (None, 0u64);
    let mut moved = Instant::now();
    let mut drawing = None;
    let mut exited = false;
    loop {
        let Ok(s) = driver.read_state() else {
            if !proc.is_alive() {
                exited = true;
                break;
            }
            if moved.elapsed() > STALL {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
            continue;
        };
        answers += 1;
        if s.status == "ready" {
            ready += 1;
            if s.frames != 0 && broken.len() < 5 {
                broken.push(format!("status=ready frames={}", s.frames));
            }
        }
        if s.frames < high && broken.len() < 10 {
            broken.push(format!("frames went down: {high} -> {}", s.frames));
        }
        high = high.max(s.frames);
        let seen = (s.status.clone(), s.frames, s.progr_done, s.seg_done);
        if last.as_ref() != Some(&seen) {
            moved = Instant::now();
            last = Some(seen);
        }
        if s.status == "running" && s.frames > 0 {
            if drawing.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2) {
                break;
            }
        }
        if s.status == "frozen" || s.status == "stopped" || moved.elapsed() > STALL {
            break;
        }
    }
    eprintln!("answers={answers} ready={ready} last={last:?} highest frames={high}");
    eprintln!(
        "shutdown: {:?}",
        proc.shutdown_graceful(Duration::from_secs(10))
    );
    let _ = std::fs::remove_file(&ipc_path);

    assert!(broken.is_empty(), "{broken:?}");
    assert!(!exited, "RPCS3 exited during the boot");
    assert!(
        ready > 0,
        "no `ready` answer: the window was never looked at"
    );
    assert!(drawing.is_some(), "the game never drew");
}
