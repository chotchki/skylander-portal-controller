# skylander-portal-controller

My kids love Skylanders, but the save data (your levels, gold and Imaginators) lives ON the figure and keeping a PS3 working is even more difficult. So the portal runs in an emulator (RPCS3) and the kids drive it from a phone over the house Wi-Fi: pick a profile (PIN-gated, anti-sibling), pick a game, tap figures onto the emulated portal. The figure files are per-profile copies on the PC, somewhere a vacuum can't end them.

It boots from Steam Big Picture and puts a QR code on the TV. Phones scan in and SHARE one portal — either kid can touch any slot (co-op, free-for-all), a colour dot per slot showing whose figure is whose.

Higher-level pitch + the demo videos: <https://hotchkiss.io/pages/projects/skylander-portal-controller>. The source-of-truth docs are in the repo: [`SPEC.md`](SPEC.md) (the long-form spec + every decision's Q&A), [`openspec/`](openspec/) (the execution plan, one change a phase) and [`CLAUDE.md`](CLAUDE.md) (the compact working reference). Research writeups under `docs/research/`.

Latest version + the full changelog: the [Releases page](https://github.com/chotchki/skylander-portal-controller/releases) (that's what it's FOR).

## How it fits together

```mermaid
flowchart LR
  phone["phone / iPad<br/>Leptos SPA (WASM)"] -- "REST + WebSocket<br/>over LAN Wi-Fi" --> server
  subgraph pc["the PC — one binary"]
    server["Axum server<br/>+ eframe launcher (the TV face)"]
    server -- "AF_UNIX IPC<br/>(drives g_skyportal direct)" --> rpcs3["patched RPCS3<br/>(--no-gui)"]
  end
  rpcs3 -- renders the game --> tv["TV / HTPC display"]
```

One binary on the PC does two jobs: an Axum web server (serves the phone SPA + the command API) and the eframe launcher window (the QR + status on the TV). It drives a PATCHED RPCS3 over a local AF_UNIX socket — `g_skyportal` control direct, instead of a robot clicking through RPCS3's menus on screen (instant, and it can't fumble a button that moved). The phone stays a dumb client: REST to send a command, a WebSocket to get state back.

## Install (end users)

