# Design

## Context

What a texture looks like on the TV is decided in four places, in order:

1. **The game** draws its 3D scene into a 960x540 target with one sample a pixel, asks for trilinear filtering at 1x anisotropy on every texture unit, blurs far scenery where a zone's script says so, runs FXAA, then copies the frame to 1280x720 with a linear filter and draws the HUD at 720p. Read from register dumps of three captures of chapter 1 (the research folder's `at-lane/rrc/`), and written down on 2.0 as "the 960x540 frame upscaled to 720p under the UI".
2. **The emulator** backs each of the game's render targets with a real image. At Resolution Scale 100 that image is the game's size. Above 100 it is larger, the game's draws land on more pixels and the GPU picks sharper mips by itself, because it measures a texture's footprint in real pixels. An uploaded texture is never resized.
3. **The emulator's present** stretches the 1280x720 frame (larger above scale 100) to its output surface. On Windows that is the game window's client size. On a Mac P8 pins it: 1280x720, or 2560x1440 when `SKYLANDER_SURFACE_2X` is set.
4. **The launcher**, on a Mac only, hosts that surface as a layer and scales it to its pane.

The product touches none of the first three today. It writes three network keys into the user's global RPCS3 config and no video key, launches with `--no-gui` and the game's `EBOOT.BIN`, and passes the P-series its switches through the environment (`SKYLANDER_BORDERLESS`, `SKYLANDER_SURFACE_2X`).

The disc's textures are small by today's measure (most between 129 and 512 on the long edge, 14 over 1024 among 12,326 names) and the game uploads them whole. A scale past the point where one texel covers several screen pixels buys edges and distance, not surface detail.

## Goals / Non-Goals

**Goals:**

- Numbers and pictures before a product change: what each setting does to one held frame of this game, and what it costs.
- The 3D scene drawn at the display's size, or as near as the machine holds, on both shipping platforms.
- The user's RPCS3 files left as they are.
- A machine that can't hold it stays as it is today, and a person can put it back by hand.

**Non-Goals:**

- A texture pack, texture replacement in the emulator or any image of ours in the frame. The research found nothing larger on the disc to substitute.
- Changing the game's code or data: its FXAA, its depth of field, its 960x540 choice, its colour. A game patch would also put addresses into the tree, which the hard rule forbids.
- Matching the rewrite's look. Its linear-light colour and missing depth of field were its own; one of its own notes has a level darker and greyer than the original.
- Per-game tuning past Giants. The other four games get the same setting once someone has looked at them.

## Decisions

**1. Measure on one held frame, with the harness, before any product code.** The harness already boots Giants hidden in a HOME of its own, pauses on a frame, takes that frame's picture before the output stretch (so the picture's size IS the scale's effect) and saves a state. One state, booted again at each setting, gives the same frame eight times: scale 100, 200, 300 and 400, each at anisotropy off and 16. The harness rewrites its config before every boot, so the two keys become options of that template. Why not eyeball it in RPCS3's own window: a moving game can't be compared with itself, and the numbers (does the target grow, how many frames a second) are what picks a default.

**2. Two levers, the rest left alone.** Resolution Scale and the Anisotropic Filter Override. Texture LOD bias stays 0 (a higher scale already sharpens mip choice, and bias on top shimmers). FSR output scaling sharpens a finished frame and invents nothing, and only runs when the output is larger than the frame. MSAA, shader precision and texture streaming don't bear on it.

**3. The settings travel in the launch environment, read by a new patch (recommended; chotchki's call, BD.7).** Three carriers exist:

| Carrier | What it takes | What it costs |
|---|---|---|
| A new patch (P12) that reads two variables after RPCS3 loads its config | One small patch and a gated emulator build | One more patch to carry across pin bumps |
| `custom_configs/config_<SERIAL>.yml` in the user's RPCS3 folder | No patch; a partial file overlays the global config | The user's own file if they made one (merge, never overwrite); its presence turns off RPCS3's config database for the title; written per game; a stock RPCS3 picks it up too, forever |
| `--config <file>` | No patch | Used INSTEAD of every other config, so the app must build a full merged copy with the network keys in it on each launch |

The patch is the house pattern (P2 and P8 already take their switches from the environment), writes nothing the user owns, differs per machine for free and disappears with the app. Both keys are live in RPCS3, so the same two values could later move to the control socket for a change without a restart; BD doesn't need that.

**4. The scale is picked from the display, capped by the measurement.** The smallest step of 100 whose scene is at least as tall as the display: 200 for 1080 lines, 300 for 1440, 400 for 2160. The measurement sets a cap per platform, and a machine whose frames fall under the game's own rate at its pick drops a step. Anisotropy goes to 16 with any step above 100, if BD.3 shows no harm. Off means exactly today's launch: no variable set, RPCS3's own config in charge.

**5. On a Mac the launcher tells the patch the surface size.** P8's fixed pairs become a size the launcher passes (the display's pixel size at the frame's 16:9), with 1280x720 when nothing is passed. `SKYLANDER_SURFACE_2X` stays honoured through one release so an older launcher beside a newer emulator behaves, then goes. Without this a scale of 400 on a Mac is shrunk to 720p before CoreAnimation enlarges it again.

**6. One setting, on the TV's settings screen, per machine.** It replaces the phone's 2x admin toggle. Stored in the app's `config.json`. Default: sharper where BD.4's numbers say the machine holds it, as today elsewhere. The exact wording and whether a family sees one switch or three steps waits for the pictures.

## Risks / Trade-offs

- **The game's fixed-size passes misbehave at a higher scale** (FXAA steps of 1/960 and 1/540 written into its program, a 512x270 glow buffer, the depth-of-field blur): halos, a blur of the wrong width, a soft frame at any scale. → BD.3 looks for each by name. If FXAA undoes the gain, the change stops at the measurement and says so; turning the pass off is a game patch, which is out.
- **Lines or bars when upscaled**, reported upstream on Trap Team (open) and on Spyro's Adventure shadows (closed as fixed). → BD.3's pictures, and BD.5 on a second scene; the other games are looked at before the setting applies to them.
- **Frame rate and heat.** 400 is sixteen times the pixels. The Mac holds about 55 to 58 frames a second at scale 100 today. → BD.4 measures each step on a quiet Mac; chotchki takes the HTPC's by hand; the cap follows the numbers.
- **One level on record.** The 960x540 reading is chapter 1's. → BD.5 takes a second scene and a cutscene.
- **A user's own RPCS3 settings.** With the patch, the launcher's values win over the user's config while the setting is on. → Off hands their config back untouched, and the setting's screen says which is in charge.
- **One more patch across pin bumps.** → It is a few lines beside RPCS3's config load, and the harness's live tests can show it took (the picture's size).

## Migration Plan

The measurement half lands by itself and changes nothing that ships. The product half lands after chotchki's word at BD.7: the patches first, then the gated emulator build, then the launcher, so no released launcher asks an emulator for something it doesn't read. A saved 2x choice becomes the new setting's nearest step. Rolling back is the setting off.

## Open Questions

- The carrier (decision 3) and whether the default is on (decision 6): chotchki's, with the pictures in front of him.
- What he compared when the rewrite looked "far better": window size, scene and the emulator's settings that day. Neither research pass found a side-by-side on record.
- Whether the game picks 960x540 itself or from the video mode the emulator reports. The disc declares 720p at most, so this only matters if someone asks for a larger native target, which BD doesn't.
