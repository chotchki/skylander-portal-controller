# E2E tests

Integration tests that drive the full stack (server + phone SPA) via a
real browser (fantoccini → chromedriver → Chrome). Tests use the mock
`PortalDriver` with failure injection via `/api/_test/inject_load`, so
they do not require RPCS3 to be running. Runs cleanly on Windows and
macOS — the mock-driver path is fully cross-platform (PLAN 10.3).

## One-time setup

1. Install **Chrome (stable channel)**.
2. Install **ChromeDriver matching your Chrome version**, on PATH:
   - **macOS:** `brew install --cask chromedriver` (Apple Silicon
     installs to `/opt/homebrew/bin`, Intel to `/usr/local/bin`).
   - **Windows:** `winget install --id=Chromium.ChromeDriver`, or grab
     a matching build from
     <https://googlechromelabs.github.io/chrome-for-testing/>.
3. Build the **phone SPA** at least once so `phone/dist/` exists.
   **Always pass `BUILD_TOKEN=e2e-test`** so the bundle's stale-
   version check matches what the test harness pins on the spawned
   server (otherwise the phone's `<git-hash>-dirty` and the
   server's drift apart whenever you edit anything between builds,
   raising a StaleVersion overlay mid-test):
   ```
   cd phone && BUILD_TOKEN=e2e-test trunk build
   ```
