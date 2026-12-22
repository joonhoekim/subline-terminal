#!/usr/bin/env bash
# Makes subline-terminal to carry to other Linux machines of this machine's architecture
# (x86_64, aarch64): target/subline-terminal-linux-ARCH-VERSION.tar.gz with the three programs,
# install.sh (tools/linux-install.sh) with the install-daemon.sh and install-names.sh it
# sources, the desktop entry and the icon, 읽어보기.txt, LICENSE.txt and
# THIRD-PARTY-NOTICES.txt (tools/notices.sh, which needs cargo-about).
#
# The programs are built for the glibc named below, whatever glibc this machine has
# (cargo-zigbuild, which needs zig): they run where glibc is that version or newer, and are
# not for NixOS, whose programs come from the flake. libwayland-client, libwayland-egl and
# libxkbcommon are linked from this machine's (pkg-config finds them) and are the
# distribution's own where the programs run; EGL is opened at run time.
# tools/package-linux-test.sh checks a package.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
# Ubuntu 22.04's, the oldest of the distributions the package is for.
glibc=2.35
arch=$(uname -m)
case "$(uname) $arch" in
    "Linux x86_64" | "Linux aarch64") ;;
    *)
        echo "tools/package-linux.sh makes a package on Linux, x86_64 or aarch64" >&2
        exit 1
        ;;
esac
if ! cargo zigbuild --help > /dev/null 2>&1; then
    echo "first: install cargo-zigbuild and zig (pip install cargo-zigbuild brings both)" >&2
    exit 1
fi
target=$arch-unknown-linux-gnu
# The distribution's libraries need symbols of this machine's glibc, which the glibc built for
# may lack: where the programs run, the libraries are that distribution's.
RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=-Wl,--allow-shlib-undefined" \
    cargo zigbuild --release --manifest-path "$root/Cargo.toml" --target "$target.$glibc" -p subline-terminal -p subline-terminald -p subline-terminal-gateway
built=${CARGO_TARGET_DIR:-$root/target}/$target/release
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
name="subline-terminal-linux-$arch-$version"
work=$(mktemp -d)
mkdir "$work/$name"
"$root/tools/notices.sh" "$work/$name/THIRD-PARTY-NOTICES.txt" "$target"
install -m755 "$built/subline-terminal" "$built/subline-terminald" "$built/subline-terminal-gateway" "$work/$name/"
install -m755 "$root/tools/linux-install.sh" "$work/$name/install.sh"
install -m644 "$root/tools/install-daemon.sh" "$root/tools/install-names.sh" "$work/$name/"
install -m644 "$root/tools/io.github.joonhoekim.SublineTerminal.desktop" "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$work/$name/"
install -m644 "$root/LICENSE" "$work/$name/LICENSE.txt"
cat > "$work/$name/읽어보기.txt" << EOF
subline-terminal $version, Linux($arch), glibc $glibc 이상(Ubuntu 22.04, Debian 12, Arch Linux와 그 뒤)

설치: 이 폴더에서 터미널로

    bash install.sh

subline-terminal, subline-terminald, subline-terminal-gateway가 ~/.local/bin에
들어가고(그 폴더가 PATH에 있어야 한다), 데스크톱 항목과 아이콘이 ~/.local/share에 들어간다. 짧은 이름 slt도 함께 링크된다
(--short slt,st로 이름을 정하고, --no-short로 뺀다). 이미 설치되어 있으면 새 버전으로
바뀌고, 돌고 있는 세션과 창은 이어진다.

돌고 있는 데몬이 세션을 새 버전에 넘기지 못하는 버전이면 아무것도 바꾸지 않고 멈춘다.
그 데몬과 세션을 끝내고 설치하려면

    bash install.sh --end-sessions

Wayland 전용이다. 배포판의 libwayland-client, libwayland-egl, libxkbcommon, EGL과 GLES(Mesa
등)가 있어야 한다. 데스크톱을 쓰는 기계에는 이미 있다.

    Debian, Ubuntu: apt install libwayland-client0 libwayland-egl1 libxkbcommon0 libegl1 libgles2
    Arch Linux:     pacman -S wayland libxkbcommon libglvnd

NixOS에서는 돌지 않는다. flake로 설치한다(문서의 설치).

라이선스: GPL-3.0-or-later(LICENSE.txt, 함께 든 소프트웨어는 THIRD-PARTY-NOTICES.txt). 소스: https://github.com/joonhoekim/subline-terminal
EOF
mkdir -p "$root/target"
rm -f "$root/target/$name.tar.gz"
tar -C "$work" --owner=0 --group=0 --numeric-owner -czf "$root/target/$name.tar.gz" "$name"
rm -rf "$work"
echo "made target/$name.tar.gz"