You bring your own RPCS3 (<https://rpcs3.net>), your own PS3 firmware, your own games and your own `.sky` figure dumps. This ships NO game or firmware content (that's piracy — dump your own). What it DOES ship is a patched copy of RPCS3, since stock RPCS3 doesn't support the level of control we need.

This describes v1.11.0 and later. An older version differs in more ways than the few noted below, so on the [Releases page](https://github.com/chotchki/skylander-portal-controller/releases) take the newest one with a name like `v1.11.0`, EVEN if it's marked Pre-release. (On 2026-12-24 GitHub's green Latest badge sits on v1.9.21, and the entries named Patched RPCS3 are only the emulator.)

### First, get your RPCS3 ready

The app reads your games and firmware out of your own RPCS3 (Windows or Mac):

1. Install RPCS3 and open it once, so it makes its folder.
2. Install the PS3 firmware: download it from Sony (the [RPCS3 quickstart](https://rpcs3.net/quickstart) says where), then File → Install Firmware. Games won't start without it, so the app won't try.
3. Add your games (your own discs) and boot each one once, so RPCS3 lists it. Only the US releases are recognized: Spyro's Adventure, Giants, SWAP Force, Trap Team, SuperChargers and Imaginators.
4. Put your figure dumps in a folder (setup calls it the firmware pack). Setup lets you skip this but don't yet! Every figure shows up in the collection either way, BUT only ones you have a file for (or have already played) can go on the portal, so a brand new install with no dumps can place NOTHING.

### Windows

1. Download the MSI or the portable zip from the [Releases page](https://github.com/chotchki/skylander-portal-controller/releases). The MSI installs to Program Files and lets your phones (port 8765) and the bundled RPCS3 through Windows Firewall. The zip unpacks anywhere but the firewall is yours to answer: allow the app AND RPCS3 when Windows asks, a game can hang behind that question. Neither is code-signed, so Windows may warn about an unknown publisher.
   - `winget install ChristopherHotchkiss.SkylanderPortalController` works too, BUT winget still hands out 1.9.21, so use the Releases page until it catches up.
2. First launch asks for your `rpcs3.exe` (your games and firmware are read from its folder, and setup shows what it found), your figure folder, and whether this is a TV with phones or a desktop window you drive from a browser on the same PC.

The copy of RPCS3 inside the v1.11.0 Windows download has NOT been run on a real PC yet.

### Mac

You need Apple Silicon and macOS 15 or later (what the bundled RPCS3 is built for, though it's only been run on newer).

1. Download the `.dmg` from the [Releases page](https://github.com/chotchki/skylander-portal-controller/releases) and copy the app into Applications. It's signed and notarized; be online the first time you open it, so the Mac can check that with Apple. (The `.tar.gz` next to it has no emulator, it only does demo mode.)
2. First launch asks for NO folder (RPCS3 on a Mac has just the one). It shows the games and firmware it found, then asks for your figure folder and TV or desktop.

The Mac downloads from v1.9.19 to v1.10.0 only start a game if Homebrew happens to hold the right libraries, so use v1.11.0 or later (its fix has booted a game with Homebrew walled off, though not yet from the signed `.dmg`).

### What it changes in your RPCS3

Every time the app starts with the real emulator (demo mode changes nothing) it sets three settings in RPCS3's global config, `config\config.yml` in your RPCS3 folder on Windows and `~/Library/Application Support/rpcs3/config.yml` on a Mac. Nothing puts your old values back, not quitting and not uninstalling. A Skylanders game stalls at start when the emulator says there is no network, and PSN `Disconnected` keeps the game from asking for an online sign-in. A game with its own custom configuration in RPCS3 keeps that one's values. (Before v1.11.0 a Windows RPCS3 that had already been run got these written to a file it doesn't read, so a game could freeze.)

| RPCS3's settings, Network tab | key under `Net:` | value |
| --- | --- | --- |
| Network Status | `Internet enabled` | `Connected` |
| DNS | `DNS address` | `8.8.8.8` |
| PSN Status | `PSN status` | `Disconnected` |

### Then the phones

1. Scan the QR code on the TV with a phone on the same Wi-Fi. That pairs it (a cookie), and it stays paired until that browser's data is cleared. A browser that refuses cookies can't pair.
2. Make a profile (up to 4, each with a 4-digit PIN), pick a game and tap figures onto the portal. Two phones can play at once.

### Demo mode

TRY DEMO MODE on the first setup page gives you a pretend portal: no RPCS3, firmware, games or figure dumps needed, it writes nothing into RPCS3 and every figure can be placed. It stays in demo until you run setup again (v1.9.19 to v1.10.0 on a Mac switched themselves back to the real emulator). On Windows, what the TV shows while a demo game is picked has NOT been checked (and before v1.11.0 picking one failed).

### Changing your answers later

Start the app with `--reconfigure` to run setup again from your current settings; your phones stay paired (before v1.11.0 every phone had to scan again). From Steam, add it to the launch options for one start, then take it out (on Windows you can also run the program with it from a terminal). On a Mac, quit the app and run `open -a "Skylander Portal Controller" --args --reconfigure` in Terminal.

Your answers, your profiles and each profile's own copies of the figures (the levels and gold are in those) live in `%APPDATA%\skylander-portal-controller\` on Windows and `~/Library/Application Support/skylander-portal-controller/` on a Mac.

### Optional, Steam

- Add it to Steam (Add a Non-Steam Game) so it launches in Big Picture.
- Non-Steam games show a blank library card. The Windows downloads drop a first-pass artwork set next to the app in `steam/`; apply it with Steam → right-click → Manage → Set Custom Artwork. Steam won't do it for you, so it's a one-time manual step.

## Running in dev

You need a Rust toolchain (with the `wasm32-unknown-unknown` target) and `trunk`. A real portal needs the patched RPCS3, on Windows or a Mac ([Mac build](docs/dev/macos-rpcs3-build.md)); for UI work set `SKYLANDER_PORTAL_DRIVER=mock` in `.env.dev` (full bringup in [the Mac bring-up](docs/dev/macos-bringup.md)).

1. Copy `.env.dev.example` to `.env.dev`, fill in the RPCS3 + firmware-pack paths.
2. Build the phone SPA: `cd phone && trunk build`.
3. From the repo root: `cargo run`. A windowed launcher comes up with a QR + URL — scan it from a phone on the same LAN, tap a slot, tap a figure, watch it load into the emulated portal.

`SKYLANDER_PORTAL_DRIVER=mock` in `.env.dev` swaps in the in-memory mock (no RPCS3) while you iterate on UI.

### One `cargo` gotcha

`Cargo.toml` sets `default-members = ["crates/server"]`, so a bare `cargo run` / `test` / `build` at the repo root touches ONLY the server crate. That's what lets step 3 work without a `--bin` flag (the workspace also holds a one-shot wiki-scrape tool that would otherwise make `cargo run` ambiguous). The consequence that bit me: a bare `cargo test` skips everything but the server — use `cargo test --workspace` (or `-p <crate>`) to actually exercise the indexer / sky-parser / etc. CI runs `--workspace` on every push, so regressions still get caught, just not by your local `cargo test`.

## Layout

- `crates/core/` — shared domain types + the wire protocol.
- `crates/indexer/` — walks the firmware pack into a figure list.
- `crates/rpcs3-control/` — the `PortalDriver` trait + its impls (IPC for the patched RPCS3, UIA fallback for stock, mock for dev).
- `crates/server/` — the binary (Axum + eframe + the driver worker).
- `phone/` — the Leptos CSR SPA (builds to WASM via trunk).
- `tools/` — one-shot helpers (firmware inventory, UIA probes, the play-through recorder).
- `docs/` — research writeups + aesthetic reference.

## Tests

```
cargo test --workspace                       # unit + integration
SKYLANDER_PACK_ROOT=… cargo test -p skylander-indexer --test real_pack -- --ignored
RPCS3_SKY_TEST_PATH=… cargo test -p skylander-rpcs3-control --test live -- --ignored
```

The `--ignored` ones need a real firmware pack or an interactive RPCS3, so they stay off by default.

## License

GPL-2.0-only (see `LICENSE`). The repo vendors RPCS3 (`vendor/rpcs3`) and carries a patch series against it (`rpcs3-patches/`); RPCS3 is GPLv2, so the patches and the combined work are GPL-2.0 too. 

Skylanders characters, images and trademarks are Activision's. This ships no game or firmware content — you supply your own RPCS3 install and firmware backups.
