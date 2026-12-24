//! The release downloads the patched emulator that
//! `.github/workflows/rpcs3-patched.yml` published, so the two workflows have to
//! name it alike. Both work the tag out from the `vendor/rpcs3` gitlink; a tag
//! written out by hand in `release.yml` shipped the previous pin's emulator for as
//! long as nobody changed it (OpenSpec AY.6). The text checks run everywhere,
//! running the steps themselves needs bash, git and awk.

use std::fs;
use std::path::PathBuf;

const STEP: &str = "- name: Resolve the emulator release's tag from the pin";
const JOBS: [&str; 2] = ["  build-windows-release:", "  build-macos-release:"];

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn workflow(name: &str) -> String {
    let path = repo().join(".github/workflows").join(name);
    // Windows may have checked it out with CRLF.
    fs::read_to_string(path)
        .expect("read workflow")
        .replace('\r', "")
}

/// The job's text: from its key to the next key at the same depth.
fn job<'a>(yaml: &'a str, key: &str) -> &'a str {
    let from = yaml
        .find(&format!("\n{key}\n"))
        .unwrap_or_else(|| panic!("no job {key}"))
        + 1;
    let body = from + key.len() + 1;
    let mut end = body;
    for line in yaml[body..].split_inclusive('\n') {
        if line.starts_with("  ") && !line.starts_with("   ") && !line.trim().starts_with('#') {
            break;
        }
        end += line.len();
    }
    &yaml[from..end]
}

/// Lines of the job that are not comments.
fn code(job: &str) -> Vec<&str> {
    job.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#'))
        .collect()
}

#[test]
fn release_writes_no_emulator_tag_by_hand() {
    let yaml = workflow("release.yml");
    for (n, line) in yaml.lines().enumerate() {
        for tail in line.split("rpcs3-patched-").skip(1) {
            let hex = tail.chars().take_while(char::is_ascii_hexdigit).count();
            assert!(hex < 7, "release.yml:{} names a pin: {line}", n + 1);
        }
    }
}

#[test]
fn every_release_download_takes_the_resolved_tag() {
    let yaml = workflow("release.yml");
    let downloads = |text: &str| code(text).join("\n").matches("gh release download").count();
    assert_eq!(
        downloads(&yaml),
        JOBS.len(),
        "a download outside these jobs"
    );
    // One write and one read a job, so nothing else sets it in between.
    assert_eq!(
        code(&yaml).join("\n").matches("RPCS3_TAG").count(),
        2 * JOBS.len(),
        "RPCS3_TAG is set or read somewhere else"
    );
    for name in JOBS {
        let job = job(&yaml, name);
        let resolve = job
            .find(STEP)
            .unwrap_or_else(|| panic!("{name}: no {STEP}"));
        // No `if:` between them, and bash named: the Windows runner's default is
        // PowerShell, which can't run the script.
        let head: Vec<&str> = job[resolve..].lines().take(3).map(str::trim).collect();
        assert_eq!(head, [STEP, "shell: bash", "run: |"], "{name}");
        let download = job
            .find("gh release download")
            .unwrap_or_else(|| panic!("{name}: no download"));
        assert!(resolve < download, "{name}: resolved after the download");
        let lines = code(job);
        let assigned: Vec<&&str> = lines
            .iter()
            .filter(|l| l.starts_with("tag=") || l.starts_with("$tag = "))
            // `Stage release artifacts` has a `$tag` of its own: the app's version.
            .filter(|l| !l.contains("GITHUB_REF_NAME"))
            .collect();
        assert!(
            matches!(assigned.as_slice(), [a] if **a == "tag=\"$RPCS3_TAG\"" || **a == "$tag = $env:RPCS3_TAG"),
            "{name}: the download's tag is {assigned:?}"
        );
        let download = lines
            .iter()
            .find(|l| l.starts_with("gh release download"))
            .expect("a download line");
        assert!(
            download.starts_with("gh release download $tag ")
                || download.starts_with("gh release download \"$tag\" "),
            "{name}: {download}"
        );
    }
}

#[test]
fn the_publisher_still_names_releases_by_nine_of_the_pin() {
    let yaml = workflow("rpcs3-patched.yml");
    // The Windows leg is PowerShell, which the run below can't execute.
    for piece in [
        "((git ls-tree HEAD vendor/rpcs3) -split '\\s+')[2].Substring(0,9)",
        "$tag = \"rpcs3-patched-$pin\"",
        "awk '{print substr($3,1,9)}'",
        "tag=\"rpcs3-patched-$pin\"",
    ] {
        assert!(
            yaml.contains(piece),
            "rpcs3-patched.yml no longer has: {piece}"
        );
    }
}

#[test]
fn release_asks_for_the_files_the_publisher_uploads() {
    let publisher = workflow("rpcs3-patched.yml");
    let publisher = code(&publisher);
    let release = workflow("release.yml");
    for (job_name, var) in JOBS.iter().zip(["$zip = ", "tarball="]) {
        let asset = publisher
            .iter()
            .find_map(|l| l.strip_prefix(var)?.strip_prefix('"')?.strip_suffix('"'))
            .unwrap_or_else(|| panic!("the publisher sets no {var}"));
        let job = job(&release, job_name);
        for file in [asset.to_string(), format!("{asset}.sha256")] {
            assert!(
                job.contains(&format!("--pattern '{file}'")),
                "{job_name} doesn't download {file}"
            );
        }
    }
}

#[cfg(unix)]
mod run {
    use super::*;
    use std::process::Command;

    /// The `run: |` block of the step that starts at `from`.
    fn run_block(from: &str) -> String {
        let mut lines = from.lines().skip_while(|l| l.trim() != "run: |");
        let head = lines.next().expect("the step has a run block");
        let depth = head.len() - head.trim_start().len();
        lines
            .take_while(|l| l.trim().is_empty() || l.len() - l.trim_start().len() > depth)
            .map(|l| format!("{}\n", l.trim_start()))
            .collect()
    }

    /// Runs a step's script as the runner would and returns what it added to the
    /// file named by `var` (GITHUB_ENV or GITHUB_OUTPUT).
    fn step_output(script: &str, var: &str, scratch: &str) -> String {
        let out =
            std::env::temp_dir().join(format!("release-pin-{scratch}-{}", std::process::id()));
        fs::write(&out, "").unwrap();
        let status = Command::new("bash")
            .args(["-eo", "pipefail", "-c", script])
            .env(var, &out)
            .current_dir(repo())
            .status()
            .expect("run bash");
        assert!(status.success(), "the step failed: {script}");
        let added = fs::read_to_string(&out).unwrap();
        fs::remove_file(&out).unwrap();
        added.trim().to_string()
    }

    #[test]
    fn release_resolves_the_tag_the_publisher_publishes() {
        let publisher = workflow("rpcs3-patched.yml");
        let derive = publisher
            .lines()
            .find_map(|l| l.trim().strip_prefix("run: echo \"pin="))
            .map(|rest| format!("echo \"pin={rest}"))
            .expect("the Mac job's pin step");
        let pin = step_output(&derive, "GITHUB_OUTPUT", "publisher");
        let pin = pin.strip_prefix("pin=").expect("pin=");
        assert_eq!(pin.len(), 9, "{pin}");

        let release = workflow("release.yml");
        for (i, name) in JOBS.iter().enumerate() {
            let job = job(&release, name);
            let step = &job[job.find(STEP).expect("the resolve step")..];
            let added = step_output(&run_block(step), "GITHUB_ENV", &format!("release{i}"));
            assert_eq!(added, format!("RPCS3_TAG=rpcs3-patched-{pin}"), "{name}");
        }
    }
}
