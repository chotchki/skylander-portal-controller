# Skylander Portal Controller — Working Notes

Compact reference for this project. [SPEC.md](SPEC.md) is the authoritative long-form requirements + Q&A log. Execution is tracked in **OpenSpec** (since 2026-12-22): each phase is a change at `openspec/changes/<id>-<slug>/` and its task list is the plan — tasks are numbered `<ID>.<N>` with a checkbox so they're traceable, and get ticked live as the work lands. Unphased work lives in [`openspec/backlog.md`](openspec/backlog.md); id allocation, task numbering, the specs policy and the 1.x track's invariant live in [`openspec/config.yaml`](openspec/config.yaml) (read it before proposing). [`PLAN_ARCHIVE.md`](PLAN_ARCHIVE.md) is the frozen pre-OpenSpec record.

## What it does

A Windows + macOS app that wraps RPCS3 (PS3 emulator) so kids can manage the emulated Skylanders portal from a phone/iPad over Wi-Fi. Launched from Steam Big Picture. Shows a QR code on the TV → phone connects → pick a game → portal-control view with the family's figure collection.

## Non-goals

- **No native reimplementation of the games, whole or a subsystem at a time.** The game's own code, running in RPCS3, makes every gameplay and rendering decision; a change here alters what goes into the emulator, what is read out of it, or how it is packaged ([`openspec/config.yaml`](openspec/config.yaml), the invariant).
- No bundling of `.sky` files or game backups (piracy). The patched RPCS3 *itself* IS bundled — GPL, source public — per the v1 distribution model (16.9.0b): Windows today, macOS via Phase U.
- No Linux support — production targets are Windows + macOS.
- No user-entered figure names.
- No audio (text-only Kaos to dodge copyright).
- No live wiki scraping at runtime — data is committed to the repo.
- **No AXUIElement macOS driver** (ex-Phase 12) — IPC to the patched RPCS3 supersedes it.

## Tech stack (committed)

- **Language:** Rust.
- **HTTP/WS server:** Axum.
- **Phone SPA:** Leptos (WASM). JS fallback acceptable if touch/UX forces it.
- **PC-side launcher window:** egui via `eframe`, fullscreen, sized for 86" TV at 10 ft.
- **DB:** SQLite via `sqlx` (async, compile-time-checked queries).
- **RPCS3 control:** AF_UNIX **IPC to a patched-upstream RPCS3** (Phase 16) — the production path on Windows, no GUI/dialog. The legacy UI Automation driver (Windows accessibility API; image/OCR, raw coordinates as last resorts) is kept only as a fallback for a *stock* RPCS3 (`SKYLANDER_PORTAL_DRIVER=uia`).
- **QR code:** any standard Rust crate.
- **E2E tests:** pure-Rust WebDriver (fantoccini or thirtyfour — no preference).

## Architecture

- Cargo workspace:
  - `crates/core/` — shared types (Figure, SlotState, Command, Event). No I/O. Public/private split enforced via `Figure::to_public()`.
  - `crates/indexer/` — walks a firmware pack, emits `Vec<PackFigure>` with the figure's stable ID and its file. The server uses it only to see what a pack holds: its figure list is the catalogue ([`library.rs`](crates/server/src/library.rs)).
  - `crates/disc-formats/` — pure parsers (no I/O, no `unsafe`) over the user's own Giants disc dump: the archive and object containers, figure roster, language table, texture decoder. Only `disc-reader` and the dev-only `tools/emu-harness` (the PARAM.SFO reader) link it.
  - `crates/disc-reader/` — reads the user's dump, read-only: which disc it is (known-dump table), the figure roster and its portraits, into a cache outside the tree; a lib plus a dev CLI ([`README`](crates/disc-reader/README.md)). Nothing in the product calls it yet.
  - `crates/rpcs3-control/` — `PortalDriver` trait; `IpcPortalDriver` (Phase 16 — blocking AF_UNIX to the patched RPCS3 via `uds_windows`; the **Windows production driver**), `UiaPortalDriver` (legacy Windows UI Automation; the stock-RPCS3 fallback), `MockPortalDriver` (feature `mock`; the macOS/dev driver). RPCS3 process lifecycle (`RpcsProcess`: a dropped handle stops the emulator, by a Job Object on Windows and its process group on Unix; `LaunchSpec`, the Unix launch with its own HOME, env and args, for the dev harness) + Win32 window handling (`SetWindowPos`) live here too.
  - `crates/server/` — the binary: Axum + eframe + driver worker + config + logging. `dev-tools` feature on by default.
