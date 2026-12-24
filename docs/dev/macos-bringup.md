# macOS dev bringup

Contributor notes for running the server + the phone SPA on macOS
against the mock RPCS3 driver: a portal held in memory, no emulator. It's
for a demo with no PS3 firmware or games, for the
[e2e harness](../../crates/e2e-tests/README.md) (including the
iOS-Simulator lane, PLAN 10.4) and for on-device iPhone/iPad iteration on
the phone SPA.

The Mac is also a production target: the shipped app drives the patched
RPCS3 over IPC, and IPC is what a dev `cargo run` picks when `.env.dev`
names no driver ([`config.rs`](../../crates/server/src/config.rs)). So the
mock has to be asked for. To bring up the real emulator instead, see
[the other bringup](#with-the-real-emulator-ipc).

## Prereqs

- Xcode + at least one iOS runtime (Settings → Platforms) — needed for
  [`ios-inspect`](https://github.com/chotchki/ios-inspect) and the iOS-sim e2e lane.
- Rust toolchain with `wasm32-unknown-unknown` target:
  ```
  rustup target add wasm32-unknown-unknown
  ```
- [`trunk`](https://trunkrs.dev/) for building the phone SPA:
  ```
  cargo install trunk
  ```
- (Optional) `brew install ios-webkit-debug-proxy` — only needed for
  iOS Simulator iteration via `ios-inspect`.

The mock driver replaces the emulator
end-to-end (`SKYLANDER_PORTAL_DRIVER=mock` in `.env.dev`); the
`RPCS3_EXE` env var becomes a sentinel path the server never opens.

## First-time setup

```sh
cp .env.dev.example .env.dev
```

Edit `.env.dev` to:

```
RPCS3_EXE=/tmp/nonexistent-rpcs3-mock-mode
FIRMWARE_PACK_ROOT=/Users/<you>/workspace/skylander-portal-controller/dev-data/firmware-pack
SKYLANDER_PORTAL_DRIVER=mock
BIND_PORT=8765
```

`RPCS3_EXE` is required-by-shape but never opened under the mock driver.
`FIRMWARE_PACK_ROOT` should point at a directory containing `.sky` files
in the `{Game}/{Element}/` layout (see
[`firmware-inventory.md`](../research/firmware-inventory.md)); without it
the library is empty and the SPA shows the empty-state copy.

About the env files:

- [`.env.dev.example`](../../.env.dev.example) carries Windows paths and
  leaves the driver line commented out: change both. `WINDOW_MODE=desktop`
  (not in the example) makes the launcher a normal window.
- A dev build reads `.env.dev` in the working directory and no other env
  file. `.env.dev.mock` isn't in the repo and nothing reads it: it's a name
  for a private mock-mode copy, to be copied over `.env.dev`
  (git ignores `.env.dev` but not that name).

Build the phone SPA at least once so `phone/dist/` holds the bundle:

```sh
cd phone && trunk build && cd ..
```

For iterative phone work, prefer `cd phone && trunk serve --address 0.0.0.0 --port 8090`
in a sibling terminal — a debug build of the server reads `phone/dist/` from
disk on every request
([`embedded_assets.rs`](../../crates/server/src/embedded_assets.rs)), so
changes show up on a phone reload.

## Run the server

```sh
cargo run -p skylander-server
```

Expected log lines on a clean boot (among others):

```
INFO starting server rpcs3=/tmp/nonexistent-rpcs3-mock-mode pack=… port=8765 driver=Mock
INFO total library figures count=496
INFO phone URL http://<your-localhostname>.local:8765/?k=…
INFO Mock RPCS3 lifecycle ready
WARN read games.yml failed: …
INFO serving on http://192.168.1.x:8765
```

The warning is expected: the sentinel `RPCS3_EXE` has no `games.yml` beside
it, and the mock doesn't need one.

The eframe launcher window opens fullscreen on a new Space (Mac
fullscreen is per-Space; swipe with three fingers or `Ctrl-←/→` to
switch back). The `phone URL` line uses the Bonjour-published
`<LocalHostName>.local` (read via `scutil --get LocalHostName`); on
the very rare Mac with a misconfigured Bonjour daemon the line drops
to a raw-IP URL warning instead — both work, only the IP form fails
to survive DHCP-lease changes for pinned PWA bookmarks.

## Connect from a browser

The server binds to the Mac's LAN IP (usually en0's), not loopback —
connect via the IP shown in the `serving on` log line:

```sh
open "http://$(ipconfig getifaddr en0):8765/"
```

`http://127.0.0.1:8765` will not respond — that's by design (the
launcher is for phones on the LAN, not the host machine). For probing
endpoints from the same Mac, use the en0 IP.

## Connect from a phone

- Same Wi-Fi network as the Mac.
- Scan the QR shown in the launcher window, or open the `serving on`
  URL directly in Mobile Safari.
- The `?k=<hex>` query param is the pairing code: the server trades it for
  a cookie and redirects to `/` (OpenSpec BC). The `serving on` IP form
  without a code shows the pairing screen. A home-screen app keeps the code
  in its start address (PLAN 4.18.1a fragment-vs-query decision).

## Connect from the iOS Simulator

Install the CLI with `cargo install --git https://github.com/chotchki/ios-inspect --tag v0.0.1`;
see [its README](https://github.com/chotchki/ios-inspect) for the simulator-driven dev loop.
The simulator and the server share the host's network stack, so
`http://<mac-en0-ip>:8765/` works the same as on a real phone. PWA
standalone mode (Add-to-Home-Screen) inside the sim is the only way
to get a non-zero `safe-area-inset-bottom` for layout work.

## With the real emulator (IPC)

The differences from the steps above: build the patched RPCS3, point
`RPCS3_EXE` at it, set `RPCS3_CONFIG_DIR` and drop the
`SKYLANDER_PORTAL_DRIVER=mock` line. The steps and the settings are in the
build doc, [Running the server against the patched Mac
binary](macos-rpcs3-build.md#running-the-server-against-the-patched-mac-binary).
Read it first: that run uses your real RPCS3 folder and writes to its
`config.yml`.

## Known caveats

- `force_topmost_via_win32`
  ([`ui/mod.rs`](../../crates/server/src/ui/mod.rs)) is a no-op on Mac. Under
  the mock (which counts as a running game) a dev launcher still asks for an
  always-on-top window level; if something covers it anyway, Cmd-Tab back.
- The mock driver returns a fixed 6-game catalogue (matching the
  `SKYLANDERS_SERIALS` table in [`crates/core`](../../crates/core)). Add or
  remove installed games via the catalogue source, not via the runtime
  `.env.dev`.
- Logs go to `./logs/` next to the working directory, not
  `~/Library/Logs/...` (dev-mode behaviour, mirrors the Windows dev
  layout). The shipped app is a release build and keeps its config, database
  and logs under `~/Library/Application Support/skylander-portal-controller/`.
