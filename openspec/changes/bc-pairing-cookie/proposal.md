# Proposal

## Why

BC changes how a phone proves it has been paired with the launcher. Nothing goes into the emulator or comes out of it differently, and nothing the game does moves.

chotchki, 2026-12-24: "I would like to revisit the qr code with embedded encryption key. Its been a constant PITA of the backend/frontend not staying in sync." Request signing drifts by construction and protects little. From a read of both sides that day (nothing run), it drifts because of:

- **Two hand-written copies of the signed string.** The server's check ([`http.rs`](../../../crates/server/src/http.rs)) and the phone's signer ([`api.rs`](../../../phone/src/api.rs)) each build `timestamp.method.path.length.body` and have to agree to the byte. They have already disagreed once: the phone signed the path with its query, the server hashed the path alone, and every HOLD TO SWITCH GAMES answered `bad signature` (PLAN 4.15.9's follow-up, 2026-04-24).
- **Four ways the key reaches the phone.** A `?k=` query, an older `#k=` fragment, the browser's local storage and the server rewriting the home-screen manifest's start address, the last one added 2026-04-24 because iOS drops the query and the fragment when a page is pinned.
- **A clock check.** A signed request is refused when the phone's clock and the HTPC's are more than 30 s apart.
- **A path only a release build takes.** A dev build accepts an unsigned request and the e2e harness sends its own unsigned, so the check a real phone meets is run by a release build on the HTPC and by little else.

What the signature protects today is small. The key is handed in plain text to any device that asks for the home-screen manifest (its start address carries it) or for the in-app invite picture (a QR of the join address), neither of which a browser can sign for. The live socket carries no key at all. One route that reads a profile's figure data checks no signature. And a paired phone states which session it is in a header the server believes, a small counting number, so it can act as the other player (BA.40, found 2026-12-24).

The trust model doesn't change: a home LAN over plain HTTP, where "has seen the code on the TV" is the whole credential and the PINs are anti-sibling. A local server can't be given a certificate a phone trusts without a service of our own to issue one per install (the Plex model), which this project won't run.

## What Changes

- **BREAKING (phone and server wire, shipped together): request signing goes.** The server sets a pairing cookie when a browser opens the join address with the right code, and the browser sends that cookie by itself on every request, picture and socket connect. The phone holds no key and signs nothing, so its clock stops mattering.
- **Everything but the page itself needs the cookie**: every data and command route and the live socket. An unpaired device is told it is unpaired and shown the pairing screen.
- **The pairing code stops leaking.** The manifest carries it only for a paired phone, and the invite picture is served only to one.
- **The server works out who is calling from the cookie.** The session header and the reconnect token go. A phone can't name another phone's session, which closes BA.40 here.
- **A page from another site can't ride a paired phone's cookie**: the cookie isn't sent across sites, and a command or socket connect whose origin isn't the server it reached is refused.
- **One path in every build.** A dev build refuses what a release build refuses, and the e2e harness pairs the way a phone does.
- **Phones paired today keep working without a scan.** A home-screen app's start address already carries the code. A browser tab's stored key is traded for the cookie on its first load of the new page.
- **The QR, the join address and the saved key don't change.**

## Capabilities

### New Capabilities

- `phone-pairing`: how a phone becomes paired with the launcher, what an unpaired device is refused, how the server knows which phone is calling and what a page from another site can't do with a paired phone.

### Modified Capabilities

None. `openspec/specs/` is empty on main.

## Impact

- **Code:** the routes, the signature check and the session lookup in [`http.rs`](../../../crates/server/src/http.rs) and its rule table [`path_rule_tests.rs`](../../../crates/server/src/path_rule_tests.rs); the page and manifest serving in [`embedded_assets.rs`](../../../crates/server/src/embedded_assets.rs); the phone's requests, boot and socket in [`api.rs`](../../../phone/src/api.rs), [`lib.rs`](../../../phone/src/lib.rs) and [`ws.rs`](../../../phone/src/ws.rs); the page's manifest link in [the phone's page](../../../phone/index.html); the harness in [the e2e crate](../../../crates/e2e-tests/src/lib.rs), which names a session by header in 54 places.
- **Dependencies:** none added. The phone drops its `hmac` and `sha2` use.
- **Owning docs:** [CLAUDE.md](../../../CLAUDE.md) "Security" and "Concurrency & takeover" own the pairing and session rules; [SPEC.md](../../../SPEC.md) question 51 is where signing was decided; [`docs/setup.md`](../../../docs/setup.md), [the Mac bring-up](../../../docs/dev/macos-bringup.md) and [the e2e README](../../../crates/e2e-tests/README.md) describe the key to a user or a developer.
- **Release reach:** ships in the next `v*` tag after it lands (the Windows zip and MSI, the macOS dmg and tarball). The page is built into the server, so the two change together. The one thing a user can meet is the pairing screen on a phone whose browser data was cleared, as today.
- **The disc:** none read.
- **Stands on:** the server lanes in flight on 2026-12-24 landing first (BB.51 and BA.20's merge both change the routes file). Its last box before a tag needs chotchki's hands on a real iPhone.
- **Supersedes:** BA.40 in [BA's task list](../ba-figures-without-dumps/tasks.md), and the session-token lane briefed for it, which was not started.
