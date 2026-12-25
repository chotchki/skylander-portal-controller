//! A setup that can't load leaves its error in a log (openspec BB.10).

use std::time::{Duration, Instant};

use skylander_server::config::{ReleaseEnv, System, load_release};
use skylander_server::startup::load_logged;

/// Every `server.log.<date>` under `dir`, joined.
fn logs(dir: &std::path::Path) -> String {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.ok()?.path()).ok())
        .collect()
}

// Runs the real binary, so it covers `main`'s ordering: logging before the config.
// `dev-tools` builds only: any other build of the binary takes the release loader,
// which reads the user's saved `config.json`, and the app then runs (openspec AX.139).
#[cfg(feature = "dev-tools")]
#[test]
fn a_config_that_wont_parse_leaves_the_binarys_error_in_the_log() {
    use std::process::{Command, Stdio};

    let dir = tempfile::tempdir().unwrap();
    // A config the dev loader can't parse, so the launcher never gets as far as
    // a window. This build has no `test-hooks`, so a window would be a real
    // fullscreen one: the bad key file stops the loader too if the port doesn't.
    std::fs::create_dir(dir.path().join("dev-data")).unwrap();
    std::fs::write(dir.path().join("dev-data/hmac.key"), "not hex").unwrap();
    std::fs::write(
        dir.path().join(".env.dev"),
        "RPCS3_EXE=nowhere\nBIND_PORT=not-a-port\n",
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_skylander-portal-controller"))
        .current_dir(dir.path())
        .env("SKYLANDER_TEST_HIDDEN", "1")
        .env_remove("RUST_LOG")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if Instant::now() >= deadline {
            child.kill().unwrap();
            panic!("the binary didn't exit on a config it can't load");
        }
        std::thread::sleep(Duration::from_millis(100));
    };

    assert!(!status.success(), "{status}");
    let log = logs(&dir.path().join("logs"));
    assert!(log.contains("BIND_PORT must be an integer"), "log: {log:?}");
}

// The release loader over a `config.json` that won't parse, through the function
// `main` calls. The only test here that opens a log in its own process (the
// subscriber is process-wide).
#[test]
fn a_config_json_that_wont_parse_is_logged_and_shown() {
    let dir = tempfile::tempdir().unwrap();
    let log_dir = dir.path().join("logs");
    let env = ReleaseEnv {
        config_path: dir.path().join("config.json"),
        runtime_dir: dir.path().to_path_buf(),
        system: System::HOST,
        force_mock: false,
        reconfigure: false,
        bundled_rpcs3_exe: dir.path().join("absent"),
        mac_rpcs3_dir: None,
    };
    std::fs::write(&env.config_path, "{ not json").unwrap();

    let mut shown = None;
    let result = load_logged(
        Some(&env.config_path),
        &log_dir,
        || load_release(&env, |_| panic!("no wizard")),
        |reason, dir| shown = Some((reason.to_string(), dir.to_path_buf())),
    );
    assert!(result.is_err());
    let (reason, shown_dir) = shown.expect("a window is asked for");
    assert!(reason.contains("config.json"), "{reason}");
    assert!(reason.contains("key must be a string"), "{reason}");
    assert_eq!(shown_dir, log_dir);

    // The writer is a background thread.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !logs(&log_dir).contains("startup failed") && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    let log = logs(&log_dir);
    assert!(log.contains("startup failed"), "log: {log:?}");
    assert!(log.contains("key must be a string"), "log: {log:?}");
}
