# Design

## Context

What the code does today, read 2026-12-24 (the proposal's Why has what drifts):

- **The key** is 32 random bytes saved in the install's config and kept by `--reconfigure`. The TV's QR is `http://<host>.local:<port>/?k=<hex>`, with the raw IP when the host name can't be read ([`main.rs`](../../../crates/server/src/main.rs)).
- **The phone** reads the key from the query, the fragment or local storage at boot, keeps it in local storage and signs each changing request with a timestamp ([`api.rs`](../../../phone/src/api.rs)).
- **The server** checks the signature in an extractor five handlers take by name; the rest of its 31 uses are tests and helpers ([`http.rs`](../../../crates/server/src/http.rs)). A dev build lets a request with no signature headers through. Reads, pictures and the socket check nothing.
- **Who is calling** is an `X-Session-Id` header holding the counting number the socket's `Welcome` gave the phone. A reconnect takes its seat back with a secret token from the same `Welcome`, sent as a socket query.
- **A home-screen app** on iOS doesn't share a browser tab's storage, and a scan opens Safari, never the app. So the server rewrites the manifest's start address to carry the key, for anyone who asks.
- **The page** is built into the server and served by one fallback handler ([`embedded_assets.rs`](../../../crates/server/src/embedded_assets.rs)). There is no service worker.

A cookie fits what a browser already does on plain HTTP: it is sent on every same-site request, picture and socket connect without the page's help, and a page can be kept from reading it.

## Goals / Non-Goals

**Goals:**

- Nothing on the phone that has to match the server byte for byte.
- One check, in one place, that a new route gets without asking for it.
- The same check in a dev build, a test build and a release.
- No phone paired today has to scan again.

**Non-Goals:**

- Defending against a device that can read or change the LAN's traffic. Plain HTTP can't, and signing didn't: the key crossed the wire in the join address and in the manifest.
- TLS. A certificate a phone trusts needs a public name and a service that issues one per install. An install whose owner has a domain of their own could be handed a certificate by hand; that is a separate idea for the backlog.
- A list of paired phones, or a way to unpair one. Nothing in the product would use it.
- Changing what a ghost seat is or how `?reclaim=<profile_id>` adopts one.

## Decisions

1. **The server sets a cookie; the phone holds nothing.** A `GET` of the join address with the right code (compared in constant time) answers `303` to `/` with `Set-Cookie`. The cookie is `HttpOnly` (the page can't read it, so no phone code can depend on it), `Path=/`, `SameSite=Lax` and 400 days long (the most a browser keeps), set again on each page load so a phone in use never runs out. A request that already holds a good cookie keeps it. A wrong code redirects with no cookie and the page shows the pairing screen.
   - *Over keeping the signature and sharing one signing function between the two builds:* that removes the first cause of drift and keeps the other three.
   - *Over moving every command onto the socket:* it rewrites the phone's whole command path and the socket still needs a credential when it connects.

2. **The cookie is a device id and a MAC, checked without a table.** Its value is 128 random bits and an HMAC-SHA256 over them, keyed by a value derived from the install's saved key. The server needs no schema and no lookup. A restart changes nothing and wiping the config unpairs every phone, as it does today.
   - *Over a random token kept in SQLite:* a migration and a query to store what a MAC proves.
   - *Over a second saved secret that never appears in a QR:* someone holding the code could then not forge another phone's cookie. They can't anyway without that phone's 128-bit id, which only its own browser is sent. A second secret costs a config field, its upgrade path and its `--reconfigure` rule.
   - The cookie's name carries a short tag derived from the same key. Cookies are scoped by host and not by port, so a dev build and a release on one Mac would otherwise overwrite each other's.

3. **One layer in front of every `/api/` route and the socket.** The check is a layer on the router, not an extractor a handler remembers to take. A route added later is behind it by construction, and a test asks for a path that doesn't exist and expects the refusal, not a 404. Outside the layer: the page, its static files, the icons, the manifest and the version route, which now also says whether the caller is paired. A refusal is `401` with the usual `{"message": …}`.
   - The phone's rule is one line: `paired: false` at boot, or a `401` from anything, shows the pairing screen. A socket that fails to connect asks the version route again, because a page can't see why a socket was refused.
   - Handlers take their bodies as typed JSON again. The raw-bytes extractor existed only to hash them.
   - *Amended 2026-12-24 (BC.32, BC.40):* a `401` only ever means "not paired", so a wrong PIN and a lockout answer `403`. The one refusal that isn't a `401` is an unpaired socket upgrade from the portal's own page: it is opened and closed at once with close code `4401`, nothing else sent and no seat touched. Another origin's upgrade is still `403` before anything opens.

4. **The cookie says who is calling.** The session registry is keyed by the cookie's device id. The session header, the `Welcome` token and the socket's token query go. A socket from a device that already has a seat takes that seat back, and a socket still open on it gets the takeover screen, which is today's rule with the cookie in the token's place. `own_profile` asks the registry for the calling device's session. This closes BA.40.
   - A session keeps a public number for the ownership pips. It stops being a credential.
   - The harness's own HTTP client, which is paired and has no socket, has no seat: a route that needs a session refuses it as it refuses an unknown session today.

5. **Cross-site: `SameSite=Lax`, plus origin equals host.** A changing request (anything but `GET` and `HEAD`) or a socket upgrade that carries an `Origin` header is refused with `403` unless that origin's host and port equal the request's own `Host`. No list of the server's names is kept: the `.local` name, the IPs and whatever a router calls the machine would be a new thing to drift. A DNS-rebinding page gets nothing either, because a cookie belongs to the host name it was set for and every route that matters now wants it.
   - *`Lax`, not `Strict`:* a `Strict` cookie can be left off the first page load after a link tapped in another app, and the manifest link in decision 6 depends on that load being recognised. `Lax` already keeps the cookie off another site's sub-requests, posts and socket connects. The origin check doesn't rest on the browser's reading of either. It holds only while no `GET` changes anything, which a test pins for every route outside the test hooks.

6. **The manifest gives the code to a paired phone, proved by a token in the page.** A home-screen app has to pair itself, so its start address keeps carrying the code. When the fallback handler serves the page to a request with a good cookie it rewrites the manifest link to carry a token (a MAC over a fixed label, the same for every phone of an install). The manifest route puts the code in the start address only for that token. Opening the start address is decision 1 again, in the app's own storage.
   - *Over `crossorigin="use-credentials"` on the link, so the cookie rides the manifest fetch:* less code, and it rests on what iOS sends when it reads a manifest at Add to Home Screen, which can't be tested from this Mac. The token rests on nothing but the page's own markup.
   - The rewritten page is served `no-store`.

7. **No bypass, and the harness pairs as a phone.** The dev build's unsigned path and the test hook that hands out the key are deleted. A harness browser opens the join address it already reads from the log. To call a route as that phone, the harness reads the browser's cookie over WebDriver (which may read an `HttpOnly` one) and sends it. Its own client pairs once through the join address. Server tests build requests through one helper that mints a cookie for a session's device.

8. **Phones paired today.** A home-screen app's start address already holds the code, and the code is the saved key, so its next launch is decision 1. A browser tab has the key in local storage: the new page, told it is unpaired, looks for it once, navigates to the join address with it and removes it. An old page still open against the new server fails its build-token check and shows the reload screen it already has.
   - *Amended 2026-12-24 (BC.33, BC.40):* that held for a page loaded after the update, not for one left open across it, which asks the version route again only when a socket opens. The server now opens an unpaired socket and closes it with `4401`, so the old page re-checks and reloads; the new page treats `4401` as "not paired" and stops. Read from v1.11.0's source and pinned from the server's side, never run against that page (BC.33).

## Risks / Trade-offs

- [A wire change across the phone, the server and the harness at once: between its boxes nothing talks] → BC.1 to BC.8 go on one branch and land together, and the gate's e2e runs on the whole.
- [The harness names a session by header in 54 places] → the largest piece of the change. Each becomes "as this phone" through one helper. The suite runs one test at a time on the Mac before the landing.
- [What iOS does with the cookie can't be measured here: whether a home-screen app keeps it between launches, whether a tab keeps it for weeks] → BC.9, by hand on a real iPhone, before a tag. A home-screen app that loses it pairs again from its start address at every launch and the user sees nothing. From memory, not measured: Safari clears a tab's script-written storage after a week unused and leaves a server-set cookie alone, which would make this more durable than the stored key it replaces.
- [A browser set to refuse cookies can't pair] → it lands on the pairing screen again after a scan. Accepted; the setup doc says so.
- [The cookie belongs to one host name] → a phone paired at the `.local` name is unpaired at the raw IP and pairs again by scanning that address. Local storage had the same edge.
- [The signature's 30 s window stopped a captured request being sent again; a cookie doesn't] → accepted with the first non-goal: whoever can capture a request can read the cookie too.

## Migration Plan

Nothing to run. The saved key, the QR and the join address are unchanged, and each phone trades up by itself (decision 8). Going back a version works the same way in reverse for a home-screen app, whose start address still holds the key; a browser tab that has already dropped its stored key scans once.

The old-key lookup in the page comes out a release after this ships (a backlog line, BC.10).

## Open Questions

- Does the in-app invite stay a picture of the join address, or should a paired phone be able to mint a one-use code for the newcomer? Nothing here needs it; the picture is now served only to a paired phone.
