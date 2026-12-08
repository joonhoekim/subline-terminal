#!/usr/bin/env bash
# clippy for the three platforms' code, from any of them: tools/clippy.sh [cargo clippy's arguments...]
# Off Linux the Linux target's build scripts ask pkg-config for libraries that are not there;
# they get stub .pc files, which is enough to check (nothing is linked).
# Needs: rustup target add aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/clippy}"

linux=()
if [ "$(uname -s)" != Linux ]; then
    stubs="$CARGO_TARGET_DIR/pkgconfig-stubs"
    mkdir -p "$stubs"
    for lib in wayland-client wayland-cursor wayland-egl xkbcommon egl fontconfig freetype2; do
        printf 'Name: %s\nDescription: stub\nVersion: 99.0.0\nLibs: -l%s\nCflags:\n' "$lib" "$lib" >"$stubs/$lib.pc"
    done
    export PKG_CONFIG_PATH="$stubs" PKG_CONFIG_ALLOW_CROSS=1
    linux=(--target aarch64-unknown-linux-gnu)
fi

status=0
echo "== linux" && cargo clippy --all-targets ${linux[@]+"${linux[@]}"} "$@" || status=1
for target in aarch64-apple-darwin x86_64-pc-windows-msvc; do
    echo "== $target" && cargo clippy --all-targets --target "$target" "$@" || status=1
done
exit $status
