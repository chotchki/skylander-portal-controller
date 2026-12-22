# Proposal

## Why

AY changes which RPCS3 the product wraps and nothing about what runs in it: the same eight patches, rebased onto a newer upstream.

chotchki, 2026-12-22: "we will need to update the rpcs3 port to the latest version which will need patch rework". It goes ahead of the feature work.

- The pin (`accfecd2d`, set 2026-09-20) shipped in v1.10.0, a prerelease that nothing ever booted on real hardware. Its validation box (V.8) never ran and 2.0's review cancelled it.
- 2.0's record says that pin dies at boot on the Mac in its default shader mode. 2.0's dev build got past it with two upstream fixes cherry-picked (`c938d3e049`, `d08d568d5e`). The product build never carried them.
- Every change after this one stands on the emulator's current code: the figure creator (figures without dumps) and the test-harness patches (AZ). Rebasing them once onto a new pin costs less than writing them on the old pin and rebasing again.

## What Changes

- **The pin moves** from `accfecd2d` to the upstream head on the day AY.1 runs (`717274790b` on 2026-12-22), or the newest commit below it that builds on both platforms. AY.1 records the choice and why.
- **P1 to P8 are rebased**, 1,680 patch lines over these emulator files: the portal device (`Emu/Io/Skylander.cpp` and its header, touched by six of the eight), the game window (`rpcs3qt/gs_frame.cpp`), the native socket, `sys_usbd`, the pad thread and pad types, and for P8 the Vulkan swapchain's macOS files and `Emu/CMakeLists.txt`.
- **The wire protocol does not change.** If upstream moved something a verb depends on, the loopback fake that pins that verb changes in the same box.
- **CI follows the pin:** the apply-clean allowlist in [`rpcs3-patched.yml`](../../../.github/workflows/rpcs3-patched.yml), the hardcoded `rpcs3-patched-<pin>` download in [`release.yml`](../../../.github/workflows/release.yml), and the Windows dependency pins (LLVM, Qt) that rot with the emulator's.
- **A numeric prerelease first**, promoted only after chotchki has played it on the HTPC. v1.10.0 stays a prerelease and its tag is never deleted.
- **BREAKING for users:** a savestate made on the old build will not load on the new one (the last bump moved the emulator's state version from 21 to 24). The release note says so.

## Capabilities

### New Capabilities

None. `skip_specs: true`.

### Modified Capabilities

None. The phone, the TV and the IPC verbs behave as before.

## Impact

- **Code:** the `vendor/rpcs3` gitlink, `rpcs3-patches/0001` through `0008`, [`apply.sh`](../../../rpcs3-patches/apply.sh) only if the CRLF normalisation set changes, the two workflow files above, [`.ci-local/build-mac.sh`](../../../.ci-local/build-mac.sh) only if upstream's Mac build moved, and [`ipc_loopback.rs`](../../../crates/rpcs3-control/tests/ipc_loopback.rs) only if a verb's wire behaviour moved.
- **Owning docs:** [`rpcs3-patches/README.md`](../../../rpcs3-patches/README.md) (the pin table and the rebase steps) and [CLAUDE.md](../../../CLAUDE.md)'s Distribution section. [`docs/dev/macos-rpcs3-build.md`](../../../docs/dev/macos-rpcs3-build.md) if the Mac build steps changed.
- **The disc:** none read by the change itself. The live checks boot chotchki's own Giants dump (`BLUS30968`), read-only, and keep nothing.
- **Release reach:** the whole release (the Windows zip and MSI, the signed and notarized dmg, the tarball), since each carries the patched emulator. Tags are numeric, so the prerelease is an ordinary tag edited to prerelease after its run, and a bad one is fixed forward with a patch release.
