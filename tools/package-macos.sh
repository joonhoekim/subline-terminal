#!/usr/bin/env bash
# Makes subline-terminal to carry to other Macs: target/subline-terminal-macos-VERSION.zip with
# the app (Apple silicon and Intel in one program), install-app.sh with the install-daemon.sh it
# sources, 읽어보기.txt, LICENSE.txt and THIRD-PARTY-NOTICES.txt (tools/notices.sh, which needs
# cargo-about); the app holds the last two as well. The app is signed by the identity
# $SUBLINE_TERMINAL_SIGN names, ad hoc without one; neither is notarised by Apple, so the Mac it
# goes to has to be told to trust it, which install-app.sh does.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
source "$root/tools/macos-bundle.sh"
targets=(aarch64-apple-darwin x86_64-apple-darwin)
for target in "${targets[@]}"; do
    if ! rustup target list --installed | grep -qx "$target"; then
        echo "first: rustup target add $target" >&2
        exit 1
    fi
    cargo build --release --manifest-path "$root/Cargo.toml" --target "$target" -p subline-terminal -p subline-terminald -p subline-terminal-gateway
done
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
name="subline-terminal-macos-$version"
work=$(mktemp -d)
mkdir "$work/bin" "$work/$name"
for program in subline-terminal subline-terminald subline-terminal-gateway; do
    builds=()
    for target in "${targets[@]}"; do builds+=("$root/target/$target/release/$program"); done
    lipo -create -output "$work/bin/$program" "${builds[@]}"
done
"$root/tools/notices.sh" "$work/$name/THIRD-PARTY-NOTICES.txt" "${targets[@]}"
cp "$root/LICENSE" "$work/$name/LICENSE.txt"
bundle "$work/$name/subline-terminal.app" "$work/bin" "$work/$name/THIRD-PARTY-NOTICES.txt"
cp "$root/tools/macos-install-app.sh" "$work/$name/install-app.sh"
cp "$root/tools/install-daemon.sh" "$work/$name/install-daemon.sh"
cp "$root/tools/install-names.sh" "$work/$name/install-names.sh"
cat > "$work/$name/읽어보기.txt" << EOF
subline-terminal $version, macOS $MACOS_MINIMUM 이상(Apple silicon, Intel)

설치: 이 폴더에서 터미널로

    bash install-app.sh

subline-terminal.app이 ~/Applications에 들어가고, 셸에서 쓰는 subline-terminal은
~/.local/bin에 링크된다(그 폴더가 PATH에 있어야 한다). 짧은 이름 slt도 함께 링크된다
(--short slt,st로 이름을 정하고, --no-short로 뺀다). 이미 설치되어 있으면 새 버전으로
바뀌고, 돌고 있는 세션과 창은 이어진다.

돌고 있는 데몬이 세션을 새 버전에 넘기지 못하는 버전이면 아무것도 바꾸지 않고 멈춘다.
그 데몬과 세션을 끝내고 설치하려면

    bash install-app.sh --end-sessions

Apple의 공증을 받지 않은 앱이라, 다른 맥에서 받은 그대로 열면 macOS가 막는다.
install-app.sh가 그 표시(quarantine)를 지운다. 앱을 손으로 옮겨 열었다면 시스템 설정 →
개인정보 보호 및 보안 → "그래도 열기".

라이선스: GPL-3.0-or-later(LICENSE.txt, 함께 든 소프트웨어는 THIRD-PARTY-NOTICES.txt). 소스: https://github.com/joonhoekim/subline-terminal
EOF
mkdir -p "$root/target"
rm -f "$root/target/$name.zip"
ditto -c -k --keepParent "$work/$name" "$root/target/$name.zip"
rm -rf "$work"
echo "made target/$name.zip"