4. No figure pack: a mock server lists the built-in catalogue and makes
   each figure's file itself. To run the mock suite over a pack of your own,
   point `$SKYLANDER_E2E_PACK_ROOT` at it.
   The `live_*` tests drive a real emulator and do need one. Resolution order:
   1. `$SKYLANDER_PACK_ROOT` (explicit override).
   2. `<repo>/dev-data/firmware-pack/` (standard contributor layout).
   3. `C:\Users\chris\workspace\Skylanders Characters Pack for RPCS3`
      (Chris's HTPC; kept for back-compat).

The harness spawns its own chromedriver per `TestServer` and kills it on
drop — no need to run `chromedriver` manually.

## Ports

The harness never picks a port. It writes `BIND_PORT=0`, the server binds
whatever the system gives it (on the LAN address it serves from) and prints
it in the `serving on` line, and chromedriver does the same with `--port=0`.
A port picked ahead on `127.0.0.1` could be free there and held on the LAN
address (another suite's server, or a root daemon's outgoing connection),
and the bind then failed. `restart_server` is the one place a port is asked
for by number, the one the server had, so it tries again for 10 s if that is
held. A server that can't start logs `fatal server error: …` and stays up
with the error on its launcher; the harness fails on that line at once, with
the server's reason. [`tests/ports.rs`](tests/ports.rs) provokes both.

## A run leaves no crash report

macOS files a report for every process that dies of SIGABRT or SIGQUIT (in
`~/Library/Logs/DiagnosticReports`, wherever HOME points), so a test that kills
a launcher or a stand-in that way ends it by `_exit` instead: the die route's
`no_report` for the launcher ([`test_exit.rs`](../server/src/test_exit.rs)),
a handler in the stand-in's script. Counting that folder proves little, macOS
stops at 25 per process name; ask the log instead:
`log show --predicate 'process == "ReportCrash" AND eventMessage CONTAINS "sending CA event for"'`
names every process it handled.

## A network drop

The suite's server is on the Mac's LAN address (`192.168.x.x`), so a Wi-Fi link
going down for a second or two fails whatever the page asks for meanwhile.
`dup_figure_across_slots` taps PLACE again when the phone says `Failed to fetch`;
other tests don't, so look for `en0` in `log show` (`configd`) before calling a
timeout a flake.

## Version-mismatch gotcha

Chrome and ChromeDriver must be the same major version. If the suite
errors with `session not created: This version of ChromeDriver only
supports Chrome version N`, either:
- **Update Chrome** to match (open Chrome → menu → About Google
  Chrome → it auto-downloads → relaunch), or
- **Pin a specific ChromeDriver** by setting `$CHROMEDRIVER` to a
  matching binary (e.g. one from
  <https://googlechromelabs.github.io/chrome-for-testing/>).

`brew upgrade chromedriver` may run ahead of stable Chrome; if you
hit this often, prefer the chrome-for-testing matched pair.

On macOS the harness looks for a pinned driver before PATH:
`~/Library/Application Support/skylander-portal-controller/chromedriver-<major>`,
where `<major>` is the installed Chrome's major version. Chrome updates
itself and Homebrew's cask stopped following it (disabled 2026-09-01), so
after a Chrome update drop the matching chrome-for-testing build there
under that name and leave `$CHROMEDRIVER` unset.

## Running

```
cargo test -p skylander-e2e-tests -- --ignored --nocapture
```

All tests are `#[ignore]`-gated so they don't run under the default
`cargo test --workspace`. The harness spawns the server binary per
test via `cargo run -p skylander-server --features test-hooks` with a
temp working directory containing a generated env file.

The whole mock suite, the way the lane gate runs it
([`tools/lanes/gate.sh`](../../tools/lanes/gate.sh)): one test at a time,
every suite but the `ios_` ones (they need a Simulator) and the `live_`
ones (a real RPCS3 on the HTPC).

```
cargo test -p skylander-e2e-tests --test smoke --test regressions … \
  --no-fail-fast -- --ignored --test-threads=1
```

`Phone::new` returns once the SPA has mounted, not at the page's load
event: the debug WASM takes seconds to compile from cold, more under load,
and a test's own deadline should time what the app does after that. A
check on something on screen waits until it shows: WebDriver reads the text
of an element at `opacity: 0` or under `display: none` as `""`.

`--test-threads=1` matters on a warm tree: six servers and six Chromes
starting at once miss the portal page's ten-second wait.

### The launcher stays off the desktop

`TestServer::spawn` sets `SKYLANDER_TEST_HIDDEN=1`, and a `test-hooks`
build of the server then opens its launcher unfocused, see-through and
deaf to the mouse, off the Dock, never activated
([`test_hidden.rs`](../server/src/test_hidden.rs)). The suite can run on a
Mac someone is using. A build without `test-hooks` never reads the key,
and the recorder's `spawn_with_env_lines` leaves the launcher visible,
because it films it. Check with `lsappinfo front` before and after a run.

### Pairing

Every server route but the version one wants the pairing cookie and no build skips that, so the harness pairs the way a phone does: it opens the join address the server logged. No test hook hands out the code, the cookie or a key. A test never sends a request of its own with a bare `reqwest` client (it gets a `401`):

- the harness's own calls: the REST helpers in [`lib.rs`](src/lib.rs), `post_test_hook`, or `paired_client(&server.url)` for a route with no helper;
- a call that acts as a phone on screen: `phone.http()`, which carries that browser's cookie (read over WebDriver);
- a socket: `connect_socket(&server.url)`;
- a browser: `Phone::new(&server.phone_url().await?, …)` is paired, `Phone::new(&server.url, …)` isn't.

The join address uses the `.local` name, which this Mac won't look up for Chrome for Testing, so the harness answers it itself (`--host-resolver-rules`) with the address the server says it serves on (a test that builds its own browser adds `resolver_rules()` to its arguments). NEVER print the code, a cookie or a key: the harness hides them in the server lines it echoes.

### Single-test runs

```
cargo test -p skylander-e2e-tests --test smoke -- --ignored --nocapture
```

Use one of the test files in `tests/` as the `--test` argument.
Suite-wide `--nocapture` is recommended — the harness multiplexes the
spawned server's stdout/stderr through `eprintln!` so you can see the
server's `INFO` / `WARN` / `ERROR` lines interleaved with test
progress.

## macOS specifics

- `phone URL …` log line uses Bonjour (`<host>.local`) and `serving on
  http://<en0-ip>:…` uses the en0 IP. The harness scrapes the
  `serving on …` line for its base URL, so loopback (`127.0.0.1`)
  isn't used.
- `127.0.0.1:<port>` will not respond — use the `serving on` URL.
- Cold cargo build for the test-hooks-flavored server is ~30–60s; the
  harness rebuilds incrementally on subsequent test runs.

## Layout

- `src/lib.rs` — `TestServer::spawn()` / `Phone` helpers used by each
  test. Exposes `inject_*` test-hook helpers and `Phone` selectors.
- `tests/*.rs` — one file per regression scenario from PLAN 3.6.
- `tests/screenshot_tour.rs` — generates the per-scene PNGs that
  populate `docs/assets/screens/`. **Re-baselining is per-OS** —
  Mac CoreText vs. Windows DirectWrite font rendering yields
  non-byte-identical pixels even at the same viewport (PLAN 10.3.4).
  When you intentionally change a screen, regenerate on the
  same OS that committed the existing baseline and `git diff
  docs/assets/screens/` to review.
- `tests/ios_simulator_smoke.rs`, `tests/ios_two_phone.rs` —
  Mac-only iOS-Simulator-driven tests. See "iOS Simulator lane"
  below.

## Screenshot tour as visual-regression contract

`tests/screenshot_tour.rs` walks the canonical first-time-user flow and
saves one PNG per screen to `docs/assets/screens/`. Originally the
per-tranche regression contract for the Phase 9 Tailwind v4 port (PLAN
9.x); the same workflow applies to any visual change. The tour fires
against a fixed 420×900 headless viewport (`--window-size=420,900` in
`Phone::new`), with deterministic inputs — three injected profiles in
the same order, Giants always booted, Kaos taunts driven by
`/api/_test/fire_*` with fixed strings — so on a single machine,
frame-to-frame the PNGs are byte-stable.

Workflow for visual changes:

1. Make the change (markup + utility classes; `@apply` only when an
   element exceeds ~12 utility classes; raw CSS only for keyframes /
   pseudo-element content / `:has()` — see PLAN 9.5).
2. Rebuild the phone bundle: `(cd phone && trunk build)`.
3. Run the tour:
   ```
   cargo test -p skylander-e2e-tests --test screenshot_tour \
       -- --ignored --nocapture
   ```
4. `git diff docs/assets/screens/` and reconcile every changed PNG
   before committing:
   - **No diff** → visually neutral; commit the code change without
     touching `docs/assets/screens/`.
   - **Intentional diff** (a deferred bug got fixed, or a design tweak
     was the point) → eyeball each screen, then commit the PNGs
     alongside the code with a note in the message.
   - **Unintentional diff** → real regression. Fix and re-run; do not
     commit drift you can't explain.

Practical caveats:

- The diff is only meaningful when before/after are captured on the
  same machine. GPU compositing, font hinting, and subpixel rendering
  vary between Windows/macOS and across Chrome versions. Capture a
  fresh baseline if you change machines.
- Animations settle for 550 ms before each capture (`settle()` in the
  test). If a step introduces a longer transition, bump that constant
  rather than racing it.

## iOS Simulator lane (macOS only)

Drives real iOS Safari inside the Simulator via the external
[`ios-inspect`](https://github.com/chotchki/ios-inspect) crate,
consumed as a git dependency pinned to tag `v0.0.1` (PLAN 10.4).
Lives alongside the
chromedriver lane but with a different test-engine and an extra
prereq stack — runs the 2-phone product feature end-to-end against
real iPhone + iPad form factors instead of headless Chrome.

### Prereqs (in addition to the chromedriver lane prereqs)

- **Xcode** + at least one iOS runtime with both an iPhone and an
  iPad device available (Xcode → Settings → Platforms).
- **`brew install ios-webkit-debug-proxy`** — the bridge from
  WebKit's Web Inspector socket to a TCP port.
- A built phone bundle (`cd phone && trunk build`) — same as the
  chromedriver lane.

### Running

```sh
cargo test -p skylander-e2e-tests --test ios_simulator_smoke -- --ignored --nocapture
cargo test -p skylander-e2e-tests --test ios_two_phone -- --ignored --nocapture
```

Wall-clock expectations:
- `ios_simulator_smoke` — ~20 s (one iPhone sim cold-boot + SPA
  load + assertion).
- `ios_two_phone` — ~60–70 s (cold-boot of iPad + iPhone in
  sequence + per-device Safari startup + dual session assertion).
- Subsequent runs in the same shell session reuse the cached sim
  device snapshots and run faster.

### How it differs from the chromedriver lane

- Tests use `ios_inspect::{boot_devices, open_url, wait_for_selector,
  query_selector_*}` directly — no separate driver process to
  install or version-pin.
- Selectors are evaluated via `Runtime.evaluate` over the WebKit
  Web Inspector protocol, which uses **innerText** semantics —
  visually-hidden elements report empty (different from
  WebDriver's `getElementText`, which has its own quirks for
  `-webkit-text-stroke` titles like the chromedriver lane hits).
- Each test owns a `TeardownGuard` that runs `shutdown_all` on
  drop, so a panic mid-test still cleans up booted sims + the
  per-device proxies. Manual cleanup if needed:
  ```sh
  xcrun simctl shutdown all
  pkill -f ios_webkit_debug_proxy
  rm -f /tmp/ios-inspect-state.json
  ```

### Known caveats

- Sim Safari reports `safe-area-inset-bottom = 0` even on
  Dynamic-Island iPhones — bugs that depend on the bottom inset
  need PWA-standalone (Add-to-Home-Screen) inside the sim or a
  real device.
- `boot_devices` does substring matching against `xcrun simctl
  list`; same-name devices across runtimes (e.g. "iPhone 17 Pro"
  on iOS 26.0/26.2/26.4) pick the first hit non-deterministically.
  Pass an exact UDID to pin a specific runtime.
- Tests use `tokio::test(flavor = "multi_thread")` so the Drop-
  based teardown can call `block_on` — current-thread runtimes
  would panic in the guard.