- Separate from the workspace: `phone/` is a Leptos CSR crate that builds to WASM via trunk. The server embeds `phone/dist/` with `rust-embed` (debug builds read it from disk on each request).
- Dev tooling, built into nothing: [`tools/lanes/`](tools/lanes/) is the shell scripts that run an OpenSpec box as an unattended lane (the lane, its gate, a review, the landing); [`docs/dev/lanes.md`](docs/dev/lanes.md) owns it.
- [`tools/catalogue/`](tools/catalogue/) — dev tool that writes [`data/catalogue.json`](data/catalogue.json) (every toy by toy id and raw variant: name, game, element, category, variant grouping) from a pack through the indexer, and reports its differences from the emulator's own figure table (OpenSpec BA.8). The server builds the file in: it is the list of figures the phone is shown.
- [`tools/emu-harness/`](tools/emu-harness/) — the dev-only test harness's Rust side (OpenSpec AZ; [`docs/dev/emu-harness.md`](docs/dev/emu-harness.md) owns it): the verbs of the [`rpcs3-patches/harness/`](rpcs3-patches/harness/) series (pause, screenshot, savestate, frame-locked pads, and no emulator dialogs), the `emu-harness` CLI and the launch under it (an isolated HOME, a check that the real RPCS3 folders came through unchanged), paused read-only PINE reads, FLIP picture compare (the `nv-flip` crate builds NVlabs' C++) and RON session scripts that place figures with the product's own `LOAD`/`CLEAR`. A workspace member outside `default-members`, Unix only (empty on Windows), linked by nothing that ships.
- Threading: main OS thread owns eframe. Dedicated background thread hosts the tokio multi-thread runtime (Axum + driver worker).
- Driver worker: single tokio task drains `mpsc<DriverJob>`; each load/clear runs inside `spawn_blocking`. Portal state lives in `Arc<Mutex<[SlotState; 8]>>`; changes broadcast through `broadcast::Sender<Event>`.
- Phone is a dumb client. REST for commands (return 202), WS for state: on connect the portal snapshot, its profile, the running game, the TV's settings screen, whether the RPCS3 folder is missing and any crash or recovery still showing, then one event per change (the installed games and whether the folder is missing among them; the phone's REST ask for the games is only what makes the server look). A phone that falls behind the event channel is sent all of that again on the same socket, and the phone reads no state over REST that the socket also carries (a late reply would undo a newer event). The server subscribes a socket to the event channel before it registers the session or reads anything, so a new event kind must stay harmless when the phone gets it twice or after a snapshot that already holds it, and a new kind of standing state goes into `send_room_state` ([`http.rs`](crates/server/src/http.rs)). The TV's crash screen and what phones are told of it change together, through `LauncherStatus::crash` and `end_crash` ([`state.rs`](crates/server/src/state.rs)), and neither replaces a goodbye or a startup error on the TV. Whoever changes what is running (a launch, the crash supervisor's restarts, a quit, the settings screen opening) holds the one `BootSlot` while it does, and SHUT DOWN or the window closing closes it for good and then kills every emulator the launcher started (`end_emulators`, [`state.rs`](crates/server/src/state.rs)). On a Mac a launcher that dies any other way is covered in [`rpcs3-control`](crates/rpcs3-control/src/process_unix.rs): hooks at `exit()` and on a main-thread panic kill the recorded groups, and what a SIGKILL or an abort leaves the next start ends from the record under the runtime root ([`leftover.rs`](crates/rpcs3-control/src/leftover.rs), which signals only a process it can prove this install launched). A launch or a quit, once it has claimed the slot, runs in a task its request awaits and does not own (`outlive_request`, [`http.rs`](crates/server/src/http.rs)): a phone that locks or loses Wi-Fi drops the request, and nothing on the TV or in the slot may go with it. No `await` may sit between the claim and that hand-off. The three slot routes follow the same rule: once the slot is marked LOADING the rest (the reset's fresh copy, the queueing) is handed to `outlive_request` with no `await` between, so a dropped request still queues its job, and a closed queue puts the slot back and tells the phones. A slot route that awaits after its mark does it inside that task.

## Data & paths

- **First-launch config** (PC keyboard, one time; `--reconfigure` edits it, keeping the pairing key, port and 2x setting): RPCS3 executable path (Windows only: a Mac's emulator has one data folder, `~/Library/Application Support/rpcs3`, which setup shows with its games and firmware and doesn't ask for, and which the release loader uses under a real emulator whatever folder an older `config.json` saved), firmware-pack root. Setup names the three network settings the app writes. PS3 firmware is looked for in setup and before every launch a phone asks for, not before the restart after a crash ([`firmware.rs`](crates/server/src/firmware.rs): `vfs.yml` first, then the two files under `dev_flash`); a launch without it is refused with a reason before any emulator starts, a check that can't tell lets it go, and the mock driver skips it. Games auto-detected by scanning RPCS3's library for known serials; missing games don't delete their per-game settings. Which `games.yml` counts is one rule for setup and the phone's picker ([`games_yml_path`](crates/rpcs3-control/src/games_yml.rs)): Windows `config\games.yml`, a root file only while there is none; a Mac the root file, `config/games.yml` only while there is none.
- **The figure list** is [`data/catalogue.json`](data/catalogue.json), embedded in the server. A **firmware pack is optional**: a configured one is walked at start to see which figures it holds a file for, and its paths never leave [`library.rs`](crates/server/src/library.rs)'s `Pack`. A pack file whose id the catalogue lacks isn't listed (the log counts them).
- **Firmware pack** layout: `{Game}/{Element}/[Alternate types/]{Name}.sky`. Top-level `Items`, `Adventure Packs` (per-game subfolders), `Sidekicks` (top-level is a duplicate — ignore it; Giants' internal `Sidekicks` is authoritative). Ignore `desktop.ini`, posters, element-symbol PNGs (the server reads no picture from a pack), readme `.txt` files.
- **Runtime state roots** (resolved once at startup, gated by the `dev-tools` Cargo feature — release builds physically can't pick the dev path):
  - Release: `%APPDATA%\skylander-portal-controller\` — `db.sqlite`, `working/<profile_id>/<figure_id>.sky`, `logs/` (daily rotation, 7-day retention). The log opens before `config.json` is read; a config that can't load, or a cancelled wizard, is logged and shown in a window before the app exits ([`startup.rs`](crates/server/src/startup.rs); never in a dev build or a hidden test run).
  - Dev: `./dev-data/` — same layout, plus `./logs/` next to it. Both are gitignored. Never write runtime state outside these roots.
  - `emulators/` under either holds one record per running emulator (Mac only), removed when it ends.
  - A `scanned/` dir an old `nfc-import` dev build left under the runtime root is ignored: nothing reads or deletes it since AD.
- **`DISC_CACHE_DIR`** (dev, [`.env.dev`](.env.dev.example)) is where the disc reader keeps what it reads off a dump: required, no default, a folder of its own outside every git checkout (it refuses one inside). Never 2.0's extract folder: a dump's cache from another version is deleted and rebuilt.
- **`DATA_ROOT`** is the tracked-asset root (`./data`: `images/`, `figures.json`, `catalogue.json`, `games/`), never the runtime root. Setting it to `./dev-data` breaks image lookup, because the server then looks for `dev-data/images/...`.
- **Known dev RPCS3 install:** `C:\emuluators\rpcs3` (note the typo; it's the real path).
- **Known dev firmware pack:** `C:\Users\chris\workspace\Skylanders Characters Pack for RPCS3`.
- **The RPCS3 folder is never created by the app.** While it is missing (looked for at start, when a phone asks for the games, before a launch or the settings screen and before a restart after a crash; nothing polls) the TV names it, phones are told only that it's missing, a launch is refused and a crashed game is not restarted. Every look that finds the folder there re-reads `games.yml` (a changed list goes to every phone over the socket) and writes the three network keys if the folder had been seen missing ([`rpcs3_folder.rs`](crates/server/src/rpcs3_folder.rs)). A phone asks when its game picker shows, when it reconnects on the picker and from LOOK AGAIN. Demo mode needs no folder.
- **A refusal a phone shows is `{"message": …}`**, a sentence with nothing in front of it on the screen; the phone's own "Couldn't …: " comes only before a reply that has none ([`Refused::toast`](phone/src/api.rs)). The server builds one with [`phone_words`](crates/server/src/phone_words.rs) (`Refusal`, `reply`) or `http::refused`, and a test reads the server's source for a plain-text one. Plain on purpose: a busy slot's `429` (the phone reads the number and shows nothing), the STATS read's, the pictures' and the manifest's, and an unreadable body. The 409 naming the game already starting is JSON the phone reads and not a sentence. Never a path or a file name in a sentence; those go to the log.
- **Phone never sees file paths or filenames** — only stable figure IDs.

## Profiles & PINs

- Up to 4 profiles. Each has a 4-digit PIN (anti-sibling, not real security). PINs stored in SQLite.
- Three wrong PINs in a row lock that profile for 5 s ([`profiles.rs`](crates/server/src/profiles.rs)). The reply that locks it, and any PIN during it, is a `403` `{"message", "retry_after_secs"}` ([`phone_words::locked_out`](crates/server/src/phone_words.rs)); the phone knows a lockout by the seconds field, never by the words, and counts that number down with the keypad off ([`api.rs`](phone/src/api.rs)). A wrong PIN is a `403` `{"message"}` without that field ([`phone_words::wrong_pin`](crates/server/src/phone_words.rs)). The phone shows either sentence as it is, with "Unlock failed: " only before a reply that has none. A profile that is gone (another phone deleted it) is a `404` saying so, ahead of the lockout, and counts no wrong PIN. On a `404` from any of those routes (unlock, delete, PIN reset, Kaos) the phone takes the profile off its picker and manage list; nothing on the socket says a profile was deleted (OpenSpec AX.180).
- Per profile: working copies of `.sky` files (copy-on-first-use from fresh pack), last portal layout.
- Profile picker is the first screen after connect ("welcome, portal master"). Game picker comes after unlock.
- Guest mode = post-MVP.
- Imaginators creation crystals: per-profile, never auto-reset without confirmation.

## Portal behavior

- Portal is an 8-slot screen regardless of game (game will complain if overloaded — we don't pre-validate).
- Portal view is a "drawer" separate from the browse/collection view. Tap figure → Add button. Tap slot's figure → Remove button. No drag-drop.
- On session unlock: prompt "resume last setup?" then auto-drive the GUI.
- Working copy auto-loads when a figure is picked. On first-ever use it comes from the pack when a configured one holds the figure, else it is made new (`blank_figure`) for a kind some game has been seen to take, else the phone is told why not ([`working_copies.rs`](crates/server/src/working_copies.rs)). **No kind has been measured yet** (OpenSpec BA.4, BA.12), so under a real emulator only pack figures and ones already played can be placed; the mock driver makes every kind. The driver is only ever handed a working copy (a session with no profile unlocked has its own, `working/_locked/`), never a pack file. What the mock driver makes goes in `working/_demo/<holder>/`, which a real emulator is never given, and every reader of a figure's file asks `copy_path` where it is. Reset-to-fresh is an explicit user action and follows the same order.
- Figure file shared across games (one working copy per profile+figure).

## Concurrency & takeover

- **Up to 2 concurrent phone sessions** (matches co-op player count). Each unlocks its own profile with its own PIN; unlocks do not propagate between phones.
- Portal is shared free-for-all — either phone can touch any slot. The single driver worker serialises operations naturally; no per-slot arbitration.
- 3rd connection evicts the **oldest** session (FIFO) — evicted phone sees the Kaos "taken over" screen with a "kick back" button.
- 1-minute cooldown applies only to forced eviction (anti-ping-pong). Joining into a free slot has no cooldown.
- Evicted session's kick-back inherits game/portal state but the profile re-locks; PIN re-entry required.
- The server pings every socket each `PING_INTERVAL` (10 s) and after `MAX_UNANSWERED_PINGS` (3) with nothing back treats it as closed ([`http.rs`](crates/server/src/http.rs), 30 to 40 s of silence): a seat with a profile becomes a ghost, one without is freed. So a phone that dies quietly, if it is the one a 3rd connection evicts, goes as a ghost (its figures cleared) and not as a live phone. A browser answers a protocol ping itself; a ping is not an event.
- A phone that reconnects takes back its own session (no PIN, no eviction, no cooldown) by its pairing cookie, even when the server hasn't noticed its old socket is gone. A socket still listening on that session (a second tab of the same browser, a copied cookie) gets the takeover screen and stays closed. `?reclaim=<profile_id>` never takes a live session, because profile ids are public: it adopts a ghost on that profile, unlocked and with no PIN, for ANY paired phone that has no seat of its own (the page sends the profile last unlocked on it), and the phone that left then can't have that seat back (OpenSpec BC.50).
- Any connected phone can display the join QR in-app ("show join code") so existing players can hand it to a new joiner.
- Portal view shows an **ownership indicator** per occupied slot (profile colour/initial) so players can tell whose figure is whose. Ownership = the profile that placed the figure into that slot.
- Post-disconnect figure-cleanup semantics (2-player case) are deliberately deferred — revisit alongside the reconnect-overlay phase.

## Security

- Trusted LAN only, HTTP.
- **A phone is paired by a cookie** (OpenSpec BC, [`pairing.rs`](crates/server/src/pairing.rs)): a `GET` of the join address with the key in `k` sets it (a device id and its MAC, `HttpOnly`, `SameSite=Lax`). One layer over the whole router (`gate`, [`http.rs`](crates/server/src/http.rs)) refuses an unpaired caller on every `/api/` route but `/api/version` and on `/ws`, so a route added later is behind it (a test walks the router). The one refusal that isn't a `401` is the socket of the portal's own page: it is opened and closed at once with `4401` (no message, no seat, no event), because a page can't see why an upgrade was refused and the v1.11.0 page re-checks the server only when a socket opens. The same layer refuses a changing request or a socket upgrade whose `Origin` isn't its `Host`, which holds only while no `GET` changes anything (a test lists them; `/api/games` makes the server look for the RPCS3 folder again, as every start does, and nothing more). The code is given out only to a paired phone: the invite picture, and the manifest for the token a paired page carries. A release build's log holds the join address without it (`for_the_log`, [`mdns.rs`](crates/server/src/mdns.rs)); a dev build logs it whole, which the e2e harness pairs from. Nothing is signed. The phone holds no key: `paired: false` from the version route or a `401` from any request (the layer's alone, so a wrong PIN is `403`) shows the pairing screen, and a key an older version stored is removed and traded for the cookie once ([`pairing.rs`](phone/src/pairing.rs), whose rules are plain functions; every request goes through `fetch_status` in [`api.rs`](phone/src/api.rs)).
- Strict input validation. No filesystem paths ever leave the server. Canonical figure names only (no user-entered names).
- **No string from the wire is joined to a path.** A working copy's folder is a [`Holder`](crates/server/src/holder.rs), whose only string is a parsed `ProfileId` (the ULID the server mints), and [`working_copies`](crates/server/src/working_copies.rs) takes nothing else; figure ids and serials from a request are only looked up. The routes that name a profile and touch its files (STATS, its edit, RESET) act for the calling session's own unlocked profile ([`own_profile`](crates/server/src/http.rs)). Which session is calling is the seat of the cookie's device (a ghost's included, so a phone whose socket just dropped still acts for its own profile) and nothing the request says; a paired caller with no seat has no profile. A new route that reaches the disk gets a row in [`path_rule_tests.rs`](crates/server/src/path_rule_tests.rs).
- **An error's text never reaches a phone.** [`phone_words::say`](crates/server/src/phone_words.rs) is the one way from an error to what a phone reads: the log gets it whole, the phone a sentence built from names and slot numbers. Every `Event::Error` is built in that file (a test reads the source for it) and a new route's internal failure answers through `phone_words::reply`.

## Aesthetic

- Match Skylanders game UI: starfield blue backgrounds, circular gold-bezeled figure portraits, bold white titles with gold outline, cartoony feel. Reference: `docs/aesthetic/ui_style_example.png`.
- Implement via CSS (wiki asset resolution isn't enough for high-res phones).
- Phone UI is theme-able (prepping for the Kaos "mind magic" takeover skin — dark purple/pink).
- **Launcher badge is 3D** (PLAN 10.7). The QR card / back-face title cards / orbiting player pips all share one GL pipeline (`crates/server/src/badge.rs::BadgeRig`): cylinder coin geometry (front fan + back fan + side wall + flatter elliptical torus), Lambert diffuse + Blinn-Phong specular, multi-turn intro spin via `LaunchPhase::badge_rotation_y`, 360° flip-on-state-change for back-face text swaps. Each unique front-face texture (QR raster, per-`BackFace` text, per-profile pip face) is rasterised once via `badge_text` (TitanOne via `ab_glyph`, faux-emboss in 3 glyph passes) and cached as a GL texture. Surfaces other than Main (Crashed / Farewell / ServerError) route through `paint_centered_3d_back_card` so the visual language is consistent across screens. The legacy 2D `paint_titled_card` / `paint_bezel` family is gone.
- **Mocks live in `docs/aesthetic/mocks/`** as standalone HTML files — open directly or via a local server. `docs/aesthetic/mocks/index.html` lists every mock grouped by flow.
- **Review mocks on a real iPhone, not just desktop preview.** Safe-area insets, Dynamic Island collisions, mobile Safari viewport behavior (address-bar hiding, pinch-zoom, orientation lock) all differ from desktop devtools. Serve with `python3 -m http.server 8089` from `docs/aesthetic/mocks/` and open `http://<mac-en0-ip>:8089/` on the iPhone (`ipconfig getifaddr en0` to find the IP). Requires the iPhone and Mac to share a network — Mac-as-hotspot (Internet Sharing) works; iPhone-as-hotspot blocks incoming connections to the Mac.
- **Safe-area pattern for top-of-screen padding:** `max(Npx, calc(env(safe-area-inset-top) + 12px))` where N is the desktop-preview value. Preserves desktop look; adapts on devices with a notch/island. Same pattern applies to L/R when content hugs screen edges.
- **Claude-driven iOS repro ([`ios-inspect`](https://github.com/chotchki/ios-inspect)).** Mac-only CLI that drives the iOS Simulator + Safari via `xcrun simctl` and the WebKit Web Inspector protocol (through `ios-webkit-debug-proxy`). Use it for **layout/CSS probes** — `safe-area-inset-*` values, computed styles on specific selectors, DOM-subtree dumps, web-content-only screenshots. Use the chromedriver e2e harness for **functional regressions** that don't depend on iOS-specific rendering. One-shot bringup from the repo root: `cargo install --git https://github.com/chotchki/ios-inspect --tag v0.0.1 && (cd phone && trunk serve --address 0.0.0.0 --port 8090 &) && ios-inspect boot && ios-inspect open http://$(ipconfig getifaddr en0):8090/`. Then iterate with `ios-inspect eval '<js>'`, `ios-inspect computed-style <selector> --filter …`, `ios-inspect screenshot --web-only -o /tmp/x.png`. Proxy lifecycle is self-healing — no manual restart mid-session. **Sim fidelity gap to remember**: non-standalone sim Safari reports `safe-area-inset-bottom = 0` (vs ~34px on real Dynamic Island hardware); bugs that depend on the bottom inset need PWA-standalone mode (Add-to-Home-Screen in the sim) or a real-device fallback. See the [`ios-inspect` repo](https://github.com/chotchki/ios-inspect) README for full usage + limitations.

### CSS escape-hatch policy (PLAN 9.5)

The phone is on Tailwind v4 (PLAN 9.x). When adding or editing styles, default to inline utilities; reach for an `@apply` rule only when readability suffers; reach for raw CSS only for things Tailwind can't shorten. Three tiers:

- **Inline utilities (default).** Layout (`flex`, `grid`, `absolute`), spacing (`p-4`, `gap-3`), typography (`font-display`, `text-body-italic`), colour (`text-gold-bright`, `bg-sf-1`), single-layer effects (`rounded-xl`, `shadow-sm`). Put them on the element in the Leptos `view! {}` macro. This is the home of 95%+ of styling.

- **`@apply` in a per-component CSS file.** Reach for this when an inline class string would exceed roughly **12 utility classes on a single element**, when the same cluster repeats across siblings (an action button group, a row of swatches), or when the element uses pseudo-element trickery (`::before` / `::after`) that needs to share styling vocabulary with the parent's utilities. Files live at `phone/styles/components/<component>.css`, are imported from `phone/styles/input.css`, and are wrapped in `@layer components { … }` so they slot beneath utility specificity.

- **Raw CSS (rare).** Reserve for things Tailwind genuinely can't help with: `@keyframes` (named animations), `@font-face` (font loading), multi-layer pseudo-element decoration with stacked-gradient `background-image`, `:has()` selectors driving cross-component layout, masked SVG silhouettes (`-webkit-mask: url(…)`), `mix-blend-mode` overlays, complex shadow stacks beyond what `shadow-[…]` arbitrary values reasonably express. Co-locate raw CSS with the component that uses it (next to its `@apply` block in the same file), not in a global stylesheet.

The migration's reference exemplars: `gold_bezel.css` (mixes all three tiers — `@apply` for layout primitives, raw `box-shadow` stacks + radial gradients), `kaos_overlay.css` (raw-heavy: six stacked layers, seven keyframes, masked SVG sigil), `framed_panel.css` (a clean two-rule file with one `::before` decoration). When in doubt, look at how a similar component handled it.

Hidden costs to keep in mind: every `@apply` in a component file means class names that don't appear inline on the element, which makes the element harder to grep for visually. Prefer `@apply` only when the readability gain on the markup side outweighs that. The 12-class rule of thumb is just a heuristic — a 6-class string with three repetitions across siblings is more @apply-worthy than an unrepeated 14-class one-off.

## Kaos feature (LAST — post-MVP)

- Wall-clock timer: 20-min warmup, then random within every hour window.
- Text-only overlay (Kaos catchphrases from wiki — text avoids copyright issues).
- 1-for-1 swap of a portal figure with a randomly-chosen compatible figure from the owned collection.
- Compatibility rule (heuristic, can enhance later): figure works in its game of origin and all later games, with known exceptions (vehicles only in SuperChargers, etc.).
- Reposes: collapsed in browse view with a "N variants" badge. Cycle button on card for variant swap.

## Testing

- (1) Unit tests for pure logic (figure indexer, protocol, state machine).
- (2) Integration tests for DB + filesystem.
- **A test's runtime folder** is never the user's: a server unit test that sets none gets one under the system temp folder in every feature set ([`paths.rs`](crates/server/src/paths.rs)), while a test under `tests/` or a started binary links the library without `cfg(test)`, so it hands the folder in or builds only with `dev-tools`.
- (3) E2E: pure-Rust WebDriver drives a headless browser against the phone SPA; test harness reads the QR URL from the log file by pattern. Run locally, not in CI.
  - **The launcher under test is hidden.** `TestServer::spawn` sets `SKYLANDER_TEST_HIDDEN=1` (honoured only in `test-hooks` builds, `crates/server/src/test_hidden.rs`): a small, unfocused, see-through window that takes no mouse or keyboard, so the suite runs while someone is using the Mac. Without it every test opens the launcher fullscreen and focused. The demo recorder is the one caller that keeps it visible.
  - **Run it one test at a time:** `-- --ignored --test-threads=1`. Six servers and six Chromes starting together miss the page's ten-second wait.
  - **A run leaves no macOS crash report** (OpenSpec AX.146): a test that would kill a launcher or a stand-in by a core-dumping signal ends it by `_exit` ([`README`](crates/e2e-tests/README.md)). The server it runs is on the LAN address, so a Wi-Fi drop fails it too.
- **The game-magic guard** ([`no_game_bytes.rs`](crates/disc-reader/tests/no_game_bytes.rs)) runs in `cargo test --workspace`, so the pre-push hook runs it: it fails on a game file's magic (or a gzip/zstd of one, a PPC64 EBOOT, bare MP3 frames, a story save's shape) in git's index or in unpushed history.
  When it fires, take the file out (and rewrite the unpushed commit that carried it). Never add an exception without chotchki.
- **The emulator harness** ([`docs/dev/emu-harness.md`](docs/dev/emu-harness.md)): its fakes run in `cargo test --workspace`, no RPCS3 needed.
  Its `#[ignore]`d live tests ([`live.rs`](tools/emu-harness/tests/live.rs), OpenSpec AZ.8) boot Giants on the Mac's harness build, hidden, one emulator at a time; the first with a figure is AZ.9, NOT written yet.
- CI deferred until the app works.
- **Every change ships with a test — including the C++ emulator patches
  (`rpcs3-patches/`), tested from Rust.** Two layers, so each side of the IPC
  contract is pinned:
  - **Controller side / wire contract (runs in CI):** `crates/rpcs3-control/src/ipc/proto.rs`
    unit-tests the codec, and `tests/ipc_loopback.rs` runs the real
    `IpcPortalDriver` against an in-process fake AF_UNIX server that answers every
    verb the driver sends (P1-P11), refusals included, as the patches do — no RPCS3
    needed (Win+mac CI).
  - **Emulator side (HTPC, `#[ignore]`d):** `tests/live_ipc.rs` (attach to a
    running instance) and `tests/live_launch.rs` (the 16.6.1 `launch_no_gui` +
    IPC-readiness + window-handle path), with `tests/live_state_boot.rs` (`STATE`
    polled through a boot), drive the **real patched binary** — proving
    the C++ listener comes up, `g_skyportal` actually loads/clears, the STATE/
    heartbeat frame counter advances, the window handle is published, and a no-GUI
    boot reaches a playable state. This is how we test the C++ without C++ test
    infra: Rust e2e tests against the running emulator (mirror the `live*.rs` UIA
    suites). The two that launch it self-manage the RPCS3 lifecycle / clean up the socket + lockfile. If a patch (P1/P2) changes wire behaviour, update the fake
    server in `ipc_loopback.rs` to match — the loopback doubles as the executable
    spec the live binary must satisfy.

## Dev mode (`dev-tools` feature flag)

- Logs to `./logs/`, verbose level.
- Skip first-launch config by reading paths from a `.env.dev`.
- E2E harness can inject a profile and bypass PINs.
- Release builds physically cannot take these shortcuts.
- The emulator harness reads `HARNESS_EXE`, `HARNESS_HOME` and `HARNESS_OUT_DIR` from the environment or the worktree's `.env.dev`, its live tests `HARNESS_TITLE` too; nothing reads `HARNESS_SAVESTATE` and `HARNESS_FIGURE` yet ([`.env.dev.example`](.env.dev.example) says what each points at).

## macOS support

- **Production target on both Windows and macOS.** Both drive a real
  patched RPCS3 over the cross-platform AF_UNIX **IPC** path
  (`IpcPortalDriver`); UIA is the Windows-only fallback for a *stock*
  RPCS3. The Phase-16 IPC pivot removed the Windows lock-in, so the
  same control path works on macOS — `UnixRpcsProcess` is wired in
  (PLAN 16.11) and `SKYLANDER_PORTAL_DRIVER=ipc` spawns/drives the
  patched Mac binary (build: `.ci-local/build-mac.sh`; run:
  `docs/dev/macos-rpcs3-build.md`). There is **no AXUIElement-based
  driver** — that's an explicit non-goal; IPC supersedes it.
  macOS status (Phase U, shipped v1.9.19+): (1) the **shipped Mac
  release BUNDLES the patched RPCS3** (nested in the signed `.app`,
  pulled from `rpcs3-patched-macos-arm64`) and **defaults to IPC** — the
  wizard persists `Ipc`, so a fresh install drives the real emulator
  (v1.9.19 to v1.10.0 only beside the right Homebrew packages: OpenSpec
  AY.99, and AY.100 for the Vulkan driver. Both are mended, and the published
  `717274790b` emulator was checked and booted without Homebrew, AY.101; no
  release carries it until the next `v*` tag).
  Demo mode (in-memory portal: demo, family-member play, iOS-Sim e2e, no
  firmware) is the wizard's demo page, saved as `demo_chosen` in
  `config.json` so it outranks the bundled emulator until setup is run
  again, or `SKYLANDER_PORTAL_DRIVER=mock` for one launch. Demo writes
  nothing into RPCS3's folder. **Dev `cargo run` mirrors prod** — the compile-time default
  is IPC on both shipping targets (Win + macOS); only Linux/non-target
  builds default to Mock (`config.rs` cfg-gate). `.env.dev` sets `=ipc`,
  `.env.dev.mock` sets `=mock` for a no-emulator demo. (2) **window
  coordination on macOS is surface-embed** (P8 /
  `crates/server/src/compositor.rs` — the game's `CALayer` is hosted
  INSIDE the launcher window via `CALayerHost`, one window, egui frames a
  rect around it), NOT the Win32 `SetWindowPos` sibling-window path. Mac
  users get the same SPA + launcher surface, now driving a real game.
- Dev: `cargo run -p skylander-server` boots cleanly with
  `SKYLANDER_PORTAL_DRIVER=mock` + a sentinel `RPCS3_EXE` path. The QR
  URL uses Bonjour (`<LocalHostName>.local`, read via `scutil --get
  LocalHostName`) so PWA bookmarks survive DHCP changes the same way
  they do on Windows.
- Full dev bringup steps + expected log lines:
  `docs/dev/macos-bringup.md`.
- iOS Simulator iteration: the [`ios-inspect` repo](https://github.com/chotchki/ios-inspect). The CLI
  drives `xcrun simctl` + `ios-webkit-debug-proxy` for layout/CSS
  probes against booted simulators; multi-device (iPad + iPhone)
  in parallel is supported (PLAN 10.2 — `ios-inspect boot
  --device <udid>` per simulator, then `--device` on every
  read/eval/screenshot).
- Release artifact: a **signed + notarized + stapled `.dmg`** (a nested
  `.app` bundling the patched RPCS3), attached to GitHub Releases
  alongside the Windows zip (PLAN 10.9.2/.4 — Apple Developer ID import +
  `xcrun notarytool` + `stapler`, live as of **v1.9.19**). Gatekeeper
  opens it on a normal double-click; no right-click + Open dance.

## Error handling

- GUI-drive failure: silent retry up to N times, then error toast on phone. Start simple, iterate.

## Distribution

- GitHub Releases: the Windows zip and MSI, the signed macOS dmg and a tarball with no
  emulator. winget's newest was 1.9.21 on 2026-12-24 (the automatic submission has been
  off since 2026-06-26, [`release.yml`](.github/workflows/release.yml)). Do **not** bundle
  `.sky` files or game/firmware content (no piracy).
- **Users supply their own** PS3 firmware + game backups, via their **existing RPCS3
  install** (the v1 model, below).
- **RPCS3 is vendored + patched (Phase 16).** `vendor/rpcs3` is a git submodule pinned
  to a pristine upstream commit; the IPC patches — **P1** (AF_UNIX portal control on the
  emulated Skylander device) and **P2** (borderless, no-focus-steal game window +
  native-handle publishing) — live in `rpcs3-patches/` (apply via
  `rpcs3-patches/apply.sh`; README has the pin + rebase procedure). This makes the repo
  **GPL-2.0-only** (RPCS3 is GPLv2; the patches are a derivative).
- **v1 distribution model (decided 2026-05-30 — PLAN 16.9.0b).** The IPC control path
  needs *our patched* RPCS3 (stock RPCS3 has no IPC listener), which users can't supply
  themselves, so the Windows release **bundles the patched RPCS3 build** next to the app
  at `<app>/rpcs3/rpcs3.exe` (legal under GPL — source is public; the binary comes from
  the gated `rpcs3-patched.yml` Windows build). For **firmware + games**, the user still
  **points the first-launch wizard at their existing RPCS3 install** (Windows; a Mac has
  the one folder and is asked nothing); that becomes
  `config_dir` (RPCS3's data/config root — installed firmware + `config/games.yml`),
  decoupled from the bundled control binary (the `config_dir` decoupling, 16.9.0). So v1
  ships no firmware/games, and the one RPCS3 config it writes is three `Net` keys (`DNS address:
  8.8.8.8`, `Internet enabled: Connected`, `PSN status: Disconnected`) set in
  the user's own global config at every start under a real-emulator driver (and again when a missing folder comes back): `<config_dir>/config/config.yml`
  on Windows (the root `<config_dir>/config.yml` only while no `config/` one exists, which the emulator
  then moves in), `<config_dir>/config.yml` on the Mac
  ([`rpcs3_config.rs`](crates/server/src/rpcs3_config.rs); the file is created if absent but never the folder, never undone, and a game's
  own `custom_configs/config_<SERIAL>.yml` beside that file overrides it), and
  nothing else unless the recorder's `SKYLANDER_BOOT_SAVESTATE` knob is set, which swaps save-state
  settings in for one boot and restores them (the rest of 16.9.1/.2 stays deferred). **macOS now ships
  the same way** (Phase U, v1.9.19+): the signed/notarized `.dmg` bundles the patched RPCS3
  (nested in the `.app`) and defaults to IPC; firmware + games still come from the user's own
  RPCS3 install. The mock driver stays as the `SKYLANDER_PORTAL_DRIVER=mock` demo-mode override.
- Steam Big Picture shell behavior is a compatibility-pass concern, not a day-1 constraint.

## Git workflow (pre-1.0)

- **Commit + push directly to `main`.** This is a solo project with no external developer coordination; GitHub PRs are pure friction at this stage. Skip them.
- **Pre-push hook** (PLAN 10.5.5) at `.githooks/pre-push` runs `cargo fmt --check` + `cargo check --workspace` + `cargo clippy --workspace --all-targets -- -D warnings` + `cargo check` and clippy on the release feature set (the wizard and release loader compile nowhere else before a tag) + `cargo test --workspace` + `cargo test` in `phone/` — the full CI lint+test lane mirrored locally (clippy added 2026-06-11 after a clippy-only example regression slipped to CI *after* a release tag was already cut; the phone's unit tests added 2026-12-23, outside the workspace and until then run by nothing). Activate with `git config core.hooksPath .githooks`; bypass with `git push --no-verify` for WIP branches.
- **CI lanes** documented in `docs/dev/ci.md`. The iOS-Simulator e2e lane is label-gated to `run-ios-sim` on PRs (and runnable via manual `workflow_dispatch`) — running it on every PR would dominate the macOS-minutes budget.
- Reserve PR ceremony for post-1.0 or for cases where a human reviewer genuinely adds value (e.g. first-time CI-bring-up or a dangerous rewrite where the diff view is the point).
- Concurrent subagents modifying overlapping files → spawn with `isolation: "worktree"` so they don't entangle WIP; merge their branches into `main` locally when done.
- **Lanes** ([`docs/dev/lanes.md`](docs/dev/lanes.md)): a box that can run unattended goes to a headless run in a persistent worktree under `~/workspace/guac-lanes/`, driven by [`tools/lanes/drive.sh`](tools/lanes/drive.sh): the lane, a scripted gate (fmt, clippy, clippy again for the Windows build as a type-check from the Mac, the workspace tests, the hidden e2e), a review by risk, then a fast-forward of `main` pushed through the hook. Sonnet implements, Opus reviews and the session only writes the prompt and reads the reports. A lane never pushes; only the landing script does, and never a tag.

## RPCS3 window/menu gotchas (UIA fallback — see `docs/research/game-launch-window-mgmt.md`)

> These apply to the **legacy UIA driver** (`SKYLANDER_PORTAL_DRIVER=uia`, stock RPCS3).
> The production IPC path (Phase 16, patched RPCS3) has **no Skylanders Manager dialog and
> no menu nav** — it drives `g_skyportal` directly over AF_UNIX and reads liveness from the
> `STATE`/heartbeat, so most of these don't apply there. Kept because UIA is the fallback.

- While a game runs, RPCS3 has **multiple top-level Qt windows that all share the same generic class** `Qt6110QWindowIcon` — main (title prefix `"RPCS3 "`), game viewport (title prefix `"FPS:"`), and the Skylanders Manager dialog (title `"Skylanders Manager"`) are only distinguishable by **title**, never by classname. Anything that grabs windows by class will mis-match. Older RPCS3 builds had distinct classes (`main_window`, `skylander_dialog`); current Qt 6.11 unified them.
- **UIA pattern menu nav works on current Qt 6 RPCS3** (verified 2026-05-03 against `0.0.40-19296` via `tools/uia-probe`). Every `MenuItem` advertises `Invoke`, `ExpandCollapse`, `LegacyIAccessible`, and `Value`. The Manage → Portals and Gates → Skylanders Portal chain reduces to three pattern calls — no keystroke synthesis, no focus dependency, no Steam Overlay competition. Submenus populate lazily on `ExpandCollapse.expand()`, so re-walk the tree (or wait ~100ms) before searching for child items. Older notes claimed Qt 6 didn't honour these patterns — that was true at the time, but no longer.
- **Dialog opens once per RPCS3 session** — `open_dialog` navigates the menu on first call, then keeps the Skylanders Manager off-screen for the rest of the session. Subsequent calls short-circuit. If RPCS3 restarts, first `open_dialog` re-does the nav (brief once-per-session flicker during boot).
- **Modal vs non-modal Qt action invokes.** `UIInvokePattern.invoke()` on a menu item that triggers a *non-modal* dialog (like Skylanders Manager) returns immediately. On an item that triggers a *modal* (like File → Boot Game's QFileDialog), the call **blocks until the modal closes** — Qt's `exec()` event loop runs synchronously. Don't drive modal-popping menu items from the main thread without a worker.
- **Focus thieves are no longer a problem for menu nav** (UIA patterns don't need focus). Still relevant for any remaining keystroke-driven path: the game viewport, RPCS3's **update-check popup** at boot — tell users to disable Settings → Advanced → "Automatically check for updates at startup".
- `RPCS3.buf` singleton lockfile next to `rpcs3.exe` survives forced kill → next launch fails. `RpcsProcess::shutdown_graceful` deletes it after the `Forced` path. Spawned processes are also wrapped in a Win32 Job Object with `KILL_ON_JOB_CLOSE` so RPCS3's re-exec shims and worker children don't leak across test runs.
- **Booting a game programmatically:** pass the game's `EBOOT.BIN` to `rpcs3.exe` as the first CLI argument (`UiaRpcsProcess::launch_with_eboot`). Direct-boot used to break menu-bar nav via synthesised keystrokes — that caveat was keystroke-specific and no longer applies now that the menu nav is pattern-driven. The serial → game directory map lives in `<rpcs3>/config/games.yml` (flat YAML); EBOOT.BIN is at `<game_dir>/PS3_GAME/USRDIR/EBOOT.BIN`. The library-view + select+Enter approach is retired (PLAN 10.8.4) — fragile under load and didn't survive cell-vs-row selection ambiguity.
- **Session isolation:** all UIA + SendInput automation is session-bound. Tests that exercise the real driver must run on the user's interactive desktop — SSH connects in session 0 and cannot see/touch windows in session 2+ at all. `RpcsProcess` launches, `EnumWindows`, UIA tree walk all return empty under SSH. Run RPCS3-live tests on the physical machine.

## Naming gotchas

- Spec originally said "RPS3" — it's **RPCS3**.
- Firmware file extension is `.sky`, not `.dump`.

## See also

- `SPEC.md` — authoritative long-form spec + full Q&A history with decision rationale.
- `openspec/` — execution: `changes/<id>-<slug>/` per phase, [`backlog.md`](openspec/backlog.md) for unphased work, [`config.yaml`](openspec/config.yaml) for the conventions.
- [`PLAN_ARCHIVE.md`](PLAN_ARCHIVE.md) — the frozen pre-OpenSpec plan (phases closed before the 2026-12-22 move).
- `docs/aesthetic/` — UI reference images.
