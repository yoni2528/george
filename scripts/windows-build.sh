#!/bin/zsh
# Builds George's Windows installers on a Mac, for ordinary PCs (x64) and ARM ones. Needs
# rustup's two *-pc-windows-msvc targets, cargo-xwin, llvm@18 and makensis from Homebrew.
# Building fetches Microsoft's C++ library: running this accepts its license.
set -e
cd "$(dirname "$0")/.."
export PATH="/opt/homebrew/opt/llvm@18/bin:$PATH" XWIN_ACCEPT_LICENSE=1
# makensis reads the installer's Hebrew as text, and without a UTF-8 locale it runs out of memory.
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
# What's handed out says nothing of where it was built, your user name included.
# And Microsoft's C runtime goes inside George: the speech library he listens with on a PC
# is built that way, and the two have to agree.
export RUSTFLAGS="--remap-path-prefix=$HOME=~ -C target-feature=+crt-static"
# C libraries keep the path they were built at, so cargo is reached by one that names nobody.
ln -sfn "${CARGO_HOME:-$HOME/.cargo}" /tmp/george-cargo
export CARGO_HOME=/tmp/george-cargo
mkdir -p installers
for target in ${=GEORGE_TARGETS:-x86_64 aarch64}; do
  pnpm tauri build --runner cargo-xwin --target $target-pc-windows-msvc --bundles nsis
  cp src-tauri/target/$target-pc-windows-msvc/release/bundle/nsis/*_$(node -p "require('./src-tauri/tauri.conf.json').version")_*-setup.exe installers/
done
ls -l installers
