#!/usr/bin/env bash
# Makes subline-terminal to carry to other PCs, in Git Bash: in target/,
#   subline-terminal-windows-VERSION.zip: the programs, install.ps1 (tools/windows-install.ps1),
#   읽어보기.txt, LICENSE.txt and THIRD-PARTY-NOTICES.txt (tools/notices.sh, which needs
#   cargo-about);
#   subline-terminal-windows-VERSION-setup.exe: the same through Inno Setup 6
#   (tools/windows-setup.iss), whose ISCC.exe is $ISCC, on PATH, or where Inno puts it.
# Neither is signed: SmartScreen asks once about what a browser downloaded.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
iscc=${ISCC:-$(command -v iscc || true)}
for guess in "$LOCALAPPDATA/Programs/Inno Setup 6" "${PROGRAMFILES:-}/Inno Setup 6" "${PROGRAMFILES:-} (x86)/Inno Setup 6"; do
    if [ -z "$iscc" ] && [ -x "$guess/ISCC.exe" ]; then iscc="$guess/ISCC.exe"; fi
done
if [ -z "$iscc" ]; then
    echo "first: install Inno Setup 6 (https://jrsoftware.org), or set ISCC" >&2
    exit 1
fi
cargo build --release --manifest-path "$root/Cargo.toml"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -1)
name="subline-terminal-windows-$version"
work=$(mktemp -d)
mkdir "$work/$name"
"$root/tools/notices.sh" "$work/$name/THIRD-PARTY-NOTICES.txt" x86_64-pc-windows-msvc
for exe in subline-terminal subline-terminalw subline-terminald subline-terminal-gateway; do cp "$root/target/release/$exe.exe" "$work/$name/"; done
cp "$root/tools/windows-install.ps1" "$work/$name/install.ps1"
cp "$root/LICENSE" "$work/$name/LICENSE.txt"
# With the mark of UTF-8, which Notepad before 1903 needs.
printf '\xef\xbb\xbf' > "$work/$name/읽어보기.txt"
cat >> "$work/$name/읽어보기.txt" << EOF
subline-terminal $version, Windows 10 1809 이상(x64)

설치: 이 폴더에서 PowerShell로

    powershell -ExecutionPolicy Bypass -File install.ps1

프로그램이 %LOCALAPPDATA%\Programs\subline-terminal에 들어가고, 그 폴더가 사용자 PATH에
더해지며(새로 연 셸부터), 시작 메뉴에 subline-terminal이 생긴다. 명령의 짧은 이름 slt.exe도
함께 들어간다(-Short slt,st로 이름을 정하고, -NoShort로 뺀다). 이미 설치되어 있으면 새 버전으로
바뀐다. 세션이 도는 데몬은 그대로 두고 다음에 새로 뜰 때 새 버전이 된다.

설치하지 않고 이 폴더의 subline-terminalw.exe를 바로 열어도 된다.

서명하지 않은 프로그램이라, 인터넷에서 받은 그대로 열면 SmartScreen이 묻는다("추가 정보" →
"실행"). install.ps1은 설치한 프로그램에서 그 표시를 지운다.

지우기: 시작 메뉴의 subline-terminal, 그 폴더, 사용자 PATH의 그 항목을 지운다. 설정은
%USERPROFILE%\.config\subline-terminal에 있다. setup.exe로 설치했다면 설정 → 앱에서 지운다.

라이선스: GPL-3.0-or-later(LICENSE.txt, 함께 든 소프트웨어는 THIRD-PARTY-NOTICES.txt). 소스: https://github.com/joonhoekim/subline-terminal
EOF
rm -f "$root/target/$name.zip"
# Entries named with / between folders, as unzip elsewhere expects, and in UTF-8.
ZIP_FROM=$(cygpath -w "$work") ZIP_TO=$(cygpath -w "$root/target/$name.zip") powershell.exe -NoProfile -Command '
    Add-Type -AssemblyName System.IO.Compression, System.IO.Compression.FileSystem
    $zip = [IO.Compression.ZipFile]::Open($env:ZIP_TO, "Create")
    Get-ChildItem -Recurse -File $env:ZIP_FROM | ForEach-Object {
        $entry = $_.FullName.Substring($env:ZIP_FROM.Length + 1).Replace("\", "/")
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($zip, $_.FullName, $entry, "Optimal") | Out-Null
    }
    $zip.Dispose()'
"$iscc" //Q "//DAppVersion=$version" "//DBinDir=$(cygpath -w "$root/target/release")" "//DNotices=$(cygpath -w "$work/$name/THIRD-PARTY-NOTICES.txt")" \
    "//DOutputDir=$(cygpath -w "$root/target")" "$(cygpath -w "$root/tools/windows-setup.iss")"
rm -rf "$work"
echo "made target/$name.zip and target/$name-setup.exe"
