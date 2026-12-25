# Proposal

## Why

BD changes what goes INTO the emulator: two of RPCS3's own video settings and the size of the surface it presents to. The game's own code still draws the whole frame. Nothing is rendered, filtered or swapped by code of ours.

It is the second of chotchki's three 1.x priorities, "add support for the better on disc textures", and his question of 2026-12-25: "figure out why my rewrite managed to produce far better looking textures compared to the emulator and how can we get the same results". Two read-only passes that night, one over the 2.0 branch and its research, one over RPCS3's source and the product, came back with the same answer (`~/workspace/guacamole-research/tex-research/a-rewrite/REPORT.md` and `b-emulator/REPORT.md` beside it; nothing was run):

- **The textures are not the difference.** In the frames on record the game hands the GPU each disc texture whole, top level included: 234 of 243 bound surfaces equal a disc image level for level, and the other 9 are render targets. No name on the disc is stored at two sizes, so there is no hidden sharper set. A texture pack or a mip patch has nothing to add.
- **The frame they are drawn into is.** Giants draws its 3D scene at 960x540 with no multisampling, runs its own FXAA over it and stretches the result to 1280x720 under the HUD. That is read from the game's own register values in three captures of one level (chapter 1), and it is the game's choice, not the emulator's. The emulator then stretches 720p to the window. The rewrite drew the same textures straight at the window's size, 2560x1440 and up in the playtests: at least seven times the pixels, and the GPU picks mips about a level and a half sharper.
- **The product leaves it there.** It writes no video setting ([`rpcs3_config.rs`](../../../crates/server/src/rpcs3_config.rs)). chotchki's Mac config reads Resolution Scale 100 and no anisotropic override. On a Mac the P8 patch pins the game's surface to 1280x720, and the opt-in 2x mode (Phase S) enlarges that surface to 2560x1440 without adding a pixel of scene.

So a 4K TV shows a 540-line scene enlarged four times each way, filtered at 1x anisotropy.

RPCS3 already has the two levers. Resolution Scale enlarges the render targets a game draws into (the 960x540 scene becomes 2880x1620 at 300 and 3840x2160 at 400), and the Anisotropic Filter Override replaces the 1x the game asks for. Both are read from source, neither has been tried on this game here, and what they cost on the two machines the product runs on is unmeasured. That is why BD opens with a measurement and ships nothing until chotchki has seen its pictures.

What settings can't reach stays out: the game's FXAA and its depth-of-field pass are its own programs, its colour arithmetic is its own shaders, and the rewrite's 4x multisampling has no RPCS3 equivalent for a game that asks for one sample (a high scale shrunk to the display does much of that job).

## What Changes

- **A measurement, dev harness only, before anything ships.** The harness boots Giants hidden with a chosen Resolution Scale and anisotropy, holds one frame and takes its picture at each setting. It records whether the scene really grows, what breaks (the game's fixed-size passes, the "lines when upscaled" reported on a later game of the family) and how many frames a second each setting holds on the Mac. The HTPC's numbers are chotchki's to take by hand.
- **A picture setting the launcher owns**, per machine, kept in the app's own config: as today, or sharper, with the scale picked from the display's size and capped by what the measurement showed the machine holds.
- **The emulator takes the two settings at launch from the launcher**, by a new patch in the P series. Nothing is written into the user's RPCS3 files for it. (The alternative, a per-game config file in the user's RPCS3 folder, needs no patch and is weighed in [`design.md`](design.md). It is chotchki's call.)
- **On a Mac the game's surface follows the display** in place of P8's two fixed sizes, so a sharper scene isn't shrunk back to 720p or 1440p before it reaches the screen. The 2x toggle folds into the new setting.
- **On Windows chotchki reads the game window's size in TV mode off the HTPC**, since the emulator's last stretch is to that window and nothing here has measured it.
- **Not in this change:** texture replacement, a patch to the game's code (FXAA or depth of field off, a larger native target), forced multisampling, colour.

## Capabilities

### New Capabilities

- `picture-quality`: the size the game's scene is drawn at on the TV, how the launcher picks it for a machine, and what it never writes to do so.

### Modified Capabilities

None. `openspec/specs/` holds no video or display requirement.

## Impact

- **Owning docs:** [`CLAUDE.md`](../../../CLAUDE.md) "macOS support" (the surface embed and the 2x pass) and "Distribution" (the one RPCS3 config the app writes); [`docs/dev/emu-harness.md`](../../../docs/dev/emu-harness.md) for the harness's config; [`rpcs3-patches/README.md`](../../../rpcs3-patches/README.md) for the series.
- **Code, measurement half:** [`tools/emu-harness/`](../../../tools/emu-harness/) (its config template takes video keys for a boot). Dev-only, linked by nothing that ships.
- **Code, product half:** a new patch and an edit to P8 under [`rpcs3-patches/`](../../../rpcs3-patches/), the launch environment in [`crates/rpcs3-control/`](../../../crates/rpcs3-control/), the setting and its screen in [`crates/server/`](../../../crates/server/), the admin toggle in [`phone/`](../../../phone/).
- **Release reach:** the measurement half ships nothing. The product half changes the patched emulator, so it needs the gated emulator build and then a `v*` tag, both on chotchki's word, and reaches users in the Windows zip and MSI and the macOS dmg (the macOS tarball carries no emulator).
- **The disc:** BLUS30968, chotchki's own dump, read only by booting it in the harness's emulator. What is kept of it: screenshots, logs and one savestate, all in the lane's folder under `~/workspace/guacamole-research/`, never in the tree.
- **The backlog** line "The better on-disc textures" is promoted here and deleted. Its first step, which mip the game uploads against the disc's, is answered by the research above for the one level on record.
