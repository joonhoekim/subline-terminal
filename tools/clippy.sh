#!/usr/bin/env bash
# clippy for the three platforms' code, from any of them: tools/clippy.sh [cargo clippy's arguments...]
# Off Linux the Linux target's build scripts ask pkg-config for libraries that are not there;
# they get stub .pc files, which is enough to check (nothing is linked).
# Lints with the Rust that Cargo.toml's rust-version states, the one CI lints with, when rustup
# has it; with the default toolchain otherwise, whose newer lints CI does not have.
# Needs: rustup target add aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc
# (with --toolchain VERSION for the stated one)
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
export PATH="$HOME/.cargo/bin:$PATH" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/clippy}"

targets="aarch64-unknown-linux-gnu aarch64-apple-darwin x86_64-pc-windows-msvc"
version=$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)
cargo=(cargo)
if [ -z "$version" ]; then
    echo "clippy.sh: Cargo.toml states no rust-version: linting with $(rustc --version)" >&2
elif command -v rustup >/dev/null && rustup toolchain list | grep -q "^$version-"; then
    cargo=(cargo "+$version")
else
    echo "clippy.sh: Rust $version (Cargo.toml's rust-version, which CI lints with) is not installed: linting with $(rustc --version), whose lints may differ." >&2
    echo "clippy.sh: to lint as CI does: rustup toolchain install $version --profile minimal --component clippy && rustup target add --toolchain $version $targets" >&2
fi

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
echo "== linux" && "${cargo[@]}" clippy --all-targets ${linux[@]+"${linux[@]}"} "$@" || status=1
for target in aarch64-apple-darwin x86_64-pc-windows-msvc; do
    echo "== $target" && "${cargo[@]}" clippy --all-targets --target "$target" "$@" || status=1
done
exit $status
