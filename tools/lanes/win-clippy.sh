#!/bin/zsh
# win-clippy.sh <cargo clippy args...>    clippy for Windows, from the Mac, in the current tree
# win-clippy.sh --have                    exit 0 when the private toolchain is there
# win-clippy.sh --why                     one line on what is missing
#
# A type-check and a lint of the Windows build, NOT a run: no Windows test runs here, and CI's
# Windows job stays the only thing that does. It exists because two landings on 2026-12-23
# passed every Mac gate and failed that job, one of them on a clippy line only Windows compiles
# (a block whose one statement sat under #[cfg(unix)]).
#
# Nothing of the user's Rust install is touched. The Windows standard library lives in a rustup
# home of its own (lanes.env's LANES_WIN_RUSTUP), and no C is compiled: a crate's build script
# that asks for a compiler, an archiver or a linker for the Windows target gets win-fakecc,
# which writes an empty file where the output was asked for. That is enough for clippy, which
# never links. A crate whose build script RUNS what it compiled would need more.
set -u
HERE=${0:A:h}; source $HERE/lanes.env
host=$(rustc -vV | awk '/^host:/{print $2}'); ver=$(rustc -vV | awk '/^release:/{print $2}')
tc=$LANES_WIN_RUSTUP/toolchains/$ver-$host
why=""
[ -x $tc/bin/cargo-clippy ] || why="no clippy for rustc $ver in $LANES_WIN_RUSTUP"
[ -d $tc/lib/rustlib/x86_64-pc-windows-msvc/lib ] || why="no Windows standard library for rustc $ver in $LANES_WIN_RUSTUP"
case ${1:-} in
  --have) [ -z "$why" ]; exit $? ;;
  --why)  echo "${why:-the private Windows toolchain is there}"; exit 0 ;;
esac
[ -z "$why" ] || { echo "win-clippy: $why (docs/dev/lanes.md, The Windows check)"; exit 3; }
export RUSTUP_HOME=$LANES_WIN_RUSTUP RUSTUP_TOOLCHAIN=$ver-$host
T=x86_64_pc_windows_msvc
export CC_$T=$HERE/win-fakecc CXX_$T=$HERE/win-fakecc AR_$T=$HERE/win-fakecc
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=$HERE/win-fakecc
exec cargo clippy "$@" --target x86_64-pc-windows-msvc -- -D warnings
