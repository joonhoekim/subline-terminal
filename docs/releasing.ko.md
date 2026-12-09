# 릴리스

[← 설계](design.ko.md) · [English](releasing.md)

버전을 어떻게 매기고, 릴리스를 어떤 순서로 만드는지를 적는다. 릴리스의 패키지를 설치하는 법은 [설치](install.ko.md#릴리스에서-설치)에, 스크립트를 확인하는 법은 [테스트](testing.ko.md#릴리스)에 있다.

## 버전

버전은 semantic versioning의 `MAJOR.MINOR.PATCH`다. workspace의 `Cargo.toml`에 하나만 있고, 두 프로그램과 패키지가 모두 그 버전이다.

| 자리 | 올리는 때 |
| --- | --- |
| MAJOR | 호환되지 않게 바뀔 때: CLI의 명령, `ls --json`의 형식, 설정 키. 또는 핫 리스타트가 직전 버전의 세션을 넘겨받지 못하게 될 때 |
| MINOR | 기능을 더할 때 |
| PATCH | 고치기만 할 때 |

- 1.0 전에는 MINOR에서도 무엇이든 바뀔 수 있다.
- 릴리스 사이의 `main`은 다음 버전에 `-dev`를 붙인 버전이다(`0.2.0-dev`). 릴리스한 버전과 그 뒤의 빌드가 같은 버전으로 보이지 않는다.
- 프로토콜 번호(`proto::VERSION`)는 버전과 따로인 정수다. 프로토콜이 바뀔 때마다 오르고, 릴리스와 상관없다([데몬과 터미널 사이](design/protocol.ko.md)).

### 릴리스 날짜

- `subline-terminal --version`은 릴리스의 버전 뒤에 릴리스 날짜를 찍는다: `subline-terminal 0.1.0 (2026-12-20) (protocol …)`. `-dev` 버전은 날짜를 찍지 않는다.
- 날짜는 `Cargo.toml`의 `[workspace.metadata.release]`에 `date`로 적혀 있고, `crates/terminal`의 빌드 스크립트가 읽어 프로그램에 넣는다.
- 빌드한 시각을 쓰지 않는다. 같은 소스는 언제 빌드해도 같은 프로그램이어야 하고, Nix의 빌드에는 시계도 `.git`도 없다.

## 릴리스 만들기

1. `main`에서, 작업 트리가 깨끗할 때 `tools/release.sh VERSION`을 돌린다(`tools/release.sh 0.1.0`).
2. 스크립트가 찍어 주는 명령으로 `main`과 태그를 푸시한다.
3. 태그가 [릴리스 workflow](#릴리스-workflow)를 시작한다. 끝나면 GitHub에 draft 릴리스가 있다.
4. draft의 글과 파일을 보고 GitHub에서 게시한다.

`tools/release.sh`는 커밋 둘과 그 사이의 태그를 만든다. 푸시는 하지 않는다.

| 만드는 것 | 내용 |
| --- | --- |
| 커밋 `Release: VERSION` | `Cargo.toml`의 버전이 `VERSION`이고 릴리스 날짜가 오늘이다. `Cargo.lock`도 따라 바뀐다 |
| 태그 `vVERSION` | 그 커밋 |
| 커밋 `Release: main carries NEXT-dev` | 버전이 다음 MINOR에 `-dev`를 붙인 것이고, 릴리스 날짜가 없다 |

- 작업 트리가 깨끗하지 않거나, 브랜치가 `main`이 아니거나, 태그가 이미 있거나, `VERSION`이 `MAJOR.MINOR.PATCH`가 아니거나 `main`의 버전보다 옛것이면 아무것도 바꾸지 않고 실패한다.
- 태그를 푸시하기 전에 workflow를 [dry run](#dry-run)으로 돌려 패키지가 만들어지는지 볼 수 있다.

## 릴리스 workflow

`.github/workflows/release.yml`은 `v*` 태그의 푸시로 시작한다.

| 작업 | 하는 일 |
| --- | --- |
| `version` | 태그가 릴리스인지 본다(`tools/release-check.sh`). 태그가 `v`와 `Cargo.toml`의 버전이 아니거나, 버전이 `-dev`이거나, 릴리스 날짜가 없으면 여기서 실패하고 패키지를 만들지 않는다 |
| `macos` | `tools/package-macos.sh`: Apple silicon과 Intel이 한 프로그램에 든 zip |
| `windows` | `tools/package-windows.sh`: zip과 setup.exe. Inno Setup 6이 러너에 없으면 설치한다 |
| `linux` | `tools/package-linux.sh`: x86_64와 aarch64의 tar.gz를 각 아키텍처의 러너에서 |
| `linux-test` | Linux 패키지를 그것이 지원하는 배포판의 컨테이너에서 확인한다(`tools/package-linux-test.sh`) |
| `checksums` | 모든 패키지의 `SHA256SUMS`와 릴리스의 글(`tools/release-notes.sh`) |
| `publish` | 패키지와 `SHA256SUMS`를 올린 draft 릴리스를 만든다. 태그일 때만 돈다 |

- Rust는 CI와 같이 `Cargo.toml`의 `rust-version`이다.
- 릴리스의 글은 직전 릴리스의 태그 뒤 커밋들의 제목을 `Area:`별로 묶은 것과, 릴리스마다 같은 안내(패키지가 서명되지 않은 것, 지원하는 Linux 배포판)다. 첫 릴리스에는 커밋 목록이 없다.
- 릴리스는 draft로 만든다. 게시는 workflow가 하지 않는다.
- 같은 태그의 draft가 이미 있으면 `publish`는 실패한다. 다시 돌리려면 그 draft를 지운다.
- 패키지는 서명하지 않는다. macOS의 앱은 ad hoc 서명이고 Apple의 공증을 받지 않으며, Windows의 프로그램과 setup.exe에는 서명이 없다([macOS](design/macos.ko.md), [Windows](design/windows.ko.md#배포)).

### Linux 패키지

- `tools/package-linux.sh`는 `cargo zigbuild`로 glibc 2.35에 맞춰 빌드한다. 러너의 glibc가 무엇이든 결과가 같아서, 한 프로그램이 Ubuntu 22.04, Debian 12, Arch Linux와 그 뒤 버전에서 돈다.
- 창이 쓰는 libwayland-client, libwayland-egl, libxkbcommon은 빌드하는 기계의 것에 링크하고, 프로그램이 도는 기계에서는 그 배포판의 것을 쓴다. EGL은 실행할 때 연다. 패키지에는 라이브러리를 넣지 않는다.
- 아키텍처마다 그 아키텍처의 러너에서 빌드한다. 링크할 라이브러리가 그 러너의 것이면 되고, 확인도 같은 러너의 컨테이너에서 한다.
- `linux-test`는 `ubuntu:22.04`, `debian:12`, `archlinux` 컨테이너에 [설치](install.ko.md#릴리스에서-설치)가 적은 실행 라이브러리만 설치하고 패키지를 확인한다. Arch Linux의 이미지는 x86_64뿐이다.
- NixOS는 이 패키지를 지원하지 않는다. 배포판이 두는 자리(`/lib64/ld-linux-x86-64.so.2`)에 로더가 없어 프로그램이 뜨지 않는다. NixOS는 flake로 설치한다.

### attestation

- `publish`는 패키지가 이 저장소의 workflow에서 만들어졌다는 GitHub의 artifact attestation을 만든다. 받은 파일은 `gh attestation verify FILE --repo joonhoekim/subline-terminal`로 확인한다.
- 저장소가 공개일 때만 만든다. 개인 계정의 비공개 저장소에는 attestation을 만들 수 없다.

### dry run

- workflow를 손으로 시작하면(Actions의 "Release" → Run workflow, 또는 `gh workflow run release.yml --ref BRANCH`) dry run이다.
- 패키지를 똑같이 만들고 확인해서 그 run의 artifact로 둔다. 릴리스와 attestation은 만들지 않는다.
- `version`은 버전을 확인하지 않는다. `-dev` 버전의 브랜치에서도 돈다.
