# Guacamole design

Status: DESIGN, started 2026-10-17 and revised the same day for chotchki's second, third and fourth rounds of
decisions.
This file owns the Guacamole track ([`openspec/config.yaml`](../../openspec/config.yaml) points here). Open
changes under `openspec/changes/`: [`aa-guacamole-shell/`](../../openspec/changes/aa-guacamole-shell/proposal.md),
[`ac-giants-decode-gate/`](../../openspec/changes/ac-giants-decode-gate/proposal.md),
[`ae-animated-turntable/`](../../openspec/changes/ae-animated-turntable/proposal.md),
[`ag-walk-one-level/`](../../openspec/changes/ag-walk-one-level/proposal.md),
[`ah-first-fight/`](../../openspec/changes/ah-first-fight/proposal.md) and
[`ap-tv-ui-on-bevy-widgets/`](../../openspec/changes/ap-tv-ui-on-bevy-widgets/proposal.md). Archived: AB
([`2026-10-18-ab-giants-extract-and-intros/`](../../openspec/changes/archive/2026-10-18-ab-giants-extract-and-intros/proposal.md)),
whose specs now live in [`openspec/specs/guacamole/`](../../openspec/specs/guacamole/), and AF
([`2026-10-19-af-oracle-foundation/`](../../openspec/changes/archive/2026-10-19-af-oracle-foundation/proposal.md)),
which carried no spec deltas (dev tooling). The later rungs of the
ladder are lines in the Guacamole section of [`openspec/backlog.md`](../../openspec/backlog.md). Until G1 the
product ([CLAUDE.md](../../CLAUDE.md), [SPEC.md](../../SPEC.md), `docs/dev/*`) is owned where it always was,
and it's frozen: the controller installed on the HTPC keeps playing the games and chotchki doesn't have to
touch it until Guacamole is ready.

## What Guacamole is

A from-scratch Rust/Bevy reimplementation of the PS3 Skylanders games WITH the original gameplay,
Skylanders Giants (BLUS30968) first, so the art can be upscaled and relit (on the Mac first, the HTPC
later). Users supply their own disc dumps, `guac-extract` pulls the assets out on first run and nothing
read from a disc ever ships or lands in this repo. The phone stays the portal, and a figure is just an
identity out of the disc's own roster, so nobody dumps a toy and nothing reads a `.sky`. It runs as a
second binary, `guacamole`, beside the product launcher until it can play a whole game.

The bar is parity: what the original game observably does, as seen through the patched RPCS3 (the
oracle), at the original logic tick, EXCEPT the deliberate departures listed below. The look is one of
them: ONE renderer, a remaster (the game's own models, materials and shading in linear light, tonemapped),
and the Enhanced line (modern lighting, upscaled textures) grows out of it (Decisions, fifth batch). The
oracle checks decoding and gameplay, not the look (and an upscaled game that plays wrong isn't the
goal).

The why is chotchki's: exploring what's even possible and bringing joy to his kids. There's no time or
cost pressure and the scale is not up for re-argument. What the motivation DOES set is ordering: every
rung of the ladder ends in something the kids can see on the TV, early and often, ahead of
plumbing-only phases.

Out of scope: the product's eframe launcher and patched-RPCS3 window management (left alone until G1), a
USB/HID portal (never), anything online and reading a `.sky` file in any form.

## Decisions

All chotchki's: the first four batches 2026-10-17, the fifth 2026-10-18. Quotes are his words (spelling
fixed). The second, third and fourth batches came later that day and a later batch wins wherever two
touched. What the second superseded (a one-way `.sky` import, sky-parser in the Guacamole path, stats
read from `.sky`, finding dumps through RPCS3's `games.yml`, the product's wizard as a prerequisite,
importing RPCS3 saves, trophies cut, PvP undecided), the open questions the third answered and the HTPC
as the gate every early rung checked against (the fourth) are gone from this doc, not kept beside it. A
proposal that needs one reversed says so and asks, it doesn't relitigate quietly.

First batch:

- Option C, a full native rewrite with original-gameplay parity, chosen knowingly over the smaller
  options. Declined as the main track: a native sandbox on extracted assets with non-faithful gameplay
  (A), original logic in a hidden RPCS3 driving a Bevy renderer (B), an RPCS3 texture-replacement/post-FX
  patch and static recompilation. Those survive only as supporting tools (texture dumps to check the
  extractor, the patched RPCS3 as the oracle).
- Codename Guacamole, in his words: Engine codename "Guacamole". Binary `guacamole`, crates `guac-*`
  (`guac-formats` pure fuzzed parsers, `guac-ir` versioned serde IR, `guac-extract` the CLI, `guac-server`
  the shared server lib). Never "Skylanders..." in a crate or binary name.
- Giants first: "I'm fine with doing Giants first especially since it will probably be easier to do the
  later games too." Scoring is in Why Giants first.
- Two binaries for the transition: "I'm fine with keeping the existing window management structure (or
  even delivering two different binaries if that makes it easier)." The product binary's behavior and
  window management stay as they are until G1; `guacamole` is a separate Bevy app embedding the same
  server. How much of the product's SOURCE moves for that is the third batch's server split.
- One app at the end: "there's no need for the multiple windows if I own the whole thing." G1 makes
  `guacamole` the only thing this repo builds and ships; G2 retires the oracle.
- Planning is pure OpenSpec in this repo: "I recommend we nuke the hooks for this repo and just go pure
  openspec." The plan-bridge hooks and state are gone, PLAN.md's open phases became
  `openspec/changes/<id>-<slug>/` with their ids kept, PLAN_ARCHIVE.md is frozen.
- Wiki data is temporary: "those were scraped out of a fandom wiki and I'd argue that once we are parsing
  the game assets directly they are not needed (and neither is the reconstructed lookup tables since
  we'll be owning all that data)." `guacamole` stops reading it once the disc roster lands; the files go
  at G1 with the product code that still reads them (Figures).
- The phone is the portal. No USB/HID portal driver, ever.
- Target hardware: "The HTPC has a 2080 Ti GPU." The HTPC (Windows, Steam Big Picture, 86" 4K TV, the
  kids' machine) is the eventual performance and feature floor. Until its bring-up the M3 Max Mac is the
  target as well as the dev box (fourth batch).
- Tooling: the rea MCP isn't used (measured, see RE toolchain). Ghidra plus RPCS3's own tools.
- Hard rule: no game bytes in the repo, ever (last section).
- Method: observe in the oracle, write the behavior down in our own words as an OpenSpec spec, implement
  from the spec, run the original script data instead of rewriting it.

Second batch:

- Figures get a FULL reset. Figure crypto was already moot ("once we own the engine none of that matters
  anymore"), and then: "On the figure crypto point, I'm fine with a full reset. The web UI already allows
  figure editing but it's buggy due to the complexity of the sky format. Bypassing it entirely saves us a
  lot of reverse engineering, also people don't have to dump all their figures (we would drop the ACR122
  support too)." Guacamole never reads a `.sky`, so there's no import, no figure crypto and no firmware
  pack or figure dumps to collect. A figure is an identity (toy type + variant) from the disc's own
  roster and its progression starts fresh in Guacamole's own store.
- Per-profile figure instances stay: "I still want to keep the separation by user of figure instances
  like we do today." One instance per profile per figure. No per-kid shelf though: "every character on
  the disc is basically what's already seen since my kids had such a vast collection", so the phone shows
  the whole disc roster.
- The ACR122 reader leaves the product "as soon as it's convenient", as its own product-track removal
  (`crates/nfc-reader`, `scanned/<uid>.sky`, `FigureScanned`), not tied to G1: change AD
  (`ad-remove-acr122`), which lands before AA and takes `GameOfOrigin::Unknown` with it (fourth batch).
  `crates/sky-parser` stays only as long as the product binary does.
- Persistence and setup: "what has to be persisted on disk for saves/progression should be way easier /
  simpler no files to copy around. the setup screens get way easier too." One SQLite database holds
  everything worth keeping, the extract dir is a regenerable cache and setup is pointing Guacamole at the
  disc dumps. Story saves start fresh too, no import of RPCS3 saves.
- Story saves belong to profiles: "Tying story progression to a kid's profile would be a great quality of
  life improvement, right now they fight over whose slot is whose. I would say the profile that starts
  the game uses its slot." One save per profile per game, no slot picker. Co-op rules are in Deliberate
  departures.
- Online out, trophies in as achievements: "anything online should be dropped, I think we could bring in
  the trophies / achievements to the save profile."
- Local PvP is in: "keep local PvP, the kids love couch battles it's part of the core game(s)". It's part
  of parity for every game, and the first couch battle is its own rung right after the first fight.
- Controllers: prompts match the physical pad in use, and on Steam Input: "we should be able to tell Steam
  to pass through the native game controls, other games do it". The hardware checks behind that: "I'd
  say this is all non-urgent testing" (Controllers).
- The product is frozen: "I have a fully functioning portal controller on the HTPC and do not have to do
  anything to it until this is ready." G1 makes `guacamole` the only thing this repo builds and ships, and
  the controller already installed on the HTPC keeps playing the other five games until Guacamole covers
  them.
- No time estimates: "I disregard any/all time estimates in the face of AI development ... any/all
  estimates are completely hallucinated" and "I will accept estimates when they are based on evidence ...
  take the agile approach and try/iterate/measure. For this project none of that matters I'll decide based
  on our progress what I want to do." This doc sequences by conditions and evidence and carries no hour,
  week or year figures.

Third batch:

- Guacamole gets its OWN database: one SQLite file under its own data root from AA on (Persistence and
  setup). Sharing the controller's `db.sqlite` would brick the frozen controller (its migrator refuses a
  migration it doesn't know), and the profiles don't come across: "set them up again, it's super simple."
  `guacamole` never opens the controller's `db.sqlite` or `config.json`, so its pairing key is its own too
  and a phone switching apps scans the TV's join code once.
- Distribution: "Eventually this will be MSI based, this is where dual binaries is a good starting point."
  The Windows MSI carries both binaries until G1, starting with the Windows/HTPC bring-up (fourth batch).
  A `v*` tag (only on chotchki's word, like every release) installs the product rebuilt from current
  source beside `guacamole`, so the controller the kids use for the other five games gets replaced on
  install and its behavior has to survive AA's split (Architecture says how that's proven).
- The server split: "I'm good with it." `crates/guac-server` takes only what `guacamole` runs. `.sky`
  editing and stats, working copies and the eframe UI stay in `crates/server` and leave with it at G1.
  NFC isn't there to split: AD (the ACR122 removal) lands before AA and takes it out first.
- Achievements in co-op, for a counter both kids feed: each profile earns it from its own share, "I'm good
  with that if we can detect it." Where Guacamole can't tell whose share it was, only the host earns it
  (the question's other option). The co-op rules in Deliberate departures carry the whole set.
- The parity target is Giants' 1.00 disc: "HTPC's Giants doesn't have the title updates I couldn't figure
  out how to install them." The extractor reads the disc alone, and a dump a title update changed is an
  unknown dump (The extractor).
- Git: "Commit freely on a branch, we'll use a 2.0 branch as our 'main' until we've gotten through some
  milestones." Guacamole and all OpenSpec work land on `2.0`; `main` holds the frozen product line
  (CLAUDE.md, Git workflow).
- Physics: Avian replaces Havok, "probably avian if I had to guess." Avian 0.7.0 and its main branch were
  still on Bevy 0.19 on 2026-10-17, so until its 0.20 release Guacamole takes the branch the developer
  recommends, avianphysics/avian#1070 (Bevy 0.20 + Parry 0.31), as a git dependency pinned by rev
  (`34c9b008d2f4` today; it was written against 0.20.0-rc.1, so the first compile against 0.20.0 is the
  check). Physics sits behind a thin internal seam either way. Nothing needs it before AG, and a
  read-only census of what Giants uses from Havok (character proxy or its own controller, rigid bodies,
  constraints, ragdolls, collision shapes) comes first, since that decides what feel parity means.
  That pin is stale (2026-10-18): #1070 closed unmerged, and #1084, built on it, merged to Avian's
  `main` as `1070759b2145`, so AG takes avian3d 0.8 from crates.io, or that `main` commit pinned by rev
  until 0.8 publishes
  ([`ag-walk-one-level`](../../openspec/changes/ag-walk-one-level/design.md) decision 3). AG.4 (2026-10-19)
  took the `main` commit: crates.io still tops out at 0.7.0 (Bevy 0.19), so `guacamole` pins avian3d
  `0.8.0-dev` by rev `1070759b2145dc078abedace91dc7fe78013a45c`, features `3d` and `parry-f32` only, and
  moves to 0.8 when it publishes. The seam is `guac-motion`'s `PhysicsSeam`, with a parry3d twin; the
  TV adds Avian's schedule, collider hierarchy, backend and trees, and none of its solver. The census ran
  (ag-levels and ag-motion in the research dir): Havok is query-only in the tutorial, and the hero moves
  by Toys for Bob's own kinematic model over their copy of Havok's character proxy.

Fourth batch:

- Mac first: "Meh doesn't matter, we're focused on mac for now, windows will come much later." That was
  his answer to whether AD needed a Windows build before a tag, and it sets the whole track's order:
  Guacamole is built, run and validated on the M3 Max Mac, which drives the TV, and no rung's exit depends
  on Windows or the HTPC. The HTPC stays the eventual target (first batch) and gets ONE later bring-up, a
  line beside the ladder in `openspec/backlog.md` that collects everything Windows the rungs used to gate
  on: the MSI carrying both binaries (and the installed-product check that comes with it), Windows CI, the
  firewall prompt, Steam Big Picture with Steam Input passthrough, DLSS and the 4K floor on the 2080 Ti,
  the pad checks on Windows, the HTPC's own Giants dump and `guacamole.exe` running there. It starts on his
  call, not on a rung. What Mac first costs the renderer is in Renderer (no temporal upscaler, synchronous
  pipeline compiles).
- The Mac's checks are by hand plus `.githooks/pre-push` ("Enable the hook": it's on in the dev clone,
  `core.hooksPath=.githooks`). Push CI fires only on `main` (`ci.yml:3-5`) and the macOS lane has been off
  since 2026-05-30 (`:150-155`), so on `2.0` the hook is the only automatic gate.
- AD's open calls: `GameOfOrigin::Unknown` goes with the scanner ("Remove it."), the wizard copy AD
  proposed stands ("Don't care, we're going to touch it again later.") and AD needs no Windows build
  before a tag (the Mac-first quote above).

Fifth batch (2026-10-18, AE's open questions and the ids):

- One look, the remaster: "remastered is all I want to support, if I wanted faithful I'd do the
  emulator." It reverses this doc's Faithful default with an Enhanced toggle. guacamole has no
  original-look mode, setting or key, and the Enhanced line grows out of the remaster (Renderer). The
  oracle checks decoding and gameplay, not the look (Deliberate departures).
- The remaster's colour: linear light, Bevy's HDR pipeline and TonyMcMapface, "let's do the modern bevy
  look, I'll decide later if there are lighting issues with it." No exposure lift until he's looked at it
  (AE.18). Since AS.3384 (2026-12-15) the curve is our shoulder in TonyMcMapface's place, measured
  against the original's frames (Renderer's colour paragraph); his look at it is AS.3437.
- Models, skeletons, materials and clips go into the IR, not glTF, by his rule for it: "whatever is
  easiest to load by bevy" (The extractor;
  [`ae-animated-turntable`](../../openspec/changes/ae-animated-turntable/design.md) decision 6 has the
  evidence).
- Ids: "I don't care, the two letter id is just a holdover from claude-plan-bridge." So the rule is ours,
  not his: the ladder's ids are reserved (Milestone ladder,
  [`openspec/config.yaml`](../../openspec/config.yaml)), replacing the third batch's floating ids, a
  working assumption that was never his either.

Sixth batch (2026-10-31, at the stock-take after AH's fight and arrival lanes landed):

- The original's interface runs: "ui, run the originals." The HUD, the menus, dialogue and hints and
  AK's upgrade screen come from the original's interface scripts on the VM, their sprite and text members
  drawn through Bevy's UI with the disc's own sprites and fonts, not rebuilt screen by screen. The sprite
  members are the disc's biggest member namespace (17.8 % of its references) and the scripts already say
  what each screen shows. The TV's own screens (setup, the portal's alerts, the cards) stay AP's.
- Foundations before the couch battle: "couch battle seems extremely far away, getting more of those
  foundations working is a far better use of our time." AI moves after AM on the ladder and keeps its id:
  it stands on AL's second player, AM's level loading and AK's movesets. Beside the ladder come the
  foundations the stock-take found missing, each mostly in the pure crates: level audio (AR), every level
  through the extractor with the VM's gaps past chapter 1 measured (AS), then the VM's whole placements
  and the interface runtime.

Seventh batch (2026-11-02, naming what a first playable build needs,
[`au-minimally-playable`](../../openspec/changes/au-minimally-playable/design.md)):

- The target: "I feel like we're getting close to a minimally playable game." That's a kid's first
  session: any figure fighting, level to level, and story progress kept, and "yes that's what I mean,
  co-op isn't part of it." AU ranks the boxes that get there (Milestone ladder).
- The level end draws with the game's art in Bevy's UI: "we'll want to draw the level end using the game's
  art but bevy's ui." The completion screen is a TV screen on AP's stack (`bevy_state`, buttons behind the
  input router) with the objectives screen's own textures and fonts off the extract, fed by what the
  original's sequencing computes on the VM; the fanfare, the movie it queues and the level switch stay
  there. Not the objectives screen's script-built sprite tree (AT.61's way, which wanted the stream loader
  and the backdrop's filter members first, so it's struck), not a screen of our own art. Reach: a menu the
  hub's chapter pick needed would follow it; the pick turned out to be Flynn's question (AU.6).
- Story saves are the original's save system run on the host, against rows of guacamole's own. The save
  scripts run on the VM, the host answers `system.save state` and keeps what they save by the names they
  give it, and the host profile's row alone advances. A row of another layout is kept, logged and ignored,
  so a change to what's saved can't crash a start or lose an older save. Rejected: a PS3 save file's
  layout, since guacamole reads no RPCS3 data and keeps one store. The store's side is under Persistence
  and setup.

## Deliberate departures from the original

Parity means matching the original EXCEPT this list. Each item is chotchki's call (Decisions); the oracle
checks everything else.

- No toy and no portal hardware. The phone is the portal and offers every character on the disc, where
  the original needs the physical figure on a USB portal.
- Figure progression lives in Guacamole's store, keyed by profile + figure, never on a toy or in a `.sky`.
  Two kids with the SAME figure each have their own instance (today's working-copy rule, minus the file).
  Nothing flows back to the original games or to RPCS3.
- The phone can edit a figure's progress (level and gold, plus reset to fresh), which the original never
  offered. It edits rows in the store, not a file.
- At the cap a figure's experience stays at 96,500 and wherever the phone or the TV shows its level or
  experience it reads MAX, as the later games show it (chotchki, 2026-10-21: "show 'MAX' when the cap is
  reached"). Giants keeps counting past the cap on the toy and never takes it back (a Restart Chapter, the
  save loaded again and the figure taken off and put back all kept 96,506-96,508, AH.52), and shows MAX
  only on its HUD's experience bar beside "Level 15".
- Story saves belong to profiles: one save per profile per game and no slot picker. The profile that
  starts the game plays on its own save.
- Trophies become per-profile achievements stored with the profile instead of PSN trophies. Names and
  icons come from the disc's `PS3_GAME/TROPDIR` if its container reads (unverified); if not, we define our
  own from the unlock conditions the oracle shows. Who earns one in co-op is in the co-op rules below.
- Online is gone: DemonWare, PSN and anything else networked beyond the LAN link to the phone. The
  DemonWare evidence comes from SSA's EBOOT (103 matching strings, `cellHttp` and `sceNp` imports);
  Giants' online surface isn't measured, and the cut covers whatever is there.
- Button prompts show the label printed on the pad in the player's hands, not the PS3's glyphs
  (Controllers).
- The look is a remaster, not the original's: the game's own models, materials and shading model worked
  in linear light at high dynamic range and tonemapped, where the original works on gamma-encoded values
  and clips each channel at 8 bits (Eruptor's orange lava flattens to yellow). There's no original-look
  mode (Decisions, fifth batch), and the Enhanced line grows out of the remaster (Renderer).
- Rendering runs above the original frame rate by interpolating between logic ticks; the logic stays at
  the original tick (Renderer).

Co-op, spelled out:

- The host is the profile whose phone started the game. Its story save loads and only that save advances;
  the second player plays along on the host's story and their own save for that game doesn't move.
- Figure progress (XP, gold, upgrades) goes to the profile that placed the figure, today's ownership rule
  (`placed_by` on each loaded slot), so both kids' characters advance.
- In PvP no story save is in play; whatever figure progress a battle awards (the oracle will say) follows
  the same placed-by rule.
- Achievements follow the same split. One tied to the story follows the host's save and one tied to a
  figure follows the profile that placed it. A counter both kids feed counts each kid's own share toward
  their own profile wherever Guacamole can tell whose share it was ("I'm good with that if we can detect
  it"); where it can't, only the host earns it. Which counters can be attributed gets settled per
  achievement when AM builds them.

Not a departure: local PvP (Battle Mode, `pvp_maincontrol.arc` in Giants) is part of parity for every
game.

## Architecture

### Two binaries until G1

Verdict: the product binary (`crates/server`'s `skylander-portal-controller`: eframe launcher, patched
RPCS3, P7/P8 window management) stays frozen in behavior and window management, and `guacamole` is a
separate Bevy app that embeds the SAME server in-process, with a data root and database of its own. On
the Mac `guacamole` runs from `cargo` beside the product. From the Windows/HTPC bring-up on, both reach
the HTPC in one Windows MSI: a `v*` tag, on chotchki's word, installs the product rebuilt from current
source beside `guacamole` (Decisions, third and fourth batches).

```mermaid
flowchart LR
  phone["Phone SPA (Leptos)"] -- "REST + WS" --> axum
  subgraph g["guacamole process"]
    subgraph bg["background OS thread: tokio runtime (guac-server)"]
      axum["Axum"] --> worker["driver worker"]
      worker --> native["native PortalDriver"]
    end
    subgraph mt["main thread"]
      bevy["Bevy app: ECS, renderer, audio, input"]
    end
    native -- "channel: placed / cleared (identity + owner)" --> bevy
  end
  subgraph root["guacamole's own data root"]
    db[("SQLite: profiles, PINs, figure instances, story saves, achievements, settings")]
    extract[("extract/, a regenerable cache: KTX2, IR, audio, video (release; dev keeps it outside the tree)")]
  end
  ctrl[("the controller's db.sqlite + config.json")]
  dumps[("disc dumps (read-only)")]
  axum --- db
  axum -.->|"never opens"| ctrl
  bevy -- "progress + saves" --- db
  bevy --- extract
  dumps --> gx["guac-extract (first run)"] --> extract
```

- Bevy owns the main thread (winit wants it, macOS insists). Axum, the phone SPA, SQLite and the driver
  worker run on a tokio multi-thread runtime on a background OS thread that `guac_server::boot` starts,
  the same split the product has with eframe on main
  ([`crates/guac-server/src/boot.rs`](../../crates/guac-server/src/boot.rs)).
- The native PortalDriver backs the existing driver worker and places by identity: the server's figure
  ids already are the tag form `<toy type>-<variant>` (`0007d6-0000`), and a placement carries that plus
  the profile that placed it (the placement seam, below). No file is involved. Of the trait's RPCS3-shaped
  methods ([`crates/rpcs3-control/src/lib.rs`](../../crates/rpcs3-control/src/lib.rs)), `open_dialog` is
  required and is a no-op, and the IPC-only ones (`ipc_socket_path`, `emu_state`, `game_window_handle`,
  `game_surface`, `window_set`, `reconnect`) keep the trait's "not applicable" defaults, as
  `MockPortalDriver` does. Trimming the trait waits for G1, when its RPCS3 implementations leave.
- The portal protocol doesn't change (REST commands return 202, WS carries the snapshot then
  `SlotChanged`). The visible differences: the figure list is the disc roster (AA's interim catalogue
  until it lands), the game list offers what `guacamole` can play from the dumps it was pointed at
  (Giants), a figure's details and edits read and write Guacamole's store (from AH; before that every
  figure is fresh, so STATS and RESET TO FRESH are disabled with a "not available yet" note) and the
  grown-ups toggles that rewrite the product's RPCS3 and window settings answer 409. The phone says the
  window-mode and 2× toggles aren't available in guacamole and its menu leaves out HOLD FOR GAME SETTINGS
  (AA.19). It knows which app it's talking to from `/api/status`'s `app` (`product` or `guacamole`, keyed
  on the driver kind), which also sets whose placements block a figure: the product refuses one already on
  the portal whoever placed it, guacamole only when the viewer's own profile did, so two kids can each put
  their own Eruptor on (AA.18).
- One binary at a time. Both bind the same HTTP port (8765, the default the controller's setup writes)
  and advertise the same mDNS name, so the join address is the same for either. The listener binds
  before anything with a side effect (the boot call, below), so the second one to start sees the port
  taken, stops there and says so on the TV instead of fighting (`guacamole` shows its already-running
  screen for 8 s and exits). The pairing key is each app's own, so a phone that last joined the other
  app gets the phone's existing pairing screen and scans the TV's join code once. On the HTPC (the
  bring-up) Steam Big Picture gets two non-Steam shortcuts, with Steam Input off on `guacamole`'s
  (Controllers).
- Data lives in `guacamole`'s own SQLite plus the extract dir, both under its own data root (Persistence
  and setup). No working copies, no scanned figures and no RPCS3 config, and the extract dir sits outside
  the tree in dev (the hard rule says why).

The crate cut (AA.1). Only what `guacamole` runs moved, into `crates/guac-server` (lib `guac_server`): the
router (`http`), the driver worker and watchdogs (`state`), the profile store, Kaos, mDNS, the round QR,
`paths`, `logging`, the embedded phone bundle, the config types both loaders fill and the `BUILD_TOKEN`
half of the build script. `firewall` went too, because `LauncherStatus` carries its result and the
connectivity watchdog calls it (leaving it would have cost a fifth hook). AA then added `boot`, `setup`,
`dumps` and `native_catalogue` there. `crates/server` kept `.sky` editing and stats (`sky_edit`,
`sky_stats`, still behind its `sky-stats` feature), `working_copies`, `display_mode`, `rpcs3_config`, its
`config` loader and first-launch wizard (never ported: Guacamole's setup is one question), its three
migrations, the eframe launcher (`ui/`, the badge and vortex rigs, `compositor`, `gl_fallback`) and the
Windows resource stamping, and re-exports the moved modules so its own code reads as before. `cargo tree
-p guac-server -e normal --no-default-features` has no eframe, egui, glow, winresource or sky-parser in it.

Where moved code needs something that stayed, it calls one of four hook traits
([`crates/guac-server/src/hooks.rs`](../../crates/guac-server/src/hooks.rs)), each implemented in
[`crates/server/src/product_hooks.rs`](../../crates/server/src/product_hooks.rs) with the code that used to
sit at the call site. The product passes all four to `boot`; `guacamole` passes none, and the missing hook
IS its Native arm at that site.

| Hook | Covers |
|---|---|
| `FigureFiles` | the figure stats, edit and reset routes; the working-copy fork on a load, Kaos swap or auto-restart restore; the rewrite on a slot reset |
| `DisplayModes` | pre-setting and capturing the per-game Windows display mode around a launch |
| `Rpcs3Config` | RPCS3's Net config at boot and the transient savestate settings |
| `SettingsWriter` | the product's settings file behind the window-mode and 2× toggles |

No behavior change for the product, and that matters more than it did: the next tag ships this source's
product, and the bring-up's MSI puts it on the HTPC. `cargo test --workspace` ran 392 tests (350 passed +
42 ignored) at the pre-AA base (46866ce) and after the cut, and the product's phone e2e suite on the Mac
passes every test that passed at the base (AA.2, again at AA.10; what still fails failed there too, and
the HTPC's check is the bring-up's).

The boot call (AA.2). `guac_server::boot(BootOptions) -> Result<ServerHandles>` is everything between
"config loaded" and the binary's UI; the product's entry point went from 825 lines at the base to 249 (GL
bootstrap, config, logging, boot, eframe). The options: the loaded config (each binary has its own loader),
the runtime root (`db.sqlite` sits directly under it), the migration set, a driver factory run ON the
tokio thread (UIA initializes COM as MTA there), the hooks, extra routes merged into the router
(`guacamole`'s `/api/_test/tv`, under `test-hooks` only) and the catalogue: `FirmwarePack { scan }` for the
product (it hands `skylander_indexer::scan` in, since the indexer links sky-parser) or `Native { games }`
for `guacamole`. Inside the thread the listener binds FIRST, then the RPCS3 Net config write (real
emulators only), the driver, the database and the rest. An `AddrInUse` sets
`LauncherStatus::port_in_use`, and the second app stops before it builds a driver, writes RPCS3's config
or opens the profile store (a boot test checks all three; `guacamole`'s own loader has already read an
existing `db.sqlite` by then, and writes nothing). With no `bind_ip` it listens on 0.0.0.0, so the lock
holds across a route change, and the QR carries `<hostname>.local` when the OS hostname reads, else the
first non-loopback IPv4 (the raw-IP URL always carries the IP). Back come the
launcher status, the client counter, the phone and raw-IP URLs, the join-QR PNG, the event sender, the
game list (shared, so `guacamole`'s setup replaces it after boot), the worker's job sender and the server
thread.

The Native table (AA.3). `DriverKind::Native` gets an explicit arm at every site that assumed RPCS3 or a
figure file, keyed on the driver kind or on the hook being absent, never on `cfg(windows)`:

| Site | Product | `guacamole` (Native) |
|---|---|---|
| catalogue at boot | indexes the firmware pack, decorates vehicle terrain | the interim catalogue (Figures); a missing [`figures.json`](../../data/figures.json) fails boot before the bind |
| RPCS3 Net config at boot | written for UIA and IPC | skipped |
| IPC STATE poller | IPC only | not spawned |
| tracked RPCS3 process | Mock installs a fake | none, ever |
| game list | RPCS3's `games.yml` (Mock: every game) | the dump scan: Giants alone when a BLUS30968 dump was found, else empty |
| load, Kaos swap, auto-restart restore | fork or rewrite the profile's `.sky` working copy, then `load(slot, path)` | no file: the job's path is `None` and the worker calls `place` |
| slot reset; figure stats, edit and reset routes | rewrite or read the working copy | guacamole's figure rows ([`editor.rs`](../../crates/guac-server/src/editor.rs), openspec AH.3): stats from the row with the game's caps (409 until the extract holds the table, 404 never placed); edit and reset 403 unless the path's profile is the session's, 409 while its own placement holds the figure; the slot reset makes the figure fresh where it stands, 409 for the hero in a level |
| launch | EBOOT lookup in `games.yml` (not for Mock); display mode pre-set, then captured after the first load | neither |
| `BootDirect` | IPC spawn, else a UIA spawn on Windows | returns before any spawn arm, on any OS (the job carries the driver kind) |
| window-mode and 2× toggles, RPCS3 settings | rewrite the settings file; open RPCS3's settings (409 for Mock) | 409 |
| quit | kills RPCS3 under a cover | `DriverJob::ResetPortal` empties the driver's slots (the TV gets `Cleared`) and keeps the saved layout for "resume last setup?" |
| "resume last setup?" offer; a load onto a filled slot, or of a figure already on the portal | the whole saved layout; loads over anything, anywhere (a Kaos swap too) | only the slots the resumer placed; 409 on a slot another profile's figure holds (AB.22), and on any other slot while the loader's own placement of the figure stands or loads (AH.37: one row, so one slot earning over it), its body naming that slot so the phone says it's already on the portal; a Kaos swap whose replacement the profile placed after the pick is dropped, checked under the same lock |

`BootDirect` was the dangerous one: its non-IPC arm was gated on `cfg(windows)`, so anything without an
IPC socket would have launched RPCS3 on the HTPC. The unit test hands it a driver that advertises an IPC
socket, so a missed arm would try `launch_no_gui`. A catalogue record has no file under Native (its path
stays empty); making the path optional in the shared figure type waits for G1 with the rest of the
file-shaped API.

The placement seam (AA.3, AA.7). `DriverJob::LoadFigure.path` is `Option<PathBuf>`: `Some` for the RPCS3
drivers and the mock exactly as before, `None` under Native. For `None` the worker builds one `Placement`
([`crates/rpcs3-control/src/lib.rs`](../../crates/rpcs3-control/src/lib.rs)) and calls
`PortalDriver::place(slot, &placement)`, which defaults to an error ("this driver loads figure files"), so
a driver that loads files never quietly accepts one. A `Placement` is the figure id, its toy type and
identity-masked variant parsed from the id (AB keys the intro on the toy type, not the id string), the
name and element, the portrait path (server-private) and the owner (profile id, initial and colour; none
when no profile is unlocked). `NativePortalDriver`
([`crates/guacamole/src/driver.rs`](../../crates/guacamole/src/driver.rs)) errors on `load`, keeps its own
8 slots for `read_slots` and sends `PortalChange::Placed` or `Cleared` over a bounded (64)
`crossbeam-channel` with `try_send`: a full or closed channel drops the change, counts it and logs a warn,
which costs a stale card, never a hung load. Placing the figure a slot already holds for the same owner
sends nothing (AB.21: RESUME on "resume last setup?" re-sends the whole layout, and the TV replayed the
intro of every figure still on the portal); a slot whose last change was dropped isn't skipped, so placing
it again repairs the card. The RPCS3 drivers still reload. The saved layout is the whole portal with each
slot's owner, saved for every unlocked profile, so a second kid's RESUME used to re-send the first kid's
figures as theirs: the pip moved and the intro replayed. AB.22 stops that in the server, gated on the
driver kind (`ServingApp` in [`http.rs`](../../crates/guac-server/src/http.rs)): guacamole's offer lists
only the resumer's own slots, and its load answers 409 on a slot another profile's figure holds. The
offer comes from the saved layout, not the live portal, and a kid's layout is re-saved only while they're
unlocked, so the 409 covers a saved slot another kid filled since (usually while the resumer was locked,
before the prompt), plus two phones' PLACEs racing for the same empty slot. A resumed figure refused that
way stays off, and the phone's toast says so in a kid's words, composed from its own portal view and
profile list (AB.23): "Bash stayed off the portal: Alice's Gill Grunt is in that spot." ("another
player's" when it can't name them). The product keeps both as they were: its resume reloads every slot
from the resumer's working copy, and SPEC Q105 leaves co-op resume open there.
A `PreUpdate` system
([`crates/guacamole/src/cards.rs`](../../crates/guacamole/src/cards.rs)) drains the channel into `PortalCards`
through a pure reducer, and the TV reconciles its cards from that: the portal keeps eight cells and
respawns only the one whose slot changed (The TV's UI). Failure injection works against either
app: the mock and the native driver both implement `LoadInjector` (`skylander-rpcs3-control`'s `inject`),
so `/api/_test/inject_load` drives both.

### Running guacamole on the Mac

Verdict: from `cargo`, never while the product runs (the port lock). The dmg stays product-only, and
the Windows MSI that carries `guacamole` is the bring-up's (AA.13).

Dev, from the repo root:

```sh
(cd phone && trunk build)    # same tree as the server, or the phone's stale-version overlay fires
cargo run -p guacamole       # add --features test-hooks for the /api/_test/* endpoints
```

- A dev build is Bevy's dev profile (AG.65, the root [`Cargo.toml`](../../Cargo.toml)): the workspace's
  crates at opt-level 1, every dependency at 3 (its build scripts and proc macros too), debug assertions
  on. Against 0a55f0e's opt-level 0 at 4 jobs, a cold target dir costs 3.9 times as long (660 s for
  `cargo build --workspace --all-targets`) and each feature set's first build 2-5 times; a one-line
  rebuild costs about the same (0.4-1.8 s more in `guacamole`, 2.7 s less after a change in
  `guac-script`); the runs take a half to a sixth (`cargo test --workspace` 61 to 32 s, the guacamole
  e2e 596 to 277 s, AH.16's disc tests 526 to 84 s, bit for bit the same numbers). So keep a target dir
  warm rather than starting another.
- The disc tests build under the root's `disc` profile (AQ.159): release with incremental compilation
  on, which release turns off, so `cargo test -p <crate> --profile disc --test giants_<name> -- --ignored`
  (each file's header has its line) rebuilds only what a change touched. After a one-line change in
  guacamole's binary, `giants_census`' build took 4.95-5.37 s there against release's 30.76-33.90 s,
  alternated three times each at a load of 6.8-11.6 (2026-11-01), its printed numbers and its 12.37 s run
  the same under both; a cold `target/disc/` cost 6 m 07 s at 4 jobs. Its codegen units stay at the
  incremental default, which cost the run nothing.
- Test runs take `TMPDIR` on a RAM disk (AQ.35):
  [`.githooks/ram-tmpdir.sh`](../../.githooks/ram-tmpdir.sh) makes a 2 GiB APFS RAM disk, runs the
  command it's given with `TMPDIR` on it and detaches it after, an interrupted run included.
  guac-extract's `write_file` flushed every file it saved (`F_FULLFSYNC`, about 4 ms each on the SSD)
  until AS.4 left the flush on the manifest's saves alone, and every test that extracts into a temp dir
  paid that; on the disk each flush is still called and
  answered at once. `.githooks/pre-push` runs `cargo test --workspace` through it, and the guacamole
  e2e goes the same way
  (`E2E_APP=guacamole .githooks/ram-tmpdir.sh cargo test -p skylander-e2e-tests --no-fail-fast -- --ignored --test-threads=1 --skip ios_`,
  [`crates/e2e-tests/README.md`](../../crates/e2e-tests/README.md)). Measured on the Mac, the disk's
  making (2.1-3.4 s) and detaching (0.3-0.4 s) included, alternated with the SSD under a 1-minute load of
  3-30: `cargo test --workspace` 34.5-39.6 s → 16.6-19.8 s, [`stages.rs`](../../crates/guac-extract/tests/stages.rs)
  20.7-22.8 s → 1.0 s (4.0 s at a load of 30), the e2e 277.4 and 280.9 s → 263.3 and 233.0 s; the
  disk's peak use 20.8 MiB of its 2 GiB. APFS only: an HFS+ disk's
  whole-second times fail guac-extract's
  [`identity.rs`](../../crates/guac-extract/tests/identity.rs) every run, so the script refuses one, and a disk
  it can't make or refuses runs the command on the usual `TMPDIR`. The disc tests don't take it: the ones that
  write make their throwaway extracts under `GUAC_EXTRACT_DIR`, not `TMPDIR`, and the rest read the dump
  in memory, so their command stays as it is. Mac only; every command works without it.
- It reads the dev env file the product reads (the keys are in
  [`.env.dev.example`](../../.env.dev.example)), and only these matter: `GUAC_DUMP_DIRS` (folders in the
  OS's path-list form; set, it overrides the stored folders and the TV skips setup), `GUAC_EXTRACT_DIR`,
  `GUAC_FFMPEG` and `GUAC_OUTPUT_LATENCY_MS` (The extractor; the first is required for any intro),
  `BIND_PORT` (default 8765), `DATA_ROOT` (default `data`, the interim catalogue's source) and
  `WINDOW_MODE` (`desktop` is a resizable 1280x720 window, anything else is borderless full screen on the
  primary display). A `test-hooks` build also reads `GUAC_TEST_KNOWN_DUMP` (`<TITLE_ID> <APP_VER>
  <manifest hash>`, the synthetic dump the e2e harness writes into its own scratch `.env.dev`, trusted
  beside the known table and logged as a warning). Never `RPCS3_EXE` or `FIRMWARE_PACK_ROOT`.
- State goes under `./dev-data/guacamole/` (`db.sqlite`); logs go to `./logs/`, the same daily
  `server.log` the product's dev build writes. `GUAC_MUTE` (process env, not the file, dev builds only)
  plays intros muted; the e2e harness sets it. `GUAC_TEST_POSTED_PADS_ONLY` (process env, `test-hooks`
  builds only) builds the TV without gilrs and without GameController's pads (AG.53), so only
  `/api/_test/tv/pad`'s pads connect and a pad paired with the Mac can't walk the hero ahead of them
  (AG.52); the e2e harness sets it too.
- `GUAC_SHOT_DIR=<dir>` (process env, dev builds only) renders the TV offscreen at `GUAC_SHOT_SIZE`
  (default 1920x1080) and saves a PNG each time it settles, with motion held still (`ReducedMotion`, The
  TV's UI). AA.8 checked its screens that way, because
  window captures on the locked Mac came back black. Since AB.10 a shot lands in each intro, a frame of
  the disc's own FMV, so the folder has to be outside any git checkout like the extract root; one inside
  is refused with an error and nothing is shot. `GUAC_SHOT_YAW=<degrees>` (default 0, facing the camera)
  is where on its turn each card's model holds still in a shot (AE.13), so a walk shoots a turn one run
  per angle.

Release, the build AA.11 runs on the TV:

```sh
(cd phone && trunk build --release)    # rust-embed bakes phone/dist into the binary
cargo build --release -p guacamole --no-default-features
SKYLANDER_APP_DIR="$PWD" target/release/guacamole
```

- An ECS error, a command on a gone entity or a system's panic, is logged at ERROR to `logs/server.log`
  and the TV plays on (AQ.193, chotchki's call after AR.24's crash), where Bevy's default handler panics.
  The switch is debug assertions, not a feature: a dev build panics as before, and a `--release` build
  with `dev-tools` (a playtest's) logs as this one does.
- No dev env file and no dev shortcuts: the window is always borderless full screen on the primary
  display, the data root is `~/Library/Application Support/guacamole/` (`db.sqlite`, `logs/` and, from
  the first Giants pick, `extract/`) and a first start asks for the dumps folder (Persistence and setup).
  Homebrew's ffmpeg is found without PATH (The extractor). Deleting the data root goes back to first run.
- The catalogue's `data/` resolves next to the executable (`paths::app_data_root`) and `target/release/`
  has none, so `SKYLANDER_APP_DIR` points it at the checkout. Without it there's no
  [`figures.json`](../../data/figures.json) and the TV shows the server-error screen.
- Measured 2026-10-18 (AA.6): 1 min 44 s cold on the M3 Max, 111 MB unstripped. Its first run on the TV
  is AA.11.

### G1: one app

At G1 (`guacamole` plays one game end to end) `guacamole` becomes the only thing this repo builds and
ships. The product binary leaves, and with it everything RPCS3 in what ships: `rpcs3-patches/` P1-P8 as a
product series, `rpcs3-control`'s product drivers (IPC and UIA), the nested-app bundling and signing, the
Win32 `SetWindowPos` tiling, the macOS CALayerHost embed (`crates/server/src/compositor.rs`),
`crates/sky-parser` and the wiki data the product's phone UI still reads. (`crates/nfc-reader` is gone
before AA, with AD on the product track.) The TV launcher surface (the QR badge, `BadgeRig` in
`crates/server/src/badge.rs`) is rebuilt as Bevy meshes and materials before then.

It leaves what SHIPS, not the repo. The RPCS3 submodule plus a dev-only patch series stay as the oracle,
built on dev machines and never shipped, until G2 (parity) retires them.

Nothing is lost on the HTPC. G1 stops BUILDING the product, it doesn't uninstall it: the controller
already installed there is frozen and keeps playing Spyro's Adventure, Swap Force, Trap Team,
SuperChargers and Imaginators until Guacamole covers them. One catch the MSI brings: the installer
upgrades in place (`MajorUpgrade` under one `UpgradeCode` in `wix/main.wxs`), so a G1 MSI that carries
only `guacamole` under that code would remove the controller. AN's packaging has to keep it installed;
how is AN's call when it's proposed.

## Persistence and setup

Verdict: `guacamole`'s own SQLite database, under its own data root, holds everything worth keeping, and
nothing else on disk is precious. Backing up the family's progress is copying one file.

- In it: profiles and PINs, per-profile figure instances (Figures), per-profile story saves (one per
  profile per game), achievements and settings (the dumps folders, the port, the pairing key). It starts
  in AA with the profiles and settings and grows a table set per rung (the figure store at AH).
- Its own file, never the controller's (Decisions, third batch). The controller installed on the HTPC
  opens its `db.sqlite` through `sqlx::migrate!` at its defaults, which refuses a database carrying a
  migration the binary doesn't know, so one Guacamole table in that file would stop the controller the
  kids still use for the other five games from starting. `guacamole` never opens the controller's
  `db.sqlite` or `config.json`, and its migrations are a set of its own, so nothing it adds can reach the
  controller's file even through the product binary it ships beside.
- Two migration sets (AA.1, AA.5). `ProfileStore::open` runs whichever `Migrator` the caller passes to
  `boot`. The product passes its own three (`crates/server/migrations/`, frozen), `guacamole` passes
  `setup::MIGRATOR` (`crates/guac-server/migrations/`): the product's three folded into one file, same
  tables (`game_display_modes` included, because the store queries it), plus a `settings` table. A test
  runs the store's queries against a database migrated by each set, so the two can't drift apart unseen.
- Settings live in that table: the dumps folders, the port (8765; only the dev `BIND_PORT` changes it,
  since nothing writes the stored one yet) and the pairing key, 32 random bytes made on the first start
  and stored only once the server came up, so a second copy that lost the port never writes one. AB
  added `ffmpeg_path` and `output_latency_ms` (0 to 1,000 ms), which nothing in a release build writes
  yet (The extractor). Its loader
  ([`crates/guac-server/src/setup.rs`](../../crates/guac-server/src/setup.rs)) writes nothing: it
  opens an existing `db.sqlite` read-write only so SQLite can roll back a crash's hot journal, and a
  database with no `settings` table reads as never set.
- Profiles aren't copied over. The kids set theirs up again in `guacamole` (name, colour, PIN, through the
  phone's existing create-profile flow), and each app keeps its own from then on.
- Where: `~/Library/Application Support/guacamole/` on macOS (the target until the bring-up) and
  `%LOCALAPPDATA%\guacamole\` on Windows (machine-local, because the gigabyte extract dir lives under it
  and doesn't belong in a roaming profile), a root separate from the controller's on either OS (its
  `%APPDATA%\skylander-portal-controller\` on Windows). Dev uses `./dev-data/guacamole/`, gitignored with
  the rest of `./dev-data/`. `paths::guac_data_root` picks it and `boot` takes it as the runtime root,
  so the product's root doesn't move.
- Not in it, and not needed anywhere: `.sky` working copies, `scanned/`, RPCS3 savedata, PS3 firmware or
  RPCS3's config. No files to copy around.
- The extract dir is a regenerable CACHE, `extract/` under the data root in release and a path outside
  the working tree in dev (the hard rule says why). Delete it and `guac-extract` rebuilds it from the
  dumps, as it already does after a layout or IR change (The extractor), so nothing in it gets backed
  up. The local Enhanced pack is the same kind of cache.
- Story saves start fresh, like figures. The kids' RPCS3 Giants saves aren't imported.
- Story saves (AS.38, AU.3, AU.4): `story_saves`, one row per profile per game per save layout, holding
  what the original's save scripts save by the names they give it (each save param's fields, the
  adventures in the order `level flags` indexes them) as JSON. The profile unlocked on the phone that
  started the game is the host, and only its save is written. A row of another layout is kept, logged
  and ignored, the profile playing on fresh with its new save beside the old one. The original's save
  system runs on the VM against it, and a later session resumes where the title's load of the save
  goes: chapter 1, then level 214 once chapter 1 is done, then the hub's stage one past the hub's
  unlocking chapters done (210, 202 and 211)
  ([`story_save.rs`](../../crates/guacamole/src/story_save.rs) has the reading). A phone's quit makes the
  pause menu's Quit Game save first and the level comes down once the store has it, 5 s at most (AU.15).
  The layout is pinned (`1:50eea71a` on the 01.00 disc) because every row is keyed by it: a reading that
  moves it takes a `FORMAT` bump.
- Setup asks one thing: where the disc dumps are. No RPCS3 path, no PS3 firmware, no figure pack and no
  `games.yml` scan. Guacamole identifies each dump itself and offers the games it can play. AA reads
  TITLE_ID from `PARAM.SFO` and nothing else; the extractor's identity key (The extractor) is AB's.
- The scan (AA.5, `dumps::scan`) looks in each chosen folder and up to two levels below it for
  `PS3_GAME/PARAM.SFO`, reads at most 64 KiB of each and reports a chosen folder it couldn't list or an
  SFO it couldn't read instead of skipping it. A subfolder it can't list is skipped without a word (a
  volume root holds system folders nobody can list), so a dump behind one goes missing silently; choosing
  the folder that holds the dumps, not a drive above it, keeps every listing failure on screen. Every
  dump it finds is listed by title; only Giants is offered (the Native table).
- The setup flow (AA.15). With no folder stored, the TV's Setup screen opens a native folder picker by
  itself after 1 s (`rfd` 0.17.2, a sheet on the window awaited from a Bevy task, so frames keep running),
  and its "Choose the folder" button, focused as the screen appears, opens it again: a pad's bottom face
  button, Enter, Space or a click on the button, never a click beside it (The TV's UI). A pick stores the
  folder whether it holds Giants or not and replaces the server's game list in place (the phone sees
  Giants without a restart). With Giants the TV shows Found, every dump by title, for 8 s or until its
  focused "Continue" is pressed, then the join code. Without it, NoGiants lists what it found plus any
  `Couldn't list` / `Couldn't read` lines and offers the picker again through its own "Choose the folder"
  button. Later starts skip Setup and rescan the stored folders: the join code while they still hold
  Giants, NoGiants when they don't (a no-Giants pick, an unmounted drive).
- The fallbacks, for a picker that won't show (whether it opens above the fullscreen window is AA.11's
  question). `guacamole --setup` asks with a plain dialog on the main thread before the window exists,
  stores the pick and starts on Found, or NoGiants when the pick has no Giants (a cancel keeps the stored
  folder). `guacamole --setup <folder>...` stores without any picker, prints each dump by title, whether
  Giants is ready and whether the dev `GUAC_DUMP_DIRS` overrides it, then exits (1 when a folder can't be
  stored, nothing stored). That report goes to stdout only; the log gets the dump count and whether
  Giants is there. A Windows release build has no console, so there the per-dump lines go nowhere (the
  bring-up decides whether to attach the parent console).
  Nobody has looked at either dialog yet (the display was locked through AA.15); that's AA.17.

## The six games

Three engine families. The surprise is Spyro's Adventure: the PS3 build is XPEC's port on their own
engine, not Toys for Bob's Alchemy. Measured by reading the discs (archive and IGZ headers, magic bytes,
PARAM.SFO), not taken from the wiki.

| Game | Engine | Container | Logic | Meshes | Physics / SPU | Audio | Video |
|---|---|---|---|---|---|---|---|
| Spyro's Adventure BLUS30779 | XPEC "Lux" port | loose `.lxb/.str/.apk/.lsa/.fnt` | Lua 5.1 (138 plaintext files) + native + `.lxb` trigger graphs | `.str`, encoding unknown | no Havok; SPURS jobs of unknown purpose | Wwise | Bink 1 (66) |
| Giants BLUS30968 | Alchemy + TfbTool | IGA v0x08 (LE header, LZMA), IGZ v6 | native + tfbScript op graphs | `igPS3EdgeGeometry` | Havok 2011.2, probably on PPU; 20 SPU ELF images, all FMOD, plus Sony Edge's SPURS jobs inside the EBOOT | FSB5 MPEG | Bink 1 `.mov` (61) |
| Trap Team BLUS31442 | Alchemy + TfbTool | IGA 0x0B LE, IGZ v8 | native + tfbScript | Edge | Havok 2013.1; FMOD on SPU | FSB5 | Bink 2 `i` (53) |
| Swap Force BLUS31076 | Alchemy + VV Laboratory | IGA 0x0A BE `.pak` (zlib), IGZ v7 | VVL (VV's .NET-like IL) | Edge | Havok 2012.1 + `.hkb` behavior graphs; 33 SPU images incl. Havok | FSB5 | Bink 2 `g` (72) and `f` (17), Bink 1 (5) |
| SuperChargers BLUS31545 | Alchemy + VV Laboratory | IGA 0x0B BE `.pak` (LZMA), IGZ v9 | VVL | Edge | Havok 2014.1; 31 SPU images | FSB5 | Bink 2 `i` (86) and `f` (1) |
| Imaginators BLUS31600 | Alchemy + VV Laboratory | IGA 0x0B BE `.pak` (LZMA), IGZ v9 | VVL | Edge | Havok 2014.1; 31 SPU images | FSB5 | Bink 2 `i` (133), Bink 1 (1) |

The Video column counts movies by their first four bytes, not their names (openspec AW.7: 495 files, 569,841 frames; [`bink/README.md`](bink/README.md) has the sizes and tracks). Every one of them decodes with `guac-bink`, our own decoder since AW, each frame and each sample measured against a reference (The extractor, guac-bink and the bink verbs).

### The whole-disc census (2026-12-07)

chotchki asked whether the later games' engines are "straight additive" over Giants'. They are not. Read off all six discs in place (18,392 files; every archive opened, 16,310 of 16,310; type names and sizes from every IGZ, 372,556 files; nothing decrypted, no emulator), the table above holds, and three things are now counted where they were sampled:

- **Trap Team is Giants' engine a version on.** Same folders, same archive and object-file family. Giants' script layout applied unchanged to Trap Team's 1,343 level files reads 12,163 scripts and 3,792,497 op positions with the same 44 op classes and no violation (Giants under the same code: 14,207 scripts, 4,617,339 positions, none). All 55 script class names are on both discs at the same size; 52 mark the same reference offsets, and the two RHS stacks moved their class word by 4 bytes. Of Trap Team's engine-member references, 396,183 of 402,164 (98.5%) go through pairs Giants' disc already uses; 156 pairs are new, 65 of them in 13 new namespaces. That is a count of names, not of behaviour. Nothing of ours reads the disc today: every container refuses the new version (IGA 0x0B, IGZ v8 with 27-bit offsets on 181 of its level files), 25 of the 170 type names shared with Giants changed size and 153 are new (the scene walk and the materials fork: `igSpatialNode` is gone, `Entity`, `Drawable` and 64 `C*Material` types arrive). Its movies are Bink 2, which the ffmpeg here doesn't decode (`guac-bink` has since AW: What carries past Giants), and 34,410 of its sound banks use FSB codec 7, which we have no decoder for.
- **Swap Force, SuperChargers and Imaginators share the asset layer and nothing above it.** Archives, object files, textures, Edge meshes, FSB5 and Havok packfiles are the same families at other versions (big-endian IGA; IGZ v7 and v9; Havok 2012.1 and 2014.1, the last with `hknp` in place of `hkp`). No file among their 353,571 object files names a tfbScript class: logic is 541, 1,808 and 2,900 `.vvl` files with .NET-shaped metadata, Havok Behavior graphs and an entity model. The types they share with Giants' 200 are 54, 40 and 41, every one an `ig*` class. SuperChargers and Imaginators are one engine (3,855 shared type names, every container version the same), though Toys for Bob built the second.
- **Spyro's Adventure on PS3 shares no game format with Giants.** Giants is not additive over this disc; its ancestor is Toys for Bob's own Wii build, which isn't on the shelf.

What carries to every game is what isn't a Giants format: the extract framework, `guac-ir`, the server, the phone, profiles and saves, the TV's own UI, the physics seam, the oracle harness. What carries to Trap Team as well: the script VM with an operand arm, most of the host's members, and the readers with a version arm each. The other four need a second script VM and host model.

The order this suggests after Giants: Trap Team; then SuperChargers and Imaginators as a pair; Swap Force and Spyro's Adventure each a project of its own. Unknown still: Trap Team's field layouts for the changed and new types (its EBOOT's static tables or the public metaobject dump would settle them), whether a member of the same name behaves the same (only the oracle says), VVL's instruction set, and whether `guac_formats::edge` decodes the later discs' segments.

### Giants in detail

- Disc: 964 files, 18 GiB. 294 `.arc` (11.2 GiB) and 599 `.bld` (3.7 GiB), all IGA; 61 `.mov`.
- IGA v0x08: a 0x34-byte header that is LITTLE-endian even on PS3, 12-byte file records
  `{offset, size, blockWord}`. `blockWord` 0xFFFFFFFF means stored, otherwise the top nibble is the codec
  (2 = LZMA) and the rest is the first slot in one of three block tables, picked by entry size: u8 small up
  to 0x7F sectors, u16 medium up to 0x7FFF, u32 large past that. Data comes in 0x8000-byte chunks and an
  entry of n chunks uses n+1 slots: slot j is chunk j's start in sectors from the entry's offset, with the
  table's top bit set when the chunk is compressed, and slot j+1 is its end. A compressed chunk is a u16
  packed length + 5 bytes of LZMA props + raw LZMA1; a chunk LZMA would grow is stored raw (1,384 on
  Giants), so NOT every chunk of an LZMA entry is LZMA. Header flags are 0 on all 893 archives. `.arc` entries are stored, `.bld` entries are LZMA. A ~150-line reader opened every archive
  on all five Alchemy discs (16,310 of 16,310, 0 errors) and 522 random compressed entries decompressed to
  exactly their declared size. Cross-checked against [igArchiveLib](https://github.com/LG-RZ/igArchiveLib)
  and [igArchiveExtractor](https://github.com/NefariousTechSupport/igArchiveExtractor). Landed as
  `guac_formats::iga` (AB.3), which reads v0x08 only and refuses every other version by name: all 893
  Giants archives open, 81,051 stored entries in the `.arc`s and 4,259 LZMA entries in the `.bld`s
  (214,944 chunks, no other codec), and every LZMA entry unpacks to its declared size (144 s release with
  `GUAC_IGA_SAMPLE=all`; the default run samples 200).
- Inner content: 85,310 entries, 17.56 GiB decompressed, of which 9.8 GiB is duplicate by name (every
  level and character bundle is self-contained). 79,509 FSB5 banks (the streamed sounds: every voice
  line in twelve languages, the music, the ambience; AR.1), 599 `level.bld` (one IGZ each), 1,542
  texture IGZ, 3,660 language packs.
- tfbScript: character behavior (attacks, upgrades, projectiles) is serialized as op graphs inside IGZ
  (`ScriptSet`, `OpCodeList`, `OpUseMacro`, `OpMacroInterface`, `OpMacroParameter`, `OpCheckValue`,
  `OpDefineMacro`, `OpFlowMacro`, `OpFlowBuiltInBehavior`, `RHSValueStack`). The structure is documented
  for the Wii build by
  [Skylanders Giants in Spyro's Adventure (Wii)](https://github.com/xirba13/Skylanders-Giants-in-SSA)
  (`xirba13`, one commit, 2026-10-06), a tools-only Python project that ports the
  eight Giants plus four variants into Wii SSA by rewriting Giants' IGZ v6 files into SSA's v5. Its
  `docs/FORMATS.md` ("Character scripts") is the write-up. What it documents: a script is an `OpCodeList`
  whose ops carry a control word counting the ops in their block; op objects are SHARED across positions
  (one `OpFlowBuiltInBehavior` serves 326 positions in Tree Rex's script); a macro call is `OpUseMacro` →
  `OpMacroInterface` → one `OpMacroParameter` per argument → `OpFlowMacro`; expressions are binary nodes
  (+ - * /); comparisons are codes 0-5; an else is an `OpAbstractFlow` jump; engine members are named by
  FNV-1a hashes. Every offset it gives is for the PAL Wii discs it pins by `main.dol` hash (SSA `SSPP52`
  revision 2, Giants `SKYZ52` and `SKYP52`; other regions and revisions untried, by its own account), so
  nothing about BLUS30968's layout is verified. Some of its helpers read a Wii SSA decompilation nobody
  could find (Open question 2). Other tfbScript reading aids, none checked against Giants:
  SkydraHeavy's C# class stubs (`OpUseMacro.cs` and kin) and two write-ups for Madagascar 2, an older Toys
  for Bob game ([mad2projects](https://github.com/unix-supremacist/mad2projects) `docs/SCRIPT_FORMAT.md`,
  [madagascar-game-asset-tools](https://github.com/MaxStache/madagascar-game-asset-tools)
  `packages/tfbscript/FORMAT.md`). The VM is the documented half; the native built-ins and engine members
  behind it aren't, and they're where the reverse engineering is.
  MEASURED on BLUS30968 (2026-10-18, a read-only census over all 5,801 IGZ through `guac-formats`, 0
  errors; tool and tables in the research dir, outside the repo): every script offset the Wii project
  gives holds on PS3, and the EBOOT's registry names the fields behind them (`_branchPC` is its control
  word). 14,207 scripts (one `tfbScriptInfo` → one `OpCodeList` each, named by its `.ai` source path),
  4,617,339 op positions over 2,596,478 shared op objects, 44 of the 61 registered op classes on disc
  (the debug ones, `OpPrint`/`OpComment`/`OpBlock`/`OpIfElse`/`OpFlow`, never appear). Every script runs
  on at least one actor through `Placement._script` (34,781 actors). `OpFlowBuiltInBehavior` turned out to
  be the `flow continue` block terminator, one object per scripted file, so counting it measures nothing
  native. The real built-in surface is the ENGINE MEMBERS: named get/set/reset properties the EBOOT
  registers (592 across 67 classes, each with a measurement type, units and a min/max), imported by
  (FNV-1a of the lowercased member name, FNV-1a of the namespace); the disc uses 414 of them in 66
  namespaces, 553,024 references, UI sprites alone 18%. Most game logic is script macros
  (`global.bld` carries 1,080 `OpDefineMacro`, the disc 212,525 `OpUseMacro` calls), not native code.
  Control flow is a program counter over the op array with relative forward skips, and 21,774 else-if
  skips cross the end of their enclosing block, so the VM steps a PC rather than walking a tree. The phone
  portal plugs in at the `redoctane*` members.
- Audio (AR, measured 2026-10-31 over the whole disc, [`ar-audio-core`](../../openspec/changes/ar-audio-core/tasks.md)):
  108,959 FSB5 v1 banks, every one a single MPEG sample (MPEG-1 Layer III at 320 kbit/s, or MPEG-2 Layer
  III at 160 kbit/s at 16 and 24 kHz), 87.9 h in all, 105,192 mono and 3,767 stereo, 44.1 kHz for
  90,621, then 32 kHz 15,523, 48 kHz 1,641, 24 kHz 1,144; no PCM, ADPCM or ATRAC3 anywhere, so every
  bank remuxes to an MP3 in our own code. FMOD pads frames with zeros, and 74,500 banks run a few bytes
  into one more frame the bank's sample count stops before; with that frame left out every bank's frames
  hold exactly its count. A bank lives in one of two places: a sound effect's inside the IGZ that names
  it, as a `tfbSoundDataInfo`'s `_data` (29,450), a voice's, music's or ambience's in the archive's
  `.arc`, found by its path (79,509; `_streamArchiveHash` names it too, by a function not found). There
  are no FMOD event files on disc: a sound is a `tfbSoundInfo`, a sequence on `ClonedSequence` as a clip
  is, which scripts start and stop as they do clips, its volume, randomness, falloff, category, priority
  and limits fields and bits AC.4's registry and the members' getters name (AR.3). A sound reaches a
  voice through the language pack loaded beside its file (an import in the `level.bld` namespace, a
  1-based position in the pack's root list); each archive's twelve `<LANGUAGE>.pak` holds a data info
  per line at the same position, a pack other than English's streaming from the line's language
  folder. All 38,283 sounds on the disc resolve to a bank. The music is ordinary streamed sounds in the
  `Music` category (AR.4): level 213's ten, 48 kHz stereo, its four 129 s beds looping their whole
  recording (no loop chunk on any), played by the level's own `Music_Level_Controller.ai` and
  `snd_*_watcher` scripts through `global.bld`'s `Music - Play Music`, which fades on `soundinfo.volume`
  and syncs to the beat (145 BPM) off the sequence members.
- Video: 61 Bink 1 `.mov` at 1280×720: 48 per-character intros named by character (`eruptor.mov`), one
  per playable character; 11 FMV (`fmv01`-`fmv12`, no `fmv05`); 2 logos. FFmpeg decodes Bink 1 (probed on
  a Giants file), and so does `guac-bink` since AW, byte for byte with it on every frame of all 133 Bink 1
  movies on the six discs (AW.10). Tracks, from AB.5's census: fmv01-fmv04 and fmv06-fmv11 carry 13 44.1 kHz
  `binkaudio_dct` tracks each, 12 mono (presumably per-language voice) plus one stereo track with Bink id
  0x0 (probably the music and effects bed, unverified); fmv12, both logos and all 48 intros carry one
  stereo track (id 0x0; 2 of those 51 at 48 kHz, the rest 44.1 kHz), so an intro's voice is its only track.
  Frame rates are 2997/100 on 23 files, 30/1 on 14 and odd rationals from 30000/1001 to 32.72 on the other
  24, and the transcode keeps each one.
- Census (AB.5, `guac-extract census`, 3.6 s): 964 files, 19.32 GB (every file under the dump, so
  `PS3_DISC.SFB` and `PS3_UPDATE` too; the identity hashes USRDIR alone). 893 little-endian IGA, 61
  Bink 1, 3 PNG and one each of the EBOOT (SCE), PARAM.SFO, PS3_DISC.SFB, LIC.DAT, TROPHY.TRP,
  PS3UPDAT.PUP and `alchemy.xml`; inside the IGAs 85,310 entries, 79,509 FSB5 and 5,801 IGZ, none
  unknown and none failing to read. No file or entry has an unknown magic and the EBOOT is the only SCE
  container, the evidence behind The extractor's "only the EBOOT is encrypted". The `#[ignore]`d
  [`census_dumps.rs`](../../crates/guac-extract/tests/census_dumps.rs) fails on any file across the dumps
  it's given that's neither flagged nor allowed, and on Giants on any unknown entry or unread archive.
- EBOOT: an encrypted SELF, 5.65 MiB of `.text` (~1.48M PPU instructions), 277 imports from 22 libraries.
  Decrypted, Ghidra counts 20,511 functions (RE toolchain). Stripped, but RTTI typeinfo strings, 115
  `*MetaField` reflection names, engine API names (`igPlatformVisualContext::drawEdgeGeometry`) and the
  reflection registry's static tables (989 types, below) survive. Sony Edge's SPU jobs ride inside it as
  SPURS job binaries, not ELFs: `EdgeGeometry` (its compress and decompress sources named in its strings),
  then `ShaderPatching` and `IntraMeshSorting`.
- Figure → asset: character archives are keyed by DECIMAL toy-type id, `character/009_eruptor.arc` ↔
  toy type 9, with variant suffixes (`_legendary`, `_alt`, `_dark`, `_red`). A placed figure resolves to
  its archive by filename, except where a toy type has no archive of its own number (five on Giants: Dark
  Spyro, toy 28, rides `016_spyro_dark` and four Legendaries ride `NNN_*_legendary`; next bullet).
  `character/` holds 227 files: 68 character `.arc`/`.bld` pairs, the card-game archives and a few UI and
  puzzle bundles.
- Figure → intro (AB.6, AB.15): intros are named by character and archives by toy type, and the bridge is
  the voice-over name in each character archive's entry list. Entry names run
  `…/champion_audio/<folder>/[<language>/]vo_<name>_<line>.wav/…`, and the name is the most common first
  `_` token of the `vo_` stems, extended a token at a time while more than half the stems under it carry
  the same next token short of their line number; underscores stripped, it names the movie. ALL 48 map by
  disc, none by the catalogue-name fallback and none twice; the 13 movies left over are exactly
  fmv01-fmv04, fmv06-fmv12 and the two logos. The read-only probes got 41 and 44, missing every
  folder/name mismatch (`spectrum`/`flashwing`, `whale`/`thumpback`, `djini`/`ninjini`,
  `spark`/`sprocket`), and a stricter every-stem rule got 46, tripped by 031's minion lines
  (`ghost_eater`, 28 of its 268 `ghost_` stems) and 019's misnamed `vo_trigger_character_specific_NN`.
  The five figures on a toy type of their own share their base's intro (`Variant { base }`): 28 Dark
  Spyro and 416 Legendary Spyro → 16, 404 Legendary Bash → 4, 419 Legendary Trigger Happy → 19, 430
  Legendary Chop Chop → 30. The index reads 31,267 voice-over entry names from 68 `.arc`s in 0.3 s;
  an entry name over 1,024 bytes is skipped and a stem over 128 bytes or 16 tokens isn't one, so a crafted
  archive can't blow up memory or the token walk.
- Roster: 48 playable characters by the intro count (one intro each), plus variants. Giants also plays
  SSA-era figures (origin-game-and-later rule, `crates/core/src/compat.rs:48`). The disc's roster is the
  catalogue the phone offers (Figures).

#### IGZ v6 (AC.5)

Verdict: every IGZ on the disc parses with nothing guessed. `guac_formats::igz`
([`crates/guac-formats/src/igz.rs`](../../crates/guac-formats/src/igz.rs)) reads Eruptor's 29 (`009_eruptor.bld`
+ `.arc`), all 158 character `level.bld` (512,595 objects) and `permanent/global.bld`'s 13 with 0 failures,
and the tfbScript census read all 5,801 through it.

- Big-endian, 32-bit pointers. `IGZ\x01` + version 6, then a section table from 0x10: 16-byte entries
  (offset, size, alignment, memory pool) ended by a zero offset, where a placeholder section (size
  0xFFFFFFFF) has no bytes. Section 0 holds the fixups: magic and version again, the first record's offset
  at +0xC, the record count at +0x10, then records of (kind, 0, 0, count, length, data start). v6 numbers
  its kinds where v7+ uses 4CC tags.
- A location is `(data section << 24) | offset`, data section 0 being the one after the fixups. Location
  lists are nibble varints, low nibble first (3 data bits plus a continue bit), each value v stepping
  v × 4 + 4 bytes.
- An object opens with its TMET index (the vtable word, in a file) and its reference count as written (1
  or 2). RVTB lists the objects and MTSZ is the step to the next one.
- A memory ref is 8 bytes, a size word then a pointer. Present: bit 31 set, the size word unmarked and the
  pointer marked kind 6, the byte count in bits 0-26 and the alignment 4 << bits 27-30 (4, 16 and 128
  seen). Null: bit 31 clear and kind 0xF on the size word, which isn't always 0 (`global.bld` has 3,022
  null refs at 0x7 and 324 at 0x10000007). Anything else is refused on read. A probe over every memory-ref
  and vector field the registry declares found 234,179 present refs, all with unmarked size words, and
  86,668 null ones, all marked 0xF. A vector is a count plus a memory ref (12 bytes).
- The runtime rewrites kind-0xF words (AC.14, from the June savestate): an untouched null ref's size word
  reads 0x11 in memory where the file has 0 (0x10000011 for 0x10000000), while present size words keep bit
  31. What the 0x11 means is open, and nothing we read depends on it.
- The loader works IN PLACE: the tutorial's `level.bld` data section (70,834 objects) sits in guest memory
  at the file's RVTB offsets, nothing copied or re-stepped.
- External refs by hash are FNV-1a32 (namespace `metaimages` = 0x843CD0C2, brute-forced).

Every fixup kind on the disc, with AC.5's census as entries in files (blank: not broken out for the
`level.bld` run):

| Kind | Name | What it is | Eruptor's 29 IGZ | 158 character `level.bld` |
|---|---|---|---|---|
| 0 | TMET | type names | 247 in 29 | |
| 1 | TSTR | the names EXNM indexes | 28 in 1 | |
| 2 | EXID | imports by hash, (object, namespace) FNV-1a32 pairs | 175 in 17 | |
| 3 | EXNM | imports by name, (namespace, name) TSTR indexes | 27 in 1 | |
| 5 | RVTB | the objects, a location list | 6,769 in 29 | 512,595 |
| 6 | | pointer words (object refs, memory-ref data) | 14,758 in 29 | 1,237,825 |
| 7 | | import words, `0x80000000 \| EXID index` | 676 in 17 | 54,493 |
| 8 | | unknown, below | 29 in 29 | 158 in 158 |
| 0xA | TMHN | memory handle blocks, (size word, location) | 60 in 17 | |
| 0xB | | memory handle words, a TMHN index | 60 in 17 | |
| 0xC | MTSZ | instance size per TMET entry | 247 in 29 | |
| 0xE | RSTR | string pointer words | 4,960 in 13 | 367,218 |
| 0xF | | size words of NULL memory refs | 922 in 13 | 47,681 |
| 0x10 | | named external refs, `0x80000000 \| EXNM index` | 3,103 in 1 (1,742 unflagged) | 262,747 (146,754 unflagged) |

- Kinds 4, 9 and 0xD never appear.
- Kind 8 stays OPEN. Giants writes it in every IGZ (5,801 of 5,801), always count 1 and one big-endian word,
  0x00000004, which equals the first object's location (always 4), so a location and a constant can't be
  told apart on this disc. It isn't a nibble list either: that reading needs a non-zero padding byte, and
  none of 8,865 real lists has one. Nothing reads it; the parser keeps it raw and counts it.
- Kind 0x10 is named external refs through EXNM: metaobjects (namespace `metaobject`) plus 208 named
  object imports in the character `level.bld` (148 SpriteInfo, 16 StringInfo, 12 ActorInfo, 12 LightInfo,
  10 ScriptStructure, 7 ValueInfo, 3 ParticleInfo). A word without the 0x80000000 flag (script types only)
  stays unresolved (`Ref::UnresolvedMeta`); no gate type uses kind 0x10, so it went no further.
- The parser refuses instead of guessing: a non-zero word no fixup marks, a word two kinds mark, any marker
  on an object's type word, a dangling pointer or one into a placeholder section, an out-of-range import,
  handle or EXNM index, and a null ref with a pointer.

#### Field layouts: the static registry (AC.4, AC.14)

Verdict: the files don't carry field layouts, and recovering them needed neither a memory dump nor
statistics. The EBOOT registers every type from STATIC tables, readable straight out of the decrypted ELF,
and the live registry agrees field for field.

- How a type registers: one call per class with (meta slot, the parent's registration descriptor,
  constructor, name, instance size, a field-registration descriptor). The field function appends a static
  array of field-kind descriptors, then sets names, per-field key slots and u16 offsets from three more
  static arrays. A constant-propagating scanner (RE toolchain) reads every such call in 0.8 s: 989 types,
  609 with fields of their own. The per-field details (an object ref's target type, a memory ref's element
  kind, array counts, bitfields, defaults) were read in Ghidra for the gate's types only.
- Checked against the disc (AC.4): all 163 types the 158 character `level.bld` use are registered, 158 with
  MTSZ equal to the registry size, and 1,346,793 reference fixups over 512,595 objects land on a reference
  field the registry declares, 0 misses.
- Confirmed live (AC.14), off the June savestate's memory read through the reflection system's own
  registered layouts: 980 of 989 types are live (9 register lazily, none a gate type) and all 980 agree on
  name, size, parent, field count and order. Own fields agree on 979 (the odd one,
  `tfbSoundInfo._categoryInfo`, is a static the scanner labelled by its storage kind). The gate's 35
  readers make 272 field reads and 272 of 272 match live offset, size and kind. No Rust constant disagrees.
- AC.4's open question 2 is CLOSED. Five types are 4 bytes bigger in every file's MTSZ than registered
  (`igAlphaStateAttr`, `igBlendStateAttr` and `igDepthWriteStateAttr` 0x14 vs 0x10, `igCullFaceAttr` 0x18 vs
  0x14, `RHSReferenceStack` 0x30 vs 0x2C). Since the loader works in place, the tail sits in memory exactly
  as on disc (3,768 of 3,768 objects), no fixup marks it and nothing reads it: step objects by the file's
  MTSZ, read fields by the registry. None is a gate type.
- In Rust: `guac_formats::igz::layouts`
  ([`crates/guac-formats/src/igz/layouts.rs`](../../crates/guac-formats/src/igz/layouts.rs)), tagged
  `IGZ v6 / BLUS30968 01.00`, for the gate's types only. A reader refuses another type, an MTSZ size off the
  registry and a fixup on a word its layout doesn't read as a reference.
- How a hero hangs together, which is where AE starts: `tfbPhysicsModel` → `_tfbBody` (a `tfbPhysicsBody`
  whose `_data` is the Havok skeleton packfile) → `_node` (the `igActor2` scene graph) →
  `igBlendMatrixSelect` palettes → `tfbRuntimeTechniqueInstance` → `igEdgeGeometryAttr` → the
  `igPS3EdgeGeometry` segments. Beside it `_combinerPrototype` → `igSkeleton2` (the Alchemy skeleton and the
  inverse joints the palette indexes), and `_animationSet` → `AnimationInfo` → `tfbPhysicsAnimation`, whose
  `_data` is a Havok clip or a `0xDEADBEEF` lip-sync block. Eruptor: 34 `igSkeleton2` bones, 33 inverse
  joints, 2 meshes over 3 segments, 44 `igImage2` in `level.bld` (the `.arc` beside it adds 16
  upgrade-screen textures, 60 in all), a 185-slot clip table with 32 filled.

#### Textures (AC.6)

Verdict: `_tile` is RSX's swizzle, all 4,527 character `igImage2` convert to KTX2 with their original
blocks (`guac_formats::texture`, [`crates/guac-formats/src/texture.rs`](../../crates/guac-formats/src/texture.rs):
our own writer, BC1_RGBA_UNORM, BC3_UNORM and R8_UNORM with an `rrr1` swizzle), and every one of Eruptor's
images his captured frames bind is exactly what RSX was given, level for level (AC.15).

- Five metaimages across the character archives: `dxt5_tile_big_ps3` 2,158, `dxt1_tile_big_ps3` 1,283,
  `dxt5_big_ps3` 1,056, `dxt1_big_ps3` 20 and `l8_tile_big_ps3` 10, all depth 1 with one image. DXT maps 1:1
  onto BC1 (RSX honours DXT1's one-bit alpha) and BC3.
- The bytes decided `_tile` (the EBOOT's format table only pairs each canonical format with a `_big_ps3`
  and a `_tile_big_ps3` name). Every tiled image is power-of-two (3,451 of 3,451) with its levels packed and
  no row padding, every linear one is single-level and not power-of-two (1,076 of 1,076, a tight pitch),
  and the pixel block is the mip chain rounded up to 128 bytes on all 4,527. That's RSX's swizzled layout
  vs its pitched one.
- RSX ignores the swizzle for DXT, so tiled DXT blocks still run in rows (smoother as rows than as Morton in
  2,913 of 3,431 images). L8 under the swizzle IS Morton-ordered: all 10 `l8_tile` come out as two
  identical rows after the unswizzle and not as stored.
- Blocks are already in BC byte order, so the endian fix is the identity: read little-endian, 18,101,440
  of 18,101,440 DXT5 colour blocks with distinct endpoints are four-colour.
- Rows are stored bottom up, OpenGL's lower-left origin (AE.31). On every image whose way up shows (the 123
  portraits, the PS3 triangle glyph, the level-up arrow, the level-select shots with their sky under the
  ground) the first stored row is the bottom, and the left and right arrows still point left and right, so
  it's a flip, not a turn. The game's own frame agrees: on an oracle screenshot its HUD draws Eruptor's
  portrait with the last stored row on top (the decode reversed correlates 0.992 with it, as stored 0.668,
  AE.31's review). RSX samples that first row at v = 0 (AC.15 and AC.21 below bind the stored bytes
  unchanged, his portrait among them), so KTX2 keeps the stored order and the disc's UVs read what the
  original does. Only an image file reverses the rows: the portraits' PNGs, whose stored order put every
  figure on the phone upside down until AE.31.
- An image of no whole 4x4 blocks is stored decoded (AH.244): RSX takes a DXT image at any size and a
  GPU doesn't (wgpu refused the level-up's arrow, 109 x 128, on AH.87's first TV run), so the extract
  writes such an image as an RGBA8 KTX2 (R8G8B8A8_UNORM, every level through `Texture::rgba8`) at its own
  size, not padded to whole blocks and squashed. 2,306 of the disc's 58,485 `igImage2` are such, nearly all
  UI (pause sprites, portraits on the HUD's sheets, upgrade art at 512 x 118); of the 1,048 textures an
  extract holds, the arrow is the only one.
- Confirmed in the June savestate's RSX state: 1,092 resident `igImage2` are byte-identical to their file
  blocks and equal level for level after our untile, and 22 texture-unit states over 18 `_tile` DXT images
  (seen across the ring's draws, on units 0 and 1 only) show the linear bit CLEAR (swizzled) with kind,
  size and mip count matching.
- Confirmed on the hero (AC.15: AC.13's three captures, `eruptor_textures_match_the_captures` in
  [`giants_capture.rs`](../../crates/guac-formats/tests/giants_capture.rs)). Across the 348 unit states of
  his 42 draws, wherever a unit holds one of his images it's exactly the image his material binds there, and
  the surface after the crate's untile equals our KTX2 level for level: `eruptor_c` on u0, `eruptorrim` (body)
  or `specrim_eye6` (eyes and teeth) on u3, `eruptor_n` on u4 and `eruptor_sp` on u6, plus his collection
  portrait in a UI draw, 6 of his 60. `LN` is clear on every one, so `_tile` = swizzled holds on his data
  too. The whole frame agrees: of the 243 distinct surfaces each capture binds, 234 equal a disc image level
  for level (`LN` clear on all 229 `_tile` ones, set on exactly the 5 `_big` ones) and the other 9 are
  all-zero render targets. The 5 `_big` are HUD health-bar pieces (DXT5 16x50, 2x50 and 15x50 at pitch 64,
  16 and 64), packed block rows, which is how the crate reads a linear pitch. Byte-identical blocks decode
  to identical RGBA, so a texture FLIP is 0 by construction.
- Confirmed on his upgrade-menu art (AC.21, `eruptor_upgrade_art_matches_the_captures` in
  [`giants_capture_texels.rs`](../../crates/guac-formats/tests/giants_capture_texels.rs)). The Skylander Info
  page's Upgrades carousel (SELECT in gameplay, no hub needed) binds 14 of the 16 `009_eruptor.arc` images
  over four unattended captures, each on u0 with `LN` SET (the linear `_big` it is on the disc), 512x360 at
  pitch 2048, and RSX's own reading of the unit (`rrc_dump::texels`, RPCS3's level layout in our own code)
  equals our KTX2 byte for byte. RSX never reorders DXT, so that reading is the uploaded rows: the check
  pins the bytes plus the unit's `LN`, pitch, size and level count, and the Morton walk waits on L8. The
  Wow Pow image lists only for a Series 2 figure.
- Not exercised yet: L8 against a bound unit (AC.24) and the two branch images (AC.25). Giants' only L8
  images are two depth-of-field focus mappers (128x2, one pair in each of 66 `level.bld`, bound by no
  material) that the EBOOT's DOF pass binds while a script has DOF on, at turrets or in atmospheric zones.
  None of the 20 frames captured so far binds one, and the oracle can't walk to a turret unattended yet. Our
  L8 untile agrees with RPCS3's own walk on every power-of-two shape up to 512 a side (`cargo test`), so
  what's left is the bound unit: its `LN` bit and RSX's reading of its surface. The branch images (DXT5
  1024x236) show where a path is offered or bought, not on a fresh figure's page. All 44 in `009_eruptor.bld`
  (the 6 above among them) sit in the session's savestate byte-identical to their file blocks, a check only
  research has run (no repo test reads a savestate yet).
- Which unit is which (AC.10): `tfbRuntimeTechniqueInstance._materialPass` lists `tfbAlphaTextureUnitIDAttr`
  binds and `igAttr._cachedUnitID` is the unit. All 2,243 character techniques bind unit 0 exactly once;
  colour sits at 0, `_n`/`_nrm` only at 4 and `_s`/`_sp` only at 6, and Eruptor's rim map at 3.

#### Edge meshes, and where skinning runs (AC.7)

Verdict: the SPU skins the heroes, and Eruptor's captured draws confirm it (AC.13). Edge decompression and
skinning run in the `EdgeGeometry` SPURS job inside the EBOOT (which the 20-image SPU census missed, it
only counted ELFs), whose scratch holds the live skin palettes (below). His draws hold POSED F32 positions
in model space, not bind pose plus bone constants: the main pass's vertex input mask is 0x4105 (slots 0,
2, 8 and 14: position, CMP normal, the F16 UV0 RSX reads in place from his RSX-only stream, CMP tangent),
so no blend weight or index reaches RSX, and the captured positions sit up to 1.351, 1.223 and 1.438 from
bind. A vertex drawn in more than one pass is bit-identical in all of them, so the SPU skins once per
frame. The shader set agrees: `tfbmulti2.fx`, which draws 2,201 of the 2,243 character techniques, sets its
skinning bit on none of its 5,120 compiled vertex-shader variants (per the AE materials research). The
other 42 use `tfbwarp.fx`, whose 2 skinning variants of 4 (like `tfbshadow.fx`'s) take an
`ig_matrix_blending` constant, so RSX skinning does exist in the shader set (whether any of those 42 draw
skinned segments is unchecked; the SPU config of the segments under each technique says). Our decoder
replaces that job; nothing in it needed decompiling. `guac_formats::edge`
([`crates/guac-formats/src/edge.rs`](../../crates/guac-formats/src/edge.rs)).

- Two SPU configs on the characters, unskinned (1,897 segments) and skinned (424); anything else is refused.
  The rest of the disc holds 4 segments on other configs, left for the level reader that needs them.
- Index compression, in our words: an 8-byte header (explicit count, bias, first-use bytes, a bit width
  0-12), one first-use bit per consumed index (the next unseen vertex or the next explicit one), a 2-bit
  code per triangle saying which edge it shares with the previous triangle (or three new indexes), and
  explicit indexes delta-coded across 8 interleaved lanes under the bias. Every explicit index on the
  characters is a back-reference (368,718 of 368,718).
- Streams: an 8-byte header plus 8-byte blocks, where the format code is RSX's own vertex type and the slot
  is the RSX input register, so each descriptor predicts a draw's vertex array. The disc uses F32, F16, U8N
  and X11Y11Z10N (RSX's CMP word, big-endian, two's complement).
- Who reads a CMP word decides its decode. On the streams the SPU reads (the skinned characters' bind
  normals and tangents) a b-bit field s is (2s + 1) / (2^b - 1), the SPU's own rule: AC.16 found it by brute
  force over the captures (with a blend left unnormalized and the encode floor((x (2^b - 1) - 1) / 2), 16,691
  of Eruptor's 16,708 posed words re-encode exactly, every miss 1 LSB at a rounding tie) and AC.23 moved the
  decoder onto it from signed normalize, which sat up to 1.439e-3 rad off on his bind words. The RSX-only
  stream the GPU reads in place stays signed normalized, s / (2^(b-1) - 1): the SPU's rule says nothing about
  the GPU, the real RSX's is unmeasured and RPCS3's is within 0.2% of it.
- Posed normals and tangents get compared as CMP WORDS, not angles (chotchki's ruling on decision 5,
  2026-10-18, "I agree on a"): the captured word against ours re-encoded by the SPU's rule, every component
  within 1 LSB. The old "within 1e-3 rad after normalization" can't hold for any decode, because the SPU
  re-quantizes every posed vector and one CMP z step is 1.96e-3 rad (x and y 9.8e-4).
- Skin: 4 × (u8 weight, u8 local matrix) per vertex, summing to 255 on all 262,899 skinned vertices. Locals
  land in two DMA ranges of 48-byte 3×4 matrices, then palette slot → `_blendMatrixIndices` → the bone with
  that `_blendMatrixIndex`.
- Disc: 2,321 of 2,321 character segments decode (624,950 vertices, 698,924 triangles, 0 degenerate) and
  every bound group's union equals its authored `igAABox` (2,005 of 2,005, gap 0). Eruptor is 3 skinned
  segments, 2,861 vertices and 4,812 triangles, bounds (-1.9696, -0.0017, -0.6243)..(1.9696, 2.1768,
  0.5144) exactly. The whole disc: 50,262 decode, the same 4 refused.
- The June savestate, on non-hero data: 708 indexed draws over 12 unskinned `global.bld` segments, and
  every drawn triangle is in our decode in the same order and vertex rotation (708 of 708). Indexes stay
  segment-local u16, a segment is one draw split into batches of up to 256 indexes, RSX reads unskinned F32
  positions in place from `_spuVertexes0` (difference exactly 0), F16 UVs and U8N colour are exact.
- Edge culling is ON: `igPS3EdgeManager._cullingState` 1 and both `_disableStaticCulling` and
  `_disableSkinnedCulling` 0 in the live state, and 10 of the 12 segments draw fewer triangles than they
  hold (96 → 54, 240 → 202). So a capture holds an ordered SUBSET of the decode, and chotchki took that
  wording over poking the two flags to 1 in guest memory (2026-10-18): decision 5 in
  [`ac-giants-decode-gate/design.md`](../../openspec/changes/ac-giants-decode-gate/design.md) checks each
  draw's triangles as an ordered subset of ours, in our order and with the same vertex rotation. What
  survives follows the pose, and back-face plus small-primitive culling reproduces 4,810 of Eruptor's 4,812
  triangle decisions on the session savestate's main pass.
- Palettes (the savestate's 43 skinned jobs over 8 NPC models): blend-index (`_inverseJointArray`) order,
  48-byte row-major 3×4, MODEL space with a separate local-to-world per job, the two DMA sources at
  `_skinMatricesByteOffsets[0]` and `[1]`, bones mapped by name. Eruptor's own jobs in the session's
  savestate hold to the same layout: all 103 of his job records take their 33 matrices from those two
  offsets, and his 4 surviving idle palettes, read that way, solve to `Eruptor_Idle` (Havok below, Eruptor's
  own). His captures agree on model space: a palette least-squares fitted to his captured vertices alone (33
  joints) leaves a residual of 3.9e-7-4.4e-7.
- Eruptor against the captures (AC.16, `eruptor_segments_match_the_captures` in
  [`giants_capture.rs`](../../crates/guac-formats/tests/giants_capture.rs)). His 3 segments draw 14 times a
  frame over 5 passes, A to E (the 503-vertex one skips C), every draw indexed u16 triangles, segment-local
  (base index 0, no restart), in batches of at most 256 indexes that triangles cross.
  - Indexes: 42 of 42 draws are ordered subsets of our decode, 0 triangles outside it, 0 rotated, 0 out of
    order; a draw keeps 14.0%-47.4% of its segment's triangles.
  - UV0: RSX reads his RSX-only stream in place, byte-identical over every draw's window, at one VRAM base
    per segment.
  - Positions: posed, so checked through the skeleton. Our bind vertices skinned with the palette solved at
    each capture's idle time (Havok model pose × Alchemy inverse joint, Havok section below) miss by 9.70e-7,
    1.24e-6 and 1.56e-6, 2.1e-7-3.4e-7 of the 4.643 `igAABox` diagonal against decision 5's 1e-4.
  - Normals and tangents pass the word check: past the 16,691 exact words above, each of the other 17 is 1
    LSB on one component whose unrounded field sits within 6.1e-4 of a step from the rounding boundary. As
    angles that's 2.40e-3 rad from our float blend (2.92e-3 signed normalized, 2.87e-3 under RPCS3's
    s × 2^(16-b) / 32767).
  - The session's savestate agrees: 50 of 50 intact hero draws in its ring are ordered subsets in the same
    rotation, positions within 8.55e-7 on all 2,861 vertices, UV0 exact, and its frame 4's main-pass words
    re-encode 5,721 of 5,722 exactly (the miss 1 LSB on one component).
  - The output byte doesn't fix the layout. All 3 carry the skinned config (output 1), and the SPU writes
    stride 12 F32x3 for passes A and C and stride 20 (F32x3, CMP normal at +12, CMP tangent at +16) for B,
    D and E. Output 0, the unskinned config, isn't drawn in these frames, and neither are the 19 unskinned
    prop segments in his `level.bld`.
- Model space reaches the vertex program. On the main pass (B), c8..c11 hold the modelview row by row
  (translation in `.w`, c11 = (0, 0, 0, 1)) and c4..c7 its inverse transposed (the inverse's translation,
  the eye in model space, in c7), so c4..c6 = c8..c10 / 2.25 (his local-to-world scales by 1.5); c8..c11's
  translation is the savestate's eye-space Eruptor, 16.76 from the eye. D and E keep that c4..c7 but load
  the view alone (world to eye, the savestate's camera) into c8..c11, C loads the view and its inverse, and
  A leaves c4..c11 zero. Each pass's c4..c11 are identical in all three captures. How the program uses
  them waits for AE; AC.18 needs them to match a frame.
- Reading aids, nothing copied: NoesisPlugins' `fmt_alchemy_igz.py`
  ([NoesisPlugins](https://github.com/NefariousTechSupport/NoesisPlugins)) for field order and the
  attribute tables (its unsigned CMP decode doesn't fit this data), the index layout as SkydraHeavy's port
  of chrrox's decompressor describes it ([SkydraHeavy](https://github.com/spyrosadventure/SkydraHeavy)) and
  RPCS3's own vertex-type tables. igCauldron's `EdgeStuff.cs` wasn't needed.

#### Havok skeletons and clips (AC.8)

Verdict: one compression on the whole disc, decoded. Eruptor's skeleton and idle clip match the oracle with
Alchemy's inverse joints as the bind (AC.17). `guac_formats::havok`
([`crates/guac-formats/src/havok.rs`](../../crates/guac-formats/src/havok.rs)), written from our own notes and
[Kovah](https://github.com/NefariousTechSupport/Kovah)'s Apache-2.0 2011.2 offsets (dumped from Giants on
Wii); [HavokLib](https://github.com/PredatorCZ/HavokLib) is GPL-3.0 and was only read.

- Packfiles ride inside `level.bld` as `tfbBuildDataInfo._data` (271 in one arena file): big-endian,
  `hk_2011.2.0-r1`, file version 9, layout rules 4/0/1/1 (4-byte pointers, big-endian, reuse padding,
  empty base), three sections, local, global and virtual fixups, classes pinned by signature.
- Clips are `hkaSplineCompressedAnimation` only, mask byte 0x45 on all 108,527 tracks (16-bit positions and
  scales, THREECOMP40 rotations), one block per clip (nothing past 256 frames), B-splines of degree 1 or 3
  over u8 knots clamped at both ends.
- THREECOMP40 is a 40-bit LITTLE-endian word: three 12-bit components scaled (v - 2047) / (2047 √2), two
  bits naming the dropped component and one its sign, the dropped one rebuilt as the largest (it is, on all
  1,576,123 quaternions; read big-endian, 102 of the idle's 391 break). The spline data is little-endian
  inside the big-endian packfile (`endian` 0 on all 3,920 clips).
- Census, every character archive: 120 skeletons, 3,920 clips and 12 empty containers parse, 0 failures;
  30 fps on 3,822 clips, 24 fps on 96. 262 clips carry the ADDITIVE blend hint; how the game layers them
  waits for an oracle comparison on one (the hero's idle doesn't use it).
- Eruptor: `Eruptor.ma` is one 33-bone skeleton, named `J_root` after its root bone. `igSkeleton2` has the
  same 33 names and parents plus an `Unnamed bone` root (34), in a different order (so bones map by name;
  the hero has no `_boneMappingTable`). `Eruptor_Idle.ma` is 1.3333 s, 41 frames at 30 fps, 33 tracks. The
  loop closes to 1.12e-8 and the ankles stay within 0.0047 while the root bobs 0.14, which needs the
  hierarchy, the rotations and the root translation right at once.
- On live NPC palettes (the savestate), solving the palette against every clip with our decode lands 12 of
  18 instances on one sharp minimum within 9.4e-7 translation and 4.8e-7 rad (6 Bird_Idle, 2
  BoxTortoise_Idle at 1.1710 s and 1.0225 s, 2 FlyingFlocker_Flying, Butterfly_Fly, Cannon_Idle). The other
  6 are blends or layered poses (4 goats 0.034 off their idle, a tortoise 0.152 off look-right, Mabu 0.275
  off a run).
- Eruptor's own (AC.17, `eruptor_idle_and_bind_match_the_captures` in
  [`giants_capture.rs`](../../crates/guac-formats/tests/giants_capture.rs)): `Eruptor_Idle` solved from each
  capture's posed vertices (worst vertex over the loop on a 2,000-step grid, then refined) lands at 0.23481,
  1.09289 and 0.62158 s, where the worst vertex is the Edge positions check's miss (at most 3.4e-7 of the
  diagonal, against the clip's 1e-3). Each minimum is unique by about five orders of magnitude (the best
  fit more than 0.1 s away is 8.1e-2 or worse), and the three times sit pairwise more than 0.1 s apart.
  Bones map by name (33 of 33), poses are model space and nothing layers over the idle in these frames: he
  stood still and silent with no upgrades (the oracle's `.sky` as the game left it has upgrade flags 0). The
  session's savestate agrees on its own: its 4 idle palettes solve within 6.6e-7 and 6.0e-7 rad on the 28
  joints the binds agree on, its frames 1-4's posed output solves 0.05 s of clip apart (0.8355498 to
  0.9855499 s, within 9.0e-7; why a rendered frame advances the clip 0.05 s is only a hypothesis so far),
  and the game's own posed bone array, found in guest memory, equals our pose within 6.1e-7 and 5.8e-7 rad.
  Open for AE, not the gate: two Spawn02 palettes keep the palms' previous-pose translation where the clip
  has no track, and one palette is a Spawn02-to-Idle crossfade whose blend rule is unsettled.
- None of the 20 SPU ELF images is Havok (all FMOD) and the SPURS jobs found so far are Edge's, so Havok
  PROBABLY runs on the PPU and physics parity needs no SPU decompilation. Not proven: the EBOOT imports
  `cellSpursJq` (12 functions), so other non-ELF jobs could exist; following those imports' callers in
  Ghidra settles it before AG leans on it.

The bind is SETTLED (AC.17): the game skins with Alchemy's `igSkeleton2._inverseJointArray`, so a palette
entry is the Havok model pose × the Alchemy inverse joint. The question was real because the two disagree:
Eruptor's Havok reference pose and Alchemy inverse joints agree on 28 of 33 bones within 1e-4, and
`J_wrist_R` plus its 4 children differ by a 20.80° turn about the wrist's local +Y (107 of the 120 skeletons
agree on every bone, 13 don't). His captures answer it:

- A palette least-squares fitted to the captured vertices alone equals our pose × Alchemy's inverse joints
  within 2.48e-6 rad and 5.5e-6 (1.3e-6 of the 4.162 extent). With Havok's reference pose as the bind
  instead, the same palette misses exactly `J_wrist_R`, `J_palm_R` and `J_hand_B1`/`F1`/`U1`, each by
  0.3631 rad (the 20.80°), and no other joint by more than 1e-4 rad. Solving the clip freely under Havok's
  bind gets no closer than 0.237-0.238, 5.1% of the diagonal. The test gates on decision 5's skeleton
  tolerance alone, which already splits the two: Alchemy's 40x under it, Havok's 3,600x over.
- The savestate rules out the last way around it, Havok's bind with the twist baked in somewhere else: the
  inverse joints the game's own posed bone array implies equal Alchemy's within 1.9e-7, and Havok's are
  off by 0.475 on the subtree.

The mirror argument that favoured Havok was the wrong lead for the game. Its geometry was right (the stored
mesh mirrors itself in x to 1e-4, Havok's joints mirror on all 10 L/R pairs within 3e-6, Alchemy's break
only at the right wrist and palm, and skinned with Alchemy's bind at the reference pose the right hand moves
up to 0.239 and sits up to 0.138 off that mirror), but it measured the asset, not what the game does with
it: the game draws the twist. The savestate's NPC lean pointed the right way (where the two binds differ by
more than 7e-7, Alchemy's fit 9 of 9). `hero_view` skins with that bind alone
(AC.22 dropped `--bind havok`). The other 12 skeletons whose binds disagree
haven't met the oracle, so Alchemy's bind for them is an inference from Eruptor and the NPC lean until one
does.

### What carries past Giants

- Into Trap Team, nearly everything: 147 of 175 sampled Giants IGZ type names also appear in Trap Team,
  79 of them script or `tfb*` types. IGA moves to 0x0B (a u64 name-table offset), IGZ to v8 (4CC
  fixups), Havok to 2013.1 and the tfbScript VM carries. A Trap Team reflection schema (metaobjects) is
  public in [ig-workshop-tests](https://github.com/spyrosadventure/ig-workshop-tests), dumped from TT 1.1.0
  (our disc is 1.00). Bink 2 is new.
- Into Swap Force, SuperChargers and Imaginators: the container, IGZ, `igImage2`, Edge and Havok-reader
  layers only (30, 25 and 18 shared type names). Their logic is VVL, a different VM (igCauldron's
  `VvlToDll` documents VV's non-standard opcodes). [igCauldron](https://github.com/NefariousTechSupport/igRewrite8)
  ships full SC 1.6.x and Imaginators 1.1.0 schemas (8,390 metaobjects for Imaginators), again later
  builds than our 1.00 discs.
- Spyro's Adventure (PS3): nothing at the format level, XPEC's Lux shares no formats with Alchemy. The
  Bevy runtime, the extractor framework, the oracle and the method carry. (TfB's own SSA is the Wii
  Alchemy build with IGZ v5 and tfbScript; it isn't on the shelf.)
- Bink 2, for every later game: FFmpeg can't decode it (probed: "Bink 2 video is not implemented"), and
  the open decoders that exist can't be shipped from a GPL-2.0-only repo ([librempeg](https://github.com/librempeg/librempeg)'s
  is GPL-3-or-later, [NihAV](https://nihav.org)'s AGPL-3 and without the in-loop deblock) or leave out
  revision `i`, three quarters of the Bink 2 files and all of Trap Team (AW's proposal). So AW wrote one of
  our own, `guac-bink`, spec-first from [`bink/`](bink/README.md): all 362 Bink 2 movies decode (revisions
  `f`, `g` and `i`), equal to RAD's own decoder pixel for pixel on every frame RAD judged, which is every
  frame of every `f` and `g` movie and of every 1024 by 576 `i` one, plus sampled runs at 1280 by 720, where
  the open reference also equals ours byte for byte (AW.13, AW.90, AW.93, AW.186; guac-bink and the bink
  verbs). That's every later game's M0 and its cutscenes, once the player takes its frames from it (the
  backlog's player line).

## Why Giants first

Scored on chotchki's own criterion, risk and leverage, then confirmed by him (quote in Decisions).

| Lens | Spyro's Adventure (PS3, XPEC) | Giants | Winner |
|---|---|---|---|
| Oracle readiness | never registered in RPCS3 on the Mac (not in `games.yml`, no cache, no savedata); compat "Ingame" | in `games.yml`, PPU AOT cache, 155 FP / 62 VP shader cache, savedata; compat "Playable"; ~60 fps SPU-LLVM on the M3 Max on the v1.9.19 build (`09d602fd5`); the product drives it on the HTPC | Giants |
| Mesh and animation decode | `.str`: no public decoder, not plain float32 | public references for v6 Edge and Havok 2011.2 | Giants |
| Logic as data | over 95% native C++; Lua is per-actor glue (~7.6k code lines, 65% of it hub story) | attacks and upgrades are tfbScript data a VM can run | Giants |
| SPU code | SPURS jobs of unknown purpose (solver/dynamics strings) | every SPU ELF image is FMOD; the SPURS jobs inside the EBOOT found so far are Sony Edge's, whose geometry format we decode instead of its code (Giants in detail) | Giants |
| Carry-over | none | strong into Trap Team, readers into the VV games | Giants |
| Closed middleware | none in gameplay | Havok-tuned physics feel, FMOD | SSA |
| Field names | self-describing `.lxb` (CRC32 name tables) | reflection needed | SSA |
| Roster | 32 | 48 | SSA |

Giants wins the three lenses that can sink the project (oracle, decode, logic as data) plus carry-over.
SSA's wins are real, but none of them can sink it the way a missing oracle can. For the kids it's also the
better game one: it plays their SSA-era figures too, ships 48 intros (M0 needs only IGA and Bink 1, both
already read) and already runs here.

What flips it: AC's decoded hero not matching its RSX capture, and it didn't. Everything the oracle drew of
Eruptor PASSED on 2026-10-18 (AC.20): decoded from the disc alone he matches what the original fed RSX, all
four layers inside the tolerances AC fixed before comparing (decision 5 in
[`ac-giants-decode-gate/design.md`](../../openspec/changes/ac-giants-decode-gate/design.md), with
chotchki's two rewordings). The gate itself stays open on what's left of AC.21, which chotchki kept in
it ("I'd rather do them than punt if its easy"): L8 against a bound unit (AC.24) and two of the 16
upgrade-menu images (AC.25), each one attended session away (Giants in detail, Textures); AC.21 matched
the other 14 on the Upgrades page. `#[ignore]`d tests check the rest on
three RSX captures from one attended session on the oracle, and research cross-checked it on the savestate
taken in the same session (The oracle; the detail is in Giants in detail):

| Layer | Tolerance | Measured on Eruptor |
|---|---|---|
| Textures | BC blocks byte-identical after the same untile | every unit of his 42 draws that holds one of his images holds the one his material binds, level for level (5 of his 60 in those draws, his collection portrait a 6th in a UI draw); 234 of each frame's 243 surfaces equal a disc image, the other 9 are zero render targets; 14 of his 16 upgrade-menu images equal RSX's own reading of their units on the Upgrades page (AC.21) |
| Geometry | indexes an ordered subset of ours (SPU culling); positions within 1e-4 of the diagonal; UVs 1/65536; CMP words within 1 LSB of ours re-encoded the SPU's way | 42 of 42 draws ordered subsets; UV0 byte-identical; posed positions through the skeleton within 1.56e-6 (3.4e-7 of the 4.643 diagonal); 16,691 of 16,708 CMP words exact, the other 17 1 LSB on one component |
| Skeleton | 1e-4 of the extent and 1e-4 rad | the skeleton a palette fitted to the captured vertices implies matches ours within 2.48e-6 rad and 4.2e-7 of the 4.162 extent, with Alchemy's inverse joints as the bind (Havok's misses the right wrist's 5 bones by 0.3631 rad) |
| Clip | 1e-3 of the diagonal at the solved time, two captures on different poses | `Eruptor_Idle` solved at three distinct times (0.23481, 1.09289, 0.62158 s), each minimum unique, worst vertex 3.4e-7 of the diagonal; the savestate's frames agree within 9.0e-7 |

So Giants stays first, the ladder carries on to AE on it and AC never proposed the Trap Team fallback (same
TfbTool island, reflection schema already public, Bink 2 for its M0). Besides AC.24 and AC.25, still open and not
gating: AC.18, a FLIP of `hero_view` against a rendered oracle frame for the record (The oracle says what
it waits on; `hero_view` matches a frame's camera, rig and fog since AE.10).

What the kids play most is unknown, and it matters less now that the phone offers the whole roster: it would
reorder which figures and levels get attention first, not the game. The only signal is on the HTPC,
where `figure_usage` holds a last-used time per (profile, figure) with no counts (the Mac's table is
empty, it's a dev box) and the product's own figure stats carry playtime. Looking at those is one-off
research on the product's data; nothing from it reaches Guacamole.

## Method

The spec sits between what the oracle shows and what we build, and the original script data runs as
shipped instead of being rewritten.

1. Observe in the oracle: run the original in the patched RPCS3 and capture what it does (input → state
   traces, RSX frames, portal traffic, script events). The decompiler is a reading aid for a mechanism
   the oracle already showed, never a source of code.
2. Write the behavior down in our own words as an OpenSpec spec, through a change's delta into
   `openspec/specs/<capability>/spec.md`: SHALL/WHEN/THEN about what the game observably does, never
   internal names (`openspec/config.yaml`'s specs rule).
3. Implement from the spec. Tests come from the spec (unit, integration) and from the oracle
   (tolerance-based comparisons, generated locally, never committed).
4. Run the original script data instead of rewriting it: a tfbScript VM over the user's IGZ. Fixes ship
   as our own code in the VM or its built-ins, never as edits to the script data.

Why it's shaped this way:

- The spec is the arbiter when the oracle and Guacamole disagree. It says which side is wrong and it's
  reviewable without Ghidra open. A transliteration of PPU code would drag SPU, Edge and RSX
  assumptions into a Bevy engine and leave nothing to review.
- Running the script data means 48 characters' moves come from one VM plus its built-ins, so a bug fixed
  in a built-in is fixed for every character. Rewriting each moveset by hand is 48 chances to drift.
- Shaders follow the same path: the shading model goes into a spec as equations, gets written fresh in
  WESL and is checked term by term against a CPU model written from the same spec. Since the look is a
  remaster, [FLIP](https://github.com/NVlabs/flip) against an oracle frame is recorded, not gated (AE.16).
  Ported microcode (with the PS3's shader patching baked in) can't move into linear light or grow the
  Enhanced line.
- The nearest prior shape is [OpenMW](https://openmw.org) (the original data and scripts on a
  from-scratch engine), not [OpenGOAL](https://opengoal.dev) (decompiles and recompiles the original code)
  or [Unleashed Recompiled](https://github.com/hedge-dev/UnleashedRecomp) (static recompilation).
- The oracle shows how a thing works; a rung is built to what plays, not to the record. A difference
  from the original that doesn't change what a player sees or does is a note, and the refinements that
  chase one are parked (`openspec/backlog.md`'s oracle-exact line) until it shows on screen or G2's
  parity needs it (chotchki, 2026-10-25: "more features built out so we're seeing a more functioning
  game").

### The stand-in ledger (AQ.2)

A stand-in is our own code doing what the original's scripts or engine do, kept until a box or a rung
runs the original's own (point 4 above). Every one is a row here: each row of AG's design decision 2
table ([`ag-walk-one-level/design.md`](../../openspec/changes/ag-walk-one-level/design.md)) and AH's
([`ah-first-fight/design.md`](../../openspec/changes/ah-first-fight/design.md)), every stand-in an open
box or [`openspec/backlog.md`](../../openspec/backlog.md) names, and every code comment that calls
something one. Each row names what retires it (a box id, or the backlog line that names it until its
rung is proposed: AJ's, AK's, AL's and AM's lines point here) and its hazard, what goes wrong if it's
still in when a named box lands and how it would show. Hazardous rows come first, and each one's
retiring or guarding box sits in the "on" list of the box it endangers; visible means a kid or chotchki
meets it at a named box; none says why not. The two design tables keep their research columns (what
runs it in the original, what was read or measured) until AG.33 and AH.32 fold them in here.

The code points at its row: every comment that calls something a stand-in carries
``stand-in ledger: `<key>` `` on the same line, so

```
git grep -n -i -E '//.*stand-in' -- 'crates/*.rs' 'tools/*.rs' | grep -v 'stand-in ledger: `'
```

prints nothing, and every key

```
git grep -h -o -E 'stand-in ledger: `[a-z-]+`(, `[a-z-]+`)*' -- 'crates/*.rs' 'tools/*.rs' | grep -o -E '`[a-z-]+`' | sort -u
```

lists is a row below. Seven lines of string literals still say it (two of them the `walker` row's log
lines, "he walks on the stand-in"): text, not comments. A test double is a fake, not a stand-in. At
2026-10-24 (AH.25's and AG.60's merge): 43 rows (AG's 15 with 1 struck, AH's 24 with 4 struck, 4 from open boxes and the
code), 4 of them hazardous (`on-screen` none since AH.107, `start-set` struck at AG.60, `swap` and `kept-health` at AH.105,
`walker` guarded by AH.106, `dev-entry` hazardous since AH.25's review); 55 comment lines in 35 files point at 23 of them.

| Row | Stand-in (from), in place of | Requirement | Retired by | Hazard | Code |
|---|---|---|---|---|---|
| `upright` | his model upright (AH.68; code): the TV draws and poses Eruptor upright with his hands; the headless tests lean his posed hands by a recorded pose (`lean_of`), in place of the original tilting his model, hands and what hangs from them to the ground (tilt 8.289°, roll 6.21° at anchor A) | hero-attacks: Eruptor's Lava Lob (where a throw leaves his hand) | AH.68 (parked 2026-10-25: `openspec/backlog.md`) | hazardous: on a slope his hand stands off the original's (0.62 m at anchor A, AH.68), so a throw on the TV leaves from there while the headless runs lean by the test's own read; AH.30 judging anchor A's events would judge a lean the TV doesn't have, so AH.68 is in AH.30's "on" list | [`crates/guacamole/tests/common/mod.rs`](../../crates/guacamole/tests/common/mod.rs) |
| `ray-touch` | a target against the ray caster (AH.90; code): the host answers no touch for a target's solid against `system.ray cast`, a hypothesis, in place of the engine's test (`Projectiles.ai`'s autoaim, three bands of range); since AS.891 (2026-11-25) a prop a hero stands on (a shape, solid to actors, an actor surface, not walked as a creature: a push block) answers by the seam, its solid at its outer size, as `Combat.ai`'s walkable-surface check asks it of the push blocks under a short ray down; since AS.902 only a ray straight down does, so the autoaim's rays keep the no for every target, the breakable walls, doors and wall spawners that pass those flags included; since AS.1060 (2026-11-26) a ray that starts inside the target's own solid (at its outer size) touches it, as Cynder's breath asks it of a wall after stepping its hurt ray onto the wall's face (answered no, her breath hurt a wall only through her head poking into it; Gill Grunt's hose makes the same step and ask), which reaches the autoaim's outline rays (`check for collision shapes`, six heroes' calls) only where a corner of the aim's area lies inside a target: the original's edge test across a wide body isn't built (AS.1080) | hero-attacks: Eruptor's Lava Lob (its aim, AH.60) | AH.90 (parked 2026-10-25: `openspec/backlog.md`) | hazardous: the autoaim picks its target by it, so a target behind another's solid may be aimed at where the original's isn't; AH.30's lob events at anchor A judge that aim, so AH.90 is in AH.30's "on" list | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `surfaces` | surfaces (AG's): no collision material's handler runs, in place of each material's surface handler | level-scene: The level is solid where the original's is | AJ's line (its handlers) | none on the opening area or AH.8's route: AG.7 found material 1 on every reachable triangle (the 83 with every prop standing, all 211 of the static reach), and AH.108 (2026-10-25) material 1 on all 117 triangles AH.8's route stood on from the spawn to anchor B, a surface id no handler acts on (the scripts read the byte's top six bits since AS.152, 2026-11-07: the elemental surfaces are 40-49, the portal's, the tether's and the safe point's 20 and 30, a walk-to's 50 and over, on bytes four times those; each elemental ground's own `Define*Surface.ai` runs on the listing since AS.153, mending a hero of its element and doing nothing to another); a hero's own ground reads 0, his footing holding no material, so what reads his (the footsteps, the camera's water) reads plain ground; the level's walkable triangles elsewhere hold 731 of material 0 and 160 of five others, for AJ's line | none |
| `camera` | camera (AG's): AG.17's chain, camera 0 following on AG.13's constants and a plane's blend on planes given by number; since AG.28's code (2026-10-24) only before a hero joins the camera's scripts; for good once one of them stops in play (handed the view where it stood, `hero.camera.scripts` `off`) or the portal manager stops by any stretch of its own (AG.191: its tick, the camera's frame in it, never runs again); and from the hero's fall-back in play (AG.190: nothing steps his camera target off the joined run; a take-off isn't one) until the next hero's scripts join the run (AG.211, 2026-10-25: the activation makes his camera target afresh on his minion and the camera's frame never stopped, so their next write takes the view back, 0.26 m from the chain's eye headless on the dump at Ninjini's stop at `Minion.ai` #842, which since AG.160 only a run without `collisioninfo.object collisions` makes, AH.197); while the camera's scripts drive and no hero is in their run (his minion gone, the next not joined yet: a swap, a defeat's handover) the view held where it stood (AH.227: their camera target follows no one then, and after a defeat their view went into the rock behind the pit until the next hero joined; not while a played card game's board holds his slot, whose own view is drawn, AS.552, nor until he's given back after it, the pirate's scenes aiming it, AS.876; from the board's going (its controller or its manager out of play) to his scene's first aim, while the scripts' viewport still stands where the board aimed it and on the step it goes wherever it stands, the view the TV drew as the board took his slot is drawn, the room by the pirate, cut to without easing, AS.876: `hero::CardViews`; the original's frames there are unread), in place of what the original's camera does with no minion; AH.25's dev entry rests it at anchor B looking along the oracle's view there (`anchors::ANCHOR_B_VIEW`, camera 5's); a solid-less awake actor's ground reads type 0 with none found (the camera target's, which `Camera - Clean Up Targets` keeps on it: a hypothesis, the recordings keep the target and no read of such a ground exists), in place of `CameraControl.ai`, `CameraSystem.ai`, the definition's cameras, volumes and planes and the sliding rocks' switch | gameplay-camera, all of it | AG.28 (the level's camera scripts on the VM, their viewport the TV's camera; redrawn 2026-10-24 from the triggers read off the extract for this chain), the chain kept as the view's fallback once a camera script stops, which AJ's line retires | visible: until AG.28 camera 0 follows everywhere, `Transition 7-1` (in reach once AH.27's breaks open the ledge route) and the sliding rocks' switch moving nothing, so the stick reads against camera 0's view past them (AG.32's walk); from AG.28 a run whose camera script stopped passes a follow check on the chain, so its runs hold the scripts driving (the e2e harness fails a read showing `off` unless its test expects it); the rock slide shakes the TV's eye twice where the original's shakes three times, its third rock opened by a goat whose script doesn't run (AG.177) | [`hero.rs`](../../crates/guacamole/src/hero.rs), [`hero_scripts.rs`](../../crates/guacamole/src/hero_scripts.rs) |
| `draw-behind` | a hero hidden behind scene art (AS's; AS.301, 2026-11-14): drawn as the level's art leaves him, nothing of him showing through it (`draw behind enabled` on an actor is a cell nothing draws), in place of whatever the original draws for a player its cutscenes keep `player draw behind val` for | gameplay-camera (the camera itself follows the level's switches as the original's does) | AS.320 | visible: at level 205's wagon the original's own camera frames the cart between it and him, and the TV shows only the cart | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (none: the cell) |
| ~~`fog`~~ | fog and the lights (AG's): zone 0's fog and three lights read off the definition's STARTUP (AG.41), in place of the atmospheric zones the definition adds | level-scene: The level is drawn in the remaster look | struck 2026-11-07: AS.127 lights the level from the zone the scripts have it in, the part's zone of that id over the manager's transition | none | none |
| `zone-sky` | the sky's share of a zone's sky colour (AS.164, 2026-11-07; AS.3380, 2026-12-15): the sky dome takes the share its start's zone sets up for the level's whole run, of the sky colour the zone manager slides, as a tint on its unfogged copies, 128 drawing it as it is (the original's 206, 100 % of 128 grey in every zone, draws its dusk dome whole from its opening's cameras; a tint is our reading of the colour, unread in any other colour: 207's start, 100 % of (60, 57, 87), is the oracle frame that settles it, AS.3381), in place of the share the original's manager sets wherever a zone is set up (a trigger volume's, a switch with no transition time: levels 202, 203 and 207-211, 215) and the colour a zone with its fog off keeps at a transition's end; a zone's depth of field, shadow volume and yon-ignore colour aren't drawn | level-scene: A level's zone lights it | AM's line | none on chapter 1 (its sky keeps zone 0's 0 % through every switch its scripts make, the death area's 100 % zones included, AS.165), 214 and the hub (no zone asks one); 206's start zone asks 100 % of (128, 128, 128), the neutral tint, so its dome draws as at 0 (AS.3380); 207's asks 100 % of (60, 57, 87) under its own 0-503 ft fog, the tint our reading darkens its dome by, once played; 212's start zone asks 100 % too, but it has no start the TV reads (AS.107); past the story levels DLC level 008's start asks 50 % and challenge 046's and PvP arena 208's 100 % | [`atmospherics.rs`](../../crates/guacamole/src/atmospherics.rs) |
| `shoulder` | the remaster's output curve past full (AS.3384, 2026-12-15): a pixel whose largest linear channel is under 0.8 drawn as it is, the original's own output with no curve, one past it scaled as a whole so that channel eases toward 1 (0.8 + 0.2(1 - e^(-(m - 0.8)/0.2))), keeping its hue, in place of the original's clip of each channel at full (which turns Eruptor's lava yellow) and of TonyMcMapface (AE.12 to AS.3384, which darkened and greyed every bright colour: 208's sunlit snow 172 where the original's frame reads 218). The knee is ours, a look choice: 208's brightest snow (0.855) moves under one sRGB code | remaster-look: One look, in linear light; The lava stays orange | chotchki's look at a level (AS.3437) | none on play; visible on every frame: the bright end of every level and card, the lava 0 % at full red and green (12.2 % with no curve, the original's frame 12.4 %) | [`shoulder.rs`](../../crates/guacamole/src/character/shoulder.rs) |
| `who-attacks` | ~~who doesn't attack~~ (AH's, struck at AU.1, 2026-11-02): only Eruptor's attack buttons did anything (AH.29), in place of each character's attack scripts. Since AU.1 every character who joins on his own scripts has the walking pad's attack buttons reach them as Eruptor's do, what his attacks spawn listed beside his walk where its viewport asks are read (`scripts::WalkerScripts::attack_scripts`; AU.1 held back three scripts of four characters for viewport asks not read, which AU.2 read) and his archive's models and emitters in the spawn and particle parts | hero-attacks: Which characters attack | AU.1 | none: a character whose attack script stops in play falls back to the controller and walks on (AH.151), on his last whole movement parameters where the attack swapped them for its own (the au-fighters review, 2026-11-03: Sunburn's teleport leaves a set holding only its knockback resistance, which kept his card and took him out of the level); what's left is AU.2's members (since AU.2, Sunburn's second attack's `move to` on the hero, AU.9) | none |
| `titan` | Titan-only boulders (AH's): they stood for every hero (AH.27), in place of the Titan feat scripts; since AG.60 their script's first tick ran (the cylinder it makes the boulder's solid, the pebbles it lays) and the feat it then waits for stayed held; since AS.3039 (2026-12-14) the feat runs every tick, so a Giant lifts and throws one (208's in its terrace's gap) and every other hero is still stopped by it. What stays a stand-in is the carry's look, unchecked against the original (AS.3113) | breakables: What only a Giant moves stays put | the backlog's Titan feats line | visible: the boulder stands under his lobs and eruptions (AH.72's look) | [`props.rs`](../../crates/guacamole/src/props.rs) |
| `encounter-pans` | dialogue and hints (AH's; AH.42's hints and Eon's line): not run (decision 6: text the TV draws nothing of), in place of the hints' and Eon's lines' scripts and the zone names; since AH.28 and AH.56 (2026-10-25) the cutscene system runs (its update, control and dialogue wrappers in the game systems' tick), so the cannon's pan, the pit's intro and Norticus' scene run from their scripts and end themselves, freeing the hero, and the spike gate lowers | none | AJ's line, with AT.15 drawing the text ([`at-original-interface`](../../openspec/changes/at-original-interface/tasks.md)) | none: a hint's text, drawn since AS.131 (2026-11-06) in a box of the TV's own, its stay the notifications' queue's; since AR.17 (2026-11-01) a scene's lines are voiced (the dialogue UI's `Dialogue Internal - Manage Dialogue UI` starting each line's voice once the VM reads a lone string and sound as a set of one, AT.44) and the scenes wait on them: Norticus' 298 steps against AH.10's 300 and the pit's intro 438 against AH.8's 449 (450 in its pause-free probe), headless and on the TV (437-438), the steps left unread (AR.32), its dialogue box, portrait and line on the interface's model, drawn nowhere (AT.15); Eon's lines ride the same path but stay off the TV's listing (AR.29); the intro's shot faces 0° where the original's faces 195° (AH.217) | none |
| `on-screen` | on screen (AH's): the host answers every point as on screen to the gameplay camera (AH.20), in place of the engine's test against it (`positionmeasurement.collision` with `viewportinfo.default`); since AH.150 an ask read as gating play is answered off the viewport the camera's scripts leave (AG.28) while they drive it, by `Viewport::shows` (the asked actor's pivot in front of the eye, inside the far clip and inside the 16:9 picture whose height is AG.13's measured 53.96°: hypotheses, no oracle read of the test), AH.20's answer before they place it and once they hand it back | none: an orb's bounce shows only on screen | AJ's line (the TV's camera as the host's viewport), which AK stands on | none on what runs, read by AH.107 off the op graphs: the disc's lists hold 5 asks, the TV's and the fight's whitelists reach 2, the orbs' idle bounce (an orb at rest off screen would wait 3-4 s, not bounce; collection takes it either way) and the magma ball's roll (off screen and 175 ft from every hero it goes: the one that gates play, but Magma Ball is upgrade 4's, which no figure has until AK, and AK stands on AJ); AH.34's route scripts add the ambient birds' 2 (shrink and go home off screen: cosmetic, inert), AG.60's start scripts none, AG.28's camera volumes and activator none (2026-10-24). AH.150 (2026-10-24) read the asks the fourteen walkers' scripts reach past the TV's own run ([`on_screen::READ`](../../crates/guacamole/src/on_screen.rs), from each script's own ops): `Minion.ai` #2920 in `World - Shake Objects Now` (Swarm, both Crushers, Hot Head, Thumpback, both Bouncers, both Tree Rexes, Eye-Brawl) gates which breakables bounce or twist at a giant's footstep or slam, with a shake sound and a draw or two, nothing read back: cosmetic, kept on AH.20's answer (its one trace: each off-screen breakable it shakes takes its draws off the session's generator, which the original seeds from the clock, so play can't tell, though a comparison started from an `rng peek` with a giant stepping near one off screen would); the other 9 gate play and are answered off the view: Warnado's tornado chase targets (`002_SkyTurtle.ai` #1421, #1432), Drill Sergeant's upgrade-4 gun target (`021_DrillBot.ai` #706), Zook's mortar target (`025_BamBazooker.ai` #3243), Hex's launched skulls going off screen and her starfall's targets (`029_ShadowMaid.ai` #1704, #2496, #2569) and Swarm's first attack's lock-on (`101_BugmanGiant.ai` #2059 and #2103, one op at two places), each on an attack's or an upgrade's path, which no walker reached until AU.1 struck `who-attacks` (2026-11-02; no figure has an upgrade until AK), so before it none ran on the dump; AU.2 read seven more, what three characters' attacks spawn reach (Sonic Boom's hatchling's target, `001_Gryphon_BabyEgg.ai` #1196; Stump Smash's acorn leaving the screen, `027_Acorn_Invisible_Ball.ai` #762; Tree Rex's woodpecker's target, its giving up and its attack's end, `112_Woodpecker.ai` #62, #188, #189 and #378, and his landing puff, #202, one op with #188's and #378's so read as they are), all gating, `on_screen::READ` 17; where one does, the pivot and the 16:9 sides decide an actor at the picture's edge (one whose pivot is just off it, its body showing, reads off), and the far clip one at the view's end. No ask holds a walker on his card since; one no one has read still does. A whitelist that grows reruns `giants_on_screen`, a walker's asks `giants_walkers`' AH.150 test | [`script_members.rs`](../../crates/guacamole/src/script_members.rs), [`on_screen.rs`](../../crates/guacamole/src/on_screen.rs), [`viewport.rs`](../../crates/guacamole/src/viewport.rs), [`giants_on_screen.rs`](../../crates/guacamole/tests/giants_on_screen.rs), [`giants_walkers.rs`](../../crates/guacamole/tests/giants_walkers.rs) |
| `walker` | the walk without his scripts (AQ design decision 7; AH.24): AG.16's controller and AG.30's locomotion for a hero whose scripts don't run (Eruptor on his measured numbers, by `walkers`, falling back when the level's part lacks his file, his join fails or his script stops in play; since AG.27's code every other modelled character walks on his own scripts, one whose script stops in play falling back on the `movement parameters` they wrote into his description and one whose join fails, or whose level's part didn't load (AG.183), keeping his card, listed in `/api/_test/tv`'s `kept` with his figure's `slot`; logged with `/api/_test/tv`'s `hero.scripts` reading `off`; one fallen back drawn on AG.30's locomotion from where his scripts' picks left him (AH.198), a walker on the walk and run his own scripts define (AG.219, `walkers::stand_in`); one fallen back on the controller (his script stopped in play, or Eruptor's join failing) has his walk and facing the controller's alone, the host dropping every script's write to them, the mover update's #608-#610 among them (AH.151, `ScriptWorld::hand_back_walk`), a write to his place, none on the TV's listing after the join, still moving him (a `teleport to` setting him down facing as it says and still); falling at the mover update's own 136.21 ft/s² to 120 ft/s, never his description's 128 (AG.173); standing on the solid his scripts last set, their `CollisionInfo` at their scale, nothing building it again (AG.170)), in place of his own scripts' movement (Minion.ai, the movement update) | hero-movement, all of it; hero-attacks: Which characters attack | AJ's line (every character's scripts); guarded by AH.106 | none since AH.106: the runs that judge his scripts hold them to the end. Every read of `/api/_test/tv` and of the scripts' log in the guacamole e2e fails on `hero.scripts` `off` with the TV's reason unless the test expects an off for that reason (`hero_scripts_held`, [`crates/e2e-tests/src/lib.rs`](../../crates/e2e-tests/src/lib.rs), a walker kept on his card by a failed join held the same by his `kept` reason since AH.166, the TV taking him out before any read; only the walking fixture's three do, its part holding no portal manager to join him, which AH.106 found); the Mac drivers record it each stage and stop on it, a step of `/api/_test/tv/scripts` logged `off` and a walker kept on his card by a failed join (AH.166) included (`guacamole-research/ah106/scripts/tvguard.py`: AH.27's `ah27.py`, and AH.25's, AH.28's, AG.100's and AG.27's when they're written); an attended look's record names whose scripts drove (AG.32, AH.31: `hero.scripts` in a `test-hooks` build, the fall-back log lines in a release one); AH.30's and AG.27's headless runs halt in strict mode; a hero in the level with no run (his file not in the level's part, or the part not linking) reads `off` too since AH.25's review (`play::NO_RUN`: he read none, which every check let through, and a Mac run over a part that didn't link walked him 7 m on the stand-in past `tvguard`). AG.31's runner judges this walk itself and AG.47's fall test the controller both walks step on, by design | [`crates/guacamole/src/hero.rs`](../../crates/guacamole/src/hero.rs), [`hero_scripts.rs`](../../crates/guacamole/src/hero_scripts.rs), [`play.rs`](../../crates/guacamole/src/play.rs), [`replays.rs`](../../crates/guac-motion/tests/replays.rs), [`giants_breakables.rs`](../../crates/guacamole/tests/giants_breakables.rs), [`giants_eruptor.rs`](../../crates/guacamole/tests/giants_eruptor.rs), [`crates/e2e-tests/src/lib.rs`](../../crates/e2e-tests/src/lib.rs) |
| `tuning` | hero tuning (AG's): Eruptor's live values (`guac_motion::tuning`) for AG.16's controller, in place of his tuning script, "Minion - Set Default Movement Params" and the boot tuning; a hat and the speed heroics add to it | hero-movement: Top speed, Turning and hard reversals, Falling and landing | AH.17 for Eruptor (his scripts set it); AG.27 for every other modelled character, his own setup scripts on the VM (redrawn 2026-10-24 from a static read of their links, struck: one writer) | none: Eruptor walks on his scripts' numbers, on these (the same live values) when he falls back (`walker`), and from AG.27 every other character on what his own scripts set, or he keeps his card; no figure in guacamole holds a hat or a heroic (AH design decision 8) | [`tuning.rs`](../../crates/guac-motion/src/tuning.rs) |
| `locomotion` | locomotion (AG's): AG.30's mix by speed, eased slides and fall (`guac_motion::locomotion`), in place of each character's locomotion definitions and `global.bld`'s locomotion script; since AH.49 (2026-10-25) only for a hero whose scripts don't run, or stop in play (the `walker` row's fall-back, carried on from where the picks left him, AH.198, a walker's mix on the walk and run speeds and clips his own scripts' locomotion states define, AG.219): while they run, `global.bld`'s locomotion script (`Macros_Animation.ai`'s every tick) picks his clips on the VM, the weights and rates his gait report and pose read (`guacamole::picks`), for Eruptor and every walker whose setup registers his locomotion (all 66 do) | hero-movement: Idle, walk and run | AH.49 (Eruptor), AG.161 (the walkers, by the same code); the fall-back's AJ's line, with the `walker` row | none: AG.11's 244 recordings and AG.58's hold the stand-in ([`gaits.rs`](../../crates/guac-motion/tests/gaits.rs)) and the VM's picks ([`giants_locomotion.rs`](../../crates/guacamole/tests/giants_locomotion.rs): every record's five weights and rates on the walk's own speed but AG.11's one parting and a lean at its 0.5° threshold; Tree Rex's six controls on AG.12's 12 rings, every record, `giants_walkers`; a walker's stand-in against his scripts' own picks at every held speed, 67 of 67 within 2.2e-5 since AG.222, Wrecking Ball's every-step play of his idle handing back his locomotion's own copy of it (AH.184), `giants_walkers`' `every_walkers_stand_in_draws_what_his_scripts_draw`) | [`crates/guac-motion/src/locomotion.rs`](../../crates/guac-motion/src/locomotion.rs), [`crates/guac-motion/src/lib.rs`](../../crates/guac-motion/src/lib.rs), [`gaits.rs`](../../crates/guac-motion/tests/gaits.rs), [`crates/guac-motion/tests/locomotion.rs`](../../crates/guac-motion/tests/locomotion.rs), [`crates/guac-ir/src/hero.rs`](../../crates/guac-ir/src/hero.rs), [`crates/guacamole/src/hero.rs`](../../crates/guacamole/src/hero.rs), [`crates/guacamole/src/frame.rs`](../../crates/guacamole/src/frame.rs) |
| `creature-pose` | a creature's pose (AH's; AH.25), and since AG.150 a skinned clone's (the push blocks' tortoises, the cannon's top; since AS.63 every skinned template's, level 214's Chompy pods and enemy gate lock among them, a clone no script runs drawn too; since AU.28, 2026-11-03, a hub's people, Flynn and Cali, drawn unwalked where their scripts stand and turn them; since AU.37, 2026-11-07, a walker's own skinned spawns, Pop Fizz's beast among them): its idle, or what its locomotion on the VM weights on it where any does, with the clips its scripts play on it laid over, oldest first, in place of the engine's blend by animation info (its tint is drawn as its scripts leave it since AH.139, a beaten Chompy's fade among them) | none | AH.183 (the blend: AH.49 split it) | none: drawn only, the timing its scripts' | [`creatures.rs`](../../crates/guacamole/src/creatures.rs), [`creature_models.rs`](../../crates/guacamole/src/creature_models.rs) |
| `random-network` | a random animation network's play (AS's; AS.180, 2026-11-08): each time a script plays the slot on one of a level's models its first clip, that clip's length, and at rest (a model whose props part keeps no idle, its slot 0 a network) its clips one after another in their order on the TV's clock, in place of the engine's pick among them by their params, unread (every network on the levels that play is a `physicsRandomAnimationNetwork` of 1-4 clips, each row of its params `1, 0, 0, 1, 1`); the pick steps an LCG of its own (The oracle's RNG read), never the session's generator, so not picking moves no script's roll. A character's own palette (`palettes/`, `spawn_rigs/`) keeps its networks as networks, so a build before AS.180 still reads it (the review); his clips go in a part of their own (`networks/`, AS.196), laid over his palette as the TV reads him, so a hero's hurt plays its first clip too (Eruptor's 0.67 s); a skinned spawn's networks still play nothing (three slots on the disc: `FlameKnightElementalForm.mdl`'s 41, `GriffinBabyTrex.mdl`'s 40 and 141) | level-scene: A person rests on its own idle | AH.183 (the blend) | none on the routes run: a script waiting on a network's play waits its first clip, where the original's pick may be another: the same length for a Chompy's or an elf's hurt (0.53 s, 0.50 s), the first of a Mabu's set where they differ (talk 6.73 s against 4.83, happy 2.83 against 1.47 and 1.07); `giants_chompy` and `giants_fights` pass unchanged; a hero's hurt moves him nowhere (AS.196: Eruptor's bites, pushes and reactions the same played or not) | [`palette.rs`](../../crates/guac-ir/src/palette.rs) (`Networks`), [`picks.rs`](../../crates/guacamole/src/picks.rs) (`under_clips`), [`models.rs`](../../crates/guac-extract/src/models.rs) (`without_random_networks`, `networks`), [`play.rs`](../../crates/guacamole/src/play.rs) (`read_palette`) |
| `script-clip` | a clip a script plays over his locomotion (AH's): each joint the clip tracks takes its transform and the rest the locomotion's, the clip dropped at once at its end (`Skeleton::blend_over`), in place of the engine's blend by animation info; since AH.49 the locomotion under it is the clips its script weights (a base clip with the layered bit it sets, drawn by AG.30's reading of the `blend percent`s it writes: the idle and the fall each at its own, the moving gaits sharing the rest by theirs, so a record's two forms draw alike) and every other clip but an additive one lies over them (`Sequence::laid_over`: AH.50's measured rule for a partial throw), so what stands in is a whole clip laid over (his eruption, his spawn), where the original lays it under the locomotion as the scripts' designer influence slides the locomotion out over 0.06 s and back over 0.2 s, a finished clip's blend-out, and his idle drawn on a frame every weight reads 0; since AH.184 a clip has one copy on an actor while it plays, a play of it then handing that copy back (refused while it has time left, as the original's is with no `allow restart`) and a stop of it stopping it, the playing set the copies, but not the engine's own rules on an actor's animations (one animation through another clip, one whole clip at a time until AS.442's `whole-clip`, a copy started again put back in the set at a whole clip's front or the rest's end, AH.204) nor a copy's `clonedsequence.parent` (a cell reading nothing, so the scripts' checks on it read false, AH.203) | hero-attacks: An attack lands when the original's does | AH.183 (split from AH.49) | none: drawn, not timed; its end snaps where the original eases out over 11-13 frames, after the ball has left (AH.50); since AH.184 the scripts' checks on which clip a copy plays read false (`clonedsequence.parent`, AH.203), so a locomotion initialized again leaves its old one's other clips playing, which nothing on the TV reaches yet (Wrecking Ball's burp follows his attack, `who-attacks`) | [`crates/guac-ir/src/clip.rs`](../../crates/guac-ir/src/clip.rs), [`crates/guacamole/src/picks.rs`](../../crates/guacamole/src/picks.rs), [`crates/guacamole/src/hands.rs`](../../crates/guacamole/src/hands.rs), [`crates/guacamole/src/script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `spawn` | spawn (AG's): `213_Init_Location`'s first waypoint, heading 0, and from AG.28 and AG.155 the scripts' camera on camera 0 at its aim and the zones on zone 0, as the intro leaves them, in place of `Start_Level.ai`, `213_Intro_IGC`'s scene 1 and its hand-over; since AS.13 a level past chapter 1 starts at its first placement running `InitializeLevel.ai`, at its first waypoint or its own place, in place of that level's scripts setting it (~~level 214's, `_Initialize2`, a marker whose script does nothing, on the ship's deck~~, struck at AS.60: its intro, `214_Intro_IGC`, awake from the load, runs on the TV's listing (`scripts::INTROS`), held until the hero's minion is in (`scripts::hold_intro`: the TV's run starts before any hero, the original's players are in the level as its intro starts, a hypothesis) and skipped a frame in, and hands him over on the deck at (-9.144, -12.578, 18.103), 4.3 m from the marker; its STARTUP takes `The_Ship_1` off and its SHUTDOWN resets it, a reset of a placement taken off bringing it back as its file has it, AS.60's reading); ~~a hub stage at its `_Level_Init`, a template the original never runs, stage 2 at none~~ (struck at AS.47, 2026-11-03: every stage starts at `CS_Hub_Intro_Final_Positions`' first waypoint, where its own intro, on the TV's listing and held for the hero as 214's is, hands him over on a load and after an adventure alike); level 201 (AS.113) at the end of `p1 WP's`, where its intro, on the listing, walks him in and hands him over, level 205 (AS.282) at the third waypoint of `205_Intro_Player_Pos_WP`, where its intro, on the listing, sets him down as it ends or is skipped (Cali's and Flynn's places before his), level 208 (AS.343) at the end of `208_Intro_P1_WP`, where its intro, on the listing, walks him in from the landing pod (a `<NNN>_Intro_P1_WP` of two points or more on a level whose intro the TV runs; level 214's holds one point, 4.3 m off its hand-over), and a PvP arena (AS.126) at `StartLoc_P1`, what its initializer names as its first player's start | level-scene: The level is chapter 1, from its start | AJ's and AM's lines (the intro cinematic); AS.47 for the levels past chapter 1 | visible past chapter 1 (AS.13): every other story level past 205 but 208 still starts at its `InitializeLevel.ai` placement, its own intro's hand-over unread (AS.143), and the arenas past the first are entered by their `StartLoc_P1` unwatched (all 18 hold one) | [`level_scene.rs`](../../crates/guacamole/src/level_scene.rs) |
| `edge-guard` | edge guard (AG's): AG.16's edge probe (`guac_motion::edge`), in place of Minion.ai's "Check for Minion Appropriate Ground" | hero-movement: An edge with nothing below | AH.17 for Eruptor (his scripts run it); AG.27 for every other modelled character | none: only `walker`'s fallback walks on it | [`crates/guac-motion/src/edge.rs`](../../crates/guac-motion/src/edge.rs), [`crates/guac-motion/src/lib.rs`](../../crates/guac-motion/src/lib.rs) |
| `entering` | entering the level (AG's): the first character placed takes the TV in after his intro (Open question 4's (a)), the intro standing for his arrival and the chapter's title (AG.72), in place of the story menus, the portal prompt and the arrival | level-scene: The first character placed walks into the level | AM's line (its menus) | none | [`play.rs`](../../crates/guacamole/src/play.rs) |
| `one-hero` | one hero (AG's): the too-many hold and no join (AG.63; AG.80 to refuse a third character at the phone), in place of the too-many hold and pad 1's South joining a second player | level-scene: One hero at a time | AL's line (co-op's join) | none | none |
| `replacement` | the replacement hero and the message (AG's): the call for a Skylander full screen, Start kept from everyone under it (`play::tests::remove_all_holds_and_start_does_nothing_under_it`), the replacement put up `walkers::REPLACEMENT_DROP` (0.40 m, the TV's `play::DROP` and `giants_breakables`' drop) straight over the last pivot and let fall by his own walk once his minion is in (AG.100: on the dump his mover update drops him in 7 steps, landing at the 8th within 6 mm, `giants_breakables`' `a_replacement_put_up_over_where_the_last_stood_drops_onto_it`; the original's from 0.38-0.41 m and 4.8-8.5 cm across, landing 4.9-6.8 cm off), in place of the game's prompt for player 1 and where its replacement's spawn location stands | level-scene: Removing the hero pauses the level; A character coming in drops onto his place | AG.76 (Start under the call), AM's line (the prompt) | none | [`play.rs`](../../crates/guacamole/src/play.rs), [`hero.rs`](../../crates/guacamole/src/hero.rs) |
| `arrival` | the arrival (AG's): AG.72's TV card (`arrival.rs`), the level held from what brings it in, a 1.2 s lead-in, then the figure over its element's colours in its card's bezel at 2.5 times (its turntable's image, its portrait for an item), its name and element, for 4 s with a white flash at the end; for a character becoming the hero after the level has started and for a magic item or sidekick placed alone of its kind, none at the first entry nor for the hero a played card game gives back (AS.910, his figure never left the portal), in place of the arrival screen and each element's burst | level-scene: A character coming in arrives | AJ's line (the burst), AM's (the screen) | none | [`arrival.rs`](../../crates/guacamole/src/arrival.rs), [`play.rs`](../../crates/guacamole/src/play.rs) |
| `other-figures` | other figures (AG's): items, sidekicks and adventure packs leave the level as it is (AG.29), in place of items' powers, a sidekick following and the magic-item limit | level-scene: Other figures leave the level as it is | AJ's and AM's lines | none | none |
| `portal-alerts` | portal alerts (AG's): full screen in the TV's look in our words (AG.63, AG.73), in place of the too-many and wrong-figure alerts | level-scene: One hero at a time; Other figures leave the level as it is; A figure Giants can't use holds the level | AM's line | none | [`alert.rs`](../../crates/guacamole/src/alert.rs) |
| `script-sprites` | what the TV draws of the interface's model (AS's; AS.99, 2026-11-07): the clones of `interface_host::DRAWN_SPRITES`'s templates alone (`Bomb_Counter`), each glyph a Bevy UI node over the level at its place in the model's frame, in place of the frame's sprite list drawn whole; the model lays them out, the scripts follow, slide and fade them, and the rest of its sprites stay unseen under the TV's own HUD and screens. No sprite carries a blend past crossfade yet, and the digits' `letter` tint is applied by hand | at-original-interface's screens; level-scene: A carried bomb shows its count | AT's draw of the whole list | none: a sprite off the list stays unseen, as every script sprite did before it | [`script_sprites.rs`](../../crates/guacamole/src/script_sprites.rs) |
| `scene-swap` | a swap past a scene's lock (AS's; AS.112, 2026-11-07): the hero's figure lifted while `need keep` holds it stays the original's (the hero stays, the level holds, the alert is our words for its toy-missing error, his figure back carrying on from where it held; no magic moment plays on the way back), but a character that walks placed under that alert lets the scene run on and comes in as the lock lets go, or `play::HELD_SWAP_BACKSTOP` (60 s of game time) on, in place of the original asking for that toy alone until it's back: a phone may have no way to place it (its profile gone), so the hold asks no more than the call for a Skylander does. What the scene pays him off the portal still reaches his own row (`Earning::earned_off`) | level-scene: A scene keeps the hero's figure | AM's line (its portal states on the VM) | none: the lock's scenes on chapter 1, 214 and the hub run seconds, and the swap at the backstop is the one every other moment makes | [`play.rs`](../../crates/guacamole/src/play.rs) |
| `reflections` | bit 9 left to the scene (AS's; AS.56, 2026-11-07): the 15 materials on the dump that leave reflections to the scene, both masks (the ship's deck decal on 214 and the four hub stages, the rest on one level each, `giants_scene_bits`), drawn with it off because `SceneBits` never raises it, in place of the original's scene, which raises it only for a receiver a planar reflection is cast on; nothing on the dump places one (no reflection attribute or object in any file, no script member), so the reading is that the original draws them as the TV does, unseen against a frame | level-scene: Reflections the scene leaves off | AS.147 (chotchki's look at the deck), then an oracle frame of 214's start if it differs | visible only if the reading's wrong: the decal's blue patches would lack what a reflection pulls them toward, half way at most | [`key.rs`](../../crates/guacamole/src/character/key.rs) |
| `button-prompt` | the world's button prompt (AG.290; code): a clone on a button-icon model (`button_prompt::BUTTON_ICONS`: `ButtonIcons_wii_c.mdl`, the PS3's △, the top position) draws its colour map swapped for a grey disc with the walking pad's letter at that position in green (X on the 8BitDo in Switch mode, Y on an Xbox-lettered pad, the position's glyph on a pad the TV can't place), drawn in code, in place of the disc's PlayStation glyph; a gesture prompt's pad icon in the screen (`ButtonIcons_HD_ps3.mdl`, AS.1984: the model the interface lays out, which the TV doesn't draw) is the same image, the top position (every gesture the TV answers is the fourth action), square in the rect the model lays out (`interface_host::DRAWN_ICONS`, `script_sprites`) | pad-input: Prompts name the button printed on the pad | AT's line (the disc's own button glyphs through `pad::prompt`, AT.12's draw list) | visible: the letter is ours, its orientation unchecked against a frame (AG.294 asks chotchki) | [`button_prompt.rs`](../../crates/guacamole/src/button_prompt.rs) |
| `set-down` | a set-down's push out (AG.289; code): a hero set down where the last stood, or whose scripts change his solid, moved across the ground off every wall he's in (`Hero::push_out`, four passes, then eight headings 10 ft out at 2 ft up for a clear spot with ground within 3 ft and nothing between his centre and its: the original's `Portal - Minion Entry Find Safe Location` as read, which its portal manager runs for a second minion coming in at once, and our reach check); none fitting, since AS.251 the nearest spot that does within 30 m (rings a metre apart, 24 headings, ground under a lift growing 0.5 m a metre out, the line from his centre meeting no triangle, then passing convex solids), and since its review only one a walk from his place reaches (`Reach`: steps a metre across, up 2 ft, down 4 m, onto ground he can stand on, nothing solid from 0.8 to 1.5 m over it), so never past a gap, a ledge or a closed door, gate or elemental wall (the lane's rings set Tree Rex past an elemental wall on chapter 1, Flynn's blocker on the hub, a pushable statue and super hard rocks on 214, and up onto ground no walk reaches); none of those fitting, since AS.264 the newest point of the trail the last hero walked that he fits, of those a walk back along it still reaches (`Trail`: a point every half metre on the ground, broken at any jump past 1.5 m such as a warp, and none at all when its newest point is over 1.5 m from where he came in (a hero lifted on the frame a warp landed him, AS.264's review); each point's ground still there, each step back up at most 2 ft and swept by the same post, so never past a door shut since, a fallen bridge or a step down he couldn't climb back); none of those fitting, he stays where he came in (`Stuck`); a flat ceiling a centimetre into him counts as a wall, a push his footing's snap undoes goes to the search, and a spot counts only once he's settled there supported and in no wall; in no wall he's left as he was, in place of whatever the original's engine does with a hero too big for his place, unread | level-scene: The level is solid where the original's is; hero-movement: A hero too big for his place comes in where a walk reaches | AG.292 (why the controller's recovery didn't walk him out), an oracle read of a replacement in a corner, and AS.277 (a Giant in Flynn's cabin, where he fits nowhere) | visible: a Giant swapped in where nothing a walk reaches or the trail holds fits stays in the wall (`giants_swap_fit` on AS.264's tree: 10 of 6,529 swaps of Tree Rex, 8 of them in Flynn's cabin's hall, the trail setting none back), and one that fits can be set up to 30 m on where the original's own search reaches 10 ft; none set past a door, a gap or a ledge | [`crates/guac-motion/src/hero.rs`](../../crates/guac-motion/src/hero.rs), [`play.rs`](../../crates/guacamole/src/play.rs), [`hero_scripts.rs`](../../crates/guacamole/src/hero_scripts.rs) |
| `pause` | pause and a lost pad (AG's): one-button overlays (AG.20), in place of the pause menu and the controller-loss screen | pad-input: Start pauses the level; One pad walks the hero | AT.16 (the pause menu), AM's line (the controller-loss screen) | none | [`pause.rs`](../../crates/guacamole/src/pause.rs) |
| `player-loop` | the player loop (AH's): the portal manager's own stretches, which run, for whom and when ours (AH.20; AG.28's the camera's frame and each player's camera target, each run apart so a stop leaves the rest running), in place of its tick | pickups: A hero collects orbs, Coins; combat: A defeated hero | AJ's line | none: its slices run where the original's order puts them (AH.59), and what it leaves out is listed in `player_loop` | [`player_loop.rs`](../../crates/guacamole/src/player_loop.rs), [`vm.rs`](../../crates/guac-script/src/vm.rs) |
| `join` | the join (AH's): the original's macros when a figure goes on (`scripts::join_request`, `join_activate`; the tag by `figure::put_on_portal`, AH.23, its toy table entry by `Portal - Get Object Level Info` since AS.153, what a wall reads his element off) and when it comes off mid-level (AH.105's deactivate path, `scripts::join_deactivate`: `Game - Activate/Deactivate Minion` with no minion as `Portal - Exit Object` calls it, then `Portal - Exit Object`'s links undone, his minion taken off and his SHUTDOWN run, and his character stream's placements and clones taken off natively, each one's SHUTDOWN run, AH.200), their scheduling ours (on the TV since AH.224 the activation the original's entry beam's: `Portal - Init Minion Enter Effect` makes his beam at the join's second half, `scripts::join_enter`, and `Portal - Manage Portal Entry Beams` runs in the portal manager's name each step, `scripts::entry_beams`, dropping the column, then at its landing the crater, glow plane and shock ring and his activation through `Portal - Entry Activate Minion`; the headless harnesses activate at once, `join_activate`, so only one joining by the beam sees what the element entries do, a giant's `Portal Entry - Giant` punching the view in 0.05 s after his activation and out a second later, AG.271, `giants_walkers`' `enter_by_the_beam`; an enemy minion's beam, level 201's life island's ambush's three evil Stealth Elves (AS.200), runs by the same manager, the headless harness stepping a level's beams each step between the frame's slides and the walk as the TV does, and with no hero's beam waiting what its on-spawn logic spawns joins the VM as a find asks for it, as in the walk (`Vm::set_adopt_in_calls`), so it sets the minion controller it makes the op after (one landing while a hero's waits gets no AI, AS.218); a hero taken off before his beam landed has his own beam cleaned up, a beam with a controller, never an enemy minion's (`scripts::clear_entry_beams`); the level runs while the beam falls, 0.25 s, where the original's gameplay looks to wait for his activation, AG.272), and the portal put in adventure mode by its mode's own macro as the first one joins (AH.28: the original's level load clones the level initializer, whose `Game - Init Minions in Level` does it, and until then the UI's tick shows no dialogue: the cannon's), in place of the portal's tag handling, the portal manager's tick and the level initializer (the tag names no `toy load hint`, so `Save - Get Tag Subtype Properties` clears a variant's repose, legendary and lightforce flags, its deco id read since AT.47: AH.324); the activation's clone answers as the hero (`ScriptWorld::hero_template`), under a handle no actor of the run held, as the original's clones the template afresh (AH.191) | none: the figure on the portal plays him either way | AJ's line | none since AH.165 (the AG.27 merge check found it hazardous: a stop in a join's macro was the portal manager's own, stopping its tick, and with it combat, the hurts and the health write, for the rest of the level, and a stop in the deactivation left his file running, to run twice when he came back). The join's macros are the embedder's calls in the portal manager's name (`Vm::call_for`), which stop nothing, and the deactivation unloads his stream whatever stopped (`Deactivated::halted`); none of the 66 walkers' deactivations the TV runs (52 until AH.150 took the fourteen's asks off the hold), nor Eruptor's at 12 points through his three attacks, stops on the dump (`giants_walkers`' `a_walker_taken_off_and_put_back_runs_his_file_once`), nor the fourteen the TV kept for their asks until AH.150 nor Tree Rex's with his setup through (AH.169's `the_asking_walkers_come_off_whatever_their_deactivation_does`); a synthetic walker stopping in each of the three calls holds each (AH.165's deactivation, AH.169's request and activation). Nor from the minion's handle since AH.191: joined under the last minion's (the headless harnesses' way, never the TV's, whose next hero is an entity of his own), his setup's `Combat - Creature Definition` found the last one's description by its `creature` and made none, so the next walker walked at the last one's numbers; `join_activate` refuses such a handle now, and two synthetic walkers keying their descriptions the same way hold it | [`crates/guacamole/src/scripts.rs`](../../crates/guacamole/src/scripts.rs), [`hero_scripts.rs`](../../crates/guacamole/src/hero_scripts.rs), [`crates/guacamole/src/figure.rs`](../../crates/guacamole/src/figure.rs), [`builder.rs`](../../crates/guac-formats/src/script/builder.rs), [`vm.rs`](../../crates/guac-script/src/vm.rs), [`giants_eruptor.rs`](../../crates/guacamole/tests/giants_eruptor.rs), [`swap.rs`](../../crates/guacamole/src/swap.rs) |
| `playtime` | playtime (AH's): the TV counts each figure's time on the portal on the real clock (AH.23), in place of the save control's timer and its tag writes | figure-progress: Playtime counts the time in play | AM's line | none | [`crates/guacamole/src/progress.rs`](../../crates/guacamole/src/progress.rs) |
| `swap-message` | the swap message (AH's): AH.26's needs-rest alert, full screen in our words, in place of the "Need Remove" interface | combat: A defeated hero | AM's line | none | [`alert.rs`](../../crates/guacamole/src/alert.rs) |
| `cosmetic` | cosmetic members (AH's): sprites, particle generators, lights and strings as value cells nothing draws, in place of the engine drawing them (AH.87 draws what an emitter clone's generators make off the disc's records; a script's writes to `particleinfo` stay value cells); the sounds left this row at AR.9-AR.10 (2026-11-01: every start of a sound the extract's `sounds` part holds plays it, its members the host's; `sound-play` has what's ours in that) | none | the backlog's Particles line, AT.9 and AT.13 (the sprites and strings); AH.65 drew the attacks' lights and AH.88 matches them | none in play | none |
| `sound-play` | the sounds' play (AR's, 2026-11-01): a sound's settings read as `guac-sound`'s crate docs give them, each marked hypothesis there (volume a linear gain, its and the pitch's randomness a uniform straying on the TV's own cosmetic draws, a linear falloff, 3D a pan with the far side at 0.3, the camera the listener and `viewportinfo.audio listener`), a full limit's steal taking the oldest copy, a copy stopping as its actor leaves play, a write to a sound's member reaching its copies playing that haven't written their own (a copy's write is its own: `Sound - Ultra Sound` fades a copy in from 0 to its sound's volume), the sound system's master volumes and rates scaling a play by whether it streams and its category; a play's length the recording's frames on the game clock (AR.12: the build's measure, `rumble duration`'s, is shorter by up to 3.23 s), the level's music scripts held while the level's sounds are on their way, never for good (AR.23, AR.30: on a first run the sounds part lands about 17 s after chapter 1's hand-off, and a start before it plays nothing and reads 0 for every member, so the music's own bookkeeping goes wrong; held, they start as the part lands and make the level start's music from there; a level past chapter 1 brings its own sounds before its load, so nothing waits, and music whose sounds aren't coming runs silent), a sequence started on a sound before the book held it given its recording's length when it's started again, a sound info itself asked a sequence member answering its recording's length (`raw duration`) and the most over its copies playing on the asking placement (`time remaining`, `percent remaining`; AR.36, aj-vm's reading of the getters, the info's own remaining read 0: Eon's first line's activator, its copy on the dialogue UI's placement, goes on 'text box remove''s first tick, the moment AR.28 leaves to the oracle), in place of FMOD's mixer and the engine's sound system | game-sound | AR.13 (chotchki's listen) for what's heard; a read of a playing sound's state on the oracle for what the scripts read | none: the scripts read a play's length and members, never a level's; the level's music runs on the TV since AR.16 (the oracle's `Macros_Music` holds the same 53 placed environment sounds and rolls the same four repeat timers at base + `random(4)` s, every script roll on the session's generator, AF.8), the first fight's victory stinger plays since AR.22 (the watcher's sleep runs its SHUTDOWN, as the oracle's does), and a first run's music starts as its sounds land, about 17 s after the hand-off, where the original's plays from the level's start (AR.23) | [`sound_members.rs`](../../crates/guacamole/src/sound_members.rs), [`sound_player.rs`](../../crates/guacamole/src/sound_player.rs) |
| `sound-loop-left` | a playing looping sound's `time remaining` (AS's; AS.824, 2026-11-22): what is left of this pass with no done margin, the next pass's at the wrap, so it never reads none while it loops (a one-shot and every animation keep AH.55's two-frame margin). A start its actor's limit refuses (a copy of that same sound still playing there) logs at TRACE, recorded as any refusal; one refused everywhere stays DEBUG | game-sound | a read of a looping sound's remaining time at its wrap on the oracle | low: read with the margin, Ninjini's hover (`109_Djini.ai`, which starts its loop again on none left) started a second copy at its first wrap that nothing stopped and was refused once a pass after (headless on 201: 78 refusals and two copies a minute, 0 and one with the rule); the crickets' refusals on 205 (4 a minute on the TV, not flagged looping in the data) are the level's placed sounds asking again while one still plays, not the margin | [`script_engine.rs`](../../crates/guacamole/src/script_engine.rs), [`sound_members.rs`](../../crates/guacamole/src/sound_members.rs) |
| `card-music` | a sound info's `sequence.looping` (AS's; AS.2243, 2026-12-09): its record's loop bit, the one its copies play by, in place of the engine's getter on a sound object, unread; `CardGame_Setup.ai`'s end plays the music from before the board again only when it reads 1, else stops the music. Before AS.2243 the read faulted and the check's skip played it again whatever it was. Every bed on 205 loops, every stinger doesn't | game-sound | an oracle read of a card game ended with a stinger the current music | low: a bed before the board gives the same branch both ways; only a stinger there plays differently (music stops, as the script asks). `Combat.ai` #805 asks it too, of the sound objects in a creature's `unstoppable sounds`, and now prunes the finished one-shots there, which `Macros_StateSystem` (#1601, #1630) prunes by `time remaining` before its stop set reads the set: 201's walk and fights and 209's driven list print the same without the answer (the review, 2026-12-09) | [`sound_members.rs`](../../crates/guacamole/src/sound_members.rs) |
| `hud` | the HUD (AH's): AH.26's in AP's theme (his health against full with the warning under 20 %, level, experience toward the next with MAX at the cap, gold, a bite's number by him; none before he's in, his join pending, AH.224), in place of the interface scripts over sprite members; his own white-then-red flash not drawn; a level-up's green arrows rising off the plate's top where the original's portrait sits, timed off the oracle's frames (AH.248, 2026-10-31, the `fight` lane: from 0.45 s to 1.9 s after the rise, the particle part's `UI_LevelUp_ArrowParticle` image; the original's portrait zoom, burst and "Level Up!" panel not drawn); hidden, a bite's numbers with it, while the scripts hide the original's: `UI Containers`' `player hud container` holding a `hide state` over 0, as `UI - Adjust UI Visibility` leaves it for `Game - Cutscene`'s hide UI and the dialogue's UI (the pit's intro and Norticus' scene since AH.28 runs them; 2026-10-30, `mergefix4`) | tv-hud: The hero's numbers on the TV, A level-up on the TV | AT.12, the arrows AT.13 ([`at-original-interface`](../../openspec/changes/at-original-interface/tasks.md)) | none | [`hud.rs`](../../crates/guacamole/src/hud.rs), [`player_loop.rs`](../../crates/guacamole/src/player_loop.rs), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `hud-messages` | the HUD's banners (AH's; AH.222): each player's replace-message queue (a level-up's, a rank-up's, a toy accolade's, each queued by the original's own `Add Message`) stepped on the original's timing ahead of the level-init gate (shown the tick after the next, its definition's init macro run; held while its icon's slam is three frames in, `UI Animations`' 3 x 0.166 s, then 1.8 s; taken off by the original's own `Clear Message`, which runs its shutdown: a level-up's raises his full health to the new level's and his health to it and clears the flag the award set, 141 steps after the award headless, AH.11's 142 records), nothing drawn, a call that stops in play parking the banner with the portal manager running on, in place of `MainUI - Player HUD - Replace Message - Update Messages` over sprite members and keyframers | combat: A hero's health; pickups: Levelling up | AT.11 ([`at-original-interface`](../../openspec/changes/at-original-interface/tasks.md)) | none: the banners' own macros run strict on the dump (`giants_figure`), and the timing is the original's but for its hide states (the TV's HUD always shows) and the keyframer's frames counted on the queue's clock | [`hud_messages.rs`](../../crates/guacamole/src/hud_messages.rs), [`player_loop.rs`](../../crates/guacamole/src/player_loop.rs) |
| `no-character` | no character left (AH's): AH.26's one button, Restart chapter, under the needs-rest alert or the call for a Skylander 5 s from his health's end, a check on No, the restart a new entry from the level's start (the portal view between); and ours where no oracle run looked: a character placed beside a dying hero waits and comes in, a dying hero lifted is beaten; in place of the defeat screen's Restart Chapter | tv-hud: No character left | AM's line | none | [`defeat.rs`](../../crates/guacamole/src/defeat.rs), [`play.rs`](../../crates/guacamole/src/play.rs) |
| `death-hop` | ~~a beaten hero held where he fell~~ (AH's; AH.39's guard, named at its review, struck at AH.250): a write relative to an actor's own remembered point while no script kept it moved nothing, in place of the original's 3.44 m hop and back by the burst, spinning a turn. Since AH.250 a placement reference set to an actor keeps where that actor stood then (guac-script's crate docs, Variables, structures and sets, a reading) and a ping-pong slider without looping comes back once and ends (Slides), so the death actor lifts him over where he fell and sets him down there (headless over the dump: 3.442 m at +20 steps, down at +41, a turn of 360°, against `restart1`'s 3.440 at +19 flips and +40), and the guard is gone | combat: A defeated hero | AH.250 (deleted) | none | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `difficulty` | difficulty (AH's): medium, the init chain clearing a fresh console save to it (AH.16), in place of the console save's option | script-runtime: Played at medium | AM's line (story saves) | none | none |
| `multipliers` | the console save's experience multipliers (AH's): 1, a fresh save's, in place of collection accolades and the Upgrade-O-Tron | pickups: Experience comes out as orbs | AM's line (accolades), AK's (the item) | none: every figure in guacamole starts fresh | none |
| `fight-wakes` | what the fight wakes past its own (AH's): inert, listed in `/api/_test/tv`'s `creatures.woken` (AH.25 found the spike gate and the intro cutscene's pan there, both run since AH.28; the route wakes `Hint_Combat` now), in place of the pit's later encounter sets and whatever else a whitelisted script wakes; since AV.1 (2026-12-07) every reach off the list (a clone, a tell, a find, a group held, a wake) is recorded, a disc test fails on each its level's allowance doesn't excuse by name and box, and `creatures.off_list` (a capture's note) lists them | creatures: What the fight wakes past its own | AJ's line | none | [`creatures.rs`](../../crates/guacamole/src/creatures.rs) |
| `effects` | effects with no model on disc (AH's): a plain shape where the ball would be (AH.22), in place of particle systems; since AH.87 the emitters `global.bld` and each fighter place draw their particles when the scripts spawn them, and since AS.17 a level's own (each standing one where its file places it by AG.7's rule, a template's clone off the level's part), bar the 29 waiting on their scripts; the experience orbs, clones of `global.bld`'s orb emitters with no model, whose two generators AH.87 burst once as each came (0.3 s lives) and AS.17's burst rule keeps lit while the orb is out, as the original's stays lit (AH.61's yellow star card over each, drawn while the glow went out after its first burst, taken off at chotchki's call, AH.350: "drop the star in favor of the orbs") | hero-attacks; pickups: Experience comes out as orbs | the backlog's Particles line (a level's own emitters, an orb's look) | none: drawn only | [`particles.rs`](../../crates/guacamole/src/particles.rs), [`emitters.rs`](../../crates/guacamole/src/emitters.rs), [`orbs.rs`](../../crates/guacamole/src/orbs.rs) |
| `element-area` | the element area under the hero (AH's): the flag reads 0 for every hero, in place of `Game - Area Entrance` from the zone triggers | pickups: Experience comes out as orbs | AJ's line | none in AH's reach: the route's and the pit's zones are 0-3, and the level gives an element to 6, 9 and 10 only, 150 m and more off (AH.12) | none |
| `level-request` | the level a script asks for (AH's; since AS.15, 2026-11-01): a `system.load level` write whose string reads, in English, as a level on the disc a player is taken into (`Level_214_Tutotial_2` is `level_214_tutotial_2`; since AS.15's review never what a level streams or a menu loads, the voice pack `global.bld` names among them) is a level change, held while it loads and entered with the hero in it (AS.49); the TV's level end (`level-end`) is held the same when its string doesn't read, said by name and read again off the interface's part (a first run's chapter 1 has no interface's model: before the review its end read as a stream and went nowhere, silently); any other (a stream: a menu, a character's, the objectives screen, the init chain's `debug/debug`) loads nothing and reads none the next step, in place of the engine streaming it into the level and holding the member while it loads; since AS.53 the stream loader (`Level Stream Loading - System Update`) runs, its queue's count bound live, each stream it loads so (its `load level variation` a cell), and the join's character stream, whose request names no level, answered done once its definition has registered its minion (the portal's own `Remove Portal Object Stream`: queued, it looped every other step), in place of his archive streamed in (the TV links his file itself); since AS.364 a request naming one of the card game's three streams on a level that places a pirate also joins that stream's running placements, which the level's load linked beside it (`card_game.rs`), the member still read as loaded at once; since AS.366 so do the stones' decks and assets a request names (the board's load string's `+cardgame_deck_NNN`, a stone's `misc/cardgame_card_NNN`), one misc stream at a time (`card-misc-slot`) | none | AS.124 (the streams), AM's line | none on chapter 1 to 214: their streams are the init chain's debug load, the join's two before its answer, and the level end's objectives screen and its letting go; nothing on them waits on a stream's archive | [`scripts.rs`](../../crates/guacamole/src/scripts.rs), [`level_choice.rs`](../../crates/guacamole/src/level_choice.rs) |
| `level-end` | ~~a level's end~~ (AS's; AS.15, 2026-11-01; struck at AS.53, 2026-11-03): once the scripts' `Game - Level End` had recorded the next level, the TV played the movie it queued and then wrote that level to `system.load level`, in place of the end-of-level sequencing between them. Since AS.53 the sequencing runs on the game systems' tick through its own states (the pause, the HUD hidden, the fanfare, the objectives stream, the completion screen, the movie, `Change Level`), the completion screen's results the objectives screen's own collection and its continue the screen's own shutdown (AU.5 draws it in Bevy's UI: AU's design decision 2); what still stands in beside it is `movie-fader`'s and `level-switch`'s; a run that can't sequence it (its game systems' placement stopped) takes the old way | level-flow: A level's end shows its completion screen | none | none | [`level_end.rs`](../../crates/guacamole/src/level_end.rs) |
| `movie-fader` | (since AS.130 a cutscene's movie scene too: `level_end::scene_movie` hands its movie to the same player and cleans up its fader, the scene's advance) the level end's movie shown (AS's; AS.19, 2026-11-02; its own row since AS.53, 2026-11-03): the sequencing's `Level End Play Movie Macro` clones the movie's sprite and makes its fader, and the TV's player plays the movie the sprite names full screen with its sound, △ or Start on any pad skipping it, then runs the fader's own clean-up (`UI - Clean up Movie Fader`), which takes the sprite off, in place of the movie sprite drawn and timed by the engine and the fader's update (`Movie Fader System Update`: its fades, its read of the playing movie, its skip off a joined player's controller), which waits on `soundinfo.active movies` (none on the TV) and does nothing meanwhile | level-scene: A level end's movie plays on the TV | AT.13 (a movie sprite through the intro player's path) | none: the fader's fade in and out aren't drawn (the movie cuts in and out) | [`movies.rs`](../../crates/guacamole/src/movies.rs), [`level_end.rs`](../../crates/guacamole/src/level_end.rs) |
| `level-switch` | the level switch (AS's; AS.15's, its own row since AS.53, 2026-11-03): once a script sets `Change Level` (the sequencing's last state; since AU.6, 2026-11-03, Flynn's outro on the hub, `Cutscene Sequence - Change Level` with no level end macro; AS.15's stand-in asking the level end's level through the same ask over a run that can't sequence it), the TV's one switch writes it to `system.load level` once a run, as the Pause Controller's switch writes it, in place of the switch itself (the level switch macros run, the load screen, the clean-ups, the next level's adventure made current and saved: the last two `story-save`'s), each TV run a fresh VM; since AU.27 (2026-11-03, the au-hub review) a level end naming the village (`999_Level_Village`: 214's outro's, every story level's but chapter 1's, the pause menu's return), whose text names no level, is asked by the hub stage the village opens, as the switch's `Global - Get Village Load` resolves it: one past the village unlocks (levels 210, 202 and 211) the run holds complete, the rule the title's load uses (`story_save::hub_stage`); one switch since the au-level-end review's merge of au-hub, a level end recorded or not | level-scene: A level's end takes the hero into the next level | AM's line (the title and a run of levels on one VM) | none: the switch macros clean up a run the TV takes down whole | [`level_switch.rs`](../../crates/guacamole/src/level_switch.rs), [`level_end.rs`](../../crates/guacamole/src/level_end.rs) |
| `yes-no` | a dialogue's yes-or-no question (AU's; AU.6, 2026-11-03): when a dialogue UI waits at its asking state on its question (Cali's challenge question, Flynn's ready question), the TV asks it on a modal over the level, in the disc's art where the extract's interface part holds it (AU.29: `global.bld`'s yes and no backdrops and bitmap font on a box of the clean text box's colour, its corners and edges not drawn), else in its own look (under the portal's hold, an alert or an arrival card, it waits unanswerable until the hold ends: AU.6's review), the question's string off the interface's model, the focus where the original's prompt starts, and runs the answer through the confirmation prompt's own `Dialogue - Yes Action` or `Dialogue - No Action` and `Menu - Close Menu Immediately` on the page (B runs the No, as the page's own back actions do: `Dialogue - Show Yes/No Prompt` lists those two, which the menu system runs on the cancel button, AS.934), in place of the menu system drawing that page and taking its accept press (the host feeds no menu buttons and the interface draws nothing) | level-flow: The hub between chapters | AU design decision 2's screen with the disc's art; AM's line (the menus) | visible: the modal is the TV's own panel, not the original's prompt, and the dialogue's lines before it are voiced but drawn nowhere (`encounter-pans`) | [`prompt.rs`](../../crates/guacamole/src/prompt.rs), [`yes_no.rs`](../../crates/guacamole/src/yes_no.rs) |
| `collected-box` | a collected item's box (AS.441, 2026-11-15; code): when a pickup's scripts make the original's collected box (`Collectible - Create Collected Dialog Box`: level 214's three ship parts, `Collectible_Items.ai`), the host notes the macro's title, item and kind as the call binds them and the strings its body's button prompt is made with (its body still run), and the TV draws them on a box of the clean text box's colour in `global.bld`'s bitmap font (its own look without the font) while `CurrentCollectibleDialog` holds the box made for that pickup, stepping aside under the portal's hold, in place of the interface drawing the box's blur pane, frame, text boxes and prompt sprites. Draw-only: the press that ends the hold is the scripts' own (the system's update macro reading any joined player's fresh accept press) | level-flow: The level's way on | AT's line (the interface drawing the original's own sprites, AT.12's draw list) | visible: the box is ours, low and centred, not the original's (unrecorded) place or slide-in, and its prompt's button is the walking pad's own glyph (the house rule, `pad::Prompt`), not the disc font's PlayStation cross | [`collected.rs`](../../crates/guacamole/src/collected.rs), [`collected_box.rs`](../../crates/guacamole/src/collected_box.rs) |
| `hub-screens` | the screens a yes on the hub calls for (AU's; AU.34, 2026-11-06): `System - Store UI - Show Menu` (Auric's, Hatterson's), `Arena UI - Show Arena Select UI` (Brock's), `System - Show Heroic Challenge Select UI` (Cali's), `Card Game - Start Card Game` (every card pirate's: Dreadbeard's on the hub, Fangs' and the others on 205, 211's and 215's) answered by the host with nothing shown, in place of the macro queuing its screen on update macros the TV doesn't run, which left every dialogue refusing its talk button from then on, Flynn's way on among them (a kid's Yes at Cali's question, which is where its focus starts, stopped the hub for good); a card pirate alone waits on what his screen would do (Dreadbeard on the hub, Fangs and the others on their levels: the as-cards-pad lane, 2026-11-20), so his `win val` reads a game quit (`prompt::quit_card_game`): his quit scene, then his talk back; while the hero stays within 6 m of where that yes was said, the same pirate's question asked again is answered with his own no and never put up (`prompt::hold_card_question`, AS.822: on the hub every talk had put the same empty question up again), and walked off the next talk asks it; since AS.366 a run built to play card games (headless, or a TV build with `played-card-games`, off by default) runs the original's start instead and none of this holds (`card-played`) | level-flow: The hub's people | AK's line (the stores, the upgrades), AI's (the arenas), the challenges' and the card game's rungs | visible: a yes ends the talk and nothing opens, a card pirate's after his quit line, and writes one line in the log naming what isn't built yet (AS.453: `prompt::UNBUILT`; the card game's once a run, at INFO, saying it isn't in this build: AS.822); nothing is bought, won, lost or saved that a no wouldn't (a yes and a no on the same stage differ in `Dialogue Last YesNo Accepted` alone) | [`prompt.rs`](../../crates/guacamole/src/prompt.rs), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `card-played` | the card game played headless (AS.366, 2026-11-15; the disc tests' harness, and since AS.367's first rung a TV build with `test-hooks` and `played-card-games`, off by default, which the landing script's playtest build names): a run with `CardStreams::play_games` called (the `card-game-seams` setters the tests' dev-dependency turns on) has `Card Game - Start Card Game` run as the original's script in place of `hub-screens`' quit; the hand select's page, once its opening has played, answered by its Play button's own action (`CardGame Menu - Menu Hand Select - Action Play`: the recommended hand) in place of a player picking on a menu the TV doesn't draw, except where the run answers it as the TV's hand select does (`CardStreams::answer_hands_on_screen`, `card-hand-select`); a quit is the board's own `Quit - Yes` run in its controller's name, in place of the card game's pause menu's confirm; the hero's character, which the board's load takes off as the portal's replacement stream, joined again by the harness's join once it's owed (`card-restore`), in place of the engine reloading him | none yet (AS.367's screen) | AS.367 (the screen, the pads on a menu, the pause menu's quit, the TV's swap reloading him: AS.552-AS.558) | none on a landed TV: a yes there is still the quit; headless, the game, its flips, opponent and end are the scripts'. A lane's build with `played-card-games` and `test-hooks` (both named on its own cargo line; no dependency turns them on) plays it on the TV the same way (AS.367's first rung, 2026-11-16), its quit over `/api/_test/tv/card_quit` and the starter stones over `/api/_test/tv/card_starters` (that build's alone; the stones through the scripts' own collection write, no game counted won, AS.675), the board and stones drawn where the scripts clone them, nothing of its menus | [`card_game.rs`](../../crates/guacamole/src/card_game.rs), [`prompt.rs`](../../crates/guacamole/src/prompt.rs) |
| `card-hand-select` | the card game's hand select on the TV (AS.555, the as-cards-pad lane, 2026-11-20): a Bevy screen of ours (`card_screens.rs`) over the page's data (`CardGame_MenuHandSelectInfo`: the recommended hand, the save's collection), in the hand select record's stone pictures, each laid out as the 2D sprites' `CardGame UI - Create Card Sprite` lays it out (AS.1322, AS.1370, the as-cards-reads lane, 2026-11-30): the record's stone tile (`CardArt_Back`) at the back scale 0.59, the picture centred on it at its own size, the element badge (`CardArt_ElementalIcon_(NN)`) at the tile's bottom left and a pip strip (`CardArt_PipN`) for each edge's strength standing out of that edge, the strengths and element read off the card list at run time (`card_game::stone_look`); the whole in the bare picture's place, and Begin and Custom buttons, in place of the menu system drawing the page and its build-hand page (AT.16); Play runs the page's own Play action, a changed hand what the build-hand page's Begin runs (`card_game::play_hand`); back on Play runs the page's back-out; a kid who presses nothing gets the hand shown played after 30 s (ours: the original waits); the buttons' labels are ours, drawn over the record's button images | none (AT.16's menus) | AT.16 | visible: the hand and two buttons centred on a dark box, no title or strengths, no tutorial lines, the focused slot's stone named under the hand in the TV's type while a hand is changed (AS.911: the build-hand page names the stone a slot is set to, `CardGame Menu - Create Card Name Sprite`; its string read at run time); Custom offered only with five stones collected; Fangs' tutorial deals its hand with no page | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs), [`card_game.rs`](../../crates/guacamole/src/card_game.rs) |
| `card-score` | the card game's score header (AS.556, the as-cards-pad lane, 2026-11-20): both scores as the board's manager keeps them (`game data ref`'s remembered player and opponent scores, which its own header update writes at each `delay score header update`), drawn on the board record's `ScoreBox` pieces at the top of the picture, the player's left, the tile reaching 2 design px under each cap (AS.1321: abutting nodes rounded apart showed a line); the place and the spacing ours (the record gives sizes only, AS.559) | none | AT.16 or AS.559's call | visible: the header's numbers, no portraits, no names, no slam-in | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs) |
| `card-quit` | the card game's quit from the pad (AS.557, the as-cards-pad lane, 2026-11-20): Start over a board waits the level as anywhere, and a confirm of ours (global.bld's yes and no backdrops, our own line, the focus on No) takes the place of Start's overlay; Yes runs the board's own `Quit - Yes` (`card_game::quit`), No or the board player's B goes back (another pad's B leaves the confirm up, it being the walking pad's: AS.930, AS.934); either lets the level go on. In place of the board's pause menu (reset, skip, quit) and its quit confirm (`CardGameQuit_Confirm`), drawn by the menu system the TV doesn't run | none | AT.16's pause menu | visible: no reset or skip; the line is the TV's words, not the record's | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs), [`pause.rs`](../../crates/guacamole/src/pause.rs) |
| `card-over` | the end of a played card game (AS.875, the as-cards-kid lane, 2026-11-24; played runs only): over a finished board a strip of ours at the bottom (a loss: South Play again, East Leave; a win: South Continue; since AS.879, at each of the tutorial's stops that waits on the accept: South Continue; the turn's intro and the hand's explanation go on by themselves and show none, as-cards-first; which stops go on by themselves is our list, `card_game::TIMED_TUTORIAL_STOPS`, two behaviour names read off the board's script, retired by reading it off each stop's own exit: a stop waits on the accept when its behaviour reads its controller's `action 1`, as-cards-first review) and, while the tutorial's message box is up, its line in a box of ours at the screen's left in the TV's own type (AS.877: the box's text sprites' strings, the disc's words read off the interface model at run time, never in the tree; the original's box sits elsewhere, ours clear of the board and the hand), and `cancel button` served to a theatrical report alone (`ScriptMembers`' pressure read, off the pad's third action as the player holds it: `ScriptWorld::hold_cancel`), which only the card game's end-of-game report reads. In place of that report's own button strip (its win and lose controls, interface the TV doesn't draw) and its cancel read, which the host never served, so a lost game could only be played again | none | AT.16's interface path (AS.559's call) | visible: our words and the pad's glyphs, not the record's strip; a lost game left by B plays his loss scene and ends as a quit would | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs), [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `card-stone-name` | the name of a stone landing on the board (AS.911, the as-cards-picture lane, 2026-11-25; played runs only): while the board manager keeps its title-bar box over a placed stone (its local `card name intro`, put up at `general turn - wait for card placement` for either player's stone and taken down once the stone's name voice has played), the box's words in a box of ours at the top of the screen, under the score header, in the TV's type (`card_game::placed_stone_name`: the box's text sprites' strings off the interface model at run time, never in the tree). In place of the title bar the interface would draw on the gameplay container | none | AT.16's interface path | visible: our box and type, not the record's title bar with its blur pane and fade; its place ours (the title bar's isn't read) | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs), [`card_game.rs`](../../crates/guacamole/src/card_game.rs) |
| `card-loot-accept` | a card pirate's loot reports passed on the player's accept (AS.368, the as-cards-pad lane, 2026-11-20): the reward card's report waits at its stage 2 and the coins' at stage 9 on `controller 1`'s or `controller 2`'s `accept button` going down, which the host serves (since AS.670) only off a pad whose hero is joined, and the TV takes the hero out for the game, so during the loot it reads released; while a pirate is in his loot behaviours a press of either pad's action 1 moves each waiting report's stage on one, as the press would, and the report's own stages slide it out and end it. Nothing sets a flag, a win or `CardTheatricsDone`: his own script goes on from the report's end | none | the hero joined through his pirate's loot, or `accept button` served off an unjoined pad once the portal manager's read of an unassigned pad is known safe (AS.670's note); headless, with the pass off (`CardStreams::leave_loot_to_accept`) the scripts' own accept passes both reports | none: the reports aren't drawn yet (they wait as before until a press) | [`card_game.rs`](../../crates/guacamole/src/card_game.rs) |
| `card-report` | the card board's own end report drawn (AS.1323, the as-cards-reads lane, 2026-11-30): while the board's reporter (`UI - Theatrical Report - Card Game - Update`) lives, the report bar (`UI TR Bar`, the global record's) across the screen at the place its update's slides end, the won or lost line and the opponent's name on it from its stage 6, each centred where the update hangs it (20 units over the bar's middle and 12 under), a box under it from stage 7 and the score line in it from stage 9 (the stage each branch moves on to, AS.1520), each string the interface's read at run time (`card_game::card_report`, `card_screens::spawn_report`), the lines and the score line in the disc's own font (AS.1410, the as-cards-left lane, 2026-12-01); the bar, the lines and the box slid as the update slides them, each from its stage's coming (`card_screens::report_offset`, AS.1411); our strip's Continue stands for its button prompt | none | the interface path drawing the report's own sprites (AT.16) | visible: no 3D stone stack or blocker on the bar and no clip of it (stages 2-3), no rays (stage 4: `UI_Godray_Selection_FX` is a 3D model), no fades or drop shadows on the lines, no stage-9 prompt (the strip's Continue, up from the board's end); the slides eased out by our curve; each left-out piece on AS.1521 | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs), [`card_game.rs`](../../crates/guacamole/src/card_game.rs) |
| `card-loot` | a card pirate's loot drawn (AS.673, the as-pad-buttons lane, 2026-11-20): while a pirate is in his loot behaviours and a report of his is up, a full-screen panel of ours over the picture (the board's camera is left where the board was, looking at nothing): the reward card report's title, the stone given as the hand select draws it (AS.1370's pips and badge) with its name, the coins report as its coin, its total and the gain in the disc's font (never its title: the reporter's default string, which the coins' layout never draws, AS.1324; the total the hero's gold before the game and a gain of 0 shown as the update shows it, which is every repeat win on ours: his reward tiers hold nothing, AS.1385, AS.1480, AS.1520; the total steps to the sum at stage 8 where the original counts it up over 0.8 s at 7, AS.1521), and a Continue line with the walking pad's bottom face; every word the interface's own string read at run time (`card_game::loot_up`, `card_screens::spawn_loot`). The camera itself is untouched, and the scripts' own report sprites and their slide aren't drawn | none | the interface path drawing the reports' own sprites (AT.16, AS.559's call), the camera read where the scripts want it | visible: our panel, not the original's report | [`card_screens.rs`](../../crates/guacamole/src/card_screens.rs) |
| `card-restore` | the hero back after a card game (AS.481, 2026-11-16; played runs only): the board's teardown runs `Portal - Restore Minigame Stream from Character`, which asks for his character's stream again; once that's seen (the portal's `loaded object for minigame` set by the game's start, then cleared) and `Cutscene State` holds no scene (the original's portal delays a character's entry under a scene the same way), `card_game::hero_owed` says so and the caller answers it as the TV's swap answers a figure put back (his file unloaded and joined again), at once, in place of the engine streaming his archive in; his minion then runs a join's own spawn sequence (under designer control for its clip, about 0.85 s); the TV's join waits out a pause that rests the portal (`scripts::join_waits`, AS.1320: a stone report's pause two frames after the give-back left his definition unticked and his entry with no minion) | none | AS.367 (the TV's own answer through its swap: `play.rs`' `card_hero_back` since AS.553, which drops an ask a hero put on during the game already answered; the restore's load time still none) | after a quit on hub stage 2 he walks (best heading 7.1 units from where he's joined again, 2.2 units from Dreadbeard and the solids of his hat and hook; 16.3 after a no, from 8 units off); after a win his pirate's loot holds him until AS.368's reports end (AS.520) | [`card_game.rs`](../../crates/guacamole/src/card_game.rs), `tests/common/cards.rs` |
| `card-particles` | a played card game's particles held to their disable time (AS.366, 2026-11-15; played runs only): `UI - Particle Remover` sets a particle's remove time from its generators' lifetimes (`particleinfo.generators`), which the host doesn't read, so the write never lands and the board's added second puts removal in the past; the stone's attack particle went at once and the flip waiting on it waited for good. Each particle a card stream's template made is given its disable time as its remove time, as a generator of no life of its own would | none | the particles' generators read (the emitters' part has their lifetimes for a level's own) | none visible: the TV draws no card game; the original's particles may outlive the disable time by their generators' lifetimes | [`card_game.rs`](../../crates/guacamole/src/card_game.rs) |
| `card-misc-slot` | the card game's misc streams one at a time (AS.366, 2026-11-15): a request for a linked misc card stream (the hand select, the reward sprites, a stone's asset) takes the last one's running placements off and runs their SHUTDOWNs before the new one joins, in place of the engine's misc stream slot replacing its stream on a load; a stone's deck or asset asked again starts its header again, as a reloaded archive does; the board's template (`CardGameManager`, file state 5) is no live placement to `control`, so the controller spawns its clone, as the original's does | none | the streams' own loading (AM's line) | none on the TV: a TV run asks a card stream only for a stand-in's win (its reward sprites), and the as-cards-game review's per-step digests of the hub, 201, 205, 208 and 214 are 2.0's to the step | [`card_game.rs`](../../crates/guacamole/src/card_game.rs), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `ship-parts` | a ship part equipped as it's collected (AS.157, 2026-11-08; AS.151's collecting before it): a legendary treasure runs on its own scripts to its gold, its report's continue passed as a hat box's is (`treasure::answer_hats`) and its name shown on the hint box (`level-words`), in place of the report's bar; its part (the level's adventure's, a part a kind: the engines, mastheads, paint and roofs, four each over the ship's own default) is equipped in its kind's place the step its report shows (`ship_parts::on_collection`, the menu's own rule: one part a kind), and at a run's start a collected part on a kind still on its default (a save from before this) is equipped the same way, the highest id of two (`ship_parts::settle`), in place of the treasure menu (`LegendaryTreasureData.ai`), which alone writes `equipped` and where a kid picks among the parts he holds, a default among them. The hub's load, the streams and `_Utilities_Controller` hanging them are the original's own | level-flow: A collected ship part hangs on the ship | AK's line (the treasure menu) | visible: a kid's newest part replaces its kind's, the default and an earlier find alike, and he can't put either back; nothing else rides on which hangs but the Dragon Engine's galley, which only opens. AK's menu takes both out with it: `settle` left in would put a kind's newest find back over a default the kid picked, at his next start. What they leave it is the menu's own record, one part a kind set in `collection - legendary treasure equipped` (the save's layout `1:50eea71a` unchanged; a row this build wrote loads and saves on the build before it, the au-ship-parts review), which the menu reads as it stands, so a kid's parts carry over as they hang | [`ship_parts.rs`](../../crates/guacamole/src/ship_parts.rs), [`treasure.rs`](../../crates/guacamole/src/treasure.rs) |
| `game-room` | the hub's game room shut on stage 1 (AS.154, 2026-11-07; AS.1690, 2026-12-02): `Door_Game_Room` waits on `PuzzleLock` (`PuzzleLock_Template.ai`), whose talk starts the lock puzzle by `Lockpuzzle - Start Puzzle` (the original streams `character/lockpuzzle_stream_all.bld` and swaps the hero for its gremlin), a win bursting the lock and opening the door by its own script. A build without `played-lock-puzzles` keeps the lock off the listing and its placement holds the doorway, so the room stays shut; one with it lists the lock and plays its board (`lock-board`), and the lock's own startup sphere (no longer meeting actors but still a surface, solid by `props::actor_body`'s rule, AS.1697) holds a walk about 5 m short of the lock until a win bursts it: a reading, the original's stop unrecorded. Stages 2 to 4 place no lock. Behind it Dreadbeard's card game, Auric's store and the vault's pile (`hub-screens`) | level-flow: The hub's people | the feature in the playtest builds, the session's call | visible: a door that stays shut until stage 2 in a build without the feature; with it the walk stops some 5 m out of the lock, before the door, where the original's stop is unread; nothing the story needs | none |
| `lock-board` | a puzzle lock's board played by the TV's own rules and screen (AS.1690, 2026-12-02; `lock_rules.rs`, `lock_puzzle.rs`, the binary's `lock_screen.rs`, behind `played-lock-puzzles`, off by default, with `test-hooks`): the TV answers `Lockpuzzle - Start Puzzle` itself, so the original's stream and its scripts (`Mechanics_LockPuzzle.ai`, `Gremlin_LockPuzzle.ai`, `GeneralBoardSetup.ai`) never run and the hero is never swapped; the board is read off the lock's puzzle data at run time and drawn flat in the TV's look (gold blocks, orb rings, a diamond per teleporter pair, a green disc for the gremlin), a turn instant (no camera swing, no fall animation, no sounds), back quits (no pause menu: no Reset, no Bribe), teleporters play (AS.1692), a board with a danger ball or belts quits at once with a line of ours saying it can't be played yet (AS.1714), and either end is told only once the lock has taken its control (AS.1710); a win reads his turns against the fewest the board allows, in our words, not the original's rating (AS.1711); the board steps aside while the level is paused or held (AS.1712); and from the lock's take to its end the board holds the players' minions and the level's `Enemies` under designer control by the scripts' own state macros and clears them, as the original's board mechanics do (AS.1713), and keeps its player's `invulnerable` up, since ours stays on the field where the original's figure has left it, a board whose player falls quitting (AS.2880). Listed: the hub's `PuzzleLock` and 203's `Lock_Template_control_room` | level-scene: A puzzle lock's board plays by turns and gravity | AS.1691 (danger ball), AS.1750 (belts), AS.1693 (look, sound), AS.1694 (pause menu), AS.1695 (the other levels' locks) | visible: a flat board in place of the original's 3D one, no turn swing or sounds, no pause menu | none |
| `hats` | a hat box's end (AU's; AU.39, 2026-11-06): the box's own scripts shake it open, take the hat into the save's `collection - hats` (the box gone at every start after, the level's hats objective counting it) and hold the hero through their report and a wear question; the TV passes the report's continue (`UI_TheatricalReporter.ai` on the listing, its stage 12 raised; since AS.670 a joined player's bottom face passes it too, as the scripts' own `accept button`, which only a theatrical report takes, but nothing the TV draws tells a kid to press, so the pass stays: `ScriptWorld::pass_hat_reports` turns it off for a test) and answers the question no, so a taken hat is kept and worn by nobody, its buffs off, and shows its name on the hint box for its report's stages (`level-words`), in place of the report's bar and the menu's Yes and No (the host feeds no menu buttons, and a Yes would ask for a hat load and a respawn nothing draws). Since AS.2104 (2026-12-08) the hat itself draws at the reveal: `Portal - Load Hat`'s stream, `outfit/hat_NNN.bld`, is the extract's hats part's, linked with the level and joined as the box asks, its own placement registering the hat's template, so the box's clone rises, turns and comes down on the hat's model as its script moves it. The empty outfit AS.158 registers stays, once a run before any box asks, so a box whose hat never joins (the hats part missing or failed, an archive the dump lacks) clones nothing rather than the hero; a hat that joins registers over it. Since AS.2105 (2026-12-09) the report is the kid's (the collected box draws its Continue, `treasure::hat_report_box`, and his press passes it) and so is the wear question (the yes-or-no modal, answered by the box's own page, `treasure::answer_wear`); what's still ours: the portal's `Portal - Respawn Player` after a yes is answered by the TV (`treasure::answer_respawn`), which runs his totals again (`Minion - Calc Minion Stats`) and the spawn's `Game - Equip Minion Hat` in place of the portal's exit and entry, so he isn't seen leaving and coming back; and at every join, in place of the portal's tag load, the TV asks the slot's `Portal - Load Hat` for his figure's saved hat between his tag and his activation and holds the activation on it (`treasure::load_hat_before_spawn`, AS.2686, up to 30 steps, `wear_at_join` putting on a hat the hold gave up on), so his own spawn's equip hangs it; every level links every hat the part holds. Since AS.2106 (2026-12-10) the worn hat outlives the session: the word his figure's values hold goes to guacamole's store with his experience and gold once the scripts move it (`figure_hats`, per profile per figure, where the original keeps it on the toy) and comes back in his tag at every join, a word the disc has no hat for coming in bare | level-flow: A hat box gives its hat; level-scene: A kid answers whether to wear a hat | AK's line (the portal's own entry, the pause screen's hat pick AS.2107) | visible: no beam or step out after a yes, the hat simply appears on him | [`treasure.rs`](../../crates/guacamole/src/treasure.rs) |
| `level-words` | the words the scripts put up over a level (AS's; AS.131, 2026-11-06): the enemy intro's card while its structure holds a sprite, and the hints on `all notifications` (their stay the original's `Notification - Manage Queue`, one of the loop's update macros since), read off the run and drawn in the TV's own look, the hints not while a scene or a zone title hides the announce container (the title's `Zone Title System Update` on the loop since the AS.153 review, its own sprites drawn nowhere), under the pause overlay, the completion screen and the modals, in place of the original's sprites (the card's backdrop sliding up, the hint's box); since AU.39 (2026-11-06) a gesture manager's words (`UI_Controller_Prompt.ai`: what says mash at a chest) and a hat box's hat's name on the same hint box, in place of the controller's prompt box and the hat's report bar; since AS.1910 (2026-12-03) the player notifications (a level's lessons, 209's war machine's; a skipped scene's line; a turret game lost) in a box of their own at the top under the hints' box, where the original stacks its pokes under its hints, at a size up from the hints', each disc button character drawn as the walking pad's glyph by position and each stick as a ring with its side's letter, in place of the poke box and the font's PlayStation icons | level-scene: An enemy's intro names him | AT.15's line (the original's interface drawn) | visible: the layout is ours, no recording of either; a lesson's shoulder words are the disc's PS3 ones (AS.1863) | [`announcements.rs`](../../crates/guacamole/src/announcements.rs), [`announce.rs`](../../crates/guacamole/src/announce.rs), [`lessons.rs`](../../crates/guacamole/src/lessons.rs) |
| `ui-blur` | a drawn script box's blur pane (AS's; AS.1930, 2026-12-04): the TV draws a timer's whole clock box as the interface model lays it out (`interface_host::DRAWN_BOXES`), all but its `UI_Blurbox_Warp`, the mask the original blurs the picture under the box through; drawn as an image it is a grey square of noise over the digits, so it is left out and the box's own fills stand over the level unblurred | level-scene: A timer door counts down | AT.15's line (the original's interface drawn) | visible: the clock's box shows the level sharp behind it, where the original's is blurred | [`interface_host.rs`](../../crates/guacamole/src/interface_host.rs), [`script_sprites.rs`](../../crates/guacamole/src/script_sprites.rs) |
| `held-attacks` | ~~an attack the TV holds back~~ (AU's; AU.10, 2026-11-06, struck at AU.37, 2026-11-07): Pop Fizz's second, and his red's, never reached his scripts. Since AU.37 they do, his beast read, timed, drawn and walked, and the mechanism is gone | hero-attacks: Which characters attack | AU.37 | none | none |
| `engine-walk` | a hero off the movers (AU's; AU.37, 2026-11-07): off the movement scripts' movers (`Movement - Remove Mover` hands the engine his numbers) the engine's own velocity model runs on him on a step no script set his walk, the stick its input while a pad is his `actorinfo.controller` and no played card game's board holds his slot (AS.933, the as-cards-long review, 2026-11-25: the board steers its cursor by that stick with his minion off, and 2 s held walked his hidden body 7.8 units), without the stick's refinements (the turn scaled by it, the top speed cut while turning, the stop past the heading gate); on a step a script set it the walk stays as written, where the original's engine takes its share of that too. Off the movers is 31 of the sweep's 268 presses, 24 characters; the walk with no stick is `steer`'s, the EBOOT's model, and a leap falls at his own deceleration as AG.12's recorded Tree Rex's does on the movers (`a_lunge_off_the_movers_falls_as_the_recorded_one_does`, 1.333 ft/s a step against 1.333-1.345); no recording holds a hero off the movers under a stick | hero-attacks: Which characters attack | AJ's line (the engine's stick model) | none known: Swarm's flight, which sets his walk each step, would run 4.67 ft/s from a centred stick against the 6 it's written at, so it's left as written; a kid sees the drift a stick gives through a punch at the attack's own numbers | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`ScriptWorld::engine_walk`), [`steer.rs`](../../crates/guac-motion/src/steer.rs) |
| `see-through-parts` | a fresh figure's parts his scripts hide as they hang them (AS's; AS.2100, 2026-12-05): the extract hangs every clone a figure's STARTUP makes (AE.23), including one whose own block writes its alpha 0; the turntable runs no script, so the TV leaves the roster's list of those (`character::attach::SEE_THROUGH_STANDING`, Eye-Brawl's optic nerve alone) out of what it draws and frames, where the original's stepper would read the write | figure-turntable | AE's line (the extract reading the hide off the clone's block, a layout bump) | none known while `giants_hero_parts`' roster check holds the list | [`attach.rs`](../../crates/guacamole/src/character/attach.rs) |
| `pad-walk` | an actor other than a hero walked on a pad (AS's; AS.2101, 2026-12-05): an actor a script makes a pad's `actorinfo.controller` (Eye-Brawl's second attack hands his pad to his eye's movement dummy, Lightning Rod's to his `003_SuperLightning`; Ignitor's `010_Element_Form` once in `giants_walkers`' sweep; the AS.2101 review found no other actor walked across 18 suite runs and every attack of the nine roster heroes whose scripts write another actor's controller, unupgraded, AS.2112) is walked by the engine's own velocity model on that pad's stick against the view, by its own ground numbers and solid, as a hero off the movers is, and isn't carried by what it hangs on while it's walked (his attack hangs the dummy and his two eyes in a ring); not under a card board's hold, not a mover's, not one a script walked that step | hero-movement | AJ's line (the engine's stick model) | none known | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`ScriptWorld::move_pad_walked`) |
| `clone-waypoints` | a clone's waypoints (AS's; AS.171, 2026-11-23): a clone keeps its template's, in place of the engine's copy, which no recording reads; since AH.17 a clone had none | the heavy elf's reveal looks from its own (a clone's), and read empty its camera looked from the world's origin; 77 camera shots over the hub, 201, 203, 205, 208 and 214 look from or at a cloned placement's own waypoints, most the card game's, the card pirates' and Auric's | an oracle read of a clone's waypoints | `PushBlock_Template.ai` reads its own waypoints 14 times: a pushed block made as a clone now has them. Its review (headless, every level standing 3,000 steps and the 201 walk): level 201's four intro Chompies (`Cutscene_Chompie.ai`, clones) now walk their paths where they stood, two of them climbing onto the rampart by the tower; the rest that hold a list read none of it (205's cyclopes, 208's and 214's intro actors, the hub's pod) | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) (`spawn`, `as_made`) |
| `part-order` | a skinned model's blended parts' draw order (AS's; AS.821, 2026-11-23): all of a model's parts sort at its one bind-pose box and draw in its own part order (a sort bias of a millimetre a part), in place of the original's order, which no capture reads | Bevy sorted each part by its own box, so Cali's eyes-and-lashes part drew before her head and its clear texels hid her lids; 14 of 255 hero and level skinned models hold two or more blended parts that write depth (Cali on five levels, the ghost, the teeth spawner, five heroes incl. Ninjini) | an oracle frame of a model with blended parts from several sides | a model's parts against another blended thing between them sort as one; a model with one blended part among opaque ones (Gryphon, Cynder, Auric's banker, the lock master) sorts it at the whole model's box now, not its own; every skinned part keeps its main-world mesh copy (memory) | [`character/mesh.rs`](../../crates/guacamole/src/character/mesh.rs) (`model_bounds`, `part_order`) |
| `viseme-blend` | how a speaker's mouth shapes weigh on his pose (AS's; AS.820, 2026-11-24): each joint a shape of his viseme set tracks goes from what posed it toward the shapes' blend, each weighed by the line's stream at the copy's time, by their total weight capped at 1, as a partial clip blends, in place of the original's mix, which no recording reads. The sets track the jaw alone on Brock, the heavy elf and Cali, three jaw joints and eight lip joints on Flynn, five lip joints and no jaw on the Hermit, four lip and two tongue joints on the Lock Master (the TV poses every joint a shape tracks); each shape is one pose (`_A` holds three frames, the TV takes its first, the open one) | the stream, the sets and the speaker are read off the disc and the scripts (the actor the line's sound copy plays on); only the blend is ours. A shape is a pose in its joint's parent's space, as a body clip's: read as an offset off the reference, the card shark (whose reference stands his jaw 37 degrees open of his idle's) would close past his face. The heavy elf's and Brock's idles hold the jaw 9 to 16 degrees off its reference, mostly about its own y, and his shapes turn it about x from the reference, so each shape also takes that turn away: 13 to 44 degrees off his idle's jaw at full weight (the as-mouths review, `notes/` there) | an oracle strip of a speaker's face with the line's stream read beside it | a speaker the scripts play a line on whose model has no face (none of the heroes yet: their sets are in their own archives, unread) keeps his mouth still; the mouth stops with the line's play (its recording's length), so a stream longer than its audio is cut there and a shorter one leaves the mouth on its last frame's shape | [`clip.rs`](../../crates/guac-ir/src/clip.rs) (`Skeleton::blend_over_mouth`), [`mouths.rs`](../../crates/guacamole/src/mouths.rs) |
| `hung-turn` | a skinned clone hung on a hero himself (AU's; AU.37, 2026-11-07): turned by what he turned through, in place of the engine's attachment, which no recording reads; a script's own turn of it stays, and what has no palette, a collider or a pivot, keeps the scripts' facing. Since AS.443 (2026-11-16) what hangs on any other actor itself, static or skinned, is drawn under that actor's drawn turn with its own on top (`Actor::carried`), the turn its scripts read being its own plus that actor's facing (AS.76), and a static model's nodes stand by its whole drawn turn: `Ships.ai` clones the masthead, roof and engine at the ship facing 0 and hangs them on it, which reads as a part of the ship; its solid in the seam (`actor_body`) keeps its own turn; the scripts' collision test of it (`ScriptWorld::query`) takes the drawn turn since AS.1262 (2026-11-29: 203's crusher damage zones, spawned at 0 and hung on crushers facing 90). One whose facing, tilt or roll a script wrote since it was hung is drawn as written (the as-ship-scenes review: the hub's talk button and exclamation mark, turned toward the camera each tick, drew turned away by their person's facing), so the carried turn reaches only what a script clones and hangs. Since AS.819 (2026-11-23) a clone hung on an actor itself (no node, no hero either side) at that actor's own facing starts square with it, its facing set to none as it's hung: the heavy elf's `Magic_Shield`, spawned at his facing and hung on him, read and drew twice his facing (headless 149.5 degrees off him through his fight, 0.1 after). A facing of its own is kept as before, read on top of the carrier's (its review: a sheep's puddle spawned at a random one, `Ships.ai`'s parts at 0); since AS.1081 (2026-11-27) a facing a script wrote since it was hung reads back as written, as it's drawn, not on top of the carrier's (Flameslinger's `pivot null actor`, turned to his pick and read back each step, read his facing twice over and let his arrow go about 205 degrees off; its review's probe over every suite found 201's bamboo platform parts, a sticky bomb on Eruptor, Roller's shield ball and Eye Brawl's eyeball read so too, nothing printed moving); whether the original keeps such a facing in the level or beside its carrier is unread. A chain pull's dust hangs on a node and isn't reached. Since AS.445 (2026-11-18) the same holds on a node axis by axis (`Actor::turned_axes`): the facing, tilt or roll a script wrote since it was hung is drawn and read as written, in the level's frame, and the axes it didn't write go with the node, where it took its node's whole turn each step (a turret's ball, aimed by `New Turret - Track Target With Barrel`, sat at its body's node turn, so the barrel on it never moved; level 201's crane baskets, whose scripts write their sway's tilt alone, turn with their cranes, the as-turrets review). Whether the original holds a written axis in the level or beside its node is unread: the review's census with the TV's nodes set headless (chapter 1, 201, 214's third island, the hub and its ship parts, 205, 208, the walkers and hero parts suites) found the turret's balls (their nodes still), 201's crane baskets and the hub's door handles (one axis written), a card pirate's key in his hand (tilt alone), 201's life walls, a block on 205's `Crane(2)` and several heroes' hung attack pieces (Terrafin's dirt trail, Bouncer's rockets, Warnado's two, Eye Brawl's optic nerve: facing written, held in the level as their node turns; AS.603) | hero-attacks: Which characters attack | AJ's line | Pop Fizz's beast faces as he does, Eye Brawl's eye and its wings as what they ride does (the sweep's only others); the palette is a gate of ours, not the engine's: whether a collider turns with what it hangs on is unread. Turned, Dino-Rang's shield collider stands where it stood, only its facing going round with the pivot his script spins at 400°/s, and the one hit the sweep gets from it (20) goes | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`place_hung_actors`) |
| `hung-draw` | what hangs on an actor taken off (AS's; AS.186, 2026-11-08): a clone hung on a node of an actor taken off, on him, or on what hangs so, drawn nowhere (a static clone hidden with its parts gone, a skinned one let go, an emitter out of play, its system kept to emit again), drawn again if he's put back, the clone kept in the world, in place of the engine's handling: the scripts show only that the engine doesn't take what hangs off with its owner (the cutscene system's own clean-up detaches a minion hung on an actor destroyed under him); whether it draws it is unread; a camera shot's rig taken off at its shot's end is the exception since AS.443 (2026-11-16): what rode it stays drawn where it stands (the sail's ship on the second island's dock, which the scene frames with Flynn on its deck) | level-scene: What hangs on someone taken off | a recording of an actor taken off with something hung on him | none: on the four levels read (213, 214, hub stage 1, 201) every person's script that hangs a hat, a tool or a weapon on itself takes it off at its shutdown but chapter 1's outro Mabu's (`213_Mabu_Generic.ai`), whose three beanies it hides; a hung clone with a solid would keep it, none such hangs on the dump's people | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`hangs_on_nothing`), [`hero_scripts.rs`](../../crates/guacamole/src/hero_scripts.rs), [`creatures.rs`](../../crates/guacamole/src/creatures.rs), [`emitters.rs`](../../crates/guacamole/src/emitters.rs) |
| `hero-tint` | a hero's tint as shown, faded or hidden (AS's; AS.444, 2026-11-16, narrowed by its review 2026-11-17; faded since AS.573, 2026-11-17): while his scripts carry him, his body drawn at his actor's tint alpha (each segment on a copy of its material at a neutral tint carrying it, the opaque ones blending under 255) and nowhere at 0, the colour never laid on his body; a blended part casts no shadow, so a fading hero's shadow goes at the fade's first step under 255 where the original's death turns it off at 0, 17 steps later; off his scripts his tint isn't read; his scripts' clones fade by their own tint as before (AH.67), and the extract's parts on his joints draw only off his scripts; his glow masks (which write his whole silhouette into the frame's alpha whatever his tint) off under 255, as his shadow is (AS.592, 2026-11-18); his actor's replace colour drawn on his body and on the clones hung on him while he's washed, through the shader's replace term in place of the scene's (AS.590, 2026-11-18), which draws each hit's red flash on him as well as his death's wash (its review), mixed on stored values as the original's effect mixes it since AS.614 (2026-11-18; in linear light before, a quarter wash reading as about 45 percent on a dark body), and since AS.611 each creature's and each clone's own wash too; in place of the engine drawing his tint (colour and alpha) on him | hero-attacks (what of him draws) | a recording of a hero fading or tinted (a Giant's cracked floor, a cutscene's tint, a hurt flash) | visible: Cynder's `032_cynder` dash slides to a black alpha 64 and draws grey at 64; his shadow and glow leave at the fade's start; each segment blends on its own, so mid-fade his far parts read through his front (AS.592) | [`props.rs`](../../crates/guacamole/src/props.rs) (`hero_drawn`), [`play.rs`](../../crates/guacamole/src/play.rs) (`show_hero`, `fade_hero`) |
| `eye-in-hero` | a hero hidden while a scene's camera stands in him (AS's; AS.1355, 2026-11-30, narrowed by its review the same day): once the eye has stood inside his reach (his solid's box grown across by its own width either side of his middle, his height as the box has it) a quarter second straight while a scene holds the game (`Cutscene State` up), his body and every clone hung on him, up the chain, aren't drawn until the eye leaves his reach; 205's card house talk looks from the pirate's waypoint 1.8 m in front of the player's mark, and the scene asks no giant alt shot, so a Giant filled the lens; in place of whatever the engine does with an actor round its lens. Hidden, he casts no shadow | hero-attacks (what of him draws) | AS.1355's oracle question: a frame of that talk's shot as a Giant | visible only, in talks and cutscenes: the review's census (Eruptor's scripts and camera, a Crusher-sized box at his pivot, 111 tests of the 201, 203, 205, 208, hub, interiors and walkers suites, 1.07 M steps) has the lane's unheld rule hiding him 31,389 steps, 169 of them under the play camera (201's fight gates, 208's plaza, runs of 1-5 steps) and 394 runs of 8 steps or fewer; held, 25,765 steps, every stretch starting under a scene and none running past one's end more than 10 steps (the eye on its way out); per step, the card house talk hides him 276 steps in one stretch, Dreadbeard's talks on 205's end 3 stretches, no flicker | [`props.rs`](../../crates/guacamole/src/props.rs) (`eye_inside_reach`, `EyeHold`), [`play.rs`](../../crates/guacamole/src/play.rs) (`show_hero`), [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`hangs_on`) |
| `story-save` | the save system's schedule (AS's; AS.38, 2026-11-02): each TV run is a fresh VM where the original's memory carries on, so at each run's start, once its init has defined the save, in the level definition's place on the run's first walk since AS.130 (`Vm::native_first`, so the definition counts what the save holds), the TV makes the title's part (the save system activated, the host profile's save loaded, else the last run's words carried, else the slot marked in use as a new game; each adventure's `complete` filled from it), the Pause Controller's switch's (the level's adventure made current, its slot level written, and since the au-level-end review the level's `level adventure data` taken again, which its definition's STARTUP read empty a step before) and the level initializer's save, since AU.39 and AS.139 (2026-11-06) with what read the save a step too early put right: the chests and hat boxes held asleep until that start, whose STARTUP reads their taken flags, and `System - Set Up Level Objectives`' already-complete loop run again on the save, and runs the system monitor's two save macros (`Save - Run Savegame Wrapper`, the autosave icon's removal) ahead of each walk in `Macros_Animation`'s name, the monitor's other macros not at all; the saves themselves, the requests and every value saved are the scripts' own, `system.save state` the host's ([`story_save.rs`](../../crates/guacamole/src/story_save.rs)); since AU.15 (2026-11-03, the au-saves review) a phone's quit makes the pause menu's Quit Game save at once off the run's words (the slot's percent complete by the scripts' own `Save - Calculate Percent Complete`, then both files to the store whole; off the last run's words between runs), without the request queue, in place of the pause menu's Quit and its save | story-saves: A profile keeps one story save per game, A later session resumes from the save, A quit keeps the level's progress | AM's line (the title and a run of levels on one VM) | none measured on 213, 214 and hub stage 1: the load lands after a run's first step, so a placement that reads the save in its STARTUP on that step reads it as its init cleared it, but of the 13, 12 and 2 placements of the collectible scripts that check the save in STARTUP (hats, story tablets, legendary treasures, fairies, UpgradeOTron widgets, champion tokens) none wakes on the first step, and of the 35, 35 and 22 scripts whose STARTUP runs then, only the init's own and `_EnemySystem_Functions.ai` (`option - difficulty`, which guacamole never moves from its default 1) call a save macro there (AS.118 for a level where one does); the monitor's macros run ahead of his minion where the original's monitor ticks right after it | [`story_save.rs`](../../crates/guacamole/src/story_save.rs), [`story.rs`](../../crates/guacamole/src/story.rs), [`player_loop.rs`](../../crates/guacamole/src/player_loop.rs) |
| `cutscene-skip` | ~~a cutscene skipped~~ (AS's; AS.15, 2026-11-01; struck at AS.81 and AS.82, 2026-11-02): one listed in `level_end::SKIPPED_CUTSCENES` was skipped once it had run a frame by the original's own skip (`CS Internal - Skip Cutscene`), in place of playing it to its end. Chapter 1's outro left the list at AS.52; level 214's intro and its sail at AS.82, whose walks each held on Flynn's or Cali's object reading no actor: no file structure on the disc holds field values of its own (1,565, none with a field list), and the placements whose STARTUP defines those objects (`Object_Flynn_Def.ai`, `Object_Cali_Def.ai`) weren't on the TV's listing (`scripts::with_cutscene_objects` lists them since). The list is empty; a player's △ skips a cutscene through the cutscene system's own check | none | none | none | [`level_end.rs`](../../crates/guacamole/src/level_end.rs) |
| `scene-walk` | a scene actor's walk (AS's; AS.52, 2026-11-02): a `move to` on an actor the engine doesn't walk as a creature (a cutscene's Mabu: no movement data of the scripts') steered by the engine's own velocity model (`guac_motion::steer`) on its movement numbers, at the height it stands, with no body under it (`ScriptWorld::scene_move`), in place of the original engine's move of such an actor, unread; since AS.166 one of the people the TV draws whose solid meets the level stands on the ground under each step instead (a ray from 2 m over it to 4 m under it meeting what the ray caster meets, the level or an actor that acts as an actor surface, its height kept over none: chapter 1's Norticus at the quarry leads the hero 5.4 m up its slope and ended under it, and the hub's walking Mabu stepped 1.78 m up onto a barrel on his path before the surface rule); since AS.187 a scene's jump flies instead, from a velocity its sequence writes with a rise until one of nothing, on that velocity under the actor's own gravity through whatever's there, as its shape is off, and once the sequence gives its shape back within a foot of its landing's height, one whose solid meets the level comes down on the ground under it and stops (201's practice pit jumps Brock off the yard to the landing 3.4 m below, where the walk carried him flat and 6.6 m short; what the engine does to land it is unread, the original's actor has a body to come down on; traced over the disc runs of chapter 1, 214, the hub and 201, the only rises written on a scene walk are Brock's two jumps); since AS.68 from the actor's own velocity as its scripts write it, the walk its one motion (a velocity written under it never flies it too); since AS.79 one whose solid meets the level and isn't one of the people walks on a body as the engine walks a creature, a wall stopping it and its gravity bringing it down onto the ground and off an edge, through its walk and once it ends (chapter 1's outro's three Mabu and level 214's intro's, capsules meeting the level; the outro 3 steps shorter for it, its Mabu stopping where they did across the ground but stepping off the platform's far edge onto the ground their paths end on, 15 m down, where off a body they stood in the air past it, and 214's dock Mabu coming down 10 m from the end of its scene's jump onto the dock: the review's), what moves such an actor in the original unread past its data; since AS.113 a hero too: a scene's walk on him (level 201's intro; his scripts zero his walk each tick while a scene holds him) steps his pivot across the ground at 20 ft/s on what's under him, facing where he goes, from further than 30 m starting there, what the headless runs' unposed rig needs; his own script's (Sunburn's teleport, AU.9) goes through his controller instead, straight at the point on the movement numbers his scripts left him (200 ft/s and 999 ft/s² for the teleport), so a wall stops him, until AU.9 reads what carries him; since AS.326 a clone of `Cali_NPC` on level 205 stands on the ground under each step too, as the level's people do (`level_205::STRETCH_2_GROUNDED`, `ScriptWorld::grounded_clones`): the galleon's scene walks her onto the dock over a 0.25 m step her 3 x 6 ft capsule's body walk stops at, which held the scene for good | level-scene: Chapter 1's outro plays to its end; A Tree Rex's homing charge; A carried bomb counts down; A scene's actor walks against the level; Level 205's way on to Cali at the galleon | AJ's line (the engine's own move read) | none on the levels that play: chapter 1's outro's Mabu walk an open platform on their own 20 ft/s and 720°/s; an actor whose solid meets no level passes through a wall, as level 214's homing charge (a box meeting neither actors nor the level) and the bomb's countdown timers (no shape) would on the original by their data; level 214's key never falls, its own script taking its shape off and its gravity's top speed to nothing (AS.79); 205's galleon Cali, on the ground rule, would climb a step up to 2 m that a body walk stops at, the original's step-up for an actor unread (AS.375) | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `tint-style` | a level material's tint track's style (AS's; AS.451, 2026-11-20): `guac_ir::tint_track` reads style 0 as a loop and 1 as out and back, keys at 60 a second times the rate, straight between them, another style held at its first key; read off the data (every style-0 track on 201, 213, 214 and the hub a flicker that only reads right looping, every style-1 track ending away from its first colour; the engine's sequences and sound envelopes number playback the same way; the data alone can't tell style 1's out and back from a pass played once and held, and 11 of 13 style-0 tracks end away from their first key, so a loop steps at its end), in place of the runtime's own reading, unread | level-scene: A level material's tint track plays | an oracle capture of 214's stove beam at consecutive frames past its track's frame 60 (a loop snaps back to dark red, out and back passes pale yellow again) | a style-1 track the original loops would snap where we glide, and a style-0 one it bounces would glide where we snap; a 2,000-frame sky fade reads either way | [`tint_track.rs`](../../crates/guac-ir/src/tint_track.rs), [`level.rs`](../../crates/guacamole/src/level.rs) |
| `tally-motion` | the completion screen's tally in motion (AS's; AS.607, 2026-11-18): each row's slide, a check's slam and a star's slam timed on the tally's clock off the keys of `UI Animations` (their times, alphas, scales and turns), moving in a straight line between keys where the keyframers name an ease per key, and the screen's shake as a side flipped every 0.05 s and dying over 0.25 s where `UI Animation - Control Sprite Shake` decides its path; the fireworks drawn since AS.621 (ledger `fireworks`) | level-scene: The completion screen's tally | AS.607 | none: no recording of a completion screen; the timings and sizes are the scripts', the eases and the shake's path ours | [`completion_motion.rs`](../../crates/guacamole/src/completion_motion.rs) |
| `fireworks` | the completion screen's fireworks at three stars (AS's; AS.621, 2026-11-19): the scripts' rule as read (rockets, rolls, speeds, lives, the hold), drawn off the screen's two emitter templates, with four guesses: a UI emitter's metre taken as 20 screen units (the templates' scale 20), the screen container's origin as the screen's middle, a trail or burst taken off making no more while what it made lives out its life (a level clone's rule, AH.87's probe; since the as-fireworks review, 2026-11-19: the cut at once they had first ended a burst's 1.5 s glows at its 0.9 s, and the last bursts' particles now finish over the screen up to 1.5 s after the pads are back), and an added generator drawn by an alpha its texture's brightness gives (Bevy's UI blends by alpha only, so what's under it dims a little) | level-scene: The completion screen's fireworks | AS.621 | none: no recording of a three-star end; the rule and the emitters are the disc's, the scale, origin, fade and blend ours | [`fireworks.rs`](../../crates/guacamole/src/fireworks.rs) |
| `stream-stop` | an emitter's stream after it's stopped (AS's; AS.626 and AS.627, 2026-11-19, named at the as-fireworks review): a stream taken off, or out of play, before it made its most keeps making at its rate for at most one of its particles' lives after the stop, then no more (`GeneratorState::off_for`), and a clone's tint alpha fades what its emitter draws, hidden at 0 while its particles live, in place of the original engine's rule for both, unread; the eruption's sparks and smoke (AH.87's reading) are made inside their 2 s lives either way, Slam Bam's Water entry's `waterRing` drops otherwise ran 16-24 s on after their clones went, Voodood's Magic entry slides its pixies' tint to 0 before taking them off | level-scene | AS.627 | none: no recording of a stopped stream past its life; the bound and the fade ours | [`particles.rs`](../../crates/guacamole/src/particles.rs), [`emitters.rs`](../../crates/guacamole/src/emitters.rs) |
| `lightning` | a level's lightning emitter (AS's; AS.700, 2026-11-21): level 208's reflect beams, a `Reflect_Beam` clone whose one generator is a lightning strip. The host answers `particleinfo.generators` on a level's own emitter whose generators hold a lightning (template or clone) as the emitter itself, `generatorinfo.lightning` the same, its `segment width` (the file's, in feet, until a script writes one), `tint color` and `target` kept per clone (`ScriptWorld::beams`), every other generator member answering nothing as every path through `generators` did before; a spawn archive's lightning (a hero's, the level-up's) is kept in the extract-wide part since AS.714 (its files `particles/<stem>.v2.*`) and answered the same, found by its emitter's name (`ScriptWorld::set_spawn_lightning`, set at each hero's join off the level's loaded emitters). The TV lays it as a camera-facing strip from its generator to that target's actor or, since AS.714, that actor's attach node (Lightning Rod's bolt ends on its projectile's last node), in its `segments` pieces, its middle points strayed by up to its chaos percent of a piece's length, drawn anew each frame (held where it freezes), and its texture's v runs along it, repeating, its u across (its sampler's v wrapped: 208's beam scales its texture 700 % along and scrolls it 300 % a second, which the stored clamp draws as nothing; every lightning texture on the built levels holds its length along v, the bolts 128 wide by 256 or 512 tall, AS.700's review; a ribbon lays its texture the same way since AS.720, its v wrapped too: 37 of the 44 ribbon textures on the disc hold their cross-section along u, the rest even both ways). The original engine's lightning draw is unread: the straying's size, the repeat, the texture's axes and the strip's facing are ours. Since AS.1125 (2026-11-28, the as-flynn-bolt lane) a lightning answers its file's `segmentgenerator.taper` (what `UI - Particle Remover` tells a lightning from a sprite by; answered nothing, a cutscene's cloned lightning was taken off the step it was made), the TV draws the tint a clone's scripts write (the remover blanks it as it lets a lightning go, about 0.06 s after it's made), and a level lightning no script gives an end ends where its emitter's file places it (`ScriptWorld::untargeted_end`; not a spawn archive's, not one whose emitter stands at the level's origin or where its clone does), in place of the original's rule for a lightning with no end, unread: every lightning generator on the disc keeps its own end field empty, and the one scene it reaches, Flynn's departure for 205 on hub stage 1, couldn't be reached in the oracle (no state past 213). Its two bolts now run from their scene objects in the sky to their emitters' file places on the ship, in the middle of the shot; no other built level's lightning clone goes without a written end. Since AS.1223 (2026-11-29, the as-bolt-look lane) a lightning's `freeze animation` and `segment count` answer per clone (written, else the file's), a frozen strip whose end its scripts take off keeps the shape it last drew while its clone stands (Cynder's breath freezes each set and fades it over 0.05 s; our reading of the freeze, the fade drawing nothing otherwise), and a lightning's colour goes in at a sprite's strength, 0x7F full, where AS.700 halved it as a ribbon's: the original's single strips at 213's anchor A draw white where her (255, 129, 255) meets the texture's core, which halved can't reach. Our camera's tonemapper still holds those cores near 244 where the original's read 255 (AS.1271) | level-scene | AS.700 | a recording of 208's first beam puzzle (no recording of 208 exists) | visible: the two beams from the start to the pivot and from the pivot along its facing, purple, 1.1 m wide | [`lightning.rs`](../../crates/guacamole/src/lightning.rs), [`particles.rs`](../../crates/guacamole/src/particles.rs), [`emitters.rs`](../../crates/guacamole/src/emitters.rs) |
| `cutscene-fade` | a cutscene's screen fade (AS.1251, 2026-11-29, the as-bolt-look lane): `Cutscene Camera - FX - Fade Out/In` slides a `Generic_GraySquare` sprite's colour; the TV finds it through `cs control data`'s current cutscene's fade record and draws its colour as one flat full-screen node over the level and HUD (z 865), not the sprite's art, and shows the strongest step since the last frame so a one-step flash lands (our reading: the original draws every step on its own frames). The cutscene's shutdown (`CS Fade Cleanup`) takes the sprite off, so no fade outlives its cutscene (AS.1280's census). The join QR, the pause, the completion screen, the alerts and the yes-or-no question draw over it | level-scene | an oracle recording of a cutscene fade (none: no state past 213) | visible: Flynn's departure whites at its bolts; every built scene's fades to black | [`screen_fade.rs`](../../crates/guacamole/src/screen_fade.rs), [`cutscene_fade.rs`](../../crates/guacamole/src/cutscene_fade.rs) |
| `intro-opening` | a held intro's opening black (AS.1300, 2026-11-29, the as-fade-tv lane): the original's level definition lets its intro go at the level's start (201's: the last op of `Level_Definition_201`'s STARTUP sets the one global `IGC_201_Intro`'s `init cs` waits on) and the intro's first scene step cuts to black, so no frame of the bare level shows before it. The TV holds the intro for the hero (`spawn`), so from the hold to the scripts' first fade (at most 60 steps past the release) it draws that black itself, while a hero is in or on his way; one whose scripts are off lets the level show | level-scene | the hold gone (the intro let go at the level's start with its players in), or an oracle recording of a level start (none past 213) | visible: every level start with an intro opens black, no bare level before it | [`screen_fade.rs`](../../crates/guacamole/src/screen_fade.rs), [`cutscene_fade.rs`](../../crates/guacamole/src/cutscene_fade.rs) |
| `turret-pick` | a turret's aim (AS's; AS.76, 2026-11-06): `New Turret - Find Target` runs on the VM, its pointer a sprite the interface lays out each step a turret runs and the view converter's `screen location` write a place on the screen unprojected through the scripts' view; the original's collision of a target against the ray read as the ray passing within 1.5 m of its pivot (`turret::PICK_REACH`), the turret's own shots passing its base (its barrel's nodes unposed, a shot leaves from its base's middle, inside the 26 ft sphere its controller gives it); the barrel aims since AS.445, its ball turned as the scripts write it and the barrel on the ball's static node with it, and the pointer and calibration circle drawn as rings in the TV's style (`turret_hud`) in place of the interface drawing the sprites | level-scene: Level 214's third island | AS.76 | none: no recording of a turret; the pick and the rings are ours, the game's rules and values the scripts' own |
| `turret-get-out` | a turret's get-out (AS's; AS.189, 2026-11-08): `New Turret - Update Player Getting Out` works out the spot a player is let go at (`get out location`, at its controller's distance from the turret, 30° round) and slides two values over 1.6 s, writing his distance from the turret as that distance less the first (0 to 10 ft to the distance) and his height over it as the second (0 up to 25 ft and back); read as written (his distance from the turret runs from the spot's down to 0 and his height back to 0, and the vehicle get-out after them only lets him go) the arc ends back at the turret's middle, so the TV carries him hung from the middle to the spot by how far the first has come and the second as his height (`turret::carry_out`), and leaves a player let go where the carry had him, the scripts' last write that step put back (`turret::let_go`), in place of the original's run of those writes | level-scene: Level 214's third island (Out of a turret) | AS.199 (chotchki's eye) or a recording of a turret's get-out | where he lands may not be the original's: read as written the original leaves him at the turret's middle as its ball turns solid again (the TV's ball lifted him onto its top), where the spot its scripts work out and their own 5 ft check (called by nothing) say he lands by it; no recording of a turret | [`turret.rs`](../../crates/guacamole/src/turret.rs) |
| `boss-camera` | a minion boss battle's camera (AS's; AS.200, 2026-11-08): level 201's life island's ambush runs without its boss camera (`BossCamera.ai` off 201's listing), the gameplay camera following the hero through the battle, in place of the boss camera's framing of the arena about its players and the evil minions (its zoom-out and top-down factors), its shake and its blur; the phase director resets the boss camera at the battle's end, which on our host resets a placement's buffer alone (AH.80), so listed it kept framing a target set the director had emptied and the view flew off over the island for good (the au-201-elves lane's `runs/life-ambush2`); listed, its first stop is the viewport's blur effect (`BossCamera.ai` #308, a value cell would answer it) | level-scene: Level 201's life island's ambush | AS.210 | none: the fight plays under the gameplay camera, which frames the hero and the three about him (the au-201-elves review's five Mac runs: every live elf inside the picture in 86-100 % of samples, none ever behind the camera) | [`level_201.rs`](../../crates/guacamole/src/level_201.rs) |
| ~~`wake-locals`~~ | a woken placement's locals (AS's; AS.224, 2026-11-09; AS.233, 2026-11-10; AS.246, 2026-11-10): on the TV only the hat box's sleepers let go of the locals their script declares at their shutdown and wake with them made anew (`scripts::ANEW_ON_WAKE`, `guac_script::AnewOnWake::Listed`), every other sleeper keeping its locals, in place of the original's rule, every sleeper's declared locals made anew, its tags and what other scripts made on it kept (AS.233 read it off two of the original's states, the VM's default `AnewOnWake::Every`). It picks its player from `Minions` by a deadline held in a local (`player ref timer`; the teleporter does too, but its take doesn't wait on that pick); kept across a sleep it sat ahead of the woken clock by the seconds the placement had run and the player stayed whoever the box had named, so a Giant swapped in at level 201's life wall waited 26 s for the hat box behind it (the au-swap-beams lane's `runs/swap-a4`) | level-flow: A hat box gives its hat | struck 2026-11-13 (AS.246): every sleeper on the TV wakes with the locals its script declares made anew, the hat box's among them (`scripts::anew_on_wake`); the two gaps kept locals hid are AS.268's (`name-extractor`) and AS.269's (`made-anew`) | none | none |
| `name-extractor` | the name extractor's reach (AS's; AS.268, 2026-11-13): `system.object namer` is the interface model's one extractor, and `nameextractor.name checksum` reads the FNV-1a of the told object's name for a placement (a clone by its template's) and any object the linked files name (a text key, a definition, an enemy type), in place of the original's, which names an attach node and the rest too; an object we can't name (a number, an attach node of an actor not posed) is a path through nothing, the read dropped and a check on it skipped as before AS.268, where the original reads its real hash. Since AS.2105 (2026-12-09) a posed actor's attach nodes read their own names (`ScriptWorld::name_nodes`: the hero and what `hands` poses), so every script's search of his nodes by name finds them, the hat's `hat` node among them and also Combat's state effects' nodes, healing food's `head location` and a Giant's carry node (`Titan_Carriable_Object.ai`), which before found none (the as-hat-wear review, AS.2725) | script-runtime: Scripts keep state under their own name | none: the original's names are the files' | hazardous: Combat's state tables and default params are now one per enemy type (before, every type read 0 and shared the first's), and the enemy intro's save fields hold names' hashes; the scripts that name attach nodes (Spyro_PortalManager's hats, Minion, Titan_Carriable_Object, Healing_Food) read as they did | [`interface_host.rs`](../../crates/guacamole/src/interface_host.rs), [`model.rs`](../../crates/guac-interface/src/model.rs) |
| `made-anew` | a woken placement's turns (AS's; AS.269, 2026-11-13; narrowed at its review, 2026-11-13): a placement woken with its declared locals made anew (the original's rule, every sleeper's, AS.233) takes its file's turns (facing, tilt, roll) and, since AS.2081 (2026-12-05, as-205-posts), its file's collision width, length and height before its STARTUP runs (`guac_script::Host::made_anew`, `ScriptWorld::made_anew`; a spike gate's STARTUP builds its row from its own width and then narrows it, so kept over a sleep each wake built a row a spike shorter, down to the one post chotchki met at 205's key door), its place left where it slept, a hung or taken-off actor and a clone left as they are, in place of whatever the original does with an actor it wakes (unread, AS.272); the original's STARTUPs read their own turns as their file's (the locked door its shut facing, the teleporter, push block and chest a tilt or roll they zero after), and Persephone's fly-in sets her down about her landing by her facing, which her first landing leaves 3 degrees off the file's, from where the circle passes 1.2 m inside her landing and never lands | level-flow: The hub's people (Persephone's upgrades) | AS.272 | hazardous: a creature or prop that slept wakes facing as its file has it wherever it stands. Put back to its file's place too (the lane's cut), the au-name-checksum review's census (a log-only probe on the TV, the story driver through chapter 1 and level 214's first two islands on the rule) had 145 wakes anew of 76 placements, 51 moving or turning something, none within 40 m of the hero (two laser-emitter dummies 50 m, Norticus' Chompy 14 m at 79 m, a spinning treasure 1.8 m, spike gates and push-block ends 0.1-0.4 m), and headless level 201's pushed blocks stood at their file's place two steps after a wake before their STARTUP took them back 9-14 m: no script asks for the place, so it stays | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `carried-wake` | where a carried hero wakes the level from (AS's; AS.284, 2026-11-14; narrowed at its review, 2026-11-14): a hero hung on what rides a camera's rig no pose has reached (a model under `Models/Cameras`, anywhere up the chain he hangs on: `ScriptWorld::carried_unposed`) is held for the activity rule where he was last measured from (`ScriptWorld::measured_from`, the TV's step through `hero_scripts::activity_from`); carried by anything posed, the TV's rigs, a sail's ship, a turret, he's measured from where he is, as before AS.284; in place of wherever the original measures a carried hero from (unread). Headless no rig is registered or posed: 205's intro holds its pod and him at the world's origin with its camera for 1,175 steps, 137 ft from Setup_004's controller (range 250), which woke, found him within its 160 ft and played its Biclops' intro over the level's; held, he's measured where he stood. On the TV the flyover's path (the review's runs on 2.0's build) comes 195 ft from that controller at its nearest: it wakes for half a second in its gate check and sleeps again, and no intro plays; a new shot's rig there is unposed for its first frame, where 2.0's build measured him at the rig's held nodes: on level 214's sail its second island's doors, key spawner and spike gate woke anew at three such frames, the gate lowering its spikes, where held they sleep once as the ship leaves | level-flow: Level 205's fights | AS.307 | low: on the TV only a new shot's first frame, held where the last frame measured him (the review's 205, 201 and 214 runs otherwise wake and sleep as 2.0's build); headless the intros' and sails' unposed hangs hold him where he stood, so 201's intro no longer wakes its plateau's bomb spawner from the origin and its Setup_001 stays awake through the intro: 201's headless walk went from 74,746 steps and 3 top-ups to 81,582 and 7, its plateau stretch now waiting 2 s for the bomb | [`script_members.rs`](../../crates/guacamole/src/script_members.rs), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| ~~`unwalked-foes`~~ | the reveal's Chompies unwalked (AS's; AS.344, 2026-11-15): level 208's first room's five Ice Chompies (`level_208::REVEAL_FOES`), whose scripts the exit's reveal waits on, run listed and drawn as the level's people, never walked: they hop where their scripts move them and bite a hero beside them, with no body the engine walks; in place of the original's creatures, walked. Walked, the reveal's `turn to` on its Chompy stops short (348.59° from 348.0°) and the reveal never ends | level-scene: Level 208's way out of its start plaza | struck 2026-11-15 (AS.385, AS.345): walked as `level_208::WAY`'s, the reveal ends; its turn never stopped short, it landed 0.0017° off the heading its scene measures and the scene waits for 0, so a walker another script turns (a scene) lands on the facing asked once within the 0.01° reading (`ScriptWorld::op_turn`) | none | none |
| `control-wakes` | a creature waking as it's controlled (AS's; AS.345, 2026-11-15): a creature the engine walks that a script put to sleep (activation range 0, a buffer over 0) wakes, its buffer set to 0, the step another script takes control of it (`control`), in place of whatever the original's `control` does to a sleeper (unread). The enemy system's queue runs a controller's enemies by `control` alone, passing no range when the controller gives none, and level 208's intro turns Setup_002's spinners and adds off (range 0, buffer 1) until its controller runs them; unwoken they never fight and Setup_002 never ends | level-scene: Level 208's first fights | a recording of Setup_002's spinners waking, or the original's `control` read | low: a walked creature a script controls while another means it asleep wakes. Off 208 it fires on 205 (Setup_001's Cyclops (70), Setup_002's six Chompies) and 201 (Setup_005's foes and spawners, the green Chompy's scene), never on chapter 1, 214 or the hub; there each fight ends on the same step with the same health with it off (the as-208-fights review's probe) | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `fov-self` | a field-of-view check on its own point (AS's; AS.345, 2026-11-15): a target standing at the check's own point is inside the cone whatever its facing (`ScriptWorld::op_fov`), in place of the original's answer (unread). The Ice Chompy's battle checks itself after its range check, so measured as heading 0 its breath waited on it facing within 15° of north. Its distance half (0 ft within 15) can't fail; its angle half has no heading to measure, and a routine that takes one from the zero vector (0°, as ours did) or a normalized dot product fails it: the pass rests on the Chompies' breath reading as the game's, not on the routine. It fires only for the Ice Chompies, on 208 alone of the levels played. Since AS.431 (2026-11-20) a check through a set leaves the cone's own actor out: a beam emitter puts itself into the set it looks through and takes the first found, which the original can't hold there or no beam would reach a crystal; a single target named keeps the rule | level-scene: Level 208's first fights | a recording of an Ice Chompy's attack | low: only a check whose target is where it looks from | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `lifted-reference` | a reference's point lifted over its own actor (AS's; AS.345, 2026-11-15): a write of a reference's own point's height measured from the actor it names (`X/remembered` vertical offset `@X`) takes the point from where that actor stands now, in place of keeping it where the reference was last set (AH.250's rule, kept for every other write). `Calc - Check Path to Target` (the combat manager's alert) writes only that, so after a cutscene set the hero's reference no enemy could see him past where he stood; elsewhere an idle enemy notices him only when a script alerts it | level-scene: Level 208's first fights | the original's measurement on a reference read | medium: every such write on levels 208 and 203 (`LIFTED_LEVELS` over `ScriptWorld::level`, set at each level's install, so it can't outlive either; 203 since as-203-walkway, 2026-11-26: its combat manager's sight check aimed at where the hero had stood at Setup_001's trigger, about 1,800 steps before, so Setup_002's lobber never noticed him even 4 m off; with it, 7 steps), and on every level a hero's own scripts' (AS.815, 2026-11-23: `Calc - Get Actor Center Point` lifts the aimer's point and its target's, so kept where they were set his ranged attacks cast their rays from where he had stood; on the base 18 of 48 heroes' attacks landed at the first spot and missed most later ones, level ground included, and Cynder's breath landed 18 of 36 up and down 201's slopes, with it 36). On 208 it takes every such write, the hero's own scripts' and the portal manager's as well as the combat manager's (the review's probe, `giants_level_208`: the point moved for 10, 76 and 72 of them). Since AS.431 (2026-11-20) not a point its own actor has displaced since its reference was set (`ScriptWorld::put_points`): a beam emitter's ray end, displaced 1000 ft along its facing by the emitter and its height set over it each step, went onto the emitter and the beam had no length. A point another actor displaces keeps the lift (the camera's follow moves its target's points every step; marked too, on a first cut, the camera's lost it). Read on the oracle (as-aim-ref, 2026-11-26, Spyro's three shots beside anchor A): the aimer's own point is at his feet when his autoaim pitches, as ours (`Calc - Autoaim At Actors` puts `from` at distance 0 from `[actor]`, a reference as the other point being where its actor stands), and ours holds the oracle's pitch within 0.01 degree (`giants_breakables`' `a_heros_autoaim_pitches_from_his_feet_as_the_oracles`); the lift's x and z (this row's question) stay unread, since there the reference is bound in the same call. Unread is which reading the original has, the point kept where the reference was set or taken from the actor where he stands; 214's third island was balanced on the first: on every level 214's third island's enemies notice him after its cutscenes and its walk's fight ends him at 15 health of 290, not 200, and the suite's walk on stops short (AS.345's bisect); the rule's spread to every writer on every level is AS.407 (tried for AS.815: it moves the foes' own fights, `giants_chompy`'s stunned Chompy past AH.10's recording and 214's bomb digits off their timer) | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `rig-hold` | a camera's rig past its clips (AS's; AS.141, 2026-11-06): an actor whose model is under `Models/Cameras` holds the last clip its scripts played, at the time it reached, once none plays (`hands::posing`), in place of the idle every other actor goes back to, its slot 0 being its first shot; the original's hold is read off what its scenes need (level 201's pod staying on the dock, the sail's ship under its three) and its headless length, not a recording | level-scene: A camera's rig holds its last clip | a rig posed the step it's made, and a recording of its hold | a new shot's rig, drawn a frame after it's made, reads where the last rig left its nodes until it's posed, what hangs on it holding there, and the first shot's reads the view (AS.145, `ScriptWorld::set_rig`), what hangs on it but a shot's follower staying put and read where it stands, so what hangs on that rides it there (AS.702, `ScriptWorld::stays_put`: a skipped intro's landing pod, its parts at the camera's eye before); a skipped cutscene's animator camera shot sets its rig's clip to its end (its `sequence.time remaining` written 0, AS.707), so the rig holds that end and the landing pod on its node lands where the played intro leaves it: the hold is ours, the original poses it the step it's made |
| `held-clip` | a scriptless placement past its clips (AS's; AS.371, 2026-11-14): a placement's own actor whose placement has no script (`ScriptWorld::scriptless`: level 205's chain pull chain, `Titan_Chain`, a template its peg drives) holds the last clip other scripts played on it, at its end, once none plays (`hands::posing`, the rule `rig-hold` gives a camera's rig), in place of going back to its idle; and the TV draws it as a creature while something hangs on it (`ScriptWorld::scriptless_hung_on`), so its clips pose the node the galleon rides. Since AS.672 (the as-cards-pad review, 2026-11-20; played card games only, lane builds) a clone of the card game's streams holds its last clip the same way (`card_game::card_clone`): a stone's stock turns over on a one-shot clip, the side it lands on its new owner's colour, and back at its idle every stone the opponent turned showed the player's colour. Since AS.1150 (the as-bolt-marks lane, 2026-11-27) a clone of a level's scriptless template holds the same way (`ScriptWorld::scriptless_template_clone`): 205's peg now spawns its chain off `Titan_Chain` (`template-control`), the galleon on the clone's node, which went out again at the clone's idle. Since AS.3039 (the as-208-notes lane, 2026-12-14) an actor only other scripts pose holds the same way (`ScriptWorld::posed_by_others`): a pushable statue's art, which its template's script tips, lies where it fell rather than standing up again across the chest's way. The original's hold is read off what the level and the board need (the galleon docked for AS.372's boarding, and the peg's own restart path holding the pull clip at its end; the board's frames against its own score), not a recording | level-scene: A Giant's chain pull brings its island in | a recording of a chain pull to its end (205's or 208's), the chain's pose and the galleon's place after it | visible: the chain drawn and the galleon at the dock; what an unscripted skinned placement nothing hangs on shows is unchanged (drawn nowhere) | [`hands.rs`](../../crates/guacamole/src/hands.rs), [`creatures.rs`](../../crates/guacamole/src/creatures.rs) |
| `cannon-shot` | the cannon's ball flies flat on level 205 (AS's; AS.372, 2026-11-15): a clone of `Canon_Ball` made on 205 has no gravity until its script sets one (`level_205::FLAT_SHOTS`, read at `ScriptWorld::spawn`), in place of the ball's STARTUP taking its fall off under a check of a deleted variable, which the VM reads switched off (guac-script's crate docs, Checks and flows; AS.96's reading, an oracle run behind it). With its template's 32 ft/s² the ball fired from the galleon falls 3.4 m onto the bluff 46 m out, 30 m short of the gate's blocker it flies flat into; the level's layout (flat over the bluff, the blocker's 23 ft face at its height) and the ball's own later behaviours setting gravity again once it hits are the evidence, not a recording | level-scene: Level 205's galleon cannon blows the gate | a recording of 205's cannon shot, or the original's read of that check settled on the ball's STARTUP (the cave interior's says it skips) | visible: the gate blows; nothing else on the TV's listings makes a `Canon_Ball` on 205; chapter 1's ball still falls | [`scripts.rs`](../../crates/guacamole/src/scripts.rs), [`level_205.rs`](../../crates/guacamole/src/level_205.rs) |
| `cutscene-menu` | a cutscene's menu (AS's; AS.76 and AU.34, 2026-11-06, each lane finding it on its own and the au-hub-people review folding them): a scene made by `Cutscene - Add Scene - Show Menu` (on the hub and level 214 Persephone's upgrade pre-menu alone) waits on its menu's `pick branch`; the TV draws no such menu and buys no upgrade (AK), so the step its scene waits it's backed out of by the scene's own back-out branch (`prompt::back_out_of_menu`), in place of the upgrade pre-menu's page and its buttons | level-scene: Level 214's third island; level-flow: The hub's people | AK | visible: Persephone says her line and her no line with no menu between, on level 214 and on the hub; upgrades are AK's |
| `told-palette` | the static palette under a tell (AS's; AS.52, 2026-11-02): the told actor's where it holds one, the running placement's own where it doesn't, as every `control` on the dump reads it (AU.37, 2026-11-07: a `control` of a beast or a pod plays that actor's clips; until then a placement with a palette of its own read that one first, so Pop Fizz timed his change on his own clip, and level 214's pods played the spawner's legs' slots, three of their five empty, a spawn 0.81 s from its windup against the pod's own 2.19 s); since AS.442 (2026-11-16) a file's placement the game systems tell reads its own too, where AS.80 read nothing (hub Cali's talk and Auric's intro played nothing); what the running placement's own stands for where the told actor holds none is unread | level-scene: Chapter 1's outro plays to its end | AS.80 | the pit's intro plays its Chompies' told clips and runs 448 steps against AH.8's 449 frames (438 before), inside AS.80's 430-455 band | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `clip-loop` | a clip's looping (AS's; AS.442, 2026-11-16): a sequence starts looping where its palette entry's `Sequence._flags` carries the bit and no script wrote the clip's looping, for a level's palettes alone (people, creatures, rigs: 220 of 612 entries on 214); a hero's own palette (`palettes/`, `spawn_rigs/`) keeps every clip one-way unless a script loops it (AH.205's rest: 1,511 of 3,579 character entries carry the bit, his idle and walk among them, which his locomotion script loops itself); a looping random network goes round its first clip, where the original may pick again each round | level-scene: A person rests on its own idle | AS.442 | none measured on the routes run: `giants_route`'s pit intro 448 steps, the suites' numbers in AS.442's note; a hero's clips the same | [`palette.rs`](../../crates/guac-ir/src/palette.rs) (`Loops`), [`levels.rs`](../../crates/guac-extract/src/levels.rs), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) (`ClipInfo::looping`), [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `whole-clip` | one whole clip at a time (AS's; AS.442, 2026-11-16; AH.204's first rule, the engine read as an aid): a base clip neither layered, partial nor additive started on an actor stops the whole one already playing on him, so a looping idle or walk doesn't go on under the next clip; AH.204's other rules (a clip refused while its animation plays through another slot, the playing set's order) stay unbuilt, and where a scene asks a talk and then an idle at once (214's recover-first-part scene, Cali in 214's intro) the idle takes the talk's place at once, which only an oracle run can say is the original's; a random network's slot is its first clip's kind (AS.1742: 203's drill boss's flinch is a network of additive hits, read as a base clip until then, which stopped the loop laying its drill on the floor). AS.1720 had held such a displaced loop in the actor's pose and came out with that read; what a played-out one-shot whole clip shows before the next is unread off a cutscene (the model's idle), and on a cutscene's object is `scene-hold`'s | level-scene: A person rests on its own idle | AH.204, AS.1742 | the hero's locomotion clips are layered, so his walk, idle and fall are untouched; a hero's two whole clips at once (an attack under a hurt) now one; the suites' numbers in AS.442's note | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`whole_replaces`), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) (`clip_infos`) |
| `scene-hold` | a running cutscene's object holds a played-out one-shot whole clip's last frame (AS's; AS.1742, 2026-12-03): while an actor is one of the current cutscene's `cutscene objects` (read each step, `anchors::scene_objects`), the last one-shot base clip played on it, played out and not stopped, poses it under the rest until a whole clip plays on it again, for at most 12 steps (`hands::SCENE_HOLD_STEPS`, counted each step by `hands::note_scene_holds`; AS.1820), then his idle (`hands::posing`); off a cutscene it goes back to its idle as before. Read off the clips: a scene's clips chain end to start (201's landing pod's `Landing.ma` ends on `GroundedLoop.ma`'s first frame, every attach node within 0.01 m) and the next scene's step comes by the camera's timing, six steps later; at the idle in between the pod's sail and yard rose and fell and the plank swung 8.9 m. Unbounded it froze people through their lines where 2.0 idled them (the as-203-drill-fix review: 214's dock Mabu on `Mabu_Sigh`'s end 26 s with no presses, Cali 5.6 s, Flynn 3 s, 208's Heavy Biclops on `HoodedBiclops_AxeThrowWindUp`'s 5.3 s); no field of the palette or the call tells the pod from them (each has a looping slot 0). What the engine shows off a cutscene is unread | level-scene: A person rests on its own idle | AS.1742, AS.1820 | the oracle on 201's landing and 214's intro: frames 0-10 after the pod's `Landing.ma` ends (landed, or its idle) and frames 0-60 after the dock Mabu's `Mabu_Sigh.ma` ends (frozen, or his idle) | visible: 201's pod stays landed through its handover (`giants_level_201`'s pod test, 0.014 m a step at most); a scene's people go back to their idle 12 steps after a one-shot (208's `its_intros_heavy_biclops_hold_a_wind_up_only_a_moment`) | [`hands.rs`](../../crates/guacamole/src/hands.rs) (`posing`, `note_scene_holds`, `played_out`, `played_out_end`), [`anchors.rs`](../../crates/guacamole/src/anchors.rs) (`scene_objects`) |
| `unbuilt-door` | a level a script asks for that the TV doesn't play (AS's; AS.1874, 2026-12-03): a `Change Level` naming a level on the disc that isn't on `guacamole::played_levels::PLAYED` (the landed story levels and the hub's four stages, one line a level) is refused by the switch (`level_switch::refuse_unplayed`); one on `played_levels::BUILT` (206, AS.3200) is built ahead and refused the same, flipped by moving it to `PLAYED`: nothing written to `system.load level`, no level end, the global emptied so his next talk asks afresh, the refusal counted on the world; the TV puts up a notice in our words for 5 s over the level (`announce::UNPLAYED_NOTICE`) and he plays on where he is. `GUAC_LEVEL` and the dev entry load any level still | the original loads the level asked; past 203 that is level 200, where nothing of its own runs (AS.1874) | each level as it lands joins `PLAYED`; the row goes when every level a script can ask is built |
| `pause-rest` | what runs through the game's pause at 0 (AS.205, 2026-11-09): the music controller (its script and its sound system update) under every pause the portal doesn't mark, where the original's pause controls it only when asked to play sound (a level end's does, a scene's movie's and Cali's yes don't); and every placement the bootstrap and `global.bld` place, less the portal's, stepping on as systems the engine runs whatever pauses, a reading (the level end's sequencing, on the game systems' update set, steps through a pause it never lifts, though the maker's rule alone would carry it, the pause being the game systems' own, and the pause's own controls of the UI, the pause controller, the trophy checks and the music read the other way: AS.220) with no recording of a pause behind it; the placements `Pause Ignore Actors` names, the one making the pause and what it takes `control` of run on as the scripts say | level-scene: The level rests while the game is paused | AS.220 | none on the routes run: the music played on under a movie before AS.205 as it does now; what the systems run under a pause is what they ran before it | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `hard-landing` | a steered actor's fall landing (AS's; AS.97, 2026-11-06, the review's 40): a walk with no destination that ends a frame on the ground begun off it, pressing into the ground past 40 ft/s (`guac_motion::hero::HARD_LANDING`, over the 35 every other landing the suites hold comes to, under the 47-89 of Setup_004B's lobber's drop and its closets' jumps), loses what pressed in, in place of the proxy's solve taking it as the original's does, unread. Under it the fall keeps its whole walk, which the next frame lays along the ground: Setup_004B's lobber, off his 12 m ledge, skidded past his path's end at 85 ft/s. Steered actors alone (`Hero::step_steered`, called only from the creatures' walk): a hero's frame, his pad's launch, his bounce and his drops never come here | none | AS.132 | none on the routes run: no landing past 30 ft/s outside `giants_island2`, none past 35 in it but Setup_004B's, and `giants_route` and `giants_hub` hold no steered landing at all | [`hero.rs`](../../crates/guac-motion/src/hero.rs) |
| `gravity-drop` | a script's gravity on an actor at rest (AS's; AS.217, 2026-11-09): an actor at rest off the ground that a script gives a gravity where it had none (a lobber's arrow, hung 80 ft over its target on a gravity of 0, then 500) falls by it as a launched one does (`ScriptWorld::drop_by_gravity`), through heroes' and creatures' bodies to the level under it, one with no solid stopped on the level's ground there and one over nothing falling out of the level, in place of the engine's mover update moving any actor with a gravity, unread | level-scene: A lobber's volley falls, burns and goes | AJ's line (the engine's movers) | visible, slightly: an arrow its script sets 1.5 ft over the ground as it lands comes to rest on the ground itself, its shaft 1.5 ft lower than its script puts it (whether the original's mover stops it there or lets it fall on is unread); a dropped actor's solid meets no hero's or creature's on its way down. It drops more than the arrows (the au-push-arrows review's census of the disc suites over chapter 1, 214, the hub and 201, 2026-11-09): door lock parts, wall bricks, a thrown bomb and an elf's helmet, each then set flying by its own script's velocity (201's run: every one of them); level 201's bridge boards from their scene's write, ~10 m to the level, where the surfaces rule (AS.168) let them go; the cutscene system's invisible minion stand-ins (`Dummy_Inviso`, at gravity 200), now on the ground under where they're made; a grunt's weapon 0.25 m up on chapter 1 and a hat box's lid | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `self-heading` | an actor's heading at itself (AS's; AS.1230, 2026-11-28): `positionmeasurement.heading` of an actor measured at that same actor reads its own facing (`ScriptWorld::get_member`), in place of the heading of the zero vector between its point and itself, 0 (+z). Widened (AS.1420, 2026-11-30) to an actor measured at the actor that spawned it, on its point, neither a hero: 205's monster door (`205_EnemyDoor.ai`) spawns its second leaf on itself and displaces it 12 ft (8 for its scaled door) along that heading plus 180, and every branch of the script then puts the leaf across its doorway; at 0 each went south, door 9's 2.4 m into its house. The same pattern places 205's two cranes' co-op checkers. Placed actors keep the zero vector's: read for any two actors on one point it also turned 214's and 205's padlock targets at their pieces, which moved 214's second turret game's padlocks and failed `giants_third_island`; a hero and his dummies keep it too. Every script that asks it turns something by it: level 203's Chompy pipes throw each Chompy along it at the pipe's id in ft/s, each pipe facing into its own arena (`GasJet_Pipe(8)` 225, `(9)` 315, `(13)` 225, `(14)` 315), and at 0 pipe (8)'s 80 ft/s throw carried every Chompy off the lower floor's north edge to die under the level; 201's `Bridge_Activator.ai` roots (listed), 203's `Crusher_Top.ai` drop zone, 208's and the hub's `Snowman_Bottom_roller.ai` spawn and 200's `200_House_Titan_Destructible.ai` debris (unlisted) ask it too (the census over every built level and the hub, as-203-lower-review `logs/census-heading-*.txt`) | level-scene: Level 203's lower floor | the original's heading of a zero-length measurement: oracle, level 203 at Setup_004's first launch, the first Chompy out of `GasJet_Pipe(8)`, frames 0-60 after its launch: its x and z (ours toward 225, theirs toward the pipe's facing or +z) | medium: at 0 pipe (13)'s Chompies also flew off Setup_001's yard to die (now fought in it, the AS.992 review), (14)'s land in its trench either way; 201's bridge roots now lie across the bridge's foot where they lay along it; the drop zone, snowball and 200's house debris turn with their actors once listed | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `fly-slide` | a launched actor carrying a hero slides on the ground (AS's; AS.540, 2026-11-17): what the flying move sweeps through the level, where a hero hangs on it or on what hangs on it (`ScriptWorld::carries_hero`), slides the rest of a step's motion past a hit along walkable ground (a normal at least the walk's 0.69 up), starting a cast's slop off it, and stops at anything steeper, in place of the engine's mover moving an actor along the ground by its velocity, unread; widened (AS.2959, 2026-12-13) and narrowed (AS.3092, 2026-12-14): a launched actor its scripts made a roller (`move type` 2, as `Rolling_Bomb.ai` sets it with its ground numbers) that a script sets going level along the ground (under 0.05 ft/s up or down: not 203's debris or coins, nor 209's lobber's dummy set 0.25 ft/s up) while it rests on it slides too, slowing by its ground deceleration till it stands (210's rolling bomb); loot and a foe's homing actor keep `move type` 0 and stop as before (with any level set rolling, a 209 gear rolled 17.2 m down a slope off a 4 m ledge on gravity's slide); the 0.05 bound and `move type` 2 as the roller's mark are our reading of the data, the engine's own mover unread; every other launched actor stops at its first hit as before | hero-attacks (an attack that carries him) | AJ's line (the engine's movers) | visible: Warnado's spin carries him along at its speed (7.77 m over its 33 hung steps headless, where it stood still), Wrecking Ball rolls in his shield ball on his roller (4.36 m, was 0.22); widened to every launched actor it let a pushed block or a landed pickup slide on forever (nothing in the flying move brakes it) and failed 11 disc tests, so a braked slide for all of them is unread; a patch over that rule, not the rule: every launched actor the review saw stopped on walkable ground has a ground deceleration of 10-500, the spin dummy 0, set by Warnado's script, and nothing else is stuck for want of a slide (AS.574) | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`sweep_sliding`) |
| `creature-paths` | a creature's way round a wall (AS's; AS.1543, 2026-12-01): a walker whose scripts `move to` a hero (no path), pressed 120 steps (it moved under 2 cm a step, short of him; at 30 short presses the base got out of by itself moved 201's walk) with no straight line to him at knee height past the level, its props and its gates (the heroes and the walked creatures don't count), walks a way found by A* over the walkable ground (half-metre cells, each a ray down; a step up to 0.5 m, down to 1 m; its half width clear of a solid at knee height, 0.3-1.2 m; 30 m round it, 3,000 cells), pulled tight to straight legs, to the first place that sees him; its search going on over steps on 1,500 rays a step shared by every walker (at most about 1 ms a step on the M3 Max's release profile, where a whole one cost up to 102 ms on 205: the as-paths review), 300 steps' wait after one that found none or a way it stood still on 60 steps; the way dropped when its scripts stop asking, when he moves 3 m from where it was found for, after 600 steps or once walked; the target itself may stand over no ground (201's hero on the crack between two floors at Setup_005) (`guac_motion::route`, `ScriptWorld::move_walkers`), in place of the original engine's routing, unread. Read from the data: nothing. The levels place `SmartPath_` nodes (201 12, 202 3, 203 16, 205 9, 207 3; activity state 5, no script, each one lone 2-6 point polyline at a corner, a ramp or a step, no links between them) that no op names, so it's the engine that reads them, by a rule unread; on 203 the cells' way round the stairs' wall passes within 1.5 m of node (14)'s bend | creatures: a chasing creature reaches a hero behind a wall | the original's routing over `SmartPath_` nodes read (AS.1543's oracle question) | visible: a creature walks round where the original's may stand or take a node's bend; a slit narrower than it on the straight line reads as walkable (the lines are rays), so it stands there as before; a search for a hero it can't reach takes up to 162 steps (2.7 s) to give up, and a way is found in 1-5 steps most often, 67 at most (of 254 found on five levels) | [`route.rs`](../../crates/guac-motion/src/route.rs), [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`way_round_press`, `way_round_aim`) |
| `flying-contacts` | a flying actor's touch on ground it could stand on (AS's; AS.836, 2026-11-24): a launched actor's level contacts (`collisioninfo.environment contacts`) keep a walkable face (a normal at least 45 degrees up) only when its step came down onto it, a tenth of the step's motion both downward and into the face, or it rests there; the step's motion is the engine's move plus what its scripts moved it by since the last one (`ScriptWorld::flown_to`), so a shot set down a slope by its position counts; walls and ceilings always count | hero-attacks (a shot up or down a slope) | the projectile manager's wall check reading the original's contacts, unread | visible: `Check for Detonation - Wall` judges a contact by its normal's heading alone, which reads 0 for level ground, so a shot held 3 ft over a climb (`Projectile Flight - Trace Ground`) touched the slope ahead and went as at a wall; on the smooth bench (six taps a case, 8 m) Storm Giant's harpoon up the slope 0 to 3 of 6 (6 level), Spyro's fireball 0 to 3 (3 level), Gill Grunt's near-up 1 to 3 (3 level), the sea dragon's down 6 kept (velocity alone took it to 4: its bolt is moved down by its script); whether the original's contacts hold the floor a shot skims is unread | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) (`lands_on`, `move_actors`) |
| `cinematic-camera` | ~~an animator camera's shot~~ (AS's; AS.52, 2026-11-02; struck at AS.78): its clip's `raw duration` read as nothing off a palette entry and a clip past one Havok block refused, so the shot lasted a step and the view held. Since AS.78 a palette clip has its length, the reader takes every block (`SplineAnimation::more`, the IR's `SlotEntry::Blocks`), chapter 1's palettes hold its camera rigs, and the drawn rig's nodes pose by its clip block by block, so the follower the camera system hangs on node 0 carries the view. A reading, no recording: the node's turn as the TV's other nodes take it | level-scene: A cinematic's camera shot lasts its clip | none | none on the shots' lengths (the clips' own); the paths' look unchecked against the original | [`creatures.rs`](../../crates/guacamole/src/creatures.rs) |
| `tool-let-go` | a bomb gone off in his hands (AU.33, 2026-11-06): a placement's reset of itself takes it out of `Player 1 Tool` and `Player 2 Tool` (`scripts::add_scripted`), in place of whatever lets go in the original when a bomb's count runs out over him: its scripts let go on a throw and on a reset while it's carried, and left held no other spawner clones a bomb and no Giant lifts, which can't be what ships | level-flow: A bomb run out in his hands is his no more | a recording of a bomb run out, read for what clears the reference | anything else a player holds that resets itself lets go too | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `fall-reset` | a hero with no ground (AS.146, 2026-11-06): nothing within the ground finder's 160 m under him, on his own feet, his ground's type reads 0, his separation how far he's fallen and a foot at least, his vertical offset 6 ft at least, in place of whatever the original's ground reads there, unrecorded: under 0 the mover update takes a mover off every step, and past 5 ft the safe point trail records nothing. So gravity and the stick go on and the minion's own check, past 225 ft, sets him back on his trail. Hung on a rig or held by a scene he reads -1 as before, his mover off: level 201's intro walks him off its pod along a plank with no solid, on no gravity. Under it `Hero::catch_fall`: falling past 1,000 ft he's set back where he stood half a second ago at least, for a hero no script ends a fall for | level-flow: A hero over nothing comes back; hero-movement: A knock over nothing comes back at once | the original's ground read on a miss, for a walk, a jump or a put over nothing (unread: no recording has a hero walk off an open edge). **The knock half** (AS.1562, 2026-12-01): a hero a hit's knock set going (`Combat - Knockback` closing on him with a returned time, `guacamole::knock`: a knock his resistance turns away, a Giant's, returns none and marks nothing; the mark held for that time and until he's on the ground, never past `KNOCK_HOLD`'s 1 s over it, ended by a rig's hold, guac-motion `Hero::knocked`) reads the ground finder's miss over nothing, past the minion's 225 ft, so his own script sets him back on its trail's newest point the next step. Read: level 213's oracle (AS.1501, as-205-mac's k1 and k3) has a bite carry him 1.21 m past an open edge and the next read, 2 flips on, back on the ground 2.7-2.9 m inside on the same trail point both sessions, never under the floor; ours now 1 step, never under it (`giants_chompy`'s edge test), where it fell 68 m first; 205's far yard 1 step, a 0.36 m dip first. A read of that one case: knocked over ground at any depth, or mid-jump over it, he falls onto it as before (guac-motion's unit tests). Not read: whether the original's rule is the knock's at all or every hero's over nothing (a walk off an open edge, never recorded), and how its finder reads a miss | a hero whose shape holds him on a lip with nothing walkable under his pivot reads a gap (AS.155, 2026-11-07: `Hero::on_a_lip`, none or past 225 ft), so his gravity slides him off the rim and his minion's check brings him back, where a gap of 0 left the walkable check refusing every heading with the stick dead: a reading, no recording has a hero at rest on one, and the proxy holds a shape there as read (support to 45°). A rim over a drop in reach reads 0 as ever, and the walk off it isn't refused; a scene holding him over nothing isn't falling and stays. A hero left in a cliff (AS.159, 2026-11-07: walking off level 214's top, his lean turned upright in the air with no cast moving him, as AG.71's replays have it, and swung him 0.39 m in, every cast stopping at once) comes out by the recovery alone, from over `INSIDE` in or from any depth once a step got him nowhere (the AS.159 review: left a hair in the third island's bank, every cast along it stopped at once), a second air step stopped on a twin plane takes it as the ground's does, a cast a solid answers at once while the motion only slides along it goes on past it (a Chompy held Tree Rex's fall against the pit's wall), a second step's cast stopped at once on no plane, a triangle met from behind, goes on through (`Proxy::integrate`), and ground only over his head, the finder's upward ray, reads as none under him (`Hero::fallen`): a reading, no recording has one | [`hero.rs`](../../crates/guac-motion/src/hero.rs), [`hero.rs`](../../crates/guacamole/src/hero.rs), [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `facing-wrap` | an actor's facing written a whole turn or more either way is kept in `[0, 360)` (AS.348, 2026-11-28, as-208-keys2): a beam pivot (`Reflect_Round.ai`) adds 45° a press, and level 208's last crystal (`208_Special_Crystal.ai`) wakes the level's end only on its pivot (5) facing between 5° and 90°, which from its placed 280° it reaches only turned past 360°; unwrapped it read 370° and the level never ended. A facing within a turn reads back as written (AS.1081's -135°) | level-flow: Level 208's end | the oracle's read of a pivot's facing after two presses past 360° (Reflect_Pivot_Round(5) at 280° pressed twice: 10° or 370°), frame-countable | every actor facing a script writes on every level (`script_members::one_turn`, the orientation facet's setter); a script comparing a facing it wound past a turn reads it wrapped | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `point-facing` | a facing a script writes to a file waypoint is kept in `[0, 360)` (AS.2070, 2026-12-04, as-pt04-world): `PushBlock_Template.ai` writes each track leg's heading on its waypoints and picks its corner arrow's facing from literal cases on the turn (90, -90, 270, -270) and the leg's facing (0, 90, 180, 270), which cover every corner only in that range; our heading's (-180, 180] read west as -90 and level 205's undead corner fell to the fallback, its arrow turned 90 the wrong way | level-flow: push blocks | the oracle's read of a push block's corner arrow at a west-to-north corner (205's `Push_Block_Template(11)` at (52.56, -40.31)): its facing, one frame | every waypoint facing a script writes on every level (`script_members`, the point turn's setter); a relative facing on a waypoint stays as written | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `remembered-turn` | a turn a script writes to a remembered point (`placementreference.remembered`'s orientation) is kept on the point, read back in place of its actor's, and dropped when the point is put somewhere or its reference set to an actor again (AS.2082, 2026-12-05, as-pt04-world2): `Calc - Autoaim At Actors` puts its `from` on the aimer, writes its `facing override` there and cuts, weighs and aims by that facing; our host refused the write and read the actor's own, so 205's rail cannon, facing east while pushed west, aimed its smash (7 ft either side of its line, out to 21 ft) behind it and left the barrels in its way inside its solid. The drop at a put is the macro's own need: with no override it reads the point's turn right after putting it on the aimer, which must then be the aimer's; whether the original's point keeps a written turn past a put otherwise is unread | level-flow: push blocks | the oracle's read of 205's rail cannon pushed its last leg west onto its barrels: which barrels stand on the frame it stops | every remembered-point turn a script writes on every level: the aim macro's override (push blocks, the cutscene clip check), `CameraControl.ai`'s look-from points (its actor's own turn, or toward its look-at, read by nothing), `Projectiles.ai` and the portal manager's exit point (their actor's own turn; the exit point's read by nothing) | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `void-floor` | a dying creature out over the void (AS.2180, 2026-12-05, as-205-posts): a creature the engine walks whose solid meets actors no more (its death's first act), with nothing under it in the ground finder's 160 m and nothing over it in its 80 m, has a measurement to its ground taken to where it stands (`ScriptWorld::void_floor`), its ground itself still none (type -1), in place of whatever the original's world does with it (unread). Given to every actor there, 208's big battle's living foes knocked over its pit never fell to their deaths and its controller waited on them. A dying creature's own death waits on it being within a couple of feet of its ground before it takes itself off (`S2_Enemy_IceChompy.ai`'s `death`): one a death blow knocked off 208's Setup_004 ledge fell for good, slept out of range 113 m under the hero and never left `Setup_004_Enemies`, so the controller never came off and jump pads (4) and (5) never turned on. Its 34 steps from death to off are its own death's, cut short: knocked over the ledge it reads as landed at once, where one dying on the floor takes about 51 (the as-205-posts review). The test is the solid's contact alone, so other walked actors with contact off out over the void answer too: food flying to the hero over an edge (205's, 208's and 214's, its own height check skipping either way), 203's cranes and 209's machine parts (hundreds of steps, their walks printing the same with the rule off) and a frozen foe | level-flow: Level 208's fights | the oracle's read of a foe knocked off 208's Setup_004 ledge into the void dying: whether and when it's taken off | low: only a dying creature out over the void, which now ends its death where it was knocked off (a puff in the air); the 7,200-step census and every `giants_*` suite on as-205-posts' tip | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `footed-ground` | a dying creature standing where its pivot isn't over its ground (AS.2196, 2026-12-06, as-pt04-holds): an actor the engine walks whose solid meets actors no more (its death's first act, as `void-floor`'s) and whose controller stands it supported, with the ground finder's point past the snap's reach (0.375 m) under its pivot or none, has its ground where it stands (`ScriptWorld::ground`: its pivot, normal up, the ray's material or 1), in place of the floor under its pivot. A creature the engine walks never reads past a prop (`surface-ground` is a still point's), so a dying one resting on a trunk or barrel reads the prop's top, within the snap's reach: its ground where it rests either way. Level 208's `Enemy_Chompy_Ice(8)`, knocked up by a death blow under another stream of draws, stood on a ledge's lip by the edge of its round body (0.864 m, centred 0.914 m up; the lip 0.22 m over its pivot, the contact inside the steepest standing slope), the floor 3.45 m under its pivot; its death waits on its ground within 1.7 ft, so it hung there dying for good, held `Setup_004_Enemies`, the controller and jump pads (4) and (5). One standing over the floor its ray finds measures as before, to the bit; a living one on a lip reads the floor under its pivot as before (given to them, two of 205's Cyclopes standing on a lip in Setup_003's fight read it and every later step of that walk moved, so what the original's living foes read there is part of the oracle's question) | level-flow: Level 208's fights | the oracle's read of a creature standing on a lip, dying and living (its ground's point and type as its scripts read them) | low: only a walked actor with contact off (a dying one, or the rest of `void-floor`'s set) its controller holds where the ray under its pivot finds nothing within 0.375 m (a lip, another walker's or a hero's body, a stair's edge), where it now ends a death resting instead of hanging; living foes on a lip are AS.2300; see AS.2196's note for every suite and census it moved | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `surface-ground` | the ground under a still point passes a prop that doesn't act as an actor surface (AS.2073, AS.2214, 2026-12-07, as-pt04-javelin): `ScriptWorld::ground`'s ray goes through a prop whose solid has `acts_as_actor_surface` 0 (a trunk, a barrel, a pot), as the ray cast does (`Minion - Check Target Blocked`'s rule, AH.21), for a placement that neither walks, flies nor has a gravity (a dummy, a marker, the point a projectile's trace measures from), in place of whatever the original's ground under a point over such a prop is (unread). A projectile aimed at a trunk holds 3 ft over the ground under its target (`Projectiles.ai`'s trace ground); with the trunk's top for that ground Chill's javelin flew over every trunk. Given to everything (the patch's form), the turret's padlock's pieces on 214's third island bounced off the floor under the padlock's target, fell off the ship and the turret's game lost its pointer, so what walks, flies or falls reads what it would meet; a hero's ground is his footing | combat: projectiles | the oracle's ground point under a projectile's target over a barrel (frame-countable: Chill 1.8 m from a trunk, first throw, does it break) | low: only still points over a trunk, barrel or pot; every `giants_*` suite and the 7,200-step census on as-pt04-javelin's tip (AS.2214's note) | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `flying-pass` | a flying solid whose actor contact is off (`interacts_with_actors` 0: Zook's rocket and its shrapnel, Eruptor's lava lob, Chill's javelin) passes every hero's and creature's body in `ScriptWorld::move_actors`' sweep (AS.2330, 2026-12-08, as-pt04-food), and meets its target only by its scripts' touch test (an overlap at a step's end reads as a touch); a prop's body (a breakable, a door, a block) still stops it, the level too. The flag's reading; the original's engine on a lob meeting a foe's body is unread | combat: projectiles | the oracle's lava lob meeting a foe's body (AS.2330) | medium: a burst's pieces now reach a second foe behind the first (Zook's shrapnel), and a lob from against a Shield Swarmer flies on; one hit per foe per shot either way | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `touch-turn` | the scripts' touch between two actors (`positionmeasurement.collision`) takes the solid of a placement running a script in `script_members::TURNED_TOUCH` (`205_Spinner.ai` alone), and of a launched actor (AS.2331, 2026-12-08, as-fly-oracle), turned by its own angles (AS.2072, 2026-12-04, as-pt04-world; narrowed at its review, 2026-12-05). The launched half is the oracle's: on 213 Chill's first throw from where the oracle stood her (real timing, 3 boots each) breaks `gourd_01(10)` and `pottery_2(5)` from anchor A and `gourd_01(12)` from its north-north-east; her spear's 18 ft capsule lies along it by its own tilt 90, and stood upright 1.37 m over the spear and circling it as it spins, ours missed both from anchor A and went over 205's `mabu_trunk(19)` from three sides; from `gourd_01(12)`'s west side the oracle leaves it standing and ours breaks it (AS.2525). A launched ball keeps its upright place, held for 203's walks and not by the data (the file's turned balls carry offsets that cancel a turned rise, as its capsules' do; AS.2555): on 203 that flipped four of the troll's bullet's touches and 18 of `giants_level_203`'s walks failed where the lobber never threw, knocked back past its own 80 ft reach of the walk's fixed spot (AS.2555; AS.2528 asks the oracle). No foe's shot takes the launched branch on the landed levels (AS.2331's as-touch-reach note). The rest of this row is the blade's: `205_Spinner.ai` hurts a minion its solid touches, and its solid is a 50 ft capsule laid along the blade's arm by its own tilt 90 and heading; stood upright at its offset (`Actor::havok`, AG.244) it touched nobody and the blades hurt no hero. Every other solid and the other tests between two actors (the separation, the gap to a shapeless one) stay upright, AG.244's open half: turned for every actor it moved what touches what on every landed level (203's `camera_change_11_10` no longer fired for Tree Rex, its troll's bullets newly hit Eruptor, Tree Rex's `112_uBludgeon_upgrade` newly touched foes) and with a 205 spike row whole at each wake failed 13 of 203's walks at his health between fights, AS.2083 | level-flow: hazards | the oracle's read of a hero's health in a 205 blade's sweep (`Spinner(8)` at (76.4, -80.0), a hero standing at (70.49, -83.31)): hurt per turn, frame-countable | 205's bone blades (`script_members::touch_shape`, `TURNED_TOUCH`) | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `support-facing` | what counts as ground in the support check (AS.229, 2026-11-10; narrowed at its review): the planes in reach facing up past 0.3 (72.5° off up) summed into a normal that holds him within 45°, beside the first reading's sum of every one past 0.08 (the line the original's check counts planes from; as read, its decision a probe straight down solved against them all, held unless it slides steeper than 45°), which still holds him too and pins him in a crease, so a face leaning back takes no ground away. A railing leaning 13° off upright, rubbed by Tree Rex's wide capsule on the hub's stairs (a 31° slope), tipped the sum to 47° and slid him back down (6 of 11 holds); 12 of 12 reach Flynn's deck after, Eruptor as before | hero-movement: A wall leaning back is not ground | a recording of the support check's own planes, or the original's probe itself (only the step's manifold is recorded) | none known: where a record holds walkable ground beside a face of 74-84° he touches, the original held him on 140 of 143 records, this rule on 140, the sum of both 128; more than 5 mm inside such a face (AG.39's falls into the cliff) it let him go on all 8 and this rule holds him on all 8, a frame or so of a fall | [`ground.rs`](../../crates/guac-motion/src/ground.rs) |
| `locomotion-clip` | a hero's and a walked creature's `turn to` or `move to` clip (AU.33, 2026-11-06; narrowed by AS.1339, 2026-11-30): `animationinfo.ambient`, `walk` and `run` read as nothing for a hero (the Giant turns to the cracked floor with no clip on), for a creature the engine walks and for any read but a mover's `with anim` (a `start sequence` of `ambient` cut the hub people's greets short, the as-205-more review), while an actor it doesn't walk (a person, a scene's actor) reads its own palette's slot 0, 1 or 3 (AG.14's locomotion slots) as a `turn to`'s, `move to`'s or `move from`'s `with anim`, `ambient` a host member over the creatures' table's cell (as a cell it never reached the host), and `turn to` plays only such a clip of the turner's own: any other clip a turn names stays unplayed, since playing them stopped chapter 1's walk at its second cave; a palette slot 0 that's a random network still plays as `random-network`'s at-rest pose (level 214's Rob) | none: a turn drawn on the clip already playing | AS.39 | none | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| ~~`platforms`~~ | what a clone stands as (AU.53, 2026-11-07): the clones of the templates a level's way names (`Encounter::platforms`: level 201's bridge planks) stand in the world as solids while their solid interacts with actors, and fall by their gravity once their script lets them go (the solid goes as it lets go, so he falls with the planks rather than riding one), in place of the engine's own rule for which actors a hero stands on. That rule, once read, is likely the collision's own: a shape, solid to actors and an actor surface (`collisioninfo.interacts with actors`, `acts as actor surface`), which the four plank templates hold and 37 clone templates on chapter 1, 214, the hub's first stage and 201 do in all (on 201 the landing pod, the life area's vine bridge platforms, the Giant's gate lift's log and push blocks; the AU.53 review's survey) | level-flow: Level 201 played to its end on foot | struck 2026-11-08 (AS.168): a clone stands for actors by its own solid, a shape solid to actors and an actor surface (`Actor::stands_for_actors`), falling by its gravity once its script lets go of one that stood; no way names its platforms | none | none |
| `warp` | the portal's warp (AS's; AS.96, 2026-11-02): `Portal - Warp Player to Location` answered by the TV in place of its body (`guac_script::Config::answered`, `interiors::answer`), the minion it names set down at its target once its delay is out (0.2 s at least, as the macro raises a shorter one), facing as the target faces and at rest as a script's `teleport to` sets him down, his minion kept, in place of the portal manager taking him off the portal (`Portal - Exit Object`) and putting him back at the target as the delay ends; a second warp of a minion already owed one dropped, as the body drops it; one owed a hero whose figure came off the portal landing the next hero once his minion's activated (the original's warp control is the player's slot's; AS.96's review); his camera target made afresh on him the step after it lands (`Camera - Generate Player Cam Target`, then `Camera - Add Camera Target` under his player number, as the re-entry's activation runs them; AS.604, `interiors::aim_after_warps`); the body's other work skipped: `find safe location` (the target itself, not a safe place found round it), `set safe points to target location` (his safe-point trail left as it was), the hold while `Cutscene State` is up for a warp not `warp during cutscenes`, and the wait for a second player in the air | level-scene: Into an interior and out | AJ's line (the portal manager's script whole) | none on chapter 1's cave: the original's re-entry stands him 0.84 m from the marker ours sets him on (AH.10's `leave`: (-919.13, 29.84, -341.64) against (-918.49, 29.84, -342.18)), facing the same way, his health the same; the original's minion is off the level for those 0.2 s, ours stays where he stood under the black screen; a bomb he carries, whose script looks for its carrier again 1.5 s after losing him (`Bomb_Rocket_Template.ai`'s `no players present`), never loses him through ours: level 214's second key rests on that bomb (AS.96), a reading no recording of 214 can check; the warps the hero's own scripts ask (a fall back onto safe ground, the two-player tether) land the same way, none reached on the TV's runs | [`interiors.rs`](../../crates/guacamole/src/interiors.rs), [`vm.rs`](../../crates/guac-script/src/vm.rs) |
| `darkness` | an interior's darkness (AS's; AS.96, 2026-11-02): a black screen over the level and its HUD at 1 - alpha / 255 of the darkest interior controller's darkness mask that shows (`interiors::darkness`, [`darkness.rs`](../../crates/guacamole/src/darkness.rs)), in place of the interface drawing the level's darkness sprite cut out by the mask (a grey square stretched over the screen, its blend `cuts out`) | level-scene: Into an interior and out | AS.99 (a level sprite's draw) | none: its timing is the scripts' own slide (0.5 s each way, black for the warp's 0.2 s and 0.3 s more); its colour black as a hypothesis, no oracle frame catching one mid-fade | [`darkness.rs`](../../crates/guacamole/src/darkness.rs) |
| `achievements` | achievements (AH's; AH.220): an unlock's id (`system.game achievement`, which every unlock an award reaches writes: level 15's is 43) kept and logged by the host, nothing awarded, in place of the console's trophy unlock | none | AM's line (per-profile achievements, the design's trophies) | none: nothing on the disc reads it back | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `dev-entry` | the dev entry's state (AH's): AH.25's entry (`test-hooks`, `dev-tools` only; since AS.891 its `crane` anchor sets him down on level 201's `Shutdown_zone_1`, which brings the crane's push blocks in, then by them, in place of the walk from the practice pit through the first door and Setup_004; on a fighter alone since AH.167, a walker refused, its `entry` naming whose route it ran; since AS.15 its `end` anchor sets him down on chapter 1's outro waypoint and wakes `Temp_Level_Ender` as `Rope_around_Post(2)` does, in place of the level's run up to there, and since AS.54 its `pods` anchor sets him down past level 214's Setup_001 trigger, then among its pods once their scene is over, in place of the bombs that open the wall between: AS.57); since AS.287 its `finale` anchor sets him down by level 205's treasure (woken) and then by Dreadbeard, and each step after `level_205::finale_stand_in`, which `giants_level_205` runs too, makes true what Dreadbeard's scene waits on: Setup_005's controller's `start pan` 2 and its 17 foes taken off, in place of that fight (AS.284), and a quit of his card game turned to a game still running with `CardTheatricsDone` set, in place of the card game and its won theatrics' card and loot screens (AS.315); and since AS.325 `level_205::card_house_stand_in`, which `giants_level_205`'s `level_205s_way_on_from_the_first_yard_ends_setup_002` runs each step, turns a quit of Fangs' card game in the card house to a game still running with `CardTheatricsDone` set, in place of that game and its theatrics (AS.329), so his outro, the room's gate killers, its key and Setup_002's fight run on the level's own scripts; and since AS.327 `level_205::jail_stand_in`, which `giants_level_205`'s `level_205s_way_on_from_setup_003s_end_ends_setup_004` runs each step after the cell's wall breaks, does the same for the jailed pirate's card game, in place of that game and its theatrics (AS.422), so his cell's scene, the gate's pirate's outro and his gate run on the level's own scripts sets the hero down a step at a time through the triggers AH.8's route fired, in its order, then at anchor B's pose (since AR.17 once a scene the landing started is over when the level's sounds voice it: the pit's intro, voiced, holds the set-down 384 steps, as AH.8's route walked there only after it), and at F0 sets the four Chompies' and Norticus' places and facings, the combat manager's next alert in its phase and the destructibles' loot counts off AH.4's reads (the generator seeded when asked); it leaves the figure's gold (the route's 17) and `trg_lvl_213_lush_peak` (fired before the oracle's route began) as they come, and the Chompies' idle wander unset (AH.140), in place of the route's breaks, coins and triggers on the way | none: dev-only | AH.28 for play (since 2026-10-25 the route plays from the level's start on the TV's listing, the entry no longer listing the fight or ending Norticus' scene), AH.140 for the wander; kept as a dev tool, never in a release build | hazardous since AH.25's review: with the wander unset `Enemy_Chompy(2)` doesn't set off at F0 + 13 as AH.10's does, so `Enemy_Chompy(4)`, 21.2 ft off it at the first alert, misses the call and comes at him late (F0 + 489 on the TV against AH.10's F0 + 24-25 in all 40 drives), the headless runs the same, and AH.30 judging anchor B's events would judge a (4) the original's doesn't have, so AH.140 is in AH.30's "on" list; decision 17's equivalence holds (it lists no wander), and the TV's two differences (that gold, that trigger) are on record (AH.25) | [`dev_entry.rs`](../../crates/guacamole/src/dev_entry.rs), [`anchors.rs`](../../crates/guacamole/src/anchors.rs) |
| `shadow-travel` | the shadows' way (AG.23; code): Bevy's cascades drawn along a constant read off AC.13's three captures (`character::shadow::SHADOW_TRAVEL`: the null axis of `tfb_shadowMapTextureMatrix`'s two rows on chapter 1's 33 receiving level draws and every receiving prop's carried into the world by its transform, 3.00° off straight down toward heading -30.0), in place of whatever the engine builds that matrix from | level-scene: The level is drawn in the remaster look (Eruptor's shadow on the flagstones) | AM's line (a level past chapter 1 projects its own way) | none: chapter 1 is the only level drawn, and the constant is its own | [`shadow.rs`](../../crates/guacamole/src/character/shadow.rs) |
| `grass-warp` | grass and warp (AG design decision 9, AG.24; code): tfbgrass's shells on a tfbmulti2-shaped stand-in (the colour map lit as the ground it grows on, unlit by the directional light, all 15 shells of a stack drawn opaque and cut to the blades its blade map times its height map squared reaches above a floor, even on the ground's shell, so the level's ground shows between them, no wind, no solid), in place of tfbgrass's blended shells (AG.268: its alpha rule, its tilings, the 5 of 45 it draws at the start); tfbwarp's surfaces drawing Bevy's screen-space-transmission copy of the frame behind them bent by their ripple map as far as tfbwarp bends it, opaque, in place of its blend by vertex alpha times tint alpha and its vertex colour (AG.269); tfbshadow (`0xAA8`, `player_shadow`) draws nothing, being the original's shadow map's | none: the look | the backlog's level material tracks line | none: drawn only | [`level_scene.rs`](../../crates/guacamole/src/level_scene.rs), [`effect.rs`](../../crates/guacamole/src/character/effect.rs) |
| `start-set` | ~~the start's set~~ (AG's, struck at AG.60): the start's scripts run on the props (`scripts::START_PROPS`), each prop's actor its one holder, drawn and solid where they leave it (`props::actor_transform`, `actor_body`), in place of AG.7's rule standing them natively beside the actor `ScriptWorld` kept | level-scene: What's there at the start is what the original has | AG.60 (deleted); what's left is `titan`'s, `nodes`' (the pebbles on their attach nodes) and AG.150's (the skinned clones the start makes, drawn nowhere) | none: `giants_props` holds every solid standing to AG.7's live ones bar the creatures', the hero's lava and the lush peak's ambience trigger (woken by the level's sound environment script, off the whitelist), and every drawn prop where AG.7's live read has it bar the propeller's roll (time's) | [`props.rs`](../../crates/guacamole/src/props.rs), [`level.rs`](../../crates/guacamole/src/level.rs) |
| `swap` | ~~the swap~~ (AH's, struck at AH.105): the hero taken off mid-level installed the TV's script run again with the level kept (AH.27's carry, `hero_scripts::reinstall_keeping_level`), in place of the portal manager deactivating his minion while the level's scripts run on; the deactivate path does that now (the `join` row) | breakables: Attacks break barrels, pots and gourds (Swapped mid-smash) | AH.105 (deleted) | none: the run goes on through a swap (`giants_chompy`'s `a_swap_mid_fight_leaves_the_four_running`, `giants_breakables`' swap, `swap.rs`' tests) | none |
| `kept-health` | ~~health kept across a swap~~ (AH's, struck at AH.105): `scripts::KeptHealth` by the figure's instance (AH.62), in place of the portal manager's per-figure stored data, which on the deactivate path runs itself: `Portal - Get/Set Tag Stored Data` in the activation and the player loop's health write bring a figure back with what it left with, keyed by its tag (AH.23's serial per profile and figure), cleared with the run at a level change | combat: A hero's health | AH.105 (deleted) | none: `giants_chompy`'s swap holds 200 off and on and another tag in at 290 | none |
| `nodes` | ~~a node's place on the model~~ (AH's, struck at AH.50): a hero's nodes posed off his attach list (`hands`); since AH.138 a drawn creature's or skinned clone's that something hangs on posed off its model's attach list in the level's nodes part, by the pose it's drawn in (its idle with its scripts' clips laid over: `creature-pose`); since the au-chests review (2026-11-07) a model's with every node on its own origin stand off that part on the TV's run (`scripts::origin_nodes`: a hat box's lid), its `actorinfo.attach nodes` holding its list's nodes since AS.431 (2026-11-20, `ScriptWorld::node_count`; 32 before, so a `last` read the pivot and level 208's beam pivot hung its crystal on none); since AS.661 a hero's own static spawns' too, off the extract's `spawn nodes` part, added at his join (`ScriptWorld::add_origin_nodes`: Sprocket's turret pieces on their nodes), their sets holding their lists by the same count (the turret's pieces spawn to the centimetre where they did before the count, the as-208-beam review); any other actor's at its pivot, in place of the engine posing each attach node by the clip playing | hero-attacks: Eruptor's Lava Lob | AH.50 for the hero (deleted); AH.138 for a drawn creature's and skinned clone's (deleted); AG.151 for the props' (the headless runs but level 208's suite, `Setup::static_nodes`, and the pebbles' draw left), AJ's line for any other actor | none known: a headless run without the lists reads every set 32 long where the TV reads its list's, and with the lists forced on 201's first three fights, 205's crane and 214's second fight move no actor at any step (the as-208-beam review); the Chompy's scripts run headless against AH.10's recordings with every node at its pivot (AH.18, AH.19); since AG.60 the Titan boulders' pebbles, laid on their nodes, lie at the boulder's pivot, so the TV draws none (`props::DRAWN_SPAWNS`; the chest's locks would too, its scripts off the TV since the AG.60 review); a creature not drawn yet (its keys still compiling) holds what hangs on it at its pivot until it is | [`script_members.rs`](../../crates/guacamole/src/script_members.rs), [`creatures.rs`](../../crates/guacamole/src/creatures.rs) |
| `slides` | ~~slides~~ (AH's, struck at AH.19): the VM runs slides over time | none | AH.19 (deleted); his locomotion's slides on the VM since AH.49 | none | none |
| `slide-gone` | a slide on something gone (AS.920, the as-cards-long lane, 2026-11-25): a slide ends, its place unwritten, once its member's receiver has left play (a placement taken off; an actor taken off or an interface sprite removed, as the host tells it) or once the placement whose local it eases is taken off, its slider back in the pool, in place of the original engine's rule, unread: nothing reads such a place again, as a sound's copy stops with its actor. Without it the card game's looping glow pulses on its sprites (`Macros_UI_Main`'s `bloom intensity`, `CardGame_External`'s `facing`) held about 19 of the pool's 400 sliders a quit game and about 22 a played one for good, and with the pool full the board stood still for good on a slide that landed at once (the eleventh to twentieth game of a sitting) | none | a recording of a slide whose receiver is destroyed under it | none a kid can see: the place written is gone | [`vm.rs`](../../crates/guac-script/src/vm.rs) (`slid_gone`), [`scripts.rs`](../../crates/guacamole/src/scripts.rs) (`slid_left_play`) |
| `stream-clones` | a card stream's clones when it leaves (AS.880, the as-cards-long lane, 2026-11-25; the card game's misc slot only): a misc load replacing the last card stream (or emptying the slot) takes off every live clone of a template of the stream it replaces, beside its placements as before, in place of the engine freeing the archive: the board hangs each stone's weapon (`Card_Model_Attach_NNN`, `CardMdlAttach_NN`, the stone's own asset's templates) on the creature it presents, takes the creature off and never the weapon, and our `Remove` keeps what hangs (`hung-draw`), so 2-5 stayed live a game | none | a recording of a stone's presentation ending, or the engine's stream unload read | none a kid can see: they were undrawn, hung on nothing | [`card_game.rs`](../../crates/guacamole/src/card_game.rs) (`take_off_clones_of`) |
| `asleep-box` | a script's box test against an asleep trigger (AS.1136, the as-pt27-cams lane, 2026-11-27): `positionmeasurement.collision` answers no touch when either actor is a placement with no script of its own that the activity rule holds asleep, as a camera switch with no activation range is until a script wakes it (214's `Transition_3-9_Post_Chain_pull` and `_post_fight` planes, 205's six `CameraSwitch_*` at range 0); it reaches every scriptless box the rule holds asleep, one out of its range too: 201's encounter triggers (`Setup_001_Trigger(4)` and others, ranges 25-50 ft) fire only once he's within range, which moves 201's walk from its first stretch, and 205's ranged planes take the camera only within theirs (the as-pt27-cams review's census, AS.1153); a hypothesis read off the data's own naming, no recording of an asleep plane exists | gameplay-camera: which plane is current | AS.1138 (the oracle read) | visible: on 205's ramp the asleep `CameraSwitch_5.2-5.1` no longer cuts the view 22.7 m and 66 degrees in a step, and by Setup_003's fight `CameraSwitch_6.3-6.4` no longer turns it north; if the original does test an asleep box, both come back and the view by the fight looks away from the yard again | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `template-control` | a `control` of a file's template (AS.1150, the as-bolt-marks lane, 2026-11-27): a placement its file holds as a template (state 5) with no script of its own is no live placement to control (a level's template with a script is still controlled, with no read behind it: the scope AS.366's test guarded; the as-bolt-marks review's census found the rule skipping only 205's `Titan_Chain` and 201's `BossCamera.ai` setting up `Boss_Camera_LookAt` and `Boss_Camera_LookFrom`, which its own loop places again each step), so the op skips its block and the script takes its spawn path, as AS.366 read for the card board's `CardGameManager` (`ScriptWorld::file_template`). 205's and 214's chain pegs are handed their chains so; read as live, 205's close-up looked from a point onto itself. A reading of the scripts' two branches, not a recording | level-scene: a script controls or spawns what it's handed | a recording of a chain pull's close-up (205's or 214's) | visible: 205's pull framed from its close-up's own dummies, the talk point on the chain's node | [`scripts.rs`](../../crates/guacamole/src/scripts.rs) |
| `rest-nodes` | a skinned clone's nodes before anything poses it (AS.1150, the as-bolt-marks lane, 2026-11-27): in the step it's spawned alone (`ScriptWorld::fresh_clones`, cleared by `advance`; read past it, a Chompy spawned and never hung on moved 201's walk from its first stretch), a clone of a skinned model reads its attach nodes at its idle's first pose (`hands::rest`, `ScriptWorld::set_rest_nodes`, the TV's `creatures::give_rest_nodes`), turned by the facing the scripts read it by, where it read its pivot. 205's peg hangs its talk point on the fresh chain's node and lets go in the same step | level-scene: what a script hangs on a clone it just spawned | a recording of 205's or 214's chain peg's talk point against the chain | visible: the peg's talk point beside the peg, not 6 m off at the chain's pivot | [`script_members.rs`](../../crates/guacamole/src/script_members.rs), [`hands.rs`](../../crates/guacamole/src/hands.rs), [`creatures.rs`](../../crates/guacamole/src/creatures.rs) |
| `mark-turn` | a facing written on something hung on a tilted node (AS.1140, the as-bolt-marks lane, 2026-11-27): with its facing alone written and its node tilted or rolled, the facing is a turn in the node's own plane (`Actor::held_on_turn`), where AS.445's rule took the node's tilt and roll as angles about the written facing; a level node, or other axes written, as before. The facing turned is the one the script last wrote (`Actor::written_facing`, AS.1325, the as-cards-reads lane, 2026-11-30), never the turn the last placing left: read back, a side mark on a picked stone, whose node sways under its focus clip, swung 69-111 degrees on the TV. A roll written beside the facing (the other side's marks, flipped by a roll of 180; AS.2052, the as-pt04-cards lane, 2026-12-04) turns about the mark's own forward after its facing, in the node's plane too, the roll kept as written (`Actor::written_roll`): through the old rule the other side's presented stone (tilt -20) stood its facing-180 mark 40 degrees out of its plane. A card stone's blade marks, each hung on the stone's node turned to its edge, now tilt with a raised stone; Flynn on the banking ship's deck node in the ship scenes turns in the deck's plane too (his feet 0.014-0.029 m off it against 0.032-0.046 m). Read off his two frames, not a recording | card-board: a stone's blade marks | a recording of a raised stone's marks (205's or a hub pirate's board) | visible: the marks on the raised stone's edges | [`script_engine.rs`](../../crates/guacamole/src/script_engine.rs) |
| `pad-type` | the pad's type (AS's; AS.1840, the as-209-ride lane, 2026-12-03): `system.hardware platform` answers the PS3 and the pad answers as a PlayStation pad, so level 209's war machine aims on the right stick (`alt stick`) and reads its shoulders by name through `360 / ps`, the Wii's remote (`wii`, `button 1` and `2`) reading released always, in place of the platform the disc never runs on (the disc is the PS3's: no Wii remote exists to read) | pad-input: One pad walks the hero | none: the disc is the PS3's | a pad without a right stick aims nothing | [`script_members.rs`](../../crates/guacamole/src/script_members.rs) |
| `black-and-white` | the drained world (AS's; AS.2846, the as-210-open lane, 2026-12-10; drawn at AS.2847, the as-210-look lane, 2026-12-13): `viewportblackandwhiteeffectinfo.level` (percent 0-100) is a value cell kept beneath the Null `viewportinfo.black and white effect` reached on the viewport the host hands the scripts (an object cell heading its path has no owner and keeps nothing: AS.3070), read as 0-1 and drawn as the tone map's post saturation on the level camera (`drain.rs`: saturation 1 less the drain, a mix toward BT.709 luma after TonyMcMapface), the HUD and the join code left in colour; in place of the original's own pass, whose curve (a linear blend toward grey by percent is our reading), its colour space and what it leaves in colour (the HUD, glows, the hero) are unread | none | AS.2847 | visible where the original differs: on 210 a kid sees the flat village 60 % grey and each post's swap bring the colour back in two steps 3 s apart, as `first_Time_Swapper.ai` writes it; no other landed level's or hub stage's run sets it off 0 in 7,200 standing steps (`Atmospherics.ai` writes 0), and at 0 no grading is laid, so their frames draw as before (the lane's GPU lane: no grading and saturation 1 byte for byte) | [`members.rs`](../../crates/guac-script/src/members.rs), [`drain.rs`](../../crates/guacamole/src/drain.rs) |

## RE toolchain

| Job | Tool | Notes |
|---|---|---|
| Decrypt the EBOOT | `rpcs3 --decrypt <copy>` (`vendor/rpcs3/rpcs3/rpcs3.cpp:392,835`) | Writes NEXT TO its input (`EBOOT.BIN` → `EBOOT.elf`), so only ever on a copy outside both the disc tree and the repo. RPCS3 has keys for all six EBOOTs. Giants' ran through the in-tree build under a throwaway HOME, with TMPDIR outside it (RPCS3 refuses a config dir under its temp dir), and came out bit-identical to an earlier decrypt. |
| Static analysis | [Ghidra](https://github.com/NationalSecurityAgency/ghidra) 12.1.4 + [clienthax/Ps3GhidraScripts](https://github.com/clienthax/Ps3GhidraScripts) (`d7cb6fd3`) | Language `PowerPC:BE:64:A2ALT-32addr`. The release zip ships NO macOS decompiler (natives for Windows and Linux x86-64 only), so on the Mac its natives get built from source with Ghidra's own `gradlew buildNatives`. The scripts go in as an installed extension (headless only finds `nids.txt` that way) with `AnalyzePs3Binary` as a pre-script, and r2 goes in `<unaffected>` in `ppc_64_32.cspec`, or the decompiler assumes every call clobbers the TOC. Giants loads globals with a single `lwz rX,d(r2)` (13,085 in `.text`, plus 2,493 `lfs` for float constants); only 2 `addis rX,r2` words exist, because the whole TOC sits inside r2's 16-bit displacement. Headless analysis takes 82 s: 20,511 functions, 277 of 277 imports named, `TOC_BASE` 0x00723C00 as one global r2 (all 14,502 `.opd` descriptors agree), 99.2% of TOC operands resolved to references. Known gap: 824 Cell-only vector ops (`lvlx`, `lvrx`, `stvlx`, `stvrx`) have no SLEIGH constructors, so a function holding one decompiles with a hole. The patched Ghidra, the project and every decompile stay in the research dir outside the repo. |
| Reflection registry | a constant-propagating PPC scanner (research dir, Python) | Walks `.text` once, tracking constants into the argument registers, and records the arguments at every call to the four registration entry points: 989 types with parents, sizes and fields in 0.8 s. It reads raw instruction words, so it walks straight through the vector-op holes that stop the decompiler. How AC.4 got the layouts (Giants in detail). |
| SPU code | [aerosoul94/GhidraSPU](https://github.com/aerosoul94/GhidraSPU) | Only if SPU code matters. Probably never for game one (Why Giants first, SPU code). |
| Live debugging | RPCS3's GDB stub | On by default at `127.0.0.1:2345` (`vendor/rpcs3/rpcs3/Emu/system_config.h:379`; the oracle's log shows it listening). PPU only, Z0 software breakpoints only and breakpoints need the PPU interpreter: under LLVM RPCS3 refuses them but the stub still answers OK, so the breakpoint silently never fires. A 0x03 byte pauses, `m` reads (about 600 bytes a packet), `vCont;c` resumes: good for targeted reads, too slow for bulk (PINE, next row). The oracle home moves its stub to 2346 and the harness never connects to either port, only binds them to see they're free: a connection pauses the emulator, and one that hangs up silently freezes it (AF.5). |
| Bulk live reads | RPCS3's PINE server | Off by default; `IPC Server enabled: true` in `ipc.yml` under RPCS3's config dir turns it on (`--config` doesn't cover that file, so an isolated HOME carries its own), and it listens on `$TMPDIR/rpcs3.sock`. 8- to 64-bit reads batched up to 450,000 bytes a reply. No pause of its own, so reads race the game unless something holds it: the harness reads only at a `PAUSE_AT` pause, and closes its connection before any stop, since an open one blocks every stop (The oracle, Memory through PINE). |
| Runtime state | Guest memory dump (`vendor/rpcs3/rpcs3/rpcs3qt/guest_memory_dumper.cpp`), or a savestate | The dumper writes a sparse 4 GB file where offset = guest address, plus SPU local stores and a JSON manifest. A savestate is a memory dump too: a parser outside the repo walks its memory section into regions (55 for the June Giants state) and fills the text segment from the decrypted EBOOT, which a state leaves out unless Inspection Mode saved it. AC.14's live-registry check ran on that. |
| Frame ground truth | RSX capture (`.rrc.gz`), read by [`tools/rrc-dump`](../../tools/rrc-dump/FORMAT.md) | Taken with the game window's RSX-capture shortcut, or unattended with the oracle's `RSXCAP`, into `<rpcs3 config>/captures/` (`vendor/rpcs3/rpcs3/Emu/RSX/RSXThread.cpp:3401`); `--rsx-capture <path>` REPLAYS one, it doesn't take one. Real vertex, index and texture bytes for one frame plus the register state. RPCS3's own serialization (magic `RRC`, version 6), no public spec, so `rrc-dump` carries our write-up of it, pins version 6 and refuses to write inside any work tree of this repo; its `texels` reads a bound unit as RPCS3 does (level layout, Morton walk), RSX's side of a texture check (AC.21). The oracle section has the recipe. |
| SPU programs | SPU ELF dumper (`vendor/rpcs3/rpcs3/rpcs3qt/elf_memory_dumping_dialog.cpp`) | Carves SPU programs out of local store into ELF. |
| Which files load when | RPCS3 `sys_fs` logging | Opens are logged by default; reads need the trace level. |
| Driving the oracle | [`tools/oracle-harness`](../../tools/oracle-harness/src/lib.rs) (the `oracle` CLI) and [`crates/guac-oracle`](../../crates/guac-oracle/src/lib.rs) | The harness builds the oracle home, boots the oracle, speaks P1 and the O-series, reads Giants' RNG and actors through PINE and runs the divergence measurement (`oracle divergence run\|report\|calibrate\|check`), writing only outside any work tree; `guac-oracle` is the pure half a rung's test can use without RPCS3 (input scripts, traces, envelopes, the comparisons and their defaults, FLIP, MT19937). The oracle section has the method. |
| Glue | small Rust or Python scripts | Read inputs from a path, write outputs outside the tree. |

Why not the rea MCP: measured, it can't see the code. It rejects the encrypted SELF ("unsupported binary
format"), rejects the decrypted ELF (its ELF gate knows `EM_PPC` = 20, not `EM_PPC64` = 21) and forcing
ELF32 fails in every provider. Its arm64 path only sees RPCS3's PPU AOT cache objects, which are
block-granular LLVM translations bound to RPCS3's `ppu_thread` ABI (less readable than Ghidra on the
ELF), and the dev Mac had no rea provider installed for them anyway. Drive Ghidra directly (headless plus
scripts or a Ghidra MCP server).

## The oracle

Verdict (AF, 2026-10-19): the oracle is the patched RPCS3 at the product's pin plus a dev-only series,
driven from Rust with nobody at the Mac, and it agrees with itself EXACTLY only on what doesn't integrate
host time. A still hero, the camera on him, the static scene, the game's frame count and the whole state
at the first pause match bit for bit across replays. A walking hero matches to 2 cm for 60 flips, then
only inside an envelope, and splits into separate outcomes wherever the level offers a branch; the RNG
parts within the first 60 flips. So a comparison against it is an envelope or a FLIP band inside a
usable horizon, and past one a distribution or a re-anchor on a savestate taken inside it; never a
frame-exact or event-exact replay of anything that moves. Every run's numbers are in AF's
[tasks](../../openspec/changes/archive/2026-10-19-af-oracle-foundation/tasks.md); this section is the method and the
numbers a rung needs.

### The build and its pin

- What it is: `accfecd2d` (the product's pin, `vendor/rpcs3`'s gitlink) + P1-P8 + the O-series in
  `rpcs3-patches/oracle/`, built on the Mac by
  [`rpcs3-patches/oracle/build.sh`](../../rpcs3-patches/oracle/build.sh) in a checkout outside the repo
  and installed where `GUAC_ORACLE_EXE` points ([`rpcs3-patches/README.md`](../../rpcs3-patches/README.md),
  The oracle series). Three walls keep it out of a product build: the directory (the product's
  [`rpcs3-patches/apply.sh`](../../rpcs3-patches/apply.sh), its CI lane and
  [`.ci-local/build-mac.sh`](../../.ci-local/build-mac.sh) glob `0*.patch` one level up only), the env
  gate below and the build location (never `vendor/rpcs3/build`, never uploaded).
- Why this pin (chotchki, 2026-10-18: "Let's patch the oracle"). `accfecd2d` aborted 23.3 s into a boot
  on the M3 Max, inside the shader interpreter's warm-up (`vk::shader_interpreter::preload` into MoltenVK's
  `addFragmentOutputToPipeline`, Metal asserting "attachmentIndex(220) must be < 8"): upstream `7022a322a`
  warms it with 2-4 colour attachments against a 1-attachment render pass and MoltenVK 1.4.2 indexes past
  its table. AF.1 showed that's the whole fault (the same build in `Async Recompiler (multi-threaded)`
  mode, which skips the warm-up, reached playable and held about 60 fps). O1 and O2 are upstream's fix
  from the day after the pin (`c938d3e049`, `d08d568d5e`, kd-11's authorship kept), and with them the
  pin's own default, `Async Recompiler with Shader Interpreter`, reaches chapter one at 58 fps. That's the
  home's shader mode: it draws a draw whose shader is still compiling instead of skipping it, so what a
  frame holds doesn't hang on compile timing. Passed over: the `09d602fd5` copy AC ran on (a CI binary, so
  no patch can go onto it, and a source build of it meant the pre-bump P-series out of history against a
  Homebrew that has moved since) and a pin bump (a product change on a frozen product). Product and
  oracle share one source tree.
- What it cost: every `09d602fd5` savestate (they list global version 21, `accfecd2d` takes only 24),
  the June state and AC.13's among them. AF needed a fresh gameplay state on any pin, so AF.8 took one
  with `SAVESTATE` (Eruptor idle in `level_213_tutotial`'s clearing, flip 700, `bd1d8c0b…`), and every
  measurement since boots it.
- Identity: every file the harness writes opens on one line, `oracle sha256=… base=… series=… checkout=…
  moltenvk=… shader=…`, read from the `oracle-build.txt` the build script writes beside the `.app` plus the
  binary's own hash, so a binary that no longer matches its record says so (`oracle_harness::identity`).
  AF measured on base `accfecd2d13e`, series commit `55f25e1e`, source tree `4bce9209` (a fresh clone
  through the product's `apply.sh` then [`rpcs3-patches/oracle/apply.sh`](../../rpcs3-patches/oracle/apply.sh)
  lands it again, 14 commits), binary `730baa6c…`, MoltenVK 1.4.2 (Homebrew's, through its ICD file, not
  bundled), LLVM 21.1.8 static, Qt 6.11.2, OpenCV 4. The tree is the reproducible part: commit hashes
  carry the apply time, so a rebuild records its own binary hash.
- Pin policy: the oracle rides the product's pin. A bump past `d08d568d5e` drops O1 and O2, replays both
  series (the product's, then the oracle's) and costs every state the oracle holds, and the tolerances
  below are this binary's, so the new one re-takes a state and re-runs `oracle divergence run` and
  `calibrate` before a rung leans on them. With the product frozen a bump is chotchki's call.
  After G1 the pin moves only for OS breakage; it retires at G2.

### The O-series verbs

Every verb rides P1's AF_UNIX line protocol and answers P1's `ERR unknown_cmd` unless `GUAC_ORACLE=1` is
in RPCS3's environment, so a client that doesn't set it sees exactly the product protocol (`live_gate`
sends all eight ungated). Every flip is the `frames=` counter P1's `STATE` and heartbeat already carry
(RSX's `int_flip_index`). Nothing in the C++ knows the game: whatever is Giants' lives in the harness.
The wire shapes and every refusal are [`verbs.rs`](../../tools/oracle-harness/src/verbs.rs)'s, and
[`verbs_loopback.rs`](../../tools/oracle-harness/tests/verbs_loopback.rs) and
[`pad_loopback.rs`](../../tools/oracle-harness/tests/pad_loopback.rs) are the fakes they're specified
against (CLAUDE.md's two-layer rule).

| Verb | Patch | What it does, and the catch |
|---|---|---|
| `PAUSE_AT <flip>` | O3 | pauses when the counter reaches `<flip>`: an absolute target the RSX thread checks at each flip beside Start Paused's count (a count set from P1's thread would race the RSX thread's decrement). A target already passed is refused (`ERR past`) or dropped, never honoured late. At a pause the harness sets the next target, then resumes |
| `RESUME` | O3 | resumes on the main thread, `OK` once it has |
| `RSXCAP` | O3 | sets the flag Option+C sets. Giants queues a frame and flips it in two GCM methods, and RPCS3 records the frame queued at a frame end and pauses after that queue, before its flip: armed at a pause at flip n, `STATE` then reads n+1 and the captured frame is the one flip n+2 presents (`control::frame_bounds` checks that shape on every capture) |
| `SCREENSHOT` | O3 | a PNG of the guest's display buffer, taken before gamma, output scaling, FSR and overlays (1280x720 here). At a pause it re-presents the paused frame, so the shot is exactly the flip it names; running, it's the counter just after a present took the request |
| `SAVESTATE` | O3 | the game window's save path: RPCS3 stops, writes the state and reboots from it to Start Paused's pause, and P5's `RECONNECT` follows. `OK` means asked, not saved: RPCS3 turns a save down when it can't lock an SPU asleep in an unsavable call for 5 s or more (a long pause counts), saying so only in its log (`failed to lock SPU threads execution`), so `Control::savestate` tails the log and fails at once and the runner asks again 30 flips on (4 refusals in AF.11's 24 asks) |
| `PAD <port> <flip> <d1> <d2> <lx> <ly> <rx> <ry>` | O4 | from `<flip>` on, port 0 or 1 reads those digital words (`CELL_PAD_CTRL_*` bits, no PS button) and stick bytes (128 centred, y 0 forward), held until that port's next entry; only ahead of the counter (`ERR past`); 65,536 entries a port |
| `PAD_CLEAR` | O4 | both pads back to the host's input, P6's presses included |
| `PAD_STATE <port> [<flip>]` | O4 | what the guest read: its last read, or a flip's first, with the flip's read count and how many reads differed from its first (Giants reads each port once a game frame, which is once a flip bar a hitch that leaves a flip none and another two, AG.35; 0 differed so far); the last 4,096 flips a port |

The frame lock: O4 picks a port's entry inside the guest's own pad read (`cellPad.cpp`'s `pad_get_data`,
under `pad::g_pad_mutex`, which the verbs take too) from the counter it reads there, so every read the
guest makes during flip N sees N's entry whatever the host's pad poll did, which P6's wall-clock press
can't give. A new emulation session (a boot, a savestate's reboot) drops the schedules, since its flips
count from 0 again. The harness loads a script only at a pause, its offset 0 on the flip after. Scripts
are RON (`guac_oracle::input`) with buttons named by position as Bevy's `GamepadButton` names them
(Controllers), so the same file can replay through Guacamole's positional mapping. AF.7 checked the lock
live: both ports read in every flip, an entry's state in the first read at its flip, and a CROSS
scheduled at an offset read down on exactly its flips.

### The oracle home

`oracle home init` builds `GUAC_ORACLE_HOME`, a HOME of the oracle's own, because RPCS3 keeps hdd0 and
hdd1 under `$HOME` and a savestate load deletes and rewrites both
([`home.rs`](../../tools/oracle-harness/src/home.rs), [`template.rs`](../../tools/oracle-harness/src/template.rs)):

- It COPIES `dev_flash` and Giants' `games.yml` entry (pointed at `GUAC_GIANTS_DUMP`) out of the dev's
  RPCS3 dir and links nothing. It refuses a home inside any work tree, one overlapping the dev's RPCS3
  dirs, one with a link anywhere from the home down to `dev_flash`, `dev_hdd0`, `dev_hdd1` or the cache
  dir, and one an RPCS3 runs from (RPCS3's own `RPCS3.buf` lock).
- It writes `ipc.yml` (PINE on), both pads on the keyboard handler (connected, with no device behind
  it), the welcome dialog off (a fresh HOME hangs a no-GUI boot in it), the `.guac-oracle-home` marker a
  launch requires, and `config.yml` from the harness's template: Start Paused (a savestate boot stops 2
  flips in, a replay's F0), Compatible Savestate Mode on and Suspend mode off, `Internet enabled:
  Disconnected` (P3's offline path), FIFO reordering off (AC.12), overlays out of screenshots, the shader
  mode above and the GDB stub moved to 2346.
- Silent unless `--audio`: `Renderer: "Null"`, quoted (yaml-cpp reads a plain `Null` as a YAML null and
  RPCS3 keeps Cubeb; one session played sound that way), with buffering off, and 10 ms of silent PCM
  where a screenshot or a recording would otherwise beep through `QApplication::beep()`. Under Null,
  cellAudio's period runs on a fixed clock instead of following the Mac's sound hardware, one host input
  fewer for a replay.
- What init doesn't do: a savestate boots only beside its trophy files
  (`dev_hdd0/home/00000001/trophy/NPWR03657_00`, from the home the state was taken in), and without them
  RPCS3 dies restoring `trophy_context_t`. A new home gets that folder copied in by hand.

The launch ([`launch.rs`](../../tools/oracle-harness/src/launch.rs)) runs RPCS3 no-GUI with `HOME` the
oracle home, `TMPDIR` a fresh per-run dir outside it (PINE's socket lands there, and RPCS3 refuses a
config dir under its temp dir), a per-run P1 socket and `GUAC_ORACLE=1`, and the CLI, the runner and every
live test ask for P8's borderless surface (nothing on screen; `oracle boot --windowed` for a window); it
removes `RPCS3_CONFIG_DIR`, `XDG_CONFIG_HOME` and `XDG_CACHE_HOME` and prints what else
the child inherits that can change a frame. It refuses to start while port 2345 or 2346 or either socket
is held, probing a port by binding it, never by connecting: a connection to RPCS3's GDB stub pauses the
emulator, and one that hung up silently froze an AF.5 boot for good. The Mac renders under a locked
screen (AF.2: about 59 fps, and AF.5's shots taken there are pictures of the level), so a run needs
nobody at the Mac. Two host hazards the runner works around: a boot started straight after the previous
RPCS3 exited hangs at `ready` on a CoreMIDI client error (`-304`; 8 of 8 such boots, none of 46 started 30
s after an exit), so `oracle divergence run` waits `--gap-secs` (30); and 3 of AF.11's 50 boots died on a
guest lwmutex check (`lv2_lwmutex::try_own`) or never flipped, so a replay that hasn't reached its pause
in 120 s is tried again, up to 3 times. Never run an RPCS3 binary by hand with the real `HOME`, not even
`--version`: it rewrites `RPCS3.log`, `RPCS3.log.gz` and `RPCS3.buf` under `~/Library/Caches/rpcs3`
(AF.7's and AG.1's build checks did, and the crash log AF.1 read there is gone); point `HOME` at an oracle home.

### Memory through PINE

The harness reads and writes guest memory through RPCS3's PINE server
([`pine.rs`](../../tools/oracle-harness/src/pine.rs)) and only while something holds the emulator still
(`PAUSE_AT`, a capture's pause, Start Paused), so a read sees every thread stopped: `read_paused` and
`write_paused` ask PINE's status first and refuse unless it reads `Paused`. A batch is cut under PINE's
caps (56,249 64-bit reads a reply, 449,997 bytes; 49,999 64-bit writes a request), and an exchange that
breaks off mid-message poisons the client rather than read the next reply out of step.

The catch: an OPEN PINE connection blocks every stop of the emulator. RPCS3's PINE thread serves its
client with a blocking read and sees an abort only between messages, so a `SAVESTATE` or a shutdown
with a connection open writes the state and then hangs at `stopped` ("Thread [IPC Server] is too
sleepy") until killed (AF.8). Drop the client before either; the runner and the live tests do. PINE is
AF_UNIX on the Mac and TCP on Windows, where the client says "Mac only until the Windows/HTPC bring-up".
Every Giants address the harness reads is the 01.00 EBOOT's, so each reader checks PINE's title and
`APP_VER` (`BLUS30968`, `01.00`) first.

A pause every flip is not a free read (AS.2331, 2026-12-08, as-fly-oracle). The game measures each
frame's host time and clamps it at three times its rate, so the frame after a pause runs a long step:
read at every flip, Chill's spear turned 72 degrees a frame where its script writes 24 times the
frame-rate scale, moved about 1.1 m a frame, and from one spot broke a gourd it leaves standing at
real timing (3 of 3). `goto`'s Read at every flip also starved the portal's link until the game reset
the portal and the hero left it. So an outcome is read at real timing, a pause before the act and one
after it, and a path one pause a boot.

### What draws random numbers (AF.8)

Found in the EBOOT with Ghidra, then checked live and in three savestates; the addresses are
[`rng.rs`](../../tools/oracle-harness/src/rng.rs)'s.

- ONE Mersenne Twister, the application's static `_random` (an `igMersenneTwisterRandomNumber`), draws
  for every gameplay roll the scripts make (crits, damage, armour deflects, coin counts, the XP orb
  downgrade, AI waits, random set picks, random-next lists, shuffled loops, random patrol waypoints) and
  for effects besides: several draws per particle spawned (the spawn count follows the measured frame
  time), one per lightning update, 2 to 4 per sound for variation. It's MT19937's twist and tempering
  behind the 1998 `sgenrand` seeding (two `69069x + 1` steps a word), not the 2002 `init_genrand`. The
  game seeds it once at power-on from the time since its timer started, in 2^-18 s units (10554, 11179
  and 11421 in the states read, 40-44 ms in), and nothing reseeds it. Lightning keeps a 69069 LCG of its
  own that it reseeds from the MT every update.
- The animation networks' weighted clip picks step a separate LCG pair (Numerical Recipes' 1664525 and
  1013904223; a seed word and the current word, both 0x12345 at power-on).
- FMOD keeps an LCG word (214013, 2531011) that no state read has seen drawn.
- Out of PINE's reach and audio only: a thread-local `rand()` (seed 1, never `srand`ed) FMOD's microphone
  init calls, and an LCG inside one of FMOD's SPU DSP programs, in SPU local store.
- Not there: a second MT, `drand48`, xorshift, a `rand` or `srand` import, a `sys_get_random_number`
  caller.

`oracle rng peek` reads the MT's `_mti` and 624 words plus both LCGs; `rng seed <n>` writes `sgenrand(n)`
with `_mti` 624, as the game's own seeding leaves it (or puts a peek back); `rng distance` counts the
draws between two peeks by twisting the earlier one forward, bounded; `rng origin` untwists a peek back to
its seed, so a checkpoint reads as draws since power-on; `rng census` finds instances by their vtable
over every mapped page. The model is `guac_oracle::rng`, pinned to the reference generator's published
output and checked against an independent C transcription of the 1998 code. For Guacamole: since effects
draw from the gameplay stream and the particle count follows frame time, which already differs between
replays at F0, the draw count carries host timing (most likely why the MT parts within 60 flips even
idle). A test of anything random compares distributions, or reseeds both sides with `rng seed` and
compares only inside the RNG's horizon. AJ writes the generator down as a spec when its VM first draws.
Guacamole's particles don't draw from it (AH.87, 2026-10-30): they take a cosmetic generator of their
own (SplitMix64, one fixed seed per TV), so a particle born never moves a script's roll and a frame-rate
hiccup changes how the fire looks, not who gets the crit. Drawing the original's share would buy nothing:
its particle draws follow measured frame time, so the gameplay stream already parts from the oracle's
within a minute idle, and matching it would tie every roll to how fast the TV draws. What the scripts
themselves roll for an effect (a coin sparkle's spawn timer, AG.215) is a script's roll and stays on the
session's generator.

### Actors and the stick (AF.9, AF.12)

The reader walks the game's own actor list, not the skinned Edge job records: a record names a geometry
segment rather than an actor, sits in SPU scratch the next frames' jobs reuse (15 of the hero's 80 were
current in one state) and doesn't exist for an actor that isn't drawn. The chain, each pointer checked
against its class's vtable before it's followed ([`actors.rs`](../../tools/oracle-harness/src/actors.rs)'s
module doc has every offset): a static points at the application (`tfbPS3Application`; its `_curFrame`
is the game's frame count and `_frameDelta` its measured frame time), and its `igInsightCore`'s
updaters include `tfbActorUpdateGame`, whose `_gameActorList` is one `tfbCorpus` per simulated actor,
drawn or not. A corpus carries its world transform (`_xform`, row vectors, the placement's scale not in
it), `_velocity`, an `igActor2` child when it's skinned and a placement (`tfbActorInfo`): the name,
`_currentMatrix` (position in metres, then tilt, heading and roll in degrees, a heading θ facing (sin θ,
0, cos θ)), `_scaleVec` (percent) and the controller. The angles make `_xform` as Rz(roll) Rx(-tilt)
Ry(heading) in row vectors, to 2.4e-7 for every actor checked in five states. The hero is the one
skinned actor a pad's controller (`tfbPS3Controller`) drives; the camera is the viewport system's current
viewport, placed the same way. Chapter one's clearing holds 162-182 actors a frame, read in 3-11 ms in
14 PINE batches.

The stick is read against the camera. Held forward, Eruptor walked along the camera's heading (15.00
deg there); held left, at the camera's +90 (105.00); 6.55 m/s once up to speed, facing within 0.2 deg
of the move. A world-relative stick would have walked him at 0 deg. Each axis goes through a dead zone of
32 of 128 counts and scales linearly to full past it (AF.12): pushes out to x 160 with y 0 (14 deg off
forward) walk the forward path bit for bit, and x 161, 165, 173 and 255 turn him 0.597, 2.981, 7.712 and
44.700 deg, each within 0.001 deg of atan((|x − 128| − 32) / 96) against full forward. Controllers
carries both for Guacamole's side.

### The frame's order (AH.59)

Measured once on the O6 build (`oracle goto --sched`: the script scheduler read at F0 and at the end pause,
and two O6 chains carrying its lists every frame, [`sched.rs`](../../tools/oracle-harness/src/sched.rs)),
over anchor B's `still` and its `fight` to F0 + 700 and a walk's start at the spawn, 1,783 records; the
decompile only explains them. Each frame the insight core takes its frame time, then reads the pads
(its input context), then runs its updaters in list order, the same twelve at anchor B, the spawn and in
the June state: the portal's USB, the physics world's step, the scripts, every actor moved by its
velocity, the camera, then particles, lights, sprites, sound and the screen. The stick moves the hero the
frame its read lands (still at the record that reads it, 0.80 m/s at the next).

The scripts' updater steps the slides, then walks its groups, each a list per kind (actors, lights,
particles) taken in list order: group 0 the activators, held by Eruptor's own minion alone in every
record, so his script (his walk off the stick, his hurt reaction) runs first; group 1 the awake
placements in the order they woke (a placement joins its group's list at the end when it wakes, spawns or
is reset; one leaving a place the walk passed steps the walk's index back), headed in every record by
`Bootstrap_Halt_LoadLevel`, `Macros_Animation`, `Macros_GameSystems`, `Macros_Music`, `Macros_Sound`,
`Macros_UI`, `Spyro_PortalManager`, `Pause Controller`, `TRG_Checker`, `Macros_Achievements`,
`PointLightManager`, `Spyro_PortalControl` and `zPortalManager`; group 2 the asleep placements' activity
checks. The music controller's tick ends by resetting `movementUpdate`, which sends it round its states:
off the awake list, its active time back to 0, and back on the list's end once the walk is through,
ticking there, so the mover update hands every scripted mover's velocity to the engine after every other
awake placement has ticked, a spawn made after the music controller's tick included (last in 891 of 900,
699 of 706 and 176 of 177 records; its active time that frame's own at all 1,780 records with a frame
before them; the eruption's lava, spawned by its tick after the music controller's, listed ahead of it at
its first record in `fight`'s three waves; behind it only placements reset after it, two push blocks'
water ends and Norticus' encounter, and what Norticus spawned then). The June state has it at the end of
group 2's list instead, asleep, its active time one frame's: what a reset does on the way is AH.80's. A
placement's reset of itself is modelled since AS.67 (a reading, no recording): its SHUTDOWN, its locals,
behaviour and timer back, round from its STARTUP at the list's end, standing again as it was made (level
214's bomb back on its spawner after its burst, its script needing both halves; the dead automaton parts
of levels 003, 202 and 209 too, a fresh fuse each round). A reset of a set resets each thing it holds, the
set kept, since AS.77 (a reading off the disc's own uses: Combat resets a creature's six per-state flags
through one set at every new state, the puzzle resetters fill a set and reset it, a cutscene's SHUTDOWN
brings back what its STARTUP took off). So
in a frame: the hero's own script, the game systems (the destructibles, the actor remover, the orbs), the
UI (the game timer), the portal manager (the death sequence, the combat and projectile managers, the
pickups), the level's placements as they woke, the mover update, then the actors move.

A level's load takes its placements in the order the file's root list holds them (its first object), not
the order its objects lie in (AH.195: one
`--sched` read at AF.8's fresh state, AH.59's way, beside the file's own root list); every actor of the
five files the scripts load with is on its file's list once. Those awake from the load (no range,
no buffer) join the awake list then in that order (29 at the state, none out of it); the rest wait on the
asleep list in that order (468 at the state, none out of it), and the activity check walks that list, so
those waking in one frame join the awake list's end in its order (54 of the 56 that woke 13.18 s before
the state, the other two at their end). One going back to sleep joins the asleep list's end, and one that had started
ticks once more that frame and runs its SHUTDOWN on the way (the state-change handler puts it on the shutdown queue
the scripts' updater runs after its groups, its started flag cleared there and the locals its script declares let go,
its tags and what other scripts made on it kept), then its STARTUP again when it wakes, its active time from 0 and
those locals made anew (AS.233: off two of the original's states a walk apart, every placement asleep since holding
no list of them and every one woken again a new one; the TV holds every script to it since AS.246, and puts the
woken one's turns back to its file's before that STARTUP, its place left where it slept, AS.269, stand-in ledger `made-anew`): AR.22, the first fight's combat watcher writing its own activation range to 0 once the four
are gone, so its sleep runs the SHUTDOWN that plays the victory stinger. AH.59's and AH.195's `--sched` reads hold
it: no asleep placement started in any snapshot, that frame's time added to each of the 17 that went to sleep
started and to none of the 9 that went unstarted, each of the 6 woken again at one frame's time. A placement woken ticks
in its wake frame, and what that tick spawns stands right behind it and first ticks a frame later
(`Bird_nest_egg` behind `Bird_nest(1)` a frame younger; a boulder waking mid-walk with its five pebbles
behind it at 0.0 s): AH.210. Since AS.83 the VM checks the asleep again after the walk and the requeued
(`Host::wakes`): one a script's write of its range brought in range during the walk wakes and runs its
STARTUP that frame, as the decompile reads group 2's walk (take each placement's activity, then tick it if
it's awake; an aid). Level 214's elf helper needs it: it writes its two elves' range, then a tick on asks
combat for both, which knows a creature only once its STARTUP has run; woken a frame late by the pass
between frames, neither answered and its invulnerability never landed. A hero's walk into range still wakes
one at the pass between frames, ticking it at the awake list's end ahead of the walk's requeued, where the
original's group 2 ticks it after them (a difference no recording has shown yet). Three of the state's placements stand where an earlier frame put them:
`Propellar_Prop`, whose range the intro's STARTUP takes to 0 and its SHUTDOWN puts back, so it slept and
woke from the list's end; `Sliding_Rock(5)`, which the goats' STARTUP resets (`Goat_Jumping_Pit.ai` and
`Goat_Running.ai`, op 2), sending it round to the end behind them, so it reads the `open` `Sheep_1` sets the
frame it's set; and `Norticus_First_Encounter(1)`, woken 0.68 s before the state. The globals ahead of the
level's keep the recorded head order ([`frame::AWAKE_HEAD`](../../crates/guacamole/src/frame.rs)):
`global.bld`'s root list orders them too, but for `Spyro_PortalManager`.

A placement taken off that has started runs its SHUTDOWN on the way out (AH.200: one session from anchor B
replaying AH.11's `swap2` with `combat control data` and the minion sets read at every pause). Eruptor's
figure taken off left his description in `combat control data`'s `creature descriptions` and him in
`Minions_Loaded` 5 frames on, the deactivation's sets (`Minions`, `EnemyTargets`) already without him; 20
frames on both had lost him, and only his SHUTDOWN's `Minion - Shutdown` takes him out of `Minions_Loaded`
(`Minion.ai` #783) and his description out of the set (`Combat - Creature Shutdown`, `Combat.ai` #3004). The
next Eruptor's join put one back, a new actor's: at most one minion's entry at every read, 5 with him in
(his and the four Chompies'), 4 while no figure was on. The VM runs it so (`guac-script`'s crate docs, The tick): a placement taking itself
off runs its SHUTDOWN at its own tick's end, one taken off by another placement or the embedder in a tick of
its own once the step's walk is done (the original's queue of shutdowns after its groups, aj-vm's reading),
the tick ending at SHUTDOWN, no seconds counted; one never started, held, inert or stopped runs none. The
deactivate path takes his minion off first and runs his SHUTDOWN while his actor stands, then his stream's
(`scripts::join_deactivate`), at the take-off where the original's ran 5 to 20 frames after the figure left
(its fade of 0.06 s first).

guacamole's fixed step runs that order in one schedule, [`frame.rs`](../../crates/guacamole/src/frame.rs)'s
sets (pads, scripts, solids, hero, actors, locomotion, hands, camera, record), every fixed-step system in
one: the VM walks the activators first and the rest in the order they woke, the player loop's slices in
their placements' places, and the mover update, reset at the music controller's, last (`guac-script`'s
crate docs, The tick). A level's running placements join it as the load adds them (`scripts::load_order`:
awake from the load first, then those that wait asleep, each in the root list's order), a character file's at
his join the same way (`scripts::join_request`; of the 67 the part links Cynder's alone lies otherwise, its
`Minion_Include_Ghost` first among its objects and last on its list), and those waking in
one activity pass wake in the order they went to sleep (`Vm::set_activity`): at the fresh state 52 of the 55
level placements the read and a run joined at the spawn both hold awake stand in the same order (the three
above the rest, `giants_camera`). A script's `reset` of another placement doesn't send it round yet (AH.80), so
`Sliding_Rock(5)` still ticks ahead of the goats (AH.209). Avian's step in `FixedPostUpdate` stands for the
next frame's physics. Sound is voiced late in the TV's frame: the sound player
([`sound_player.rs`](../../crates/guacamole/src/sound_player.rs)) voices the plays in `Last` (AR.24), once
bevy_audio's playback has given each new voice its sink in PostUpdate. Beside it there, with no order
possible (bevy_audio's set is private), a voice whose play ended the frame after it was made was despawned
at the sync point ahead of its sink's insert, and Bevy's default handler panicked the TV (chotchki's
playtest, sound on; every gate before ran muted).

### How far it drifts from itself (AF.11)

The protocol, `oracle divergence run|report`
([`divergence`](../../tools/oracle-harness/src/divergence/mod.rs)): AF.8's state, each replay a fresh RPCS3 process and a fresh copy of the figure (the game writes to it), all in one home. A state's load puts back the game's data dir and hdd1's cache but not the users' saves and trophies, so the runner checks those unchanged after every replay and stops when one isn't (none changed in AF.11 or AF.12).
Start Paused holds it at F0 (flip 2 every time), then `RECONNECT`, `LOAD`, the script loaded with offset 0
on F0 + 1, and observations at `PAUSE_AT` pauses (the hero, the camera, every actor, an RNG peek) with a
shot at F0 + 1,800. Two scripts: idle (both pads at rest) and walk (at rest 60 flips, the stick forward
90, left 90 into the gate's corner, at rest, a jump at 300 and an attack at 360). Set A observes only at
the end and saves a state there; set B pauses every 60 flips. 10 replays each, interleaved so other lanes'
load landed on all four groups alike (1-minute load average 3.75-27.67), plus 5 idle replays to F0 +
7,200.

| Observable | Idle | Walk | Usable horizon |
|---|---|---|---|
| hero position and heading | bit for bit at every checkpoint, out to F0 + 7,200 | 0 through F0 + 60 (the stick moves at 61), 8.8 cm at 120 (2.0 cm without the one replay that hitched), then 1.01 m at 180 and 1.24 m from 240: at the gate's corner 15 of 20 walks slid along it and 5 turned free, ending 1.3-1.7 m further on | idle: past 7,200; walk: 60 at floor 0, 120 at 0.1 m |
| camera | bit for bit to F0 + 7,200 | 5.4 cm at 120, 1.31 m from 300 | as the hero's |
| the game's frame count since F0 | exactly the offset at every checkpoint | the same | to the end |
| MT draws since F0 | equal only at F0: 645-706 at 60, 20,975-22,365 at 1,800 | 657-710 at 60, 33,789-41,965 at 1,800 | F0 |
| animation LCG steps | equal through 180, then up to 4 apart | equal through 180 | 180 |
| actors listed | agree through 1,200 | through 120, up to 11 apart after | 1,200; 120 |
| anything moving on its own | 6 of 166 actors already apart at F0 (falling lava 0.23 m, flockers, a butterfly): Start Paused's 2 flips run on host time | the same | none |
| the game's measured frame time | already 0.032-0.038 s across replays at F0 | the same | none |
| FLIP between end shots (largest pair) | 0.069 (the idle pose differs) | 0.36 | a band, below |

Observing moves the run. Set B against set A at F0 + 1,800: about 19 more MT draws per pause idle
(rank-sum z +3.17) and z +2.65 walking; the walking camera comes to rest 3.33-3.55 m behind the hero in
set B against 3.05-3.23 in set A (no overlap) and the hero stops 5-7 cm short; a hero standing still
doesn't move. AF.12 found the mechanism: each pause adds about a frame of game time (a walk paused every
5 flips was 1.46 m further along at F0 + 120 than set B's median). So both sides of a comparison pause on
the same schedule, or observe only at the end.

Spreads don't follow the host's load average (Spearman |rho| 0.03-0.57 against a replay's distance from
its group's median, either sign; -0.70 over the 5 long replays, more load nearer the median); they follow each replay's own hitches (its running time against that
distance, rho up to +0.79), and the furthest-out replays are the slow ones (one ran 55.6 s for 30 s of
flips). Load can cause a hitch, but its average doesn't foretell one. Set A's end states, diffed region by
region with the research dir's savestate parser (recorded, not gated): 6,541-6,743 of 108,032 pages
differ idle (6.1%), 6,867-7,174 walking, the RSX command ring 495 of its 512 pages every time.

What the oracle can be a test for:
- Exactly (spread 0): what doesn't integrate host time. A hero and camera at rest, the static scene, the
  game's frame count against flips, the state at F0.
- Inside an envelope, for about 60 flips of motion: a walking hero agrees to 2 cm (7 cm for a replay that
  hitches) until the level offers a branch (a corner, a collision), where the replays split into
  outcomes. An envelope over N replays covers a split only while each outcome has two of them.
- Not as an exact sequence: anything random past 60 flips (distributions, or a reseed through
  `rng seed`), and frames anywhere (a FLIP band).
- Past a horizon: statistically over more replays, or re-anchored on a savestate taken inside it.

### Tolerances (AF.10, AF.12)

The shapes ([`guac_oracle`](../../crates/guac-oracle/src/lib.rs)'s `trace`, `events`, `totals` and
`frames`, design decision 9 as built):
- Trajectory envelope: N replays give each component at each checkpoint a [min, max]; a candidate passes
  inside [min − m, max + m], m = max(floor, k × that component's spread there), and the report names the
  worst excursion, signed, with its flip.
- Usable horizon: the last checkpoint of the unbroken run, from the first, where every replay agrees
  within the floor (identical states for the RNG). It takes two replays.
- Event sequence: the candidate's events equal the prefix all N replays agree on, each event's flip
  within [earliest − floor, latest + floor] of the replays' stamps; it stops at the first wrong or
  missing event, since everything after it is shifted.
- Totals (XP, gold, damage): within the replays' [min, max] widened by a floor.
- Frames: the candidate is FLIPped against every replay's frame at a checkpoint, and its largest mean
  has to sit at or under the replays' largest pair mean plus a floor.

The defaults ([`guac_oracle::tolerance`](../../crates/guac-oracle/src/tolerance.rs), each doc comment
citing its numbers). A floor is the largest spread the replays reached while they still agreed, the
hitching replay included, rounded up:

| Default | Value | Why |
|---|---|---|
| `POSITION` | floor 0.1 m, k 1 | the walk's 8.8 cm at F0 + 120; a frame of walking is 11 cm, so one frame still shows |
| `ANGLE` | floor 1e-4 deg, k 1 | the facing's 1.5e-5 deg before the split (2 ulps of an f32 near 105) and the camera's 2.1e-5 anywhere, against the split's 6.1e-3 |
| `COUNT` | floor 0, k 1 | game frames since F0 (exactly the flips, every checkpoint of every replay) and MT draws (identical states only at F0): these agree or don't |
| `ACTORS` | floor 1, k 1 | actors listed and skinned: idle-B-09, a slow replay, listed one more at F0 + 1,260 while the other nine agreed to 1,500, so floor 0 fails it; the walk's outcomes still part by 7 at 240 |
| `ANIMATION_STEPS` | floor 1, k 1 | the animation LCG: idle-B-01 stepped once at F0 + 240 while the other nine hadn't, so floor 0 fails it |
| `FRAME_FLOOR` | 0.03 | at floor 0 the two replays of a checkpoint's largest pair fail their own leave-one-out by construction; the largest lead any replay had over the others' band was 0.0262 (a slow idle replay's end shot) |
| `anchor_a` (AH.51) | per event kind on game time: press and throw 5 ms, break and the eruption's later states 20, spawn and gone 35 (the default), a coin's pickup 20 | AF.12's method over AH.9's 50 pause-free replays from anchor A, every kind stamped, the largest need of five groups rounded up to 5 ms: a frame (1/60 s) or two where a replay keyed later. Judged under AH.45's (b): a kind no roll times stamped wherever it falls, the horizon gating only the rolled ones (a coin's pickup here). Every replay passes, and each first press moved 1 or 2 flips fails on the throw as well as the press |
| anchor B's event floors, totals floors | not set | AH.10 measured anchor B's (AH.64 names them); the totals are AH.30's (both parked 2026-10-25 with the oracle-exact refinements: `openspec/backlog.md`) |

The acceptance is leave-one-out with each replay a candidate against the other nine, judged inside THEIR
horizon, as a Guacamole run will be. AF.12's first cut read the horizon over all ten, the replay judged
included, which passes every replay by construction (all ten lie within the floor of each other there),
so it couldn't fail at any floor or k; the AF.11-AF.13 review's re-check is what moved the actor and
animation floors off 0, and pins the position floor's lower edge: walk-B-06 sits 6.8 cm past the other
nine at F0 + 120, where they agree to 2.0 cm. Inside a horizon k matters only once a spread passes its
floor; over whole runs at k 1, leave-one-out failed nothing but the replays that hitched and one- or
two-step animation LCG excursions. A rung that needs other numbers argues them in its own design.

AF.12's checks moved two shapes:
- Frames are gated only inside the scene's horizon (the hero's and the camera's, whichever ends first)
  and reported past it, as trajectories are. Of six unperturbed controls one alone took the corner's
  other branch, and its frames failed the other five's band by 0.11-0.20 past the floor from F0 + 180
  on: a band over two branches holds only while each has two replays.
- Frames need shots where the run is live. At F0 + 1,800, the only shot AF.11 took, the corner absorbs
  both required perturbations, so the reference a candidate is judged against is set C: set B's pauses
  with a `SCREENSHOT` at F0 and at each. Its trajectories match set B's (rank-sum |z| ≤ 1.13), so a shot at
  each pause leaves the run alone.

The self-checks run as `oracle divergence calibrate` and `check` and as the `#[ignore]`d `calibration`
test, which also pins the numbers each default cites and the sensitivity ladder below, so a default that
drifts from its measurement fails there. Leave-one-out passes on AF.11's four groups and on set C. The six
controls fail it, on walk_control-C-04 alone: it alone turned free at the corner, so the other five agree
past it and it fails them there. A reference that holds no replay of a branch claims a horizon past it,
and a candidate on that branch fails; at the 8 in 36 unperturbed walks that turned free here, 10 replays
hold none about 8% of the time (0.78^10), so a rung checks its reference's branch counts, not just N. The
perturbations, one walk each (`oracle divergence run --perturb`), with the smallest change that fails
inside the horizon:

| Perturbation | Trajectory metric | Frame metric |
|---|---|---|
| the walk's first push moved | fails at 2 flips either way (±1 stays 3.6 cm and 8 mm inside) | fails at 1 flip either way (0.152 and 0.158 against a limit of 0.111) |
| the push 3 flips late (required) | fails: hero +0.31 m at F0 + 120 | fails: 0.294 |
| the stick turned | facing fails from the first step past the dead zone (0.6 deg), position from 1.2 deg | fails from 0.6 deg |
| the stick at x 173, 7.7 deg in game (required) | fails | fails |

A press after the corner (the jump at 300, the attack at 360) acts past every horizon and leaves the hero
where he stands, so nothing gates it; the frames still show it at F0 + 420 (the attack's eruption shakes
the camera), where either press moved 3 or 10 flips fails and 1 flip passes (and the jump moved 30). Gating a press that late
needs a reference re-anchored on a state taken inside its horizon.

### FLIP

FLIP is the [`nv-flip`](https://crates.io/crates/nv-flip) crate (0.1.2, whose `nv-flip-sys` vendors
NVlabs' v1.2 C++), called as `guac_oracle::frames::flip(reference, test, reference_pixels_per_degree())`
and averaged with `FlipMap::mean` (`mean_masked` for a mask). The catch is the viewing distance:
`nv-flip`'s `DEFAULT_PIXELS_PER_DEGREE` is 67 flat, while the reference computes 67.0206 (0.7 m from a 0.7
m wide monitor 3,840 pixels across). On the reference's own example pair 67 scores 0.159717, and
67.0206 scores the reference's 0.159693 with an error map identical bit for bit to the current
reference's (0 of 2,073,600 pixels), so never the crate's default. The dev profile builds every dependency
at opt-level 3 (AG.65), `nv-flip-sys` among them: at 0 it took 7.1-8.5 s a FLIP and put 1,665 pixels off in
the last bit. Picked over the reference CLI because it runs in process, so `guac-oracle` stays pure
(nothing built outside the tree for a key to point at, and no subprocess fed PNGs); AC.18 and AE.16 call the same function. The
`#[ignore]`d `flip_reference` re-runs the example pair from a clone at `GUAC_FLIP_REF`.

### Captures and savestates

The unattended route is O3: `live_verbs` runs AC.13's scenario with nobody at the Mac (a cold boot, P6
CROSS to the portal prompt, P1 `LOAD` of a copy of Eruptor's `.sky`, then `PAUSE_AT`, `RSXCAP`,
`SCREENSHOT` and `SAVESTATE`), every output into `GUAC_CAPTURE_DIR` with the identity line. It gives
AC.18 the rendered frame it lacked (Eruptor idle in the level at exact flips, under the same build as the
captures beside it). The viewer matches one since AE.10 (`hero_view --view-proj`, `--frame`, `--size`, the
frame's numbers read from beside its capture at run time), so AC.18 waits on AE.16's frame alone.

The attended recipe, as AC.13 ran it (2026-10-18, chotchki at the unlocked M3 Max, on the `09d602fd5`
copy). The prep notes and launch line are in
`~/workspace/guacamole-research/captures/BLUS30968/09d602fd5/SESSION.md`, the run's record in AC.13's
note, both outside the repo:

1. Cold boot the `09d602fd5` copy `--no-gui --config <research>/oracle/run/config-capture.yml
   --input-config capture-input`, with P1's socket set (`SKYLANDER_IPC_PATH`) and WITHOUT
   `SKYLANDER_BORDERLESS` (P8 hides the game window on the Mac and publishes a surface instead, and the
   hotkeys live on that window). The per-run config is RPCS3's own plus FIFO reordering OFF (so RPCS3
   doesn't merge draws, AC.12), `sys_fs: Trace` (reads and seeks too, RE toolchain), capture hints off and
   Compatible plus Inspection Mode savestates; with `--config` RPCS3's own file is never read or written.
   The input config moves Circle and Left Stick Down off C and S: the keyboard pad sees the hotkeys too, so
   Option+C would also press Circle and Cmd+S push the stick, either of which knocks the hero out of idle.
   `--input-config` takes a name under `<config>/input_configs/global/` and only works with `--no-gui`.
2. P6 `BUTTON_PRESS CROSS` through the boot videos, menu and Eon's monologue to the "put a Skylander on the
   Portal of Power" prompt, then P1 `LOAD` a COPY of the dev's Eruptor `.sky` (the game writes to it). He
   lands in Chapter 1: `sys_fs` logs `level/level_213_tutotial.arc` and `.bld` opening at 0:00:54.6 and
   `character/009_eruptor.arc` and `.bld` at 0:01:51.1.
3. With Eruptor idling on screen, standing still and silent, upgrades recorded (none on his copy): Option+C
   on the focused, UNLOCKED game window. The next frame end arms the capture, the one after writes
   `<config>/captures/BLUS30968_<datetime>_capture.rrc.gz` (24-26 MB) and PAUSES the emulator; Cmd+P
   resumes. Wait for that write and its pause (2.4-2.5 s after Option+C here) before Cmd+P, or it pauses
   instead. AC.13 took three, at log 0:05:00.6, 0:05:22.6 and 0:05:33.8, which solved to three different
   idle poses; the third's Cmd+P landed 0.8 s before its write and paused the game, so it took a second
   Cmd+P to resume. On a locked screen the keystrokes land in the lock screen's password field, which is
   why the overnight attempt sent none.
4. Cmd+S on the game window for the savestate (the guest memory: 92 MB, 56 regions with Inspection Mode
   on), then shut down. With `Suspend Emulation Savestate Mode` off RPCS3 saves, then restarts from the
   state WITHOUT the `--config` override, so every config line the log prints after that restart is the
   global config's, not the run's (from line 132838 of AC.13's log, so its `Disable FIFO Reordering:
   false` there isn't what the captures ran under).
5. Move the captures, the savestate, `RPCS3.log` (the `sys_fs` open log) and `TTY.log` into
   `$GUAC_CAPTURE_DIR` with the `.sky` as the game left it (AC.13's:
   `captures/BLUS30968/09d602fd5/session-20261018/` in the research dir), check RPCS3's Giants savedata and
   trophies against the pre-session backup (the cold-boot nav can write a save slot; AC.13's hashed
   identical afterwards), then `rrc-dump --list` each capture (AC.12).

A savestate is lighter than a capture for most of this. Taken DURING GAMEPLAY it carries nearly everything
a capture gives except render targets: RPCS3 serializes the RSX state and the 2 MiB command ring lives in
guest memory, so a replay is exact. On the June Giants state, replaying the ring (148,387 commands, 4,833
draws, 59 flips) reproduces the serialized state with 0 mismatches (547 registers, 468 of 468 transform
constants, 2,176 program words), and the last 3D frame's Edge job records and per-job scratch survive
(that's where the skin palettes came from). Render targets come back zero, since RPCS3 doesn't write them
back, and an RSX capture's are no better: AC.13's frames bind 9 render targets, every byte zero, because a
capture snapshots guest memory, not GPU-resident surfaces (AC.12). A rendered frame is `SCREENSHOT`'s.
The June state (parked on a pause screen in `level_213_tutotial`, the game's own spelling, so no hero is
drawn) boots only on the `09d602fd5` copy (AF.6 read PINE in it); every savestate check in Giants in detail parsed a state offline, the June one or AC.13's.

### What it still lacks

- P4 reports `PE cmd=write` with no block id or payload (`rpcs3-patches/0004-P4-*.patch:107`). That's
  fine: figure-side ground truth (XP and gold awarded, upgrades bought) comes from the game's own state
  through PINE or what it shows on screen, never from diffing a `.sky`, which would drag the format the
  full reset skips back in. The oracle still needs a `.sky` to put a figure on its emulated portal; that's
  the dev's own pack, dev-only like the rest of RPCS3.
- Determinism: RPCS3 has none (guest time comes from the host TSC, PPU and SPU run as host threads under
  the OS scheduler, RSX runs asynchronously), and AF measured what that costs instead of patching it. A
  deterministic RPCS3 is a deep patch with no upstream path, proposed separately only if a rung can't live
  with the horizons above and chotchki wants it.
- A per-frame state stream (P9) and asset loads with the guest's return address (FSTRACE) wait for the
  rungs that need them; PINE already covers bulk peeks, so no MEMSNAP verb.
- A second player measured in play: port 1 reads every flip (AF.7), and AG.6 joined one (a second figure
  on the portal holds single-player play under "too many Skylanders" until pad 1's South joins it), but
  no run has measured co-op itself (AL's, AI's).
- Windows: the HTPC's oracle build, PINE over TCP and its divergence runs are the Windows/HTPC bring-up's
  ([`openspec/backlog.md`](../../openspec/backlog.md)).

## The extractor

Verdict (AB, landed 2026-10-18): only a dump whose hash is in the known table gets extracted, read-only,
into one cache dir outside any checkout; anything else gets a report and nothing more. Three crates:

- `guac-formats` (`#![forbid(unsafe_code)]`, no I/O): parsers over byte slices that bound every length
  before they allocate and name the offset and field when they fail. AB landed PARAM.SFO and IGA v0x08
  (raw LZMA1 through `lzma-rust2` 0.23, AB.3's pick: faster than `lzma-rs` on the whole disc, a real
  encoder for the test writer and a strict end check), AC the IGZ, `igImage2`, Edge and Havok readers.
  Each registers with a property test `cargo test` runs (random and mutated bytes, no panic, bounded
  allocation) and has a cargo-fuzz target in `crates/guac-formats/fuzz/`, outside the workspace because
  it needs nightly (all 8 ran 1 h each on 2026-10-18 with no crash, recorded in AB.0; that was
  `guac-formats` as of 1789cb5, and AC.23 has since changed Edge's CMP decode).
- `guac-ir`: serde types behind `IR_VERSION = 1`, every file an envelope `{ ir_version, body }`, so an
  older extract fails on its version instead of its shape. RON in dev for diffing, postcard in a release
  build.
- `guac-extract`: the filesystem, hashing, the manifest and ffmpeg, as the library guacamole calls on its
  own thread (progress over a channel, the seam AA uses for portal events) and as a dev CLI over the same
  code, `guac-extract identify | census | intros | transcode <dump>`, plus `bink info | convert <movie>`
  since AW (a movie as Y4M and WAV through `guac-bink`, no ffmpeg: guac-bink and the bink verbs, below). The
  CLI reads `GUAC_EXTRACT_DIR`, `GUAC_FFMPEG` and `GUAC_FFPROBE` from the environment, else from `.env.dev`
  in the current folder; the bink verbs need none of them.

The plan the crates serve:

- Input is plaintext `PS3_GAME/USRDIR` from the dump the user pointed setup at, plus `PS3_GAME/TROPDIR`
  for achievement names and icons if its container turns out readable. Never the EBOOT: the field layouts
  RE recovers live in `guac-formats` as code, so an install needs no decryption and no firmware.
- Giants' parity target is the 1.00 disc (Decisions, third batch): the HTPC's Giants has no title update,
  so the extractor reads the disc alone and never looks for an update (`dev_hdd0/game/<TITLE_ID>/USRDIR`
  in RPCS3's layout, which setup doesn't know about anyway).
- Identity key: `(TITLE_ID, disc APP_VER, plaintext-USRDIR manifest hash)`, with no update field. All six
  discs here are APP_VER 01.00 (Trap Team's PARAM.SFO VERSION says 01.01); only Swap Force has an
  installed update on the Mac, and it replaces only the EBOOT. An unknown dump gets its own error code and
  a report, not a guess, and a dump a title update changed (files merged into USRDIR, a PARAM.SFO past
  01.00) is one of those: reported, never handled. A later game's target gets settled when that game
  starts.
- "Only the EBOOT is encrypted" HOLDS on Giants: AB.5's census found the EBOOT the disc's only SCE
  container and no file or IGA entry with an unknown magic, so nothing high-entropy goes unexplained
  (Giants in detail). It reads all six discs; the other five's archives wait for their games.
- Output: one extract dir per identity (layout v1, below), rebuilt by itself when the layout or the IR
  version moves, which is why a proposal must say whether it changes either. The extract dir is a cache,
  never a save (Persistence and setup).
- Commodity assets transcode to formats Bevy loads natively. Textures → KTX2 carrying the original BC
  blocks (untile and endian fix only, no re-encode). Meshes, skeletons, materials and animations → the
  IR, not glTF: chotchki's rule was "whatever is easiest to load by bevy" (fifth batch). Bevy's glTF
  loader takes the game's material only as a vendor extension we'd write and a load hook would parse
  (by default it makes a `StandardMaterial`), can't take KTX2 through `KHR_texture_basisu` and wants
  Havok's splines converted, where the IR builds a `Mesh`, a skin and the game's own material directly
  ([`ae-animated-turntable`](../../openspec/changes/ae-animated-turntable/design.md), decision 6). FSB5 MPEG → MP3, a remux in our own code (the frames as the disc holds them, FMOD's padding and a cut
  last frame dropped), no ffmpeg: the `sounds` part (AR.5) holds, for `global.bld`, the 67 modelled
  characters and level 213, every sound and data info as IR (`sounds/<stem>.<ron|postcard>`) and each
  bank as `audio/sounds/<sha256 prefix>.mp3`, English voices only, a bank two archives share one file:
  5,875 files, 504.8 MiB (492.9 MiB audio), 46 s; `guac-sound` looks a script's sound up in it. The
  interface (AT.8) is an extract-wide `interface` part (`global.bld`, `bootstrap.bld`, every character
  archive with its `.arc`'s upgrade images, the 16 menu archives) and a per-level `sprites` part, each
  archive's templates whole, its fonts with their glyphs and its English strings with their settings, in
  files named for the record's shape (`interface/<stem>.v2.<ron|postcard>`, a level's `sprites.v2.*`):
  `guac_ir::interface::RECORD` is 2 (AT.27 gave each string its flags and digits, AT.25 each template its
  two matrices), the manifest's currency check asks every recorded file to carry it, and an extract
  holding another shape's names reads those two parts again and nothing else, `IR_VERSION` and the
  layout unchanged. The screens a level's end streams in have their scripts in a part of their own (AS.53:
  `screen scripts`, the objectives screen's `level.bld` raw at `scripts/ui_objectivesscreen.igz`, written
  by the script stage so a first run's chapter 1 links it, resumed alone), their art the interface part's. A
character's random networks (a hero's hurt: slot 41 on 46 of the 67) are a part of their own beside his palette
(AS.196: `networks/<load file>.<ron|postcard>`, 67 files, 10.5 MiB in RON), written with the models or, on an
extract made before them, read alone off the character archives (8.0 s on the Mac, once), so a build from before
AS.180 never opens them; his palette keeps them as networks.
  The model stage is a part of its own as well (AT.30: `models`, its record
  `ir/models.<ron|postcard>` with every failure and unsettled hero), so a start that isn't current for
  another part keeps the models without opening an archive (2.8 s to chapter 1's hand-off against 13.4 s).
  What a template's fields mean on screen, orientation, flips, clipping and the blends among them, is
  `guac-interface`'s (AT.28). Bink 1 → ffmpeg → H.264 Constrained Baseline in MP4
  plus an MP3 of the voice track (AB.7's pick, below). Logic data (scenes, collision, tfbScript graphs,
  tuning, localization) → IR. Content-hash dedupe (Giants is more than half duplicate bytes by name).
- ffmpeg is a tool the user installs, found at extract time and never needed after; bundling it waits
  until guacamole ships alone (ffmpeg and the transcode, below). Since AW it decodes nothing on the six discs
  that `guac-bink` can't, so the backlog's player line takes it out with the transcode rather than bundling
  it.
- Nothing in the repo: unit tests use synthetic byte fixtures built in code, the e2e intro is ffmpeg's
  `testsrc` made at run time, and tests that need a disc are `#[ignore]`d and read the dump path from
  `.env.dev` (No game bytes in the repo).

Local-only upscale pipeline (Enhanced). A first-run "generate my pack" step on the user's machine; the
output never ships and, like the extract dir, is a cache. Texture roles route by the suffix in each
texture's authoring path (Giants uses suffixes like `_diffuse`, `_normal`, `_specular` and `_ao`, plus
per-character rim/matcap textures like `armorrim`). The chain: a 1x de-BC1 pass, a GAN upscale on albedo
only (Real-ESRGAN class, compact models by default), normals through a vector path (decode, denoise,
guided upsample, renormalize; never a colour GAN), spec/AO/masks by guided upsampling against the new
albedo, mips regenerated in linear light, then BC7 colour, BC5 normals and BC4 masks. Tileables get wrap
padding, atlases get island dilation (that needs mesh UVs, so it follows AC), flipbooks go cell by cell.
Giants is roughly 1.1-1.2 Gtexel unique (13,275 unique texture paths, mostly 128-512 px, full mip
chains); how long a full pass takes gets measured when the pipeline runs.

### Identity and the known-dump table (AB.4, AB.14)

- The manifest hash is SHA-256 over every file under `PS3_GAME/USRDIR` but the top-level `EBOOT.BIN` (a
  nested one counts), sorted bytewise by `/`-separated relative path, each fed as path, NUL, size (u64
  LE) and the file's own SHA-256. A symlink, a non-UTF-8 name or a file that changes size while it's
  hashed is `GUAC-E-DUMP-UNREADABLE`. SHA-256 is `sha2` 0.11, which picks the ARMv8 SHA instructions at
  run time (0.10 uses them only behind its C `asm` feature).
- The known table ([`known.rs`](../../crates/guac-extract/src/known.rs)) holds identities and hashes,
  never content. One entry: BLUS30968 01.00
  `5e933248f8cc7c54ac25bddf031e6cdc18f8bd44e7c8c8d4d539468f160d2d12`, the Mac's dump (955 files,
  19,043,586,478 bytes; a Python re-implementation outside the tree gets the same hash). The HTPC's joins
  at the bring-up if it hashes differently.
- Anything else is `GUAC-E-UNKNOWN-DUMP` plus `unknown-dump-<UTC stamp>.json` in the extract root's
  parent, written before the root exists: the code, title, version and hash, the dump folder, every file's
  path, size and SHA-256 and the table it was checked against, so two dumps diff by hand. No manifest is
  written, so an unknown dump re-hashes every start.
- The hash cache is every manifest under the root for this dump folder: a file whose size, mtime, inode
  and ctime still match its record isn't read again. Size and mtime alone can't tell two dumps of this
  disc apart (every file carries the disc's whole-second 2012 mtime, and a re-dump or `cp -p` keeps it),
  and no write puts a ctime back, so a same-size change always misses. Inode and ctime come from unix
  metadata; until the bring-up fills them on Windows, every Windows start re-hashes.
- Measured on the M3 Max (release, the internal SSD): a first run with no manifest takes 2.4 s with the
  disc in the page cache (AB.4: 2.4-2.9 s over four threads, 6.5-8.0 GB/s) and 3.3 s disk-cold after
  `sudo purge` (AB.14: `iostat` moved 18,347 MB, about 5.8 GB/s, the SSD's read rate), so a cold first
  hash costs about a second more. A start over a manifest takes 0.01 s, all 955 files from the cache.

### Extract roots and the checkout refusal (AB.4)

- Release: `extract/` under guacamole's data root (Persistence and setup), and `GUAC_EXTRACT_DIR` is
  ignored. Dev: `GUAC_EXTRACT_DIR` from `.env.dev`, required, no default (`GUAC-E-NO-EXTRACT-DIR`),
  because the dev data root sits inside the checkout. The binary picks by its own build (`RootMode` in
  [`root.rs`](../../crates/guac-extract/src/root.rs)).
- An `ExtractRoot` exists only after the check: made absolute, `..` folded, then a `.git` (a folder, or a
  worktree's file) looked for up both the path as written and its resolved form, so a symlink into a
  checkout is caught too (`GUAC-E-EXTRACT-IN-CHECKOUT`, naming the folder and the working tree). `open`
  checks again at use, and refuses a root inside the dump or a dump inside the root
  (`GUAC-E-EXTRACT-OVERLAPS-DUMP`, since a rebuild deletes under the root), by path and on unix by
  (device, inode), because macOS `realpath` keeps a `/System/Volumes/Data/...` firmlink spelling. The dump
  is only ever opened with `File::open`, and AB's disc tests check its files keep their sizes and mtimes.
- A release root's walk stops at the data root (AB.18, option (a); chotchki, 2026-10-18: "that's fine"):
  only a `.git` in the data root or in `extract/` refuses it, under the same checks as above. A symlink that leads out from under the data root (the data root itself, or
  `extract/`) gets the any-ancestor walk on where it leads, so neither can point the root into a checkout
  (AB.18's review). A home folder kept under git (`git init ~`) no longer gets `GUAC-E-EXTRACT-IN-CHECKOUT`
  on every Giants pick, and the hard rule still holds, since it protects this repo and the OS data dir is
  never inside it. A dev root and any root the CLI or a test is handed keep the any-ancestor walk. The
  other option, a release `extract_dir` setting the refusal pointed at, wasn't taken: no setting moves the
  release root.

### Layout v1 and IR v1 (AB.4, AB.6, AB.8, AB.15)

```text
<root>/<TITLE_ID>-<APP_VER>-<hash8>/    e.g. BLUS30968-01.00-5e933248/
  manifest.json
  ir/characters.ron                     postcard (.postcard) in a release build
  video/intro/<movie>.mp4
  audio/intro/<movie>.mp3
```

- `manifest.json`: the extractor's version (recorded, not compared), `layout` (`LAYOUT_VERSION`, 1),
  `IR_VERSION`, the identity, the dump folder, `complete`, the source records (the hash cache), every
  output with its size and SHA-256, and `transcode`: the target's tag, then per movie its recipe and the
  version line of the ffmpeg that encoded it.
- Every write, the manifest included, goes to `<file>.partial`, is synced and renamed. A start finds the
  dir Fresh, Current (complete), Resume (stray `.partial`s swept, finished outputs kept) or Rebuilt:
  another layout or IR version, or a manifest that won't parse or names another identity, and the dir is
  deleted and started over.
- IR v1 is one table so far, `CharacterTable`
  ([`characters.rs`](../../crates/guac-ir/src/characters.rs)): the dump identity, then per decimal toy
  type its character archives (each stem with the variant suffix it adds, `016_spyro_dark` → `dark`), the
  voice-over name, and the intro as `{ movie, source, voice }`. `source` is `Disc`, `NameFallback` or
  `Variant { base }` (Giants in detail), and `voice` is `Only` or `Stream { index, bed }`, data rather
  than a constant so a later game's multi-track intros pick their English track there. Giants' table: 53
  toy types, 48 by disc and 5 by variant, RON 24,423 bytes, postcard 2,548.

### ffmpeg and the transcode (AB.8)

- Discovery (`find_tool` in [`ffmpeg.rs`](../../crates/guac-extract/src/ffmpeg.rs)): a configured path
  (`ffmpeg_path` in guacamole's settings, `GUAC_FFMPEG` over it in dev) wins outright, and one that isn't a
  program is the error, not a fall-through that hides the broken setting. Then `ffmpeg` beside the
  executable, then the first PATH folder holding an executable one, then on macOS Homebrew's
  `/opt/homebrew/bin` and `/usr/local/bin`: an app started from Finder, the Dock or launchd gets PATH
  `/usr/bin:/bin:/usr/sbin:/sbin`, and nothing in a release build writes `ffmpeg_path` yet. The census
  finds `ffprobe` the same way (`GUAC_FFPROBE`).
- `Ffmpeg::locate` checks the find: `-version` runs, and `-encoders` and `-decoders` list `libx264`,
  `libmp3lame`, `binkvideo`, `binkaudio_dct` and `binkaudio_rdft`, else `GUAC-E-FFMPEG-UNUSABLE` naming
  what's missing. None found is `GUAC-E-NO-FFMPEG` with the install line, `brew install ffmpeg` on macOS
  and `winget install Gyan.FFmpeg` on Windows (whether Gyan's build lists the codecs is the bring-up's).
- The format is one constant, `transcode::TARGET`
  ([`transcode.rs`](../../crates/guac-extract/src/transcode.rs)): H.264 Constrained Baseline (`libx264
  -profile:v baseline -preset medium -crf 18 -pix_fmt yuv420p -fps_mode passthrough`, no scaling, the
  source's own rate) in MP4 with faststart, and MP3 (`libmp3lame -b:a 192k`), both from one ffmpeg run
  per distinct movie, its `-progress pipe:1` parsed into progress events. MP4 rather than raw `.h264`
  keeps each frame's timestamp at Bink's odd rates (Eruptor's is 1087911/33250). `Only` maps the movie's
  one audio track; `Stream` maps the picked one and, with a bed, mixes it over the stereo bed (bed first
  into `amix`, or the mix comes out mono). Every Giants intro is `Only`.
- Resume and dedupe ride each movie's recipe: 16 hex of SHA-256 over the source's SHA-256 and the
  path-free command line, so source bytes, voice and target all move it. A movie whose two outputs still
  hash to their records under a matching recipe is skipped; one whose recipe matches a movie already done
  is hard-linked (a copy as the fallback), not re-run, which no two Giants intros need. Another target tag
  redoes every intro, and a complete extract transcoded under another tag opens as Resume, not Current.
- Giants: 48 intros, 627,811,281 bytes. Eruptor's ffprobe matches its source to the frame and the
  microsecond (363 frames, 11.094 s), and over all 48 the frame rate equals the source's and the duration
  is within 1 ms.

### guac-bink and the bink verbs (AW)

Verdict (AW, 2026-12-11): every Bink movie on the six discs decodes with code of our own, each frame and
each sample measured against a reference run as a black box. `guac-bink` is a pure crate (no I/O on its
shipping features, no dependencies, `#![forbid(unsafe_code)]` in the library) written spec-first: one party
read the public sources and wrote the format in our own words under [`bink/`](bink/README.md), another wrote
the decoder from those pages alone. The README says what that is and isn't (a procedural clean room, not a
legal one). Its API is pull-shaped, the caller reading the file a frame's byte range at a time off the
index, so an 80 MB cinematic streams. File by file: [`guacamole-crate-map.md`](guacamole-crate-map.md).

| Family | Movies, frames | Measured against | Result | Box |
|---|---|---|---|---|
| Bink 1 `i` | 133, 138,936 | stock FFmpeg | every plane byte for byte | AW.10 |
| Bink 2 `g` | 72, 93,269 | RAD's frames through [`colour.md`](bink/colour.md)'s arithmetic | 0 differing pixels on every frame | AW.90, AW.13 |
| Bink 2 `i`, 1024 by 576 | 154, 180,867 | RAD, the same way | 0 differing pixels on every frame | AW.93 |
| Bink 2 `i`, 1280 by 720 | 118, 136,853 | the open reference; RAD on runs of 40 | byte for byte; 0 differing pixels on the runs | AW.12, AW.13, AW.179 |
| Bink 2 `f` | 18, 19,916 | RAD | 0 differing pixels on every frame | AW.186 |
| Bink Audio (DCT) | 4,371 tracks | stock FFmpeg | [`audio.md`](bink/audio.md)'s pass, none of 10,990,414,080 values more than 1 apart as 16-bit | AW.9, AW.71 |

- RAD is the measure for Bink 2. The open reference (a librempeg build, AGPL-3, run as a tool and never
  read) has three faults on `g` and `i`, and two more in `f`'s residual blocks that take it off RAD on
  inter frames (AW.56; `fmv12a` falls to 25.5 dB by frame 299 in AW.2's sampled run). As it is, it leaves
  RAD on 7,639 `g` frames and on 133,162 frames of the 1024 by 576 `i` files, by up to 97 levels (AW.92,
  AW.93).
  With two of those faults reproduced behind test-only switches the decoder equals it byte for byte on 343
  of the 344 `g` and `i` files (AW.12), and the switches never reach a shipping build (AW.165, AW.220).
- Colour: RAD reads BT.601, full range when header video flag `0x10` is set (every `g` and `i` file) and
  limited without it (every Bink 1 file, 6 of the 18 `f`) (AW.2). `colour::to_rgba` is what a player draws
  with, plain BT.601 by that flag and no dither, within 2 levels of RAD on every frame judged; RAD's exact
  arithmetic, dither and all, is the judge's ruler and nothing else (AW.17, AW.55). Today's limited-range
  picture of Giants' intros is right, and reading a later game's movie that way would wash it out (the
  change's design decision 10).
- Sound: a track ends at the lesser of the movie's length and its packets' decoded sum, nothing padded,
  where RAD's converter ends one (AW.59, AW.156); on every disc track the length is the lesser, by 1 or 2
  samples on 168. The transform's cos and sin and section 2's `Q` are [audio.md](bink/audio.md)'s
  constants, built from IEEE add, subtract, multiply and divide alone, no libm and no fused multiply-add
  ([`audio_dct/exact.rs`](../../crates/guac-bink/src/audio_dct/exact.rs), AW.172), so every track decodes
  to the same bits on aarch64 and x86-64: 263 tracks hashed equal under Rosetta 2 at the default CPU, the
  Windows target's features and `x86-64-v3` (AW.23's merge-6 note); a Windows build itself is the
  bring-up's to check.
- Speed, AW.20's table (the shipping crate on one thread, mean ms a frame over whole files, the M3 Max at
  a 1-minute load of 1.1 to 3.1, 2026-12-12, after AW.170's pass): under `--profile disc` Bink 1 at 1280
  by 720 Giants' `eruptor.mov` 1.155 and `fmv01.mov` 1.344; Bink 2 `i` at 1024 by 576 1.215 and at 1280
  by 720 1.486, `g` at 1040 by 620 1.465 and at 1280 by 720 1.552, `f` at 1280 by 704 1.842 to 1.848 and
  at 1024 by 608 1.057; every family under 2 under `release` (`fmv12a` 1.943 the most) and under 3 in
  dev, against a frame's 33.4 ms. Sound decodes `fmv01.mov`'s 13 tracks in 2.805 s, about 1,180 times
  real time a track (91 times the movie's own 254.8 s for all 13), and `to_rgba` takes 0.544 ms a 1280 by 720 frame limited and 0.560 full. The 95th
  percentiles, the reference decoders' times and the x86-64 ratios are in AW.20's table; every number is
  the Mac's, and the 5800X3D's are the bring-up's (the change's design decision 9).
- `guac-extract bink info <movie>` prints the header and writes nothing. `guac-extract bink convert <movie>
  [--video <y4m>] [--audio <wav>] [--track <id>]` writes Y4M (the rate as its exact fraction, 4:2:0,
  centred chroma, the range tag) and a 16-bit WAV of the track asked for by id, one frame in memory at a
  time, the two outputs renamed into place together or not at all. Stock FFmpeg reads its Y4Ms back to the
  reference's frame hashes on every frame of four Bink 1 movies, a `g` one and an `i` one (AW.16, AW.145,
  AW.221); two `f` ones, flagged and not, give the crate's own decode on every frame and RAD's on 120
  frames each from start, middle and end (AW.16). Refused before anything is written: an output inside a git working tree, inside a dump or under
  the folder holding the dump the movie is read from (`game_discs/` itself on chotchki's Mac, Spyro's
  Adventure's by a widening), that folder never a filesystem root, home or a folder holding it. The rule and
  its known limits are design decision 11 of [`aw-bink-decoder`](../../openspec/changes/aw-bink-decoder/design.md),
  the error codes the crate map's.
- `guac_formats::bink` stays for now: AS.8's Bink 1 header reader (frames, size, rate, each track's rate,
  flags and id), which the transcode picks a movie's English voice with (`transcode::english_voice`). It
  reads nothing past the header and leaves with the transcode, its one caller, in the player change.
- What doesn't change yet: guacamole's player still plays the transcoded MP4 and MP3 (Playing video in
  Bevy, First run and intros), and the cinematics still convert through ffmpeg (Levels and cinematics on
  demand). Taking frames from `guac-bink`, with ffmpeg, the transcode and openh264 leaving, is the
  backlog's player line, which AW left out while three AS lanes held guacamole.

### Playing video in Bevy: the spike's pick (AB.7)

openh264 0.9.9 (its `source` feature) decoding H.264 Constrained Baseline, with the sound as MP3 through
Bevy's `mp3` feature. The criteria and the full record are decision 7 in
[`ab-giants-extract-and-intros/design.md`](../../openspec/changes/archive/2026-10-18-ab-giants-extract-and-intros/design.md)
and AB.7's note. crates.io still had no Bevy 0.20 video player on 2026-10-18 (the ones that play files sit
on Bevy 0.9-0.19, the newest on FFmpeg). Measured on the M3 Max with the display locked:

- Build: `cc` alone, and the binary links only macOS system frameworks. On aarch64 the build assembles
  OpenH264's NEON; on x86 it gets assembly only with `nasm` on PATH and drops to C without a warning
  otherwise, so the HTPC build needs `nasm` (the bring-up's). dav1d and libvpx need system libraries, and
  rav1d builds only without its assembly.
- Decode: 2.0-2.4 ms a frame on average on one thread over all 48 intros (16,428 frames, p95 3.7 ms), plus
  1.1-1.4 ms to RGBA, against 33.4 ms a frame. With NEON gated out it's 3.4 ms. rav1d without assembly
  took 15.5 ms with single packets up to 169 ms, and AV1 only buys file size (5.6 MB against 12.3 MB for
  the longest intro).
- Upload, measured headless: swapping the bytes of a `RENDER_WORLD` `Image` costs a `write_texture` of
  0.5-0.9 ms on average per new frame, the worst under 4 ms, with no stall.
- Sync: Bevy's MP3 decode gives exactly the Bink source's sample count at lag 0. Over the longest intro
  (12.31 s) the wall clock and the audio clock drift 0.3-1.9 ms apart, under 0.06 of a frame. The
  audio clock steps in whole device buffers (`AudioSink::position()` moves about 42 ms at a time), so
  presenting by it skipped 76-80 of 369 frames, the spike's anchored wall clock 0-2 and AB.10's player
  (below) none in its runs.
- Nothing at runtime but the binary: OpenH264 links statically and symphonia is pure Rust. Building
  OpenH264 from source forgoes Cisco's patent coverage, which covers only Cisco's own binaries.

AW gave guacamole a decoder of its own (guac-bink and the bink verbs, above): on one thread under
`--profile disc` Giants' `eruptor.mov`, an intro, takes 1.155 ms a frame mean (the cinematic `fmv01.mov`
1.344) plus 0.544 to 0.560 ms to RGBA (AW.20's table, load 1.1 to 3.1), against openh264's 2.0-2.4 plus
1.1-1.4, AB.7's means over the 48 intros' transcoded copies, with no transcode and no ffmpeg behind it.
The player doesn't take it yet: its `intro-decode` thread still decodes the transcoded H.264 until the
backlog's player line moves it onto `guac-bink`.

### First run and intros in guacamole (AB.9, AB.10, AB.20, AB.21)

- The first portal screen after a Giants pick starts the extraction on an `extract` thread over the dump
  setup found ([`extraction.rs`](../../crates/guacamole/src/extraction.rs)): `open`, and on Current the IR
  read back and nothing else; otherwise ffmpeg, the intro index (the interim catalogue's base names as its
  fallback), the IR, the transcode and the manifest marked complete. Progress comes back over a channel
  drained in `PreUpdate`, and the TV draws it as a band in the portal header (title, detail line, bar)
  rather than a screen of its own, so a figure placed meanwhile gets its card (and no intro, then or once
  the extract is ready). Progress stays hidden for the first second (`QUIET_START`), so a start over a
  current extract shows nothing. A failure (an unknown or unreadable dump, no or an unusable ffmpeg, a
  root in a checkout, the thread dying as `GUAC-E-EXTRACT-IO`) stays up until guacamole starts again.
- Chapter 1 goes to the TV the moment its own parts are in (AT.26): the level's parts the TV reads
  (`levels::PLAYED`, every part but the sprites), the fight's scripts and the attacks' emitters, then
  `Event::LevelReady` hands it over; what nothing draws yet reads after, on the same thread (the level's
  sprites and the interface until AT.9, the sounds until the TV plays them), then the intros. So a kid
  plays while the rest reads, and a sprites part that won't read keeps nothing from the TV. Each part
  names itself on the band, archives done of total, and logs a line, a warning when it doesn't read,
  the moment its stage ends (AT.31: `Event::Ended` carries the stage's result; the run's return logs
  only the intros, so a failed part is warned minutes before a first run's transcode ends, and even when
  the app quits during it). The sounds part, once read or kept whole, is handed to a level loaded before
  it (AR.21: `Event::SoundsReady`, forwarded on a channel beside the level's), which reads it again into
  the live run on a task off the frame once its scripts are linked: on a fresh root (release, 2026-11-01,
  load 5.0-7.0) chapter 1 was handed over at 36.2 s and the sounds 17.3 s after it, Eruptor's lobs from
  38.9 s playing nothing until 53.5 s and finding their recordings from 54.1 s.
  Measured on the dump (release, 2026-11-01): on a fresh root the hand-off moved from 139.3 s after the
  pick (it waited on the 48 intros' transcode; load 5.0 to 18.5) to 34.9-37.3 s (load 3.8 to 6.9 up to
  the hand-off); on an extract made before AT.8 from 35.2 s to 13.9 s (load 3.6-4.8), Eruptor in the
  level at 16.5 s with the interface still reading.
- The extraction's thread runs at macOS's utility class (AG.298, `EXTRACT_QOS`), under the TV's frame
  and its level load. What it starts takes the same ([`guac_extract::qos`](../../crates/guac-extract/src/qos.rs)):
  the dump's hashing threads set their spawner's class (a thread starts at the default otherwise), and
  the transcodes' ffmpeg runs under `taskpolicy -c utility`, which clamps every thread of it (a child
  starts its main thread at user interactive otherwise, its encoder threads at the default). Windows
  takes no call yet.
- Measured on the Mac: the first pick on a release build with no `extract/` yet took 63.5 s from pick to
  ready (AB.20, chotchki at the Mac: identify 3.2 s with all 955 files hashed, index 0.3 s, 48 intros
  transcoded in 59.8 s), against 127.2 s for the same first pick under a load average of 23-33 from other
  work (AB.9: hash 8.3 s, index 0.6 s, transcode 118 s). The transcode is nearly all of it and wants free
  cores. A restart over the finished extract is ready in 13.5 ms with no band, and a kill after 20 of 48
  intros resumed with the other 28 (65.0 s), every output hashing the same as an uninterrupted run's.
- The queue ([`intro.rs`](../../crates/guacamole/src/intro.rs), pure) runs idle, playing, a FIFO behind,
  over the driver's `Placed` and `Cleared` (read off the cards' drain, so cards and intros hear one
  channel), skip, a play's own `Ended` and leaving the portal. A placement resolves through its toy type
  in the extract's character table, so Legendary Ignitor plays Ignitor's intro and Dark Spyro Spyro's; a
  toy type with no intro (the magic items and sidekicks) stays a card. Removal drops a queued intro or
  stops the playing one, and a placement over an occupied slot drops that slot's first.
- Playback ([`video.rs`](../../crates/guacamole/src/video.rs),
  [`intro_player.rs`](../../crates/guacamole/src/intro_player.rs)): the MP4 demuxed by `mp4` 0.14 (AVCC to
  Annex B; the track bounded to 1920x1080, the file to 256 MiB and the samples to an hour at 60 fps) and
  decoded by OpenH264 on an `intro-decode` thread four frames ahead, into a 16:9 `ImageNode` on a black
  full-screen overlay at `GlobalZIndex` 1000 above the portal tree, which keeps rebuilding underneath. The
  MP3 plays through Bevy audio once the first frame is decoded; its bytes go through rodio first, so a
  file rodio can't open plays the intro silent instead of panicking inside bevy_audio. A frame is due by
  the anchored clock, the wall time since the sink appeared minus the smallest (wall − sink position)
  seen, held back by the output latency. No sink within 500 ms plays by the wall clock alone; an intro
  ends when every frame is out and the sink is empty (or 2 s past the video's end), and the next queued
  one starts in the same frame. A muted one (`GUAC_MUTE`, dev builds) ends when every frame is out
  (AQ.167): its sink drains as slowly as the output does, and the shut MacBook's speakers took 15.2 s to
  play 1.5 s. Any key or gamepad button skips.
- The output latency is `output_latency_ms` in guacamole's settings, 0 to 1,000 ms
  (`GUAC_OUTPUT_LATENCY_MS` over it in dev), logged at start. Its default, `DEFAULT_OUTPUT_LATENCY`, is a
  PROVISIONAL 43 ms: one rodio device buffer (2048 frames at 48 kHz) without the output path's own
  latency, which differs between the speakers and HDMI to the TV. The lip-sync run that sets it moved to
  the TV pass in [`openspec/backlog.md`](../../openspec/backlog.md) (ex-AB.16 and ex-AB.19), and nothing
  in a release build writes the setting yet.
- Measured: the first frame lands 49-84 ms after an intro starts at the 43 ms default (57 ms in AB.20's
  release run) and 116 ms at 120 ms; full intros show every frame with none skipped. On the Mac's own
  display and speakers (AB.20) Eruptor's intro played full screen with sound and a key skipped Double
  Trouble's. A controller skip and the TV are the TV pass's.
- A figure already on the portal plays no intro again (AB.21). RESUME re-sends the saved layout, and the
  native driver sends nothing for a slot that already holds that figure from that owner (the placement
  seam), so the product's reload is untouched. A co-op resume by the OTHER kid still re-places the first
  kid's figures as the resumer's, intro replayed and pip moved. AB.22 waits on chotchki's pick (SPEC Q105
  left two-player resume open): no intro for a figure already on the portal whoever placed it, RESUME
  sending only the resumer's own slots, or today's behavior written into the spec.

### Levels and cinematics on demand (AS)

AS ([`as-every-level`](../../openspec/changes/as-every-level/design.md)) took the extractor from one level to
every level on the disc without a first run writing them:

- A first run extracts `levels::FIRST_RUN` (chapter 1) alone, byte for byte as before, and only that list
  decides whether an extract is current. Any other level is extracted when asked for by name
  (`stages::extract_level`) through the same per-part reading and recording into `levels/<archive>/`, its
  textures into the shared store, a name off the disc's list refused before anything is read
  (`GUAC-E-NO-SUCH-LEVEL`). The list is the dump's own `level/*.bld` files as the dump scan records them
  (`levels::on_disc`, each with its kind: 20 story levels, 4 hub stages, 18 PvP arenas, 45 challenge levels,
  21 arena challenges, 9 mesh bundles, a voice pack, 19 ship parts, the title, the credits and 4 packs).
  Measured with every part's bytes checked against an in-memory read: chapter 1 422 MB in 7.7 s, level 200
  426 MB in 10.5 s, PvP arena 1 260 MB in 5.7 s, hub stage 1 343 MB in 6.4 s, each resumed in under 0.25 s
  (load about 4).
- Outputs aren't flushed one by one any more; the manifest's saves still are. A start re-hashes every kept
  output against its record, so one a crash left short is written again, and only a torn manifest costs
  the extract. Chapter 1's level stage went from 10.5 s to 7.7 s, and a part's new textures now go in
  under one manifest save (AR's `IdentityDir::write_outputs`, AS.26), not one each: 8.3-8.5 s to 3.9 s at
  a load of about 10, the same 655 files byte for byte.
- 141 of the 143 levels read whole (3 did before): a draw under a transform is baked into its segment
  (positions through the matrix, normals through its inverse transpose, tangents through its 3 x 3 part,
  each at its own length, winding and handedness flipped under a mirror; a scene bakes whatever moves it,
  a prop only a still transform, so a keyframed prop stays listed until AS.20 plays it); a level's
  material may carry the water's bit 6 and a normal map without its hint (the refuse-rather-than-draw
  rule cost ten levels their whole scene for one material each, a scene being one part; a character
  still refuses both, and the TV has to refuse both until AS.24 draws them: bit 6 its shader key
  already refuses, and the hub's felt, whose normal map is DXT1 where the stage's 153 hinted ones are
  DXT5 with X in alpha, it has to refuse by its texture's format, since its shader would read it in DXT5's layout,
  AS.13); the atmosphere's definition is
  the one script whose STARTUP adds zones, whatever it's called, a level with none (55 of them) setting
  none up; two literals under an operator compute as the VM computes them; a literal switch in the
  definition's STARTUP is the zone it starts in (AS.23: 203's). PvP arena 4 (one zone copying another's
  lights) waits on AS.22.
- A cinematic (`fmv` and a number, 11 on Giants) converts the first time it's asked for
  (`transcode::transcode_movie`) on the intros' target into `video/fmv/` and `audio/fmv/`, recorded beside
  the intros. Its voice comes off its Bink header (`guac_formats::bink`): the ten with 13 tracks carry 12
  mono voices whose ids are the 12 language packs' ids plus one, so English (6) is the track with id 7,
  mixed over the stereo track with id 0 (presumably music and effects until chotchki listens, AS.10).
  fmv11 converts in 2.6 s to 18.5 MB, its 35.47 s kept to within 0.02 s.
- A level's end runs the original's end-of-level sequencing on the TV (AS.53): the game systems' tick runs
  `System - End of Level Sequencing` once the level's `Game - Level End` adds it, through its own states
  (the pause, the fanfare, the objectives screen's stream, the completion screen, the movie, `Change
  Level`), the stream loader running too with every stream read as loaded. The completion screen (AU.5,
  AU's design decision 2) is a TV screen in Bevy's UI over the held level, drawn with the objectives
  screen's own images and `global.bld`'s bitmap font, showing what the screen's own `Collect Data`
  computed on the VM (its sprite tree never built), its tabs behind the router, the accept button its
  continue (the screen's own shutdown); the movie plays on the TV's player in its state, the fader's own
  clean-up after it; the level the sequencing sets is written as the level switch would (the ledger's
  `movie-fader` and `level-switch`). From the level end to that ask the pads move no one and Start pauses
  nothing while the level's clock runs (AS.125's pads, the original's pause holding its players), and the
  portal rests: the sequencing pauses the game at 0, which runs only the pause's ignored actors, and the
  portal manager and the portal's control are the portal pause's alone, run by a pause of 1 (the portal's
  own alert's), so the TV holds its portal alert as it stood and a lifted hero in the level until the
  game's unpaused or the run's taken down (AS.125, `scripts::portal_suspended`; a scene's movie and a
  step of Cali's yes rest it too, the review's); a run
  whose game systems stop under the screen lets it go and takes AS.15's way. While a movie converts or the
  next level is read, the band saying so shows over the held level (AS.88), waiting under a portal alert.

A hub stage brings the ship's parts with it (AS.157): the village's switch loads a stream per part
(`level/ship_part_NNN.bld`, all 19, the save's 16 and the three defaults), each a template on its model and a
definer, so a hub stage's fetch extracts each one's four streamed parts with it (`levels::STREAMED`: props,
placements, script, palettes; `stages::extract_streams`, no sounds, the 19 in one pass: a first visit's
fetch 9.1 s against 6.8 s before, load 5-13; 3.0 s on an extract made before it, its stage kept, the
au-ship-parts review), its load links each stream's script part after the stage's
(`level_scripts::load_with_streams`, one whose script part doesn't read left out) and draws its template's
model among the clones' (the engines skinned, with their own clips), and once the run's save is in the
switch's own loads are asked, each stream's own id put over the head of their list, and the definers join
the run. The original's load brings all 19 in id order, so the list is its own; the put is the TV's guard
for an extract missing one, which then shifts none after it. The
stage's `_Utilities_Controller` then hangs what the save holds equipped at its `AttachPoint`, the Dragon
Engine opening the galley's stair.

On the TV (AS.13), a level is asked for by name (`GUAC_LEVEL` in a dev build, `/api/_test/tv/level` under the
test hooks, [`level_choice.rs`](../../crates/guacamole/src/level_choice.rs)). The ask waits for the pick's
extraction to end, since that owns the manifest while it runs, is checked against the dump's own list, then goes
through the on-demand entry with its progress in the portal's header (level 200 in 4.8 s, PvP arena 1 in 3.9 s,
hub stage 1 in 4.0 s, 266-430 MB each at a load of about 8; a level already in kept in 0.2 s) and loads as
chapter 1 does, the last level taken down first. While a hero is in a level an ask is refused, at its start and
again when its parts are in (a figure placed while they read), so no level changes under him (AS.49), and a level
the load can't take fails by name (hub stage 2 with no start, AS.50; levels 206's and 207's start zones fogging
their sky domes whole were refused until AS.164 drew them). It's drawn, solid and propped by AG.7's rule from its start: its
first placement running `InitializeLevel.ai`, the script chapter 1's `213_Init_Location` runs, which past chapter
1 has no path and so stands at its own place (a story level whose intro walks him in starts where his path ends and
level 205 where its intro sets him down, a PvP arena where its initializer starts its first player: stand-in ledger `spawn`, AS.47, AS.113, AS.126, AS.282). Its scripts aren't read until AS.15, so a prop without a range doesn't stand. A material the TV can't
draw yet is left out by name rather than drawn wrong: bit 6 by its shader key, and a tfbmulti2 normal map whose
texture isn't DXT5 by its KTX2's format (the hub's card-table felt is DXT1; every normal map chapter 1 binds is
DXT5). A bit a material leaves to the scene is the scene's, and the one past those it answers that any material on
the dump leaves is bit 9, reflections, on 15 of them (AS.56): the original's scene raises it only under a planar
reflection, which nothing on the dump places, so they draw with it off (stand-in ledger `reflections`). No recording of any level but chapter 1 and the title exists to compare with; what the three lack on their
own shots: hub stage 1 holds no sky at all (AS.46). A level's sky goes with the eye: AC.13's first capture draws
chapter 1's 14 sky draws through the view with its translation out, so its file coordinates are metres from the
eye and the TV hangs the sky's segments from a node at the level camera (AS.45). The header stays up through the load, its parts read, handed to the
graphics card, then its keys compiled (AS.14): a level's census is the keys its load reads off its own parts,
the level's scene switches being the same everywhere (so a hero's, a creature's, a clone's and a particle's keys
are the census's in any level), and the three compile 45, 19 and 28 pipelines under it and none after they
show (on a level's first load on the Mac its pipelines compile one a frame at 220-260 ms under the header; later
loads at 16-29 ms). A walker's attack draws stay out of every load and every start (AU.19): once his figure's placed his
spawn models and emitters are read on a task and go into the level that's up a share a frame, and the walkers' keys
(`WALKER_SPAWNS`, `WALKER_GLOW`, `WALKER_CREATURES`, `WALKER_CREATURES_GLOW`) warm once, his arrival held until both
are in, so nothing compiles in play. His skinned spawns (AU.37: Pop Fizz's beast, Stealth Elf's knives) draw as
creatures do, their clips and attach lists a part of their own, `spawn_rigs/<archive>`, every character archive's
whether it holds any (an extract made before it resumes for it alone). Leaving a level takes its entities, solids and assets down as the next comes up, the GPU's
share back to the byte, but malloc's live bytes keep -1 to +14 MB a round trip, nearly all of it Bevy's GPU
preprocessing buffers and bind groups for the bins the last level drew (AS.48).

What every other level's scripts need from the VM is measured by guac-script's `giants_levels`: each level
linked with `bootstrap.bld`, `global.bld` and `init_setup.bld` and run strict on a host that keeps every
registered member as a value cell and finds no target for any world op, each absent member filled in and
the level run again until its ticks run clean. All 143 link; 19 gaps rank by the levels reaching them,
`clonedsequence.clones` on 47 levels first (the level audio controllers), then the music controller's
reverb members (29), `for each` over `undefined` (13) and `placement.script suspended` (11); the levels'
own scripts name 121 members no table registers, the reach a host answering more would go to. Each is a
box in AS for the VM lane (AS.27-AS.36). After it (AS.27-AS.35, 2026-11-01) the level audio controllers'
members, the sprites' and a placement's script load are value cells of guac-script's `members::LEVELS`, a
template's copies, the save state and a creature's walk and run its host members, `placement.script
suspended` the VM's own (the step's walk passes a suspended placement, read off the EBOOT), and `for each`
over `undefined`, a tag holding a roll, a colour's roll, a stray parameter and `undefined`'s count are
modelled: every level runs both phases clean but 214, whose candlesticks' hurt loop runs out its ops on
the null host, and the run takes 581.8 s where it took 1,251.8 s (the slider check indexed, the VM's maps
off SipHash; the loads differed, 3 against 9, so the clean measure is 214 to B250 on one harness, 134.5 s
before and 50.1 s after). A tag's roll is drawn at its first find, a reading until AS.41 says when the
original draws it. The TV's run registering the table and its host's answers are AS.37-AS.39, 214's loop
on guacamole's host AS.40.

## Renderer

One renderer, a remaster, and the Enhanced line grows out of it. chotchki, 2026-10-18 (Decisions,
fifth batch): "remastered is all I want to support, if I wanted faithful I'd do the emulator." No
original-look mode, no toggle.

The remaster keeps the game's own look and changes the colour space under it. Giants' material look is
painted diffuse (lighting and AO baked in by the artists), tangent normals, specular colour and
per-character rim/matcap lookups, the same model SSA uses; its characters draw with one effect,
tfbmulti2, one function of 14 feature bits
([`ae-animated-turntable`](../../openspec/changes/ae-animated-turntable/design.md), decision 9). The
shading model goes through the method above (spec, WESL, a CPU model from the same spec). The game does
its arithmetic on stored, gamma-encoded values and clips each channel at 8 bits, so Eruptor's orange lava
flattens to yellow. The remaster decodes the colour, spec and rim maps and the disc's light colours into
linear light, renders HDR and tonemaps with TonyMcMapface: "let's do the modern bevy look, I'll decide
later if there are lighting issues with it." No exposure lift is tuned until he's judged it (AE.18).
What multiplies stays as stored, since decoding a multiplier moves its neutral: tints and a level's gloss
map (AG.22). Twice the vertex colour goes into linear light after the doubling, (2·vc)^2.2, half grey
staying 1 (AS.3384, AG.291's rule): a level's baked shading and colour, as stored, came out flat and
grey against the original's frames (208's sky (142, 156, 221) where its frame reads (112, 117, 231);
(109, 115, 227) so). Bevy's tonemapper is linear (no curve; its pass stays for the drain's grading) and a pass of ours is the curve (AS.3384, stand-in ledger
`shoulder`): under 0.8 linear a pixel draws as it is, the original's own output, and past it scales as
a whole toward 1, so the lava keeps its hue. TonyMcMapface, the curve from AE.12 to then, darkened and
greyed every bright colour: 208's sunlit snow drew 172 where the original's frame reads 218, 211 since. Two multiplies now keep the original's depth instead: a level's rim that
multiplies takes its decoded map times its strength raised to 2.2 (AG.79: the coins' and chests' metal
environments at strength 2, the gems' at 4; decoded at the bare strength, a half grey turned a coin brown
at 0.43 times its colour), and a placement tint the scripts move takes each channel's ratio to neutral raised
to 2.2 (AH.67: the lava's going-black (34, 20, 20) darkens it to 5.5 % of its red where as stored it kept
27 %), since (s·c)^2.2 = s^2.2·c^2.2 carries the original's stored-value product into linear light. Neutral
is untouched either way; the characters' rims and the material tints stay as AE set them (AG.95). A
level's sky draws as the original's does (AG.13's capture): after its solid scenery, writing no depth, its
see-through layers in the scene's order before anything else that blends (AG.79: written, a cloud plane
cut a hard-edged slab out of the cap). A level draws the game's glow as a card does (AH.65): each glowing
part's mask goes into the frame's own alpha once everything else has drawn and a fullscreen pass has
cleared it, tested against the level's depth and writing none, and the chain runs off that alpha, so one
camera keeps the original's order (its mask pass reads the colour pass's depth too) and the chain matches
its CPU reference to the stored step on the GPU lane. A level is lit by up to three point lights a frame,
its placed ones and those `global.bld`'s point-light manager hands out for the scripts (Eruptor's ball,
its burst, his eruption's 22 ft up and fading over 1.5 s), the nearest the hero first; they sit in one
buffer every level material reads, so a light that moves rewrites no material, and every level key
carries all three slots, dark ones adding nothing, so none recompiles as lights come and go. The same
buffer holds the zone's three directional lights and fog (AS.148), so a zone's
transition rewrites it alone: lit per material, each of a transition's relights took a frame of 26-39.5 ms
on level 201's house and chapter 1's cave, against none past 16 ms since. The sky dome takes its share of
its zone's sky colour as the zone manager leaves it (AS.164): the share its start's zone sets up, held over
every timed switch (the manager slides the sky's colour over a transition but sets its share only where a
zone is set up), as a tint on its own unfogged copies of its materials, 128 drawing the dome as it is
(AS.3380: level 206 asks 100 % of 128 grey in every zone and the original's frames show its dusk dome
whole, where the flat blend toward the colour AS.164 drew turned the whole dome grey; stand-in ledger
`zone-sky`). What the
scripts spawn draws its particles (AH.87): each emitter clone's generators, off the extract's particle
part, make and age their particles each drawn frame on the TV's virtual clock (a pause stops them) and
lay them out as quads facing the level camera (or flat in their generator's plane, a scorch mark), and a
ribbon as a strip along where its emitter has been. They draw on the character material unlit: the
texture times the vertex colour times two (a sprite generator's 0x7F is full strength), its alpha times
the colour's, added or blended by it, writing no depth and owning the level's fog and point lights off,
and a generator with a bloom glows by its alpha in the frame's mask, so the census holds one new key and
its mask and nothing compiles mid-fight. An emitter the scripts take off stops and what it made lives out
its life (the throw's flash is taken off a step after it comes); one taken off before it made its most
alive still makes them, for at most one of its particles' lives after it stops (AS.627: Slam Bam's
entry's slow drops otherwise ran 16-24 s on), which is our reading of the eruption's sparks and smoke, not
a measurement; a clone's tint alpha fades what its emitter draws (AS.626: the Magic entry's pixies). A
generator at a burst's rate (9999 a second) fills its room at once and again as its particles die while
it's on (AS.17), as a 999-a-second stream already did: the experience orb's one particle stays lit while
the orb is out, as AH.10's frames show the original's, and a level's falling dust keeps its 2-9 alive. A level's own
emitters (AS.17) are a part of that level's, read with its other parts: the disc's 143 level files place
15,383, every one reading, 12,986 of them templates whose clones the scripts make (a breakable's dust,
the chest's flash, the cannon's smoke: found in the level's part by their object, since a level's names
repeat), 2,343 ranged, 25 with neither range nor buffer and 29 waiting on their scripts (a buffer and no
range: level 214's mining pick, level 3's catapult); none rides a parent. A placed one stands by AG.7's
rule, which the live read of chapter 1's 188 emitters at the fresh state confirmed (one of its 31 ranged
in range, 5.7 m from the start), from the hero's pivot or the level's start before he's in, its particles
living out their lives once he leaves, and its generators share a material wherever they draw alike
(chapter 1's 474 generators off 103 images), keyed with the level so nothing compiles once it shows.
Not drawn yet: the emitters a level's scripts wake (AS.92), lightning generators, `_maxDistance`, the
`tfb_particle_for_depth` draws into the glow mask's depth (the backlog's Particles line).
A level takes the original's drop shadow (AG.23): its casters (the characters' opaque parts) draw into
Bevy's cascades along the axis the original projects its own map by, 3.00° off straight down on chapter 1
(read off AC.13's captures, stand-in ledger `shadow-travel`), and the level's materials that receive turn
the cascades' visibility into the shadow term's sample, the original's 0.54 full shadow taken into linear
light (0.258), so the hero's shadow lies under him as the oracle's does. The characters receive none. The original's
props cast too (113 caster draws on 62 transforms in AC.13's frame), which ours don't yet (AG.261).
Its grass and warp draw on stand-ins (AG.24, ledger `grass-warp`): each grass shell lit as the ground it
grows on and cut to the blades its maps reach above a floor, so the ground shows between them and a patch
thins out at its edges (no wind, no solid), where tfbgrass blends its shells and draws 5 of chapter 1's 45 at
the start (AG.268); and each warp (the water, the level-up's ring) drawing the frame behind it bent by its
ripple map as far as tfbwarp bends it (a 64th of the frame a unit off its middle), off Bevy's screen-space
transmission: tfbwarp's one map is offsets, not colour, and it reads a copy of the frame, blended by its
vertex alpha times its tint's, which the stand-in doesn't yet (AG.269). tfbshadow (`player_shadow`) draws
only into the original's shadow map, which the cascades replace, so it draws nothing.
Giants' render pipeline beyond the characters isn't characterized yet. Trap Team's is (a data-driven
`tfbRenderer.igx` with a G-buffer, tiled deferred lights, CSM, AO, bloom, DoF, motion blur, FXAA and
LUTs) and Giants is probably kin, but that's unverified.

The oracle checks decoding and gameplay, not the look. AC's gate matched textures, geometry, skeleton and
clips against what the original fed RSX, and AF's metrics compare gameplay from AG on. A FLIP of the
remaster against an oracle frame (AE.16) is recorded, never gated: the look departs by design (Deliberate
departures).

Enhanced is the remaster's next steps, not a second look: the stylized model stays the look and the light
transport around it modernizes (higher-resolution CSM with PCSS or contact shadows, GTAO, TAA, DLSS on
the HTPC, tuned bloom and DoF, the upscaled pack). No wholesale PBR conversion and no de-lighting the
albedo; that's re-art-direction, not a remaster. With one look, nothing keeps two material sets resident
or swaps post stacks.

Frame rate: logic runs in `FixedUpdate` at the original tick, in the original's order within a tick
(The oracle, The frame's order), and rendering interpolates transforms between ticks, so 60 fps+
doesn't touch game logic. The TV draws at the display's rate focused or not
(AG.55): Bevy's default updates an unfocused window off a 1/60 s timer, and the walk eased off that
timer's uneven ticks judders against the display's even ones, so unfocused waits at most 1/240 s (a
display's vsync outlasts that up to 240 Hz; an occluded window nothing paces stops there) and winit's
occluded drops it to 1/60 s. Cards the level hides rest their turntables (1.6 ms of a 7.8 ms render
frame in the 1280x720 window). Adventure co-op is one shared camera with leashed
players, so parity needs no split screen.

The floor is the Mac until the Windows/HTPC bring-up (Decisions, fourth batch): the M3 Max driving the
TV, on Bevy's Metal backend. What that means now:

- No temporal upscaler. Bevy has TAA but no DLSS, FSR or MetalFX on macOS, so every frame the TV shows is
  either rendered at the TV's output resolution or upscaled with no temporal reconstruction. Enhanced gets
  sized to what the M3 Max holds at that resolution, not to what DLSS would buy (the ~1440p-internal plan
  below is the HTPC's).
- Synchronous pipeline compiles. macOS compiles each render pipeline inside the frame that first needs it,
  so a material or a post effect seen for the first time hitches. Every material and post effect a scene
  needs gets pre-warmed at load, and on the target machine that's a requirement, not polish. Measured at
  AE.14 on the M3 Max: macOS keeps what it compiles in a per-user shader cache, so a pipeline is slow
  only the first time a Mac compiles it (one start's 45 UI pipelines took a 3.39 s frame; the same 45
  took 90-133 ms on every start after), and with the turntables' warm no placement's frame passed
  37.2 ms on a warm cache. A cold cache under load is AE.25's.
- An open macOS rendering-corruption bug to watch
  ([bevy #25595](https://github.com/bevyengine/bevy/issues/25595)).
- Not measured: a frame with CSM, SSAO, TAA and bloom at the TV's resolution on the M3 Max. AE measures it
  (GPU timings from `RenderDiagnosticsPlugin`), and that number is the budget the Enhanced line has to
  fit until the bring-up.

The HTPC, at the bring-up:

- RTX 2080 Ti (Turing, 11 GB) is DLSS-capable, so the plan for the 86" 4K TV is ~1440p internal with DLSS
  up to 4K. Bevy's DLSS integration is Vulkan-only on Windows, so the HTPC runs Bevy's Vulkan backend.
- First-generation RT cores make ray tracing an option at most, never a target. Bevy's RT GI
  (Solari) also only takes `StandardMaterial`, can't render skinned meshes and doesn't light from
  point or spot lights yet, so it doesn't fit the game's material model in any case.
- Not measured: a 4K frame with CSM, SSAO, TAA and bloom on the 2080 Ti, DLSS on Vulkan. The bring-up
  measures it.

Bevy 0.20 has no HDR display output on either machine; the TV's HDR waits on Bevy.

Bevy is 0.20.0, pinned per milestone. Upgrades land at milestone boundaries as their own change, because
every 0.x release breaks API (0.20's switch to WESL broke every custom shader written for 0.19).

## Controllers

Verdict: Guacamole reads the real pad, maps by position and shows the label printed at that position on
the pad in the player's hands.

- chotchki's pads are 8BitDo Ultimate 2s, all one model (AG.5, 2026-10-20: "all my ultimate 2
  controllers are identical"), printed Nintendo-style (B at the bottom, A on the right). The plan
  assumed a second, PC variant printed Xbox-style (A at the bottom, B on the right); none is in the
  house, so an Xbox-lettered pad's prompts are checked by unit test only.
- Mapping is positional, because the original's controls are positional. Bevy already names face buttons
  by position (`GamepadButton::South`, `East`, `West`, `North`), so the game binds positions and only the
  prompt glyphs change per pad. Never the PS3's glyphs.
- The original reads the left stick against the camera (not the world) and each axis through a dead zone
  of 32 of 128 counts, scaled linearly to full past it, so a push up to 14 deg off forward walks straight
  forward (measured through the oracle, AF.9 and AF.12; The oracle, Actors and the stick).
- On the HTPC (the bring-up), Steam Input passthrough is the decision: Steam Input off on the `guacamole`
  shortcut, so Guacamole sees the real device instead of Steam's virtual pad. Telling pads' labels apart
  is probably SDL3-class identification, vendor and product id against a gamepad database (SDL3 picks a
  pad's face labels that way). Bevy's `Gamepad` does carry the vendor and product id its gilrs backend
  reports; whether that's enough to tell the 8BitDo apart from an Xbox-lettered pad on Windows is the
  bring-up's to check. If it isn't, this doc's fallback was a glyph-set choice in settings; what the
  prompts show then is chotchki's call, AG's Open question 5 (a settings choice, one per pad, or a
  position glyph that claims no label).
- On the Mac the pads come from Apple's GameController.framework, not gilrs (AG.53,
  [`game_controller.rs`](../../crates/guacamole/src/game_controller.rs)). AG.5 (2026-10-20, chotchki's one
  8BitDo Ultimate 2, Nintendo letters printed) found its dongle and cable present XInput, which nothing
  on macOS reads, and over Bluetooth it's a Switch Pro that gilrs connects and then reads nothing of,
  while GameController reads every element. So on macOS bevy_gilrs's plugin is left out (one source per
  pad; the crate is still built in, through Bevy's `ui` collection), a `NonSend` system drains each pad's
  input-state queue into Bevy's own gamepad stream every frame (a tap inside one frame still counts),
  faces map by position per product category (the Switch Pro measured: Apple's B at the bottom), and a
  prompt's letter is the one Apple names the element at that position by, which matches the 8BitDo's
  printing position for position. No ids reach Bevy there, so the id table is gilrs's, for Windows.
- What the Home button does in Guacamole is open (Open question 1). For now it does nothing (chotchki,
  2026-10-20). It doesn't keep Home from macOS: guacamole asks for Home's system gesture off, a
  preference Apple says the system needn't respect, and at AG.51 macOS still opened its Games app on
  Home. Keeping it from macOS and a switch-games or exit screen are the backlog's Home menu line.
- Hardware checks ("all non-urgent testing"):
  - On the Mac, with any `guacamole` build: does each variant show up with an identity Guacamole can map
    to the right glyphs, and does Home reach Guacamole? This half moved into AG as its first input box
    (AG.5 in [`ag-walk-one-level`](../../openspec/changes/ag-walk-one-level/tasks.md)), because AG's
    prompt resolver is built on its answer; it gates that resolver and nothing else.
  - On the HTPC at the bring-up, a backlog item that gates no rung, with Steam Input off: the same
    identity question, where the Switch variant is the shakier one (if it presents as a Switch Pro-class
    pad, Windows has no XInput path for it and only a HID-level driver reads it; SDL's HIDAPI is the
    reference). Does Home reach Guacamole, or does Steam keep it for its overlay? Can the per-shortcut
    Steam Input setting be applied automatically, or is it a one-time step by hand?
- AG's input spec carries the prompt rule, since walking a level is the first rung with a pad in hand.

## The TV's UI

Verdict: the TV is Bevy 0.20's own UI stack, `bevy_ui` with `bevy_state`, `bevy_ui_widgets` and
`bevy_input_focus`, behind one input router of ours, and it wears the phone's Skylanders design language
([`design_language.md`](../aesthetic/design_language.md)) at the TV's type scale
([`navigation.md`](../aesthetic/navigation.md) §3.7). No BSN, no `bevy_feathers`, no third-party UI crate.
AP built it ([`ap-tv-ui-on-bevy-widgets`](../../openspec/changes/ap-tv-ui-on-bevy-widgets/design.md), whose
design has the why of each call); a kid never touches the TV, so it's a grown-up's setup screens, the join
code and the portal's cards.

The stack ([`tv.rs`](../../crates/guacamole/src/tv.rs)):
- Screens are a fieldless `TvState` (so another game on the portal is no transition), which
  `follow_screen` sets from the pure `screen_for`'s kind with `set_if_different`; each screen spawns
  `OnEnter` under a `ScreenRoot` carrying `DespawnOnExit`. Inside a screen nothing respawns that didn't change: one
  system per changing line patches it in place (the players line, the join address, the error message,
  Setup's lines, the extraction band), and the portal keeps eight `Cell`s for its life, each respawning
  only its own content when its slot in `PortalCards` differs (`sync_cells`). What redrew writes a
  `Redrawn` message, which arms the layout report and the shots.
- Every choice is a `bevy_ui_widgets` `Button` with `TabIndex(0)`, `AutoFocus` and a `FocusId`
  (`choose-folder` on Setup and NoGiants, `continue` on Found, `close` on AlreadyRunning and ServerError),
  built by `choice_bundle` and acted on by one `Activate` observer, `on_choice`. Import it by name, `use
  bevy::ui_widgets::Button;`: the prelude still exports the deprecated `bevy_ui::Button`, which fails
  clippy's `-D warnings`. A click presses a button only when it lands on it; the error screens alone keep
  Esc and a click anywhere (AA.6's fix for a mouse-only TV PC, `click_or_beat_closes`), and AlreadyRunning
  still closes itself after 8 s. The rules are `guacamole/shell`'s two AP requirements.
- The headless test app (`portal_app`) adds `StatesPlugin`, `InputFocusPlugin` and the widgets'
  `ButtonPlugin`, so the layout, mirror and router tests run the stack the window runs.

What's skipped, and when to look again: BSN at the next Bevy bump, if its syntax held a release;
`ModalDialog`, `Dialog` and `RequestClose` with the Home menu, which also takes the directional moves (ex-AP.7:
`DirectionalNavigationPlugin`'s geometry-based navigation, nothing to move between until a screen has two
choices; the backlog's Home menu line); `Checkbox`, `Slider`, `RadioGroup`, `ListBox` and `Tabs` not while
settings live on the phone; `bevy_feathers` never as a dependency (editor-only by its own charter; its
focus-indicator module is the pattern to read); and third-party UI and input crates (`bevy_flair`,
`bevy_enhanced_input`, `leafwing-input-manager`) because each puts a crate on the Bevy-upgrade path, while
gameplay's action mapping is AG's input spec.

The router ([`input.rs`](../../crates/guacamole/src/input.rs)) is the one place that decides who gets a
press:
- `route_input` runs in `PreUpdate` after Bevy's input systems and reads every `Gamepad` (South, East and
  Mode just pressed, the D-pad, the left stick past 0.5), the keys the widgets don't take (the arrows, Esc,
  NumpadEnter) and one press a frame posted to `/api/_test/tv/press` (a `test-hooks` build only).
- It hands the frame to the top layer alone (`Layer::top`). An intro playing over the portal or the level
  takes any pad button, key or posted press as its skip and nothing under it sees the press; the intro
  overlay holds `InputFocus` meanwhile, so an Enter the widget would see lands on a node with no `Button`.
  While the level shows, its layer reads the pads itself ([`pad.rs`](../../crates/guacamole/src/pad.rs),
  AG.20: the first pad connected walks the hero, Start pauses, a lost pad waits for a press) and the
  screen hears nothing. Otherwise the screen hears `TvInput`s. The level shows once the first figure
  placed that walks has entered it ([`play.rs`](../../crates/guacamole/src/play.rs), AG.21), and the
  hero's fixed step reads the walking pad's stick against the following camera's view. While the portal
  holds the level (AG.29: a portal alert, or no hero in it) the layer keeps the pads from everyone,
  Start included (the original opens its pause menu on Start under the call for a Skylander, AH.11:
  AG.76), and `Time<Virtual>` stops as it does for a pause: no script step runs, and no attack pressed
  before or under the hold reaches the hero's scripts after it (AH.24's attacks; past the hold's first
  frame `HeroActions` lets them go). The hero taken off takes his scripts off the run by the deactivate
  path ([`swap.rs`](../../crates/guacamole/src/swap.rs), AH.105): the original's `Game - Activate/
  Deactivate Minion` with no minion, as `Portal - Exit Object` calls it mid-level (his projectiles, sets,
  hat, camera target and controller), then his file's placements and every clone of its templates off,
  the level's scripts running on as they were; the hero who comes in where he stood joins that run as the
  first did, back with the health his figure's stored data in the portal manager kept.
- The portal's alerts ([`alert.rs`](../../crates/guacamole/src/alert.rs), AG.29, AG.63, AG.73): too many
  Skylanders, too many magic items, a toy Giants can't use and the call for a Skylander once the hero
  comes off, each full screen and opaque, as the original hides the level behind its own (AG.6, AG.64),
  ruled by `play::judge` off the extract's roster. TV UI at 940, over the pause overlays' 900; the
  small join code stands in the corner at 960 whenever the level or an alert covers the portal view's
  header, so another kid can still join; an intro's 1,000 stays on top. AH.26 adds the needs-rest alert
  (a beaten figure on the portal with no character to come in).
- Over the level (AH.26): the HUD ([`hud.rs`](../../crates/guacamole/src/hud.rs)) at 800, bottom left
  where the original's sits, under the pause overlays, a bite's number by the hero at 850; and Restart
  chapter ([`defeat.rs`](../../crates/guacamole/src/defeat.rs)) at 950, between an alert and the corner,
  the first modal: while it shows (`input::ModalOpen`) the router's top layer is `Layer::Modal`, under an
  intro and over the level's, so the pads and keys reach it as `TvInput`s (South presses its focused
  button, a move left or right goes between its check's Yes and No, Back closes the check) and the
  level's layer swallows them.
- The level draws under the TV's UI (AG.50, `level::tv_over_level`): its camera first on the TV's target,
  the TV's after it, which while the level shows clears to no colour, hides its screen and lays its UI
  over the level with a premultiplied write (`level::TV_OVER`). So Start's overlay, the controller
  message and an intro land on the level in `GlobalZIndex` order, and the start's pass, whose own level
  output (drawn only to compile it) sits under the TV the same way, compiles that write before the first
  screen.
- Mapping is positional, as Controllers has it: South activates (`act_on_input` triggers `Activate` on the
  focused button and holds `Pressed` on it while South is down), East is Back (it closes the error
  screens), Mode is Home (nothing until Open question 1 is answered), and the D-pad, the arrows and the
  stick move, a held one repeating per `NavRepeat`: one move on the press, the first repeat 400 ms later,
  then one every 150 ms on schedule at any frame rate. Nothing takes a move yet.
- Enter and Space are never mapped: the widget's own key observer takes them from the focused entity, so
  nothing activates twice. NumpadEnter, which the widget ignores, is ours. The router triggers `Activate`
  itself rather than observing `FocusedInput`, which needs exactly one `PrimaryWindow` (the headless app
  has none), so the pad path is testable headless.
- Focus never strays: `keep_focus` puts it back when it's off the screen's choices (a click on anything
  without `TabIndex` clears it), on the choice with the `FocusId` it last had, else the `AutoFocus` one.
  `InputFocusVisible` goes on at boot and again with every pad or key input, console-style, since a mouse
  press turns it off.

The theme ([`theme.rs`](../../crates/guacamole/src/theme.rs)): `TvTheme` holds §1's palette, §2's text
roles (`Role`: primary warm white, accent gold, muted, all opaque) and §3.7's scale (`Step`: 96, 64, 40, 32,
24, nothing under 24). Every line goes through a `Pen` taking a `Step` and a `Role`, so no call site names
a size or a colour, and a Kaos skin later is another `TvTheme`. `scale_ui` (`UiScale` is the TV camera's
height over 1080) stays the one 10-ft knob: the design screen is 1080 tall whatever the window.

The surfaces ([`surfaces.rs`](../../crates/guacamole/src/surfaces.rs)) are §3's materials in bevy_ui 0.20's
own gradients, borders and shadows, sized as the phone's CSS scaled by each surface's size over the phone's:
the gold bezel (§3.1) round each portrait, the card's gold `BorderGradient` edge on §3.3's framed panel and
§3.2's blue card on the buttons. bevy_ui isn't a browser, and three conversions follow:
- Shadows. bevy_ui reads a `BoxShadow`'s blur as its Gaussian's sigma, where CSS's blur is twice the
  sigma, and its spread as the growth of the node's whole width, where CSS's grows each side
  (`bevy_ui_render`'s `box_shadow.rs` and `box_shadow.wesl`). Every §3 shadow goes through
  `css_shadow(color, offset, blur, spread)` with CSS's numbers, which halves the blur and doubles the
  spread; passed as written they drew twice as soft with outlines half as thick (AP.12, fixed in the
  AP.11-AP.14 review).
- Blending. bevy_ui blends in linear light where a browser blends sRGB values, so a faint colour over the
  dark sky lands brighter than in CSS: 0.12 gold over `--sf-2` at red 94 where a browser gives 35.
  `css_over` returns the colour that, blended in linear light, lands where CSS's blend does (the title
  halo's stops go through it), and the card's top glow is 3% where §3.3 has 8-10%.
- No inset shadow in 0.20, so a ring's dark line is a border (the pip's, a hard radial stop) and its inset
  light and shade are gradient layers over its fill.

Two departures from §3.1, both written there too. A figure's ring wears its element's gradient instead of
gold, the phone's rule since its PLAN 9.7 playtest (`gold_bezel.css`; chotchki, 2026-05-04: "color code the
element instead of just a gold ring"), because the portrait covers the plate and the card's edge is gold,
so a gold ring would leave the element showing nowhere but the caption (AP.12); a figure without one keeps
the gold ring. And the owner pip stays in the card's top-right corner, where §3.1 puts the ownership pip
bottom-right (chotchki, 2026-10-18: "b, top right bottom right will interfere with player 2's ui"): a 60
design px small bezel, 10 px in, round the owner's colour with the initial in its ink.

The sky ([`starfield.rs`](../../crates/guacamole/src/starfield.rs)): §1's three gradients on every screen
root, under stars generated in code (never a disc or wiki image), one in each 240×135 design-px cell in
the phone's mix of sizes and tints, each a node of its own drawing one of two sprites built at startup.
They drift up and to the left, 960 design px across and 1620 up every 140 s (`--dur-sky-drift`). The sky
repeats every 4080 px across and every loop's drift on the diagonal: a loop lands every star on a copy of
itself, so the drift has no seam, and no screen up to 32:9 shows a star twice (AP.11's first sky, a
960×540 tile, showed 2×2 on a 16:9 screen; fixed the same day). Each star is drawn at its one copy in a
window wider and taller than any such screen, so a star leaving one edge comes back in at the other off
the screen.

Titles go through a shader ([`title.rs`](../../crates/guacamole/src/title.rs),
[`title.wesl`](../../crates/guacamole/src/title.wesl)). The seven screen titles and the portal's game name,
in caps (§2: Titan One is for caps), wear §2's display treatment, built by a WESL `UiMaterial`
(`TitleMaterial`) from the glyphs' alpha: the gold glow, the blurred black drop, the `--gi` and `--gs` hard
shadows, the `--gi` stroke and the `--gb` → `--g` fill.
- A title is a wrapper holding its `Text` hidden as the layout box, so a screen lays out as it would with
  a plain line, headless included, and the surface laid over it, grown by the treatment's margin (40
  design px at 96, 28 at 64). Behind the seven screen titles sits §2's ray halo, the TV launcher mock's at
  its gold and size, faded to its own edge; the game name over the cards has none.
- The string renders once, white, into an image the surface's size, by a camera of its own (order -1,
  cleared to `Color::NONE`, a UI root on it under `UiTargetCamera`), which goes inactive the frame after
  its glyphs land and keeps its image (`draw_titles`). A title renders again only when its string, its
  size, the TV camera's scale factor or `UiScale` changes, and its camera and ink go with its surface.
- The fragment ships inside the binary (`embedded_asset!`, `embedded://guacamole/title.wesl`), so a
  release build needs no assets folder.
- Every title camera is a second `Camera2d`, so the TV's own carries `TvCamera` (and `IsDefaultUiCamera`)
  and whatever reads it (`scale_ui`, the layout report, the mirror, the shots) finds it by that; a
  `With<Camera2d>` query's `.single()` would fail silently.

AP.8's spike checked what the design couldn't read off the 0.20 sources, and its record is the pipeline's
rulebook:
- An inactive camera keeps its image: read back off the GPU the frame it drew, the next and 60 later,
  byte-identical. A target drawn at order -1 is sampled the same frame (20 of 20 frames read their own
  colour; drawn at order 1, 0 of 20). The `Color::NONE` clear reaches the sampler as alpha 0.
- The Retina rule: a title camera's `ImageRenderTarget::scale_factor` is the TV camera's
  `target_scaling_factor()`, not a bare handle's 1.0, or every title draws at half size on the Mac's
  display; `UiScale` reaches a title's UI as it does the TV's. Bevy keys an image target by handle AND
  scale factor, so a `Screenshot` of an image a camera draws at 2 has to name that scale factor or it
  comes back empty.
- CSS's blend: composited in linear light, the glow came out about three times too bright and grey-tan,
  so the fragment composites in sRGB and hands over the colour and alpha that, blended in linear light
  over the sky's `--sf-2`, land where a browser's blend does. The stroke is centred on the outline as
  `-webkit-text-stroke` is, and the hard shadows are the glyphs' own, not the stroked glyphs'. Measured
  against Chrome drawing the same stack in CSS: within 1-2 levels at every distance, at 1080p and 4K. The
  one deliberate difference is the `--gb` → `--g` fill where §2 has flat `--gb`.
- Headless: the test app has no render app, so `Titles` registers only the asset type
  (`init_asset::<TitleMaterial>()`) and the running TV's `TitleShader` adds
  `UiMaterialPlugin::<TitleMaterial>`; the plugin in the headless app panics for want of the `Shader`
  asset type. The headless tests run the whole pipeline but the GPU.
- The cost on the M3 Max, GPU waited on: two titles 0.25 ms over none at 1080p and 1.1 ms at 4K with their
  cameras inactive, 0.4 ms more always active, nearly all of it the fragment's ~140 taps a pixel. If that
  ever matters, the finished treatment renders once into a second target and gets sampled.

Motion ([`motion.rs`](../../crates/guacamole/src/motion.rs), [`look.rs`](../../crates/guacamole/src/look.rs),
[`card_motion.rs`](../../crates/guacamole/src/card_motion.rs)) is §5's curves through `bevy_curve`
(`CubicSegment::new_bezier_easing`) on our own `Tween`s, and moves inner nodes only: `UiTransform`
composes into the `UiGlobalTransform` the mirror, the layout report and the tests read, so a marked node
never moves.
- A focused choice's face (`ChoiceFace`, the node inside its `Button`) takes §3.2's hover gradient, scale
  1.05 and §3.1's picking glow on `--ease-spring` over 200 ms; `Pressed` dips it to 0.96 on `--ease-tap`
  over 120 ms. A mouse press hides the look until the next pad or key input.
- A card is a face (`CardFace`) laid absolutely over the `CardSlot` box: the box wears nothing and keeps
  the rect everyone measures, the face wears the panel, its edge and its clip, and moves. It rises (§5.1:
  from 24 design px below at 0.97 to rest over 500 ms of `--ease-spring`, 80 ms after the card before it
  on the portal's entrance; a placement rises alone, at once). The rise drops §5.1's fade: bevy_ui 0.20 has
  no opacity for a subtree, so a fade means easing every colour on the card; a card waiting for its turn
  is hidden instead, as the CSS's from-frame hides it.
- A placement flashes white to gold over its bezel (§5.4, 600 ms, 0 to 2×), clipped by the face so it
  never covers a neighbour; the phone's ring brightness spike needs a filter bevy_ui doesn't have. A
  loaded bezel floats ±2 design px over 4.5 s (§5.3) on the bezel (`Floats`), not the whole card, as the
  phone's does, each slot out of step with its neighbours, and waits for its card's rise and impact before
  easing in (§5.6, one focal animation at a time).

`ReducedMotion` ([`motion.rs`](../../crates/guacamole/src/motion.rs)) is on whenever `GUAC_SHOT_DIR` is
set: the drift and the float stop, and every entrance and focus look lands at its end the frame it's
aimed, stricter than §5.7 (which keeps entrances at 200 ms linear) because a shot has to come out the same
twice. It's a switch for dev shots, not a user setting, and a release build has no shots and never
reduces. Two walks of the same screens match byte for byte everywhere but inside the join QR, whose noise
ring is random every boot (a backlog line).

The cards' turntables ([`turntable.rs`](../../crates/guacamole/src/turntable.rs),
[`character/turntable.rs`](../../crates/guacamole/src/character/turntable.rs); AE.13, the AE change's
design decision 14) draw a placed character's own model in its bezel's plate, where the portrait was:
- One scene per occupied slot, outside the UI tree, on render layers of its own (16 + 2·slot for the
  model, the next for its glow masks), drawn by the remaster's camera at order -1 (its glow camera at -2)
  into an image the slot keeps. Scenes are reconciled from `PortalCards` by (slot, placement), so a UI
  rebuild never respawns one; `show_turntables` points the plate's `ImageNode` at the image once the
  model is up, in place, so the card neither respawns nor rises again.
- The extraction hands the TV a `Shelf` (the extract's folder, each character figure's load file, what
  the model stage reported, the sprite rig) once the models are in: guac-extract's `ModelsReady`, ahead
  of the intros, or a current extract at start or on the pick. A model reads on a task, off the frame.
- The warm ([`warm.rs`](../../crates/guacamole/src/warm.rs); AE.14, decision 15): whenever a shelf lands,
  every model on it is read on a task for the pipelines it draws (a material's key on its mesh's vertex
  layout, the glow pass's alongside; the roster's 67 models draw 33), and a hidden turntable on the
  render layers past the eight slots' draws them one a frame, the render world confirming each one
  compiled. A card whose model is read waits on its portrait until every pipeline it draws is compiled,
  the warm taking those first, so no model comes up on a pipeline macOS would compile in that frame.
  `/api/_test/tv` reports the warm (`warm`: state, keys, compiled, failed, took) and
  `/api/_test/tv/frames` hands out the TV's frame times, each with the pipelines compiled in it.
- The portrait shows while the model loads (or the extract is still making it) and stays for good when
  there's no model to show: a figure with no character model on the disc, one the model stage reported,
  one that won't read. Each is logged by figure and why; `/api/_test/tv` mirrors every card's `state`
  (`model`, `portrait`, `loading`), its `reason` and its plate's rect.
- Framing: the model turns about a vertical axis through the middle of what its idle loop reaches across
  the ground, and the cylinder that loop sweeps about it (24 poses, skinned on the CPU) is fitted inside the
  plate's circle with 6% clear, at a 12° downward pitch and a 30° field of view, so nothing leaves the card
  in a turn. About its own origin a long tail or a weapon held to one side swept a cylinder far wider than
  the body (AE.35: Spyro's three at 0.29 of the circle, ten of the 67 models under two fifths); about its
  middle none is, the least Bash's 0.40, Dark Spyro's 0.46. One turn every 12 s; under `ReducedMotion` the idle's first pose at
  `GUAC_SHOT_YAW`.
- The image is the largest plate's size in pixels (128 at 1080p, 256 at 4K, 86 at 720p, where the
  plates lay out 85 or 86 by where they sit), so no card draws it scaled up, and clears to the darker
  stop of the figure's element, opaque, so blended and additive parts and the glow's halo land on what
  the card shows. The light is the disc's sprite rig fixed to the camera, fog on past everything.

What only the TV at couch distance can judge (the titles and the 24 px floor at 10 ft, the focus glow,
the drift) is on the backlog's TV pass line.

## The original's interface

Verdict (AT, decision sixth batch: "ui, run the originals"): the HUD, the menus, dialogue and hints come
from the original's interface scripts running on the VM, their sprites kept by a pure model and drawn
through Bevy's UI; the TV's own screens (setup, the portal's alerts, the cards) stay The TV's UI's.
[`at-original-interface`](../../openspec/changes/at-original-interface/design.md) owns the plan; what
each member does is [`guac-interface`](../../crates/guac-interface/src/lib.rs)'s crate docs, read off the
EBOOT by aj-vm's method and written there before the code.

- **The model** (`guac-interface`, pure, AT.4-AT.7, AT.25-AT.29): sprites made from the disc's
  templates, their tree, every one of the 64 interface members' get, set and reset, the strings and the
  bitmap font's measure, the layout and a draw list. A unit is 1.5 frame pixels from (64, 36), the
  mapping AT.3 measured on AC.13's captures, which falls out of the tree once the scripts build it.
- **The members' keeper** (AT.9): `guac-script`'s registry has a keeper beside the host's, the cells and
  the VM's, `members::INTERFACE` (the 64, typed as aj-vm's live table types them, 31 of them cells or
  host members before) and the viewport's `title safe zone`. A run registers them only when its world
  holds a model; without one they stay the cells they were. guacamole's host hands them to
  `guac_interface::Keeper`, which answers a sprite's members on the sprite its receiver names, a sprite's
  scale and turns and an initial matrix's turns as objects of its own, and never stops a script: a
  member asked of what holds no sprite, or one it doesn't answer on its own objects, reads as a path
  through nothing and is counted, so a run's test names any. A clone of a sprite template is an
  instance, not an actor; a remove takes it off. The string converter's `value set` and the text colour
  converter's `color set` are set references the VM keeps (the script's own set, read back as written)
  with a copy the model keeps, so element references still work and a `text` write still hands back
  the text's characters (`Kind::SetRef`, `Host::set_elements` and `Host::set_ref`).
- **What the run holds**: the level's load reads the model off the extract's `interface` part and the
  level's `sprites` part ([`interface_host.rs`](../../crates/guacamole/src/interface_host.rs)), every
  template under its object in its archive's `level.bld`, its `_ID` and activity state read where the
  link parses the file; each install starts its run from a copy. The model holds the gameplay viewport's
  container (`RT Viewport 0`, the frame's size), which `viewportinfo.container sprite` names, and its
  title-safe info at 64, 64, 36 and 36 frame pixels (a hypothesis until AT.10 reads them live: only their
  sums are fitted, 128 across and 72 down making `_UI_Container` 768 by 432 as the June savestate holds
  it; it stands centred, so how the sums split moves nothing). A template its file holds
  active or unmanaged is awake from the load (16 on the dump, every one in the June savestate's live
  list); `Init_Setup.ai`'s `UI - Init UI Containers` builds the root tree over them. On a first run
  chapter 1 is handed over before the interface part reads (AT.26), so that session's run keeps the
  cells; AT.40 takes the part to the next install.
- **Measured** (headless, `giants_hud`, `giants_route`, `giants_chompy`, 2026-11-01): Eruptor's join
  builds the HUD strict, 60 instances, its main box 237 by 96 bottom-left on bottom-left 20 up at frame
  (64, 510); AH.8's route and the first fight run strict on the model; a bite's numbers come and go.
  The draw list isn't yet where AC.13 draws: 0 of its 51 HUD quads within 1 px (AT.39).
- **Drawing** waits on AT.12: one retained `bevy_ui` node per drawn sprite, glyphs cut from the fonts'
  atlases, a `UiMaterial` for the blends `ImageNode` lacks. The render side's order is AT.33's: the
  original sorts its sprite list on a join by visual type then a word of the kind's, an order AC.13's
  frame contradicts, so the model keeps drawing by computed priority until a reading settles it.

### The card game's screen (AS.367)

Verdict (AS.367's first rung, 2026-11-16, the as-cards-board lane): the board and its stones are the
scripts' own 3D clones, drawn where the scripts put them by the clone draw a level's spawns already get;
the hand select, the score header and the quit confirm are the original's menus and interface sprites,
which no path of the TV draws yet, so each gets a Bevy piece of ours in the disc's images over the VM's
state (the completion screen's way), named on the ledger when it's built. The table it rests on is the
lane's (`~/workspace/guacamole-research/as-cards-board/notes/table.md`), read off a game played on the TV.

- **What the scripts place** (a lane build, hub stage 2, Dreadbeard): every board piece is a clone of a
  card stream's or stone's template with a model: `cardGrid3x3`, the backdrop
  (`cardgame_board_back`), each stone (`CardPart_CardStock` on `skyStone`) with its pips
  (`cardStrengthx1`-`4`) and its face (`cardPic_*` off the stone's deck), the creature a played stone
  presents (its asset's template). The TV reads an archive's models off the extract's `card game art`
  part when its stream or stone joins the run (`Level::ask_card`, read as a placed walker's models are),
  so a level's load reads none and a run with no game played draws as before.
- **What no path draws**: the hand select is the menu system's page over the hand select stream's 112
  images (AT.16 isn't built, and `interface_host::DRAWN_SPRITES` holds one template); the score header
  is the board record's `ScoreBox` sprites; the quit is the card game's pause menu, whose yes runs the
  controller's `Quit - Yes`. Each gets its Bevy piece in those images, calling the scripts' own actions
  (the Play button's, `Quit - Yes`), until the interface path reaches them.
- **Not read yet**: the turn's prompts and tutorial lines, the wrong-element confirm (no element square on
  hub stage 2's board).
- **The board's camera** (AS.552, the as-cards-view lane, 2026-11-17): not the second layer, which the
  manager touches only on the Wii U (its pad's picture), but the gameplay viewport itself, which the
  manager places and tilts every step from its packed camera values while the board holds the hero's slot.
  The TV draws that view then (AH.227's hold, for a hero with no minion, doesn't apply while a played
  game's board holds the slot, nor after it until the hero is given back: the pirate's loot, win, loss and
  quit scenes aim the same viewport, and held there the board's last view drew the void under the level for
  5-11 s, AS.876); it frames the board as the scripts mean once a packed value's halves read
  as the disc holds them (AS.560). The faces hang on the stones' attach nodes, which the art part writes
  (AS.554), and the hero comes back after a game through the TV's own swap (AS.553).
- **A kid's first game** (the as-cards-play lane, 2026-11-19): the pirate's script asks the save's
  collection only when the current adventure is 205's, so Fangs' first game on a fresh save is the
  tutorial and its win collects the starter stones, and Dreadbeard's games never are. The TV's story
  session names the level's adventure (`story_save::start_run`), so that holds on the TV as built; the
  205 card suite starts the session the same way for its first-game test (`fangs_games_with`).
- **His hand on his turn** (AS.584): by the board's script as read, the opponent's stones rest 20 ft up
  past the far side, in none of its four framings; what his turn shows is the stone he plays, slid to
  10 ft before the camera. Whether the original shows more waits on one of its frames (AS.662).
- **Built, ours** (AS.555-AS.557, the as-cards-pad lane, 2026-11-20): the hand select, the score header
  and the quit confirm are Bevy pieces over the VM's state in the disc's images (`card_screens.rs`, ledger
  `card-hand-select`, `card-score`, `card-quit`), as this section's verdict has it; each runs the scripts'
  own actions (Play, the build-hand page's Begin, the back-out, `Quit - Yes`). What a move to the
  interface path (AS.559) would replace: their layout, the focus look and the confirm's line, all ours.
- **After a win** (AS.368): the pirate's loot holds on its reports, which wait on the controller's accept
  button; the host serves only `action 1`-`4`, so the TV passes them on the player's own accept
  (`card-loot-accept`) and his script goes on to his win scene, `CardTheatricsDone` and his next talk.
  The reports themselves aren't drawn.
- **A departure, not settled** (the as-cards-board review, 2026-11-17): the interface records hold no
  layout. Every template in the board's and the hand select's records sits at (0, 0), only an image, its
  size, scale and colour (the board's: `ScoreBox_Cap`/`_Tile` and their strokes, 16 and 1 by 44 px, the
  two pause images, 159 px; the hand select's 112, `Card_Sprite_NNN` at 128 px; no text keys in either). So
  the layout a kid saw is wherever the scripts put the sprites in the interface model, which those two
  records join as linked units (on the TV the board's and the hand select's do, from the level's load; the
  disc tests' model leaves every card unit out and neither reads the art part's records, AS.561), and AS.99's path already draws a listed template's clones where the model
  lays them out (`interface_host::DRAWN_SPRITES`), where a Bevy piece places them by our own. The lane's evidence
  that nothing draws, `sprites.shown` empty, lists only what `DRAWN_SPRITES` draws, so it doesn't say
  whether the manager's scripts place the score header's sprites in the model. If they do, listing them
  is nearer the original than a piece of ours. That's chotchki's call (AS.559), after that read.

## Figures

Verdict: a figure is an identity, toy type + variant, out of the disc's own roster, and its progress
lives in Guacamole's store per profile. Guacamole never reads a `.sky`.

- Identity: the phone picks a figure by id, and the server's figure ids already are the tag identity
  (`<toy type>-<variant>`; `ToyTypeId` and `TagVariant` in
  [`crates/core/src/figure.rs`](../../crates/core/src/figure.rs)). In Giants
  the toy type names the character archive directly (Giants in detail).
- Catalogue: the disc roster, all of it, with no per-kid filter. Names, elements and portraits come from
  the disc (where each lives in Giants' data is for AC and AE to find), and the roster lands with the
  first decoded models in AE. It doubles as the compatibility list: Giants offers what Giants has
  characters for, which replaces today's origin-game-and-later heuristic (`crates/core/src/compat.rs:48`).
- AA's catalogue was interim (AA.4's `native_catalogue.rs`, deleted at AE.4 when the disc roster replaced
  it; the shared list is [`crates/guac-server/src/figures.rs`](../../crates/guac-server/src/figures.rs)): the
  wiki data already in the repo ([`data/figures.json`](../../data/figures.json), keyed by the same toy
  type + variant, plus `data/images/` portraits, under `DATA_ROOT`), cut to what Giants plays and checked
  row by row at boot, the same list for every profile, no `.sky` and no firmware pack. Checked because the
  data is patchy and partly mis-keyed (the rekey from wiki pages to tag ids put some pages on the wrong
  rows) and wrong is worse than missing: a TV that calls Spyro "Cynder" is the failure, a missing repose
  isn't. The rules:
  - a row is in when its `firstrelease` is Spyro's Adventure or Giants;
  - a base row needs a name, and a variant row's name must contain its own toy type's base name, which
    drops the mis-keyed rows (a "Cynder" on Spyro's toy type) and keeps real variants ("Legendary
    Ignitor", "Polar Whirlwind");
  - one name keeps one toy type (Wrecking Ball's row also sits on three SWAP Force toy types, really
    Stink Bomb, Rattle Shake and Wash Buckler, and only 0x17 keeps it), and a variant whose base lost its
    name goes too;
  - game and element (read case-insensitively) come from the row; category comes from the base row's
    `alignment`, which a variant takes too (Gnarly Tree Rex's own row says "Skylander" for a Giant), a
    variant's group is its base's name and its tag is the rest of its own name ("Legendary"); the
    portrait is `data/images/<id>/thumb.png` when it exists;
  - a hand-written supplement fills the four base characters the data lacks or mislabels: 0x06 Dino-Rang
    (Earth), 0x0D Wham-Shell (Water), 0x15 Drill Sergeant (Tech) and 0x64 Jet-Vac (Air), with no portrait
    (their `thumb.png` files show a screenshot, a crab and a building). chotchki's check of the four is
    AA.14.

  On the committed 489 rows: base 262 → 61 kept (197 later games, 1 nameless and 3 duplicate names
  dropped), variant 227 → 12 kept (199 later games and 16 failing the name rule dropped), plus the 4 = 77
  figures, every one on RPCS3's figure list after `& 0x0BFF`. The disc roster research
  (`~/workspace/guacamole-research/ae-roster/FINDINGS.md`, outside the repo) found 123 figures on the
  Giants disc, all 77 among them, but only 60 agree exactly: 12 variant ids differ from the disc's
  (Granite Crusher is 0x0202 here, 0x0402 on the disc), 5 items have no element where the disc's macro
  default says 0 (keep None, the research says) and 46 disc rows aren't here at all (Series 2, LightCore,
  locations, a few items). It confirmed AA.14's four supplement rows. The disc roster replacing this
  catalogue (below) closes the id and coverage gaps. chotchki's calls (2026-10-18): ids take the disc's
  bits ("agreed"), and Series 2 and LightCore are figures of their own ("separate figures"). AE carries
  both ([`ae-animated-turntable`](../../openspec/changes/ae-animated-turntable/design.md), decisions 2-4).

  `guacamole` stops reading it once the disc roster lands, and the files themselves
  (`data/images/`, `data/figures.json`, `data/figures.manual.json`, `data/rekey-log.json`,
  `data/vehicle_terrain.json`, `data/games/*.png`, `tools/wiki-scrape`) go at G1 with the product code
  that still reads them.
- The roster's groundwork (AB.6, AB.15): IR v1's character table (The extractor) is the first cut of the
  disc's own roster, the toy types Giants has characters for, read off its own archives: 48 with an archive
  of their number (0-27, 29-32, 100-115), plus the five variants that share a base's intro (Giants in
  detail). Cross-checked against the interim catalogue, no toy type has an archive the catalogue lacks,
  so nothing joined AA's supplement, and the disc's voice-over names (`dino_rang`, `wham_shell`,
  `drill_sergeant`, `jet_vac`) back AA.14's four supplement rows. 17 catalogue toy types have no archive
  of their number: the magic items 201 Hidden Treasure, 202 Healing Elixir, 205 Sky-Iron Shield, 206
  Winged Boots and 207 Sparx the Dragonfly, the sidekicks 505 Terrabite, 514 Gill Runt, 519 Trigger
  Snappy, 526 Whisper Elf, 540 Barkley, 541 Thumpling and 542 Mini-Jini (those twelve stay cards with no
  intro), and the five variants. AB didn't change what the phone lists, and what each archive suffix
  means as a variant is AE's.
- Portraits, a recommendation: the game's own UI portrait textures if Giants ships them (`igImage2`, which
  AC decodes anyway, and it's the original art), rendered from the extracted model as the fallback.
  Either way the Giants disc only covers the figures Giants plays; Swap Force through Imaginators figures
  arrive with their own discs.
- Instances: one per profile per figure, keyed by profile + figure identity and shared across games, the
  way today's working copies are (`working/<profile_id>/<figure_id>.sky`, minus the file). The profile is
  one of `guacamole`'s own (Persistence and setup), so nothing is keyed to the controller's profile ids. A
  figure a profile has never placed starts fresh on its first placement. The store's columns grow with
  the rungs: XP and gold at AH, upgrades and path at AK, the rest (hats, nicknames, hero points ...) when a
  rung needs them.
- Phone editing: the editor the phone already has (level and gold, plus reset to fresh) is buggy today
  because `crates/server/src/sky_edit.rs` has to decrypt, edit and re-encrypt a `.sky`. Under Guacamole it
  edits rows in the store instead, from AH, and reset to fresh deletes the instance. `sky_edit` and
  `sky_stats` stay product-only in `crates/server` (the server split) and leave with it at G1.
- Ownership: the "profile that placed it" rule stays, so two phones keep working and co-op progress lands
  on the right kid (Deliberate departures).
- No scanned figures. The ACR122 reader leaves the product first, in AD (a product change that lands
  before AA), and `GameOfOrigin::Unknown`, which only scans produced, goes with it (Decisions, fourth
  batch).
- The card shows identity only (name, element, portrait), and stays that way past AH: since AG the level
  takes the TV at the first placement, so the portal view shows mostly during a first run's extraction,
  and a kid sees the hero's level and gold on the TV's HUD and every figure's on the phone (AH design
  decision 10).

## Milestone ladder

Every rung ends in something the kids can see except AC (the decode gate) and AF (the oracle foundation),
which the rungs after them stand on. A rung starts when the ones it stands on have landed; there are no
dates. The ids the ladder names are reserved (`openspec/config.yaml`; Decisions, fifth batch), so a
change off the ladder takes the next id past the highest used or reserved, as AP did. Before that rule
the ACR122 removal (`ad-remove-acr122`) took AD, so every rung after AC moved up a letter. The milestone
names (M0-M9, G1, G2) are the stable handles. Every rung is built and checked on the Mac driving the TV
(Decisions, fourth batch); the Windows/HTPC bring-up isn't a rung, it sits beside the ladder in
`openspec/backlog.md`, gates no rung and starts on chotchki's call.

| Rung | Where | What the kids see | What it proves |
|---|---|---|---|
| AA | `aa-guacamole-shell` | place a figure on the phone, the TV shows its card (name, element, portrait), in `guacamole` | the embedded server, the native driver over a channel, Guacamole's one-question setup, its own database and profiles, the interim catalogue with no `.sky` and no firmware pack, one binary at a time, all on the Mac driving the TV (the MSI carrying both binaries is the bring-up's) |
| AB, M0 | `ab-giants-extract-and-intros` (archived 2026-10-18) | place a figure, its original intro video plays | `guac-extract` skeleton (identity, IGA, manifest, census, Bink 1 transcode to H.264 + MP3); Bevy video through openh264, AB.7's spike pick. The 48 intros are named by character, not toy type; the voice-over name in each character archive bridges all 48. A figure without one keeps its AA card |
| AC | `ac-giants-decode-gate`, in parallel with AA and AB | nothing yet (a dev viewer) | IGZ v6, `igImage2`, Edge and a Havok 2011.2 skeleton plus one clip, matched against an RSX capture. PASSED 2026-10-18 on everything the oracle drew of Eruptor, all four layers, so Giants stays first; AC.24 and AC.25 (L8 against a bound unit, two upgrade branch images; AC.21 matched the other 14) hold the gate open, each one attended session away (Why Giants first) |
| AE, M1 | `ae-animated-turntable` | their figure as an animated, textured turntable on the TV | the first 3D, in the one remaster look; the Mac's renderer floor measured; the disc roster replaces the interim catalogue |
| AF | `af-oracle-foundation` (archived 2026-10-19) | nothing | the oracle foundation: an unattended oracle on the product's pin (pause at a flip, capture, screenshot, save, two frame-locked pads, guest memory through PINE), its drift measured (exact only for what doesn't integrate host time; a walk agrees for 60 flips) and tolerance metrics calibrated on it. Lands before any gameplay comparison |
| AG, M2 | `ag-walk-one-level` | walk the opening of chapter 1 (no scripts run yet, so the breakable door and rubble wall close it off) | level scene, collision, character controller, camera; the input spec, with prompts that match the physical pad (feel against the oracle, AG.31, parked 2026-10-25 with the oracle-exact refinements: `openspec/backlog.md`) |
| AH, M3 | [`ah-first-fight`](../../openspec/changes/ah-first-fight/proposal.md) | first fight: chapter 1's four Chompies in the pit below the walkway, reached the original's way after smashing the clearing for its gold; XP and gold earned and kept on the kid's profile | combat from the original scripts on the tfbScript VM's core, pulled forward from AJ by chotchki's rule for stand-ins (`f772507`: a stand-in that would rewrite a script body sends it to the VM); the per-profile figure-progression store, with the phone's figure editor on it; the oracle's event, totals and distribution floors calibrated (the fight judged against them, AH.30, parked 2026-10-25 with the oracle-exact refinements: `openspec/backlog.md`) |
| AJ, M5 | backlog | the level comes alive | the rest of the level's scripts on AH's VM core, and the built-ins and members they reach |
| AK, M6 | backlog | upgrades and the upgrade screen | upgrades and path kept in the store, movesets from script data |
| AL, M7 | backlog | co-op, two pads and two figures in the adventure | the second player on the host's story, the shared camera, each kid's figure progress on their own profile |
| AM, M8 | backlog | chapter one | a run of levels with story and cutscenes; profile-owned story saves (the host's, no slot picker); achievements, by the co-op rules |
| AI, M4 | backlog, after AM since 2026-10-31 (Decisions, sixth batch) | first couch battle: one Giants PvP arena, two pads, two phones | a second pad and a second profile's figure in play; the PvP rules as the oracle shows them |
| AN, M9 = G1 | backlog | the whole game | `guacamole` becomes the only thing this repo builds and ships; the launcher surface lives in Bevy; the installed controller keeps the other five games |
| AO, G2 | backlog | parity | the oracle retires |

AP ([`openspec/changes/ap-tv-ui-on-bevy-widgets/`](../../openspec/changes/ap-tv-ui-on-bevy-widgets/proposal.md))
sits beside the ladder too: the TV's own screens on Bevy's UI stack (retained screens, one input router,
`bevy_ui_widgets` buttons a pad works, titles through a shader) in the Skylanders look. It starts once AB
has merged, and the TV's later screens of its own (the Home menu) build on it. It took the first
letter past the ladder's ids instead of the next free one, so the rungs kept theirs (its proposal says
why).

AR ([`openspec/changes/ar-audio-core/`](../../openspec/changes/ar-audio-core/proposal.md)) sits beside
the ladder as well: the original's sounds read off the disc, extracted and looked up (FSB5, the sound
layouts, the music, the `sounds` part, `guac-sound`), then played on the TV by its wiring boxes (Bevy
audio, the `soundinfo` members, music by level, scenes timed on their voices). AJ's living level and AM's
cutscenes stand on it; it promoted the backlog's "Combat sound" line.

AT ([`openspec/changes/at-original-interface/`](../../openspec/changes/at-original-interface/proposal.md))
sits beside the ladder as well, one of the sixth batch's foundations (Decisions): the original's interface
from its own scripts on the VM, their sprites and text drawn through Bevy's UI with the disc's own art and
fonts, in place of screens rebuilt one by one. A pure crate, `guac-interface`, holds the sprites the scripts
clone, their tree, every interface member's semantics (read off its handler in the EBOOT, checked against
the oracle), the bitmap fonts' text measure and a draw list; guacamole's adapter draws that list under the
TV's own screens. The HUD goes first, since the join already builds it into value cells today, and it
deletes the stand-in HUD and its banners; dialogue and hints, the pause menu and AK's upgrade screen follow
as the VM's whole placements, its script pause and archive loading, AR's voices and AK land (its design,
decision 8). AP keeps the TV's own screens.

AS ([`openspec/changes/as-every-level/`](../../openspec/changes/as-every-level/proposal.md)) sits beside
it too: every level on the disc through the extractor on demand, chapter 1 alone on a first run, the
cinematics converted when asked for, and the measured list of what every level's scripts need from the
VM (The extractor, Levels and cinematics on demand). It delivers no milestone itself; AI, AJ, AM and AN
start from it, and its wiring boxes put a chosen level on the TV.

AU ([`openspec/changes/au-minimally-playable/`](../../openspec/changes/au-minimally-playable/proposal.md))
sits beside the ladder as a target, not a rung: Giants minimally playable (Decisions, seventh batch), a
fresh profile with any figure fighting, chapter 1 into level 214 and on to the hub, picking up next time
where the save goes. It ranks boxes where they live, AH.29's sweep and AS's save system, level end, hub and
level 214 staying in their changes, and adds boxes only where a part has none: every figure attacking, the
store and the resume, the level-end screen, the hub's way on and the playthrough. So it reaches across AJ,
AM and AS's wiring and delivers no rung whole. Out: co-op (AL), upgrades (AK), couch battles (AI),
achievements, chapters past the first the hub offers beyond reaching them, and Windows. It exits on AU.7,
chotchki's playthrough on a release build, the first build he can hand the kids as a game.

## Risks

Ranked by how much each could move the plan, each with the experiment that answers it.

| Risk | Why it matters | Experiment | Where |
|---|---|---|---|
| IGZ v6 field layouts aren't in the files | no public Giants metaobject dump (ig-workshop's Giants data has enums and fields only; AlchemyMetadataDumper doesn't list Giants PS3 and is a PRX built with Sony's SDK) | RETIRED 2026-10-18: the EBOOT registers every type from static tables, read out of the decrypted ELF with no memory dump (AC.4: 989 types, 0 misses over 1,346,793 reference fixups), and the live registry in the June savestate agrees (AC.14: 980 types live, 272 of 272 gate field reads) (Giants in detail) | done, AC |
| Edge geometry on v6 | every mesh is Edge-compressed for SPU | RETIRED 2026-10-18: 2,321 of 2,321 character segments decode (AC.7), and Eruptor's 3 match his 42 captured draws (AC.16): indexes ordered subsets under the SPU's culling, UV0 byte-identical, posed positions through the skeleton within 3.4e-7 of the diagonal against 1e-4, 16,691 of 16,708 CMP words exact and the rest 1 LSB (Giants in detail) | done, AC |
| Havok 2011.2 animation | likely compressed clips; skeletons feed everything after M1 | RETIRED 2026-10-18: one compression on the whole disc, 3,920 of 3,920 clips (AC.8), and Eruptor's skeleton and idle match the captures (AC.17): the implied skeleton within 2.48e-6 rad on Alchemy's bind against 1e-4, the idle solved at three times within 3.4e-7 of the diagonal against 1e-3. How ADDITIVE clips layer and crossfades blend stays open past the gate (Giants in detail) | done, AC |
| RPCS3 run-to-run divergence | decides whether the oracle can be a test at all, and how loose the tolerances get | MEASURED 2026-10-19 (AF.11, AF.12): exact only for what doesn't integrate host time (a still hero and camera to F0 + 7,200, the game's frame count, the state at F0); a walk agrees to 2 cm for 60 flips, then splits at the level's branches; the RNG parts within 60 flips; pausing to observe moves the run. Tolerances calibrated on it pass their own leave-one-out and catch a push moved 2 flips (The oracle) | done, AF (the HTPC's runs: the Windows/HTPC bring-up) |
| A tagged MSI reinstalls the product from current source | the kids' other five games run on it. (Guacamole tables in its `db.sqlite` were the old risk here; `guacamole`'s own database resolves that one by design.) | AA's split lands as moves only and passes the product's e2e suite on the Mac at its pre-AA count before any native code; the bring-up runs the HTPC live smoke and checks the installed product from the MSI | AA, then the Windows/HTPC bring-up and every tagged release |
| How much of Giants is script data | sizes the VM vs the native built-ins | RETIRED 2026-10-18: the whole-disc census (Giants in detail, tfbScript) confirmed the Wii offsets on PS3 and sized the built-ins as 414 engine members in 66 namespaces; `OpFlowBuiltInBehavior` was the wrong yardstick | done, before AJ |
| Bevy video playback | M0 depends on it, Bevy has no video player | RETIRED 2026-10-18: AB.7's spike picked openh264 (2.0-2.4 ms a frame against 33.4, an upload under 1 ms on average, A/V drift under 0.06 of a frame), AB.10 plays intros full screen against the audio clock and AB.20 heard Eruptor's through the Mac's speakers (The extractor). The later games' Bink 2, which no ffmpeg decodes, MEASURED 2026-12-11: AW's own decoder, `guac-bink`, decodes all 495 movies on the six discs, Bink 1 byte for byte with FFmpeg and Bink 2 pixel for pixel with RAD wherever RAD judged, at 1.06 to 1.85 ms a frame mean on one thread under `--profile disc` on the Mac (AW.20's table, 2026-12-12: `fmv02` at 1024 by 608 1.057 to `fmv11` at 1280 by 704 1.848; under 2 under `release`, under 3 in dev; guac-bink and the bink verbs). Still unmeasured: decode on the HTPC CPU, now `guac-bink`'s (the bring-up), lip sync over HDMI (the TV pass in the backlog) and the player on `guac-bink` (the backlog's player line) | done, AB and AW |
| Embedding the server in a Bevy app | the bootstrap was eframe-shaped | RETIRED 2026-10-18: AA.2 lifted it into `guac_server::boot`, `guacamole` boots it from Bevy with the native driver (AA.6) and the product's phone e2e on the Mac passes every test that passed at the pre-AA base (AA.10: 32 of 35, the 3 failures the base's) | done, AA |
| The Mac's renderer floor | the Enhanced stack at the TV's resolution with no temporal upscaler, plus synchronous pipeline compiles | a Bevy scene with CSM, SSAO, TAA and bloom at the TV's resolution on the M3 Max, GPU timings from `RenderDiagnosticsPlugin`, pipelines pre-warmed at load | AE |
| HTPC performance floor | 4K on a 2080 Ti with the Enhanced stack | the same scene at 4K on the 2080 Ti, DLSS on Vulkan | the Windows/HTPC bring-up (backlog) |
| Feel parity (camera, controller, collision, Havok-tuned physics) | the long tail, never retired | not a spike: measured continuously by the oracle from AG on | AG onward |
| Reading the real pads | wrong prompts, or a Switch-variant pad Windows can't read without Steam | read both variants' ids in a Bevy app on the Mac, then on the HTPC with Steam Input off for its shortcut at the bring-up | backlog (non-urgent) |
| Trophy data on the disc | achievements without the original names and icons | open `PS3_GAME/TROPDIR` on the Giants dump and see whether its container reads | before AM |
| Encrypted data outside the EBOOT | the extractor assumes plaintext USRDIR | RETIRED 2026-10-18 for Giants: AB.5's census found no unknown magic in any file or IGA entry and the EBOOT the only SCE container (Giants in detail). Each later disc's archives get the same census when that game starts | done, AB |
| Bevy churn | every 0.x release breaks API | pin per milestone, upgrade at boundaries as its own change | ongoing |

## No game bytes in the repo

HARD rule, no exceptions: no extracted assets or scripts, no decrypted EBOOTs, no decompiler or
disassembler output (Ghidra projects included), no RPCS3 memory dumps, no RSX captures, no keys.

- They live outside the tree: research scratch, the local Ghidra project and the user's own extract
  dir. In dev the extract dir ALSO points outside the working tree (a path in `.env.dev`), because a
  gitignored `./dev-data/` is one `git add -f` away from a leak.
- The repo holds our code, our specs in our own words, synthetic test fixtures and links to public work.
- Disc dumps are read-only. Nothing writes into them (`rpcs3 --decrypt` writes next to its input, so it
  only ever sees a copy).
- Enforced by construction since AB.1: the game-magic guard,
  [`crates/guac-extract/tests/no_game_bytes.rs`](../../crates/guac-extract/tests/no_game_bytes.rs), a
  `cargo test` that fails when any file git would commit or push starts with a game magic. That's the
  index (`git ls-files`) plus every blob HEAD or a local branch reaches that no remote-tracking ref does
  (`git rev-list --objects HEAD --branches --not --remotes`), because a push sends commits and a file
  committed then deleted still ships with its commit. The magics are `GAME_MAGICS` in
  [`magic.rs`](../../crates/guac-extract/src/magic.rs), the same list AB.5's census sniffs with: IGA in
  both byte orders (`IGA\x1a` on Giants and Trap Team, `\x1aAGI` on every later `.pak`), IGZ in both
  (`IGZ`, `\x01ZGI`), `BIKi`, `KB2`, `FSB5`, the Havok packfile, Wwise `BKHD` and `AKPK`, Spyro's
  Adventure's `APKF`, `strm` and `\0ASL`, `SCE\0`, `\x7fPKG`, `NPD\0`, `\0PSF`, the disc's own
  TROPHY.TRP, LIC.DAT, PS3_DISC.SFB and PS3UPDAT.PUP heads, `RRC` and RPCS3's savestate head `RPCS3SAV`
  (AF). Only each blob's first 64 KiB is read (a zstd blob's first 256 KiB, a whole first block), so a
  staged disc image costs that, not its size. Three of the rule's items hide their magic: RPCS3 writes RSX
  captures gzipped (`.rrc.gz`) and savestates zstd-compressed (`.SAVESTAT.zst`), and a decrypted EBOOT is
  a plain big-endian PPC64 ELF. So a gzip or zstd blob is inflated and checked again, up to three layers
  deep, and a 64-bit big-endian ELF with machine 21 fails too, as does the sounds part's audio (AR.5): bare
  MPEG Layer III frames with no tag, caught by two frame headers from the first byte (zeros between them
  skipped, as a bank's sample has them). Of its 19 tests one scans this repo and
  the rest build their fixtures in code in throwaway git repos. Fixtures everywhere else are built in code
  at test time too, so none ever trips it, and the e2e intro is ffmpeg's `testsrc` made at run time.
  `.githooks/pre-push` runs `cargo test --workspace` on every push from the dev clone. The Windows CI
  lane runs it too, but push CI fires only on `main`, so on `2.0` a `--no-verify` push gets past the
  guard until a merge to `main` or a dispatched run. A guest memory dump has no magic at all; only the
  outside-the-tree rule above keeps it out.

## Measuring progress

No time or effort estimates (Decisions): each rung reports what it measured (layers decoded, oracle
deltas, what ran on which machine) and chotchki decides what comes next from that.

## Open questions

1. What does the pad's Home button do in Guacamole?
2. Where's the Wii SSA decompilation the tfbScript project's helpers read (`SSA_DECOMP`, a
   [decomp-toolkit](https://github.com/encounter/decomp-toolkit) layout for `SSPP52`)? Not found on
   2026-10-17: GitHub code search for its config files and symbol names, the project owner's repos and
   stars, decomp.dev (shutting down, its project list gone) and web searches all came up empty
   (`spyrosadventure/ReSSA` is a recompilation template, not it), so it's private, unpublished or
   somewhere those searches don't reach. Nothing waits on it; it would help AJ read the Wii engine's side
   of the VM.
   Searched again 2026-10-18 with the same result, plus a likely answer: every address the project's
   helpers name is a decomp-toolkit auto-name (33 distinct `fn_`/`lbl_`, no symbolic name anywhere) and the
   folder layout is [dtk-template](https://github.com/encounter/dtk-template)'s, so it's probably a local
   auto-split of the owner's own `main.dol`, not a decompilation (hypothesis; asking xirba13 settles it).
   Anyone with the disc can regenerate that layout, and the PS3 EBOOT plus its registry already tell AJ
   more, so this stays closed unless something turns up.
