# Tasks

## AY. RPCS3 pin bump (accfecd2d to the upstream head, P1-P8 reworked)

- [ ] AY.0 Phase exit: every box below ticked; [`.githooks/pre-push`](../../../.githooks/pre-push) green; the loopback suite green on the Mac; the Mac live checks of AY.5 and the HTPC check of AY.8 each recorded with the machine that ran them; [`rpcs3-patches/README.md`](../../../rpcs3-patches/README.md) names the new pin everywhere the old one stood.
- [x] AY.1 Measure the window and pick the pin. In a scratch clone outside the repo (never in `vendor/rpcs3`): the commit count from `accfecd2d` to upstream's head that day, which of the files P1 to P8 touch moved and by how much, whether `c938d3e049` and `d08d568d5e` (the Mac shader-mode boot fixes) are ancestors of the candidate, whether upstream's own CI was green on it for Windows and macOS, and whether the emulator's figure creator (`rpcs3qt/skylander_dialog.cpp`) changed, since the figures-without-dumps work reads it next. Verify: the box records the chosen commit, the counts and one line of why, and a `git log --oneline accfecd2d..<pin> -- <the P-series files>` listing is kept in the research folder.
  - 2026-12-22, measured in a scratch clone taken that day (nothing built, `vendor/rpcs3` untouched).
  - **Pick: `253dc1f6cf3abf9269ea14320e115e5a4e3a852f`** (2026-12-17T21:49:28+03:00, `v0.0.44-94`), the newest commit whose Windows AND Apple Silicon builds both passed upstream. An older one if AY.2 or AY.5 finds a regression that bisects into the window.
  - **Head that day:** `717274790b958e4383e6311b86243d21d65ba390` (2026-12-21T19:03:49+01:00, `master`). Its Mac Apple Silicon build is red, so are `291ceaf04`, `c2eb64591` and `ffbb3493f` below it. The two logs read (head, `ffbb3493f`) die in KosmicKrisp's Mesa build, where Xcode's `bison` rejects `-W`. The 7 commits passed over: 4 SPU recompiler, a macOS SDK-header fix, a wolfssl bump, one in Clans.
  - **Upstream rewrote `master`** from `62d32ab45` (2026-06-06) up, so `accfecd2d` is NOT an ancestor of head and only `origin/master-snapshot` still holds it. Its twin on `master` is `e382867515` (same tree, and the 584 trees up to each match one for one). The 6 Claude `Co-Authored-By` trailers in the old range are gone from the new one. Counts below run from the twin.
  - **Counts:** 747 commits `e382867515..253dc1f6cf`, no merges (754 to head; the literal `accfecd2d..253dc1f6cf` says 1331 because it counts the rewritten commits again). 8 of the P-series' 12 files moved, +219 -25 net, 49 commits between them. None renamed or deleted.

    | File | Patches | Commits | Lines |
    |---|---|---|---|
    | `Emu/CMakeLists.txt` | P8 | 37 | +51 -2 |
    | `Emu/Cell/lv2/sys_net/lv2_socket_native.cpp` | P3 | 2 | +14 -0 |
    | `Emu/Cell/lv2/sys_usbd.cpp` | P5 | 2 | +2 -2 |
    | `Emu/Cell/lv2/sys_usbd.h` | P5 | 0 | none |
    | `Emu/Io/Skylander.cpp` | P1 P4 P5 P6 P7 P8 | 1 | +66 -13 |
    | `Emu/Io/Skylander.h` | P1 | 1 | +4 -1 |
    | `Emu/Io/pad_types.h` | P6 | 3 | +9 -0 |
    | `Emu/RSX/VK/vkutils/metal_layer.h` | P8 | 0 | none |
    | `Emu/RSX/VK/vkutils/surface_publish.mm` | P8 | 0 | P8's own new file |
    | `Emu/RSX/VK/vkutils/swapchain_macos.hpp` | P8 | 0 | none (still CRLF) |
    | `Input/pad_thread.cpp` | P6 | 5 | +66 -4 |
    | `rpcs3qt/gs_frame.cpp` | P2 P7 P8 | 2 | +7 -3 |

  - **Mac boot fixes:** `git merge-base --is-ancestor` says NO for `c938d3e049` and `d08d568d5e` (the pre-rewrite hashes), YES for their twins `1bfc2c4af6` and `4c2afb24c6` (equal `patch-id`s). Both fixes are in.
  - **Figure creator:** one commit changed `skylander_dialog.cpp`, `Skylander.cpp` and `Skylander.h`: `733c3dd75` "Skylanders Portal IPC Server" (2026-10-10). The portal dialog dropped its own slot table and reads each slot back from the portal on a 500 ms timer; `skylander_crc16` moved into `Skylander.cpp`; the creator dialog itself is unchanged. `load_skylander` takes a requested slot and returns `0xFF` when it can't place a figure (it used to `ensure`), plus a new `get_figure_info`.
  - **Upstream now has its own portal server** (`Emu/Io/SkylanderPortalIPC.cpp`, same commit): off by default, `rpcs3.skylanders.sock` under `TMPDIR` (TCP 127.0.0.1:28013 on Windows), `load`/`remove`/`status`/`clear`, one command a connection. It has no heartbeat, state, window, surface, button or portal-event verb, so it doesn't replace P1. For AY.2: P1's `LOAD` must treat a `0xFF` return as an error.
  - **Upstream CI on the pick:** GitHub Actions, 13 check runs, Windows (MSVC, both Clang, unit tests), Mac Apple Silicon, Mac Intel and Linux green, FreeBSD red (we don't ship it). The commit-status API holds 0 statuses and the tree has no Azure or Cirrus config, so there was nothing else to read.
  - **Patch forecast** on a throwaway branch at the pick, CRLF step first. [`apply.sh`](../../../rpcs3-patches/apply.sh) as it stands stops at P1. `git apply` uses no fuzz. P4 to P8 fail one at a time partly because P1's rejected hunks are missing under them, so the last column is a 3-way merge of the whole stack P1..Pk (base: the twin, where all eight apply clean) against the pick.

    | Patch | `apply --check` | `am --3way`, in order | Conflicts it adds to the stack |
    |---|---|---|---|
    | P1 | rejects `Skylander.cpp`, `Skylander.h` | conflicts in `Skylander.cpp` (`.h` merges) | 2, `Skylander.cpp` |
    | P2 | rejects `gs_frame.cpp` | clean | none |
    | P3 | offset 1 line | clean | none |
    | P4 | rejects `Skylander.cpp` | conflicts (P1 missing) | none |
    | P5 | rejects `Skylander.cpp`; `sys_usbd` clean | conflicts (P1 missing) | none |
    | P6 | rejects `Skylander.cpp`; pad files offset 6 and 40 | conflicts (P1 missing) | none |
    | P7 | rejects `Skylander.cpp`; `gs_frame.cpp` offset -1 | conflicts (P1 missing) | none |
    | P8 | rejects `Skylander.cpp`; rest clean or offset 4 to 49 | conflicts (P1 missing) | none |

    Both conflicts are two insertions at one spot (P1's globals against the CRC table, P1's listener against `get_figure_info`). Textual only: nothing was compiled.
  - **For AY.5 and AY.6:** the pick's Windows build wants Qt 6.12.1 (`QT_DATE` 202611180427) and LLVM 23.1.6 where [`rpcs3-patched.yml`](../../../.github/workflows/rpcs3-patched.yml) pins 6.11.2 and 22.1.8 (Vulkan and ccache pins match). [`.ci-local/build-mac.sh`](../../../.ci-local/build-mac.sh) links `llvm@21`. Upstream added a KosmicKrisp Vulkan driver for arm64 Macs in the window (`2a01c354c`, touches `Emu/RSX/VK` too); P8 was validated on MoltenVK, so AY.5 should record which driver the build loads.
  - **Listings** in `~/workspace/guacamole-research/ay-1-pin-window/runs/`: `p-series-window.log` (49 lines, the window from the twin), `p-series-as-written.log` (70 lines, `git log --oneline accfecd2d..253dc1f6cf -- <the P-series files>`), `p-series-window-by-file.log`, `forecast.log`, `stack.log`, `ci-candidate.txt`.
- [ ] AY.2 Rebase P1 to P8 onto the pin in that scratch clone, one commit a patch, on top of a CRLF-to-LF normalisation commit as [`apply.sh`](../../../rpcs3-patches/apply.sh) makes it. Verify: `git rebase` ends clean; the box holds a table, one row a patch, of the hunks reworked by hand and why; the emulator configures and compiles the touched translation units on the Mac.
- [ ] AY.3 Regenerate the series and move the gitlink. `git format-patch` from the normalisation commit (not from the bare pin), eight files into `rpcs3-patches/`; the `vendor/rpcs3` gitlink reset to the pristine pin and staged alone, so `apply.sh`'s own commit can't swallow a dirty submodule pointer. Verify: on a fresh checkout `rpcs3-patches/apply.sh` applies all eight with no fuzz and no reject; `git -C vendor/rpcs3 status` is clean before it runs; `git diff --stat` on the series shows only the eight patch files.
- [ ] AY.4 The wire contract. Run [`ipc_loopback.rs`](../../../crates/rpcs3-control/tests/ipc_loopback.rs) and the codec's unit tests in [`proto.rs`](../../../crates/rpcs3-control/src/ipc/proto.rs) against the rebased patches' verb set, read side by side. Where a rework changed what a verb sends (a field, an error string, the heartbeat), the fake and the driver change in this box. Verify: `cargo test -p skylander-rpcs3-control` green; the box says "no wire change" or lists each one.
- [ ] AY.5 The Mac build and its live checks. Build with [`.ci-local/build-mac.sh`](../../../.ci-local/build-mac.sh) and run [`live_launch.rs`](../../../crates/rpcs3-control/tests/live_launch.rs) and [`live_ipc.rs`](../../../crates/rpcs3-control/tests/live_ipc.rs) against it in a HOME of its own (a fresh home made by 2.0's `oracle home init` from a 2.0 worktree, which is where that tool lives until AZ), never the real one. Giants boots to a playable state in the DEFAULT shader mode, the IPC listener comes up, LOAD and CLEAR change the portal, the STATE frame counter advances and P8 publishes its surface. Verify: both suites pass on the Mac; the real RPCS3 folders' listing (paths, sizes, mtimes) is identical before and after; the frame rate over a minute of play is recorded beside the old pin's.
- [ ] AY.6 CI follows the pin. The apply-clean allowlist in [`rpcs3-patched.yml`](../../../.github/workflows/rpcs3-patched.yml) (the P-series file set, sorted under `LC_ALL=C`), the `rpcs3-patched-<pin>` tag in [`release.yml`](../../../.github/workflows/release.yml), and the Windows LLVM and Qt pins checked against what the new emulator commit expects. Trigger the gated build once and push nothing else until it ends (a push cancels a build in flight). Verify: `rpcs3-patched-<pin>` is published with a Windows and a macOS artifact; the macOS `lipo` step's known failure is either gone or recorded as still not release-critical.
- [ ] AY.7 Cut the prerelease, on chotchki's word: the next numeric `v*` tag, its GitHub release edited to prerelease once the run is green. Verify: the release holds the Windows zip and MSI, the notarized dmg and the tarball; the dmg passes `spctl -a` on the Mac; the release note names the new pin and says old savestates won't load.
- [ ] AY.8 chotchki, on the HTPC, from the prerelease zip or MSI: Giants boots from Steam Big Picture, a phone joins, a figure placed from the phone appears in the game and one removed leaves it, a second phone takes over. This is the check V.8 asked for and never got. Verify: his word, recorded here with the date and the build; anything that failed becomes a new box in this change.
- [ ] AY.9 Docs. [`rpcs3-patches/README.md`](../../../rpcs3-patches/README.md): the pin table, the rebase steps as this bump actually went, each trap hit this time. [CLAUDE.md](../../../CLAUDE.md) Distribution if the artifact names moved; [`docs/dev/macos-rpcs3-build.md`](../../../docs/dev/macos-rpcs3-build.md) if the Mac build did. Verify: `git grep -n accfecd2d` finds only history (the README's pin table, the archive).
- [ ] AY.10 Release: promote the prerelease (`gh release edit <tag> --prerelease=false --latest`), on chotchki's word, once AY.8 passed. If AY.8 failed, the fix ships as the next patch tag and that one is promoted.
