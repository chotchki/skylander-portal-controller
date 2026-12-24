# CI

What runs in `.github/workflows/`, why, and on which runners.

## Lanes

| Lane | Workflow | Runner | What it covers | Triggers |
|---|---|---|---|---|
| `fmt` | `ci.yml` | `ubuntu-latest` | `cargo fmt --check` (workspace + phone) | every PR + main |
| `clippy-build-test` (windows) | `ci.yml` | `windows-latest` | `cargo clippy -- -D warnings`, `cargo build --workspace --all-features`, `cargo check` on the release feature set, `cargo test --workspace` | every PR + main |
| `clippy-build-test` (macos) | `ci.yml` | `macos-14` | same as Windows; cross-OS coverage of the workspace under Apple Silicon | every PR + main |
| `phone-wasm` | [`ci.yml`](../../.github/workflows/ci.yml) | `ubuntu-latest` | `trunk build --release` for the phone SPA, then its unit tests on the host (`cargo test` in `phone/`, since 2026-12-23) | every PR + main |
| `e2e-mock-macos` | `ci.yml` | `macos-14` | mock-driver chromedriver e2e tests (currently `tests/smoke.rs` only — see 10.3.6) | every PR + main |
| `e2e-ios-sim` | `ci.yml` | `macos-14` | iOS-Simulator-driven e2e (PLAN 10.4) | label-gated (`run-ios-sim`) + manual dispatch |
| `build-windows-release` | `release.yml` | `windows-latest` | `cargo build --release` + zip | tag push + manual dispatch |
| `build-macos-release` | [`release.yml`](../../.github/workflows/release.yml) | `macos-15` | `cargo test --workspace`, `cargo build --release`, tar.gz, then the signed dmg; [`check-macos-bundle.sh`](../../tools/check-macos-bundle.sh) stops it when the emulator inside needs anything outside the bundle | tag push + manual dispatch |
| `build-macos` | [`rpcs3-patched.yml`](../../.github/workflows/rpcs3-patched.yml) | `macos-15` | the patched emulator: the bundle check's self-test, the build (which installs `molten-vk` and copies its driver into the bundle), the same check (a Vulkan loader with no driver fails it), `--version` with Homebrew denied, then the tarball | manual dispatch with `full_build` |

Both release jobs download `rpcs3-patched-<pin>`, the pin read from the `vendor/rpcs3` gitlink as the patched workflow's publish does ([`release_pin.rs`](../../crates/rpcs3-control/tests/release_pin.rs), in `cargo test --workspace`, holds the two together). A pin whose gated build hasn't published fails the release at that download. A change to the patches alone does NOT: the tag names the pin only, so run the gated build before the next `v*` tag (OpenSpec AY.130).

The bundle check's self-test needs a Mac, and the two Mac lanes of [`ci.yml`](../../.github/workflows/ci.yml) are off (`if: false`), so no push runs it in CI. The pre-push hook on a Mac does.

## Host choice

GitHub-hosted `macos-14` (Apple Silicon) is the default for everything Mac-side, including the iOS-Simulator e2e lane (PLAN 10.5.1).

**Why GH-hosted over self-hosted:**
- Free for public repos (within the macOS minute budget; macOS minutes are 10× the cost of Linux but the runner is fast and the Phase 10 lanes are short).
- Xcode + iOS runtime + Homebrew all pre-installed; no provisioning headache.
- No machine to keep awake.
- One vendor's outage instead of two.

**Tradeoffs accepted:**
- Cold simulator boot is ~30–60 s on a fresh runner (no warm sim cache between runs). The iOS-sim lane is label-gated specifically because of this; running it on every PR would dominate CI wall-clock.
- macOS minutes are budgeted; if the lane usage grows past the free tier we revisit.

**When to switch to self-hosted:**
- iOS-sim lane runs more than once per PR on average (warm cache becomes worth it).
- A workflow needs persistent dev state (e.g. real RPCS3 install for live tests — currently developer-machine-only per CLAUDE.md).
- Free tier exhausts and the team prefers fixed-cost infra to per-minute billing.

## iOS-sim lane gating

The iOS-Simulator e2e suite (`tests/ios_*.rs`) is the most expensive lane: cold-boot of one or two simulators + Safari + WS handshake adds 20–70 s per test, on top of the `cargo build` cost. Running it on every PR is overkill; it gates only when:

1. **Label `run-ios-sim` applied to the PR**, or
2. **Manual `workflow_dispatch`** from the Actions UI.

Skipped by default on `push` to `main` (the assumption is reviewers add the label when a PR touches phone/iOS-sensitive code; if it slips through and breaks main, the next phone-touching PR catches it).

PRs whose diff touches `phone/`, `crates/e2e-tests/`, or `crates/server/src/http.rs` are flagged in the bot reminder (TBD — for now, reviewer judgement).

## The release feature set

`release.yml` builds both systems with `--no-default-features --features sky-stats,mock-driver-runtime`. Everything else builds with the default `dev-tools`, which compiles the first-launch wizard and the release config loader out. The hook and the lanes' gate (`lint`) therefore run both of these, and the Windows CI job runs the check:

```sh
cargo check  -p skylander-server --no-default-features --features sky-stats,mock-driver-runtime
cargo clippy -p skylander-server --no-default-features --features sky-stats,mock-driver-runtime -- -D warnings
```

Type-check only, dev profile. Clippy stays out of the CI job until it has been seen clean on Windows. If `release.yml`'s feature list changes, these change with it.

## Pre-push hook (opt-in)

`.githooks/pre-push` runs `cargo fmt --check` (workspace + phone), `cargo check --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, the release feature set's check and clippy, `cargo test --workspace` and the phone crate's `cargo test` locally before push. It compiles for the host only, so code behind a `cfg(windows)` is first compiled by the Windows lane. Opt-in:

```sh
git config core.hooksPath .githooks
```

The hook is `.sh`-based and runs against whatever cargo / rustup / system Rust is on the developer's PATH. To skip it for a specific push (e.g. WIP branch):

```sh
git push --no-verify
```

(`--no-verify` bypasses **all** hooks, not just pre-push — use sparingly.)
