# Releasing

[← Design](design.md) · [한국어](releasing.ko.md)

How versions are numbered, and the order in which a release is made. How to install a release's packages is in [Install](install.md#installing-from-a-release), and how to check the scripts is in [Testing](testing.md#releases).

## Versions

The version is the `MAJOR.MINOR.PATCH` of semantic versioning. There is one, in the workspace's `Cargo.toml`, and all the programs and the packages have that version.

| Part | When it is raised |
| --- | --- |
| MAJOR | On an incompatible change: the CLI's commands, the format of `ls --json`, the setting keys. Or when a hot restart can no longer take over the sessions of the version before |
| MINOR | When a feature is added |
| PATCH | When there are only fixes |

- Before 1.0 anything may change in a MINOR too.
- Between releases `main` carries the next version with `-dev` (`0.2.0-dev`). A released version and the builds after it do not show as the same version.
- The protocol number (`proto::VERSION`) is an integer apart from the version. It is raised whenever the protocol changes, whatever the release ([Between the daemon and the terminal](design/protocol.md)).

### The release date

- `subline-terminal --version` prints the release date after a release's version: `subline-terminal 0.1.0 (2026-12-20, protocol …)`. A `-dev` version prints no date.
- The date is written as `date` under `[workspace.metadata.release]` in `Cargo.toml`, and the build script of `crates/terminal` reads it into the program.
- The time of the build is not used. The same source has to build the same program whenever it is built, and a Nix build has neither a clock nor `.git`.

## Making a release

1. On `main`, with a clean work tree, run `tools/release.sh VERSION` (`tools/release.sh 0.1.0`).
2. Push `main` and the tag with the command the script prints.
3. The tag starts [the release workflow](#the-release-workflow). When it ends there is a draft release on GitHub.
4. Read the draft's text and files, and publish it on GitHub.

`tools/release.sh` makes two commits and a tag between them. It pushes nothing.

| What it makes | What is in it |
| --- | --- |
| The commit `Release: VERSION` | The version in `Cargo.toml` is `VERSION` and the release date is today. `Cargo.lock` follows |
| The tag `vVERSION` | That commit |
| The commit `Release: main carries NEXT-dev` | The version is the next MINOR with `-dev`, and there is no release date |

- It changes nothing and fails when the work tree is not clean, the branch is not `main`, the tag is there already, or `VERSION` is not `MAJOR.MINOR.PATCH` or is older than the version of `main`.
- Before the tag is pushed, the workflow can be run as a [dry run](#dry-run) to see that the packages are made.

## The release workflow

`.github/workflows/release.yml` starts on the push of a tag `v*`.

| Job | What it does |
| --- | --- |
| `version` | Checks that the tag is a release (`tools/release-check.sh`). When the tag is not `v` and the version of `Cargo.toml`, the version is `-dev`, or there is no release date, it fails here and no package is made |
| `macos` | `tools/package-macos.sh`: a zip with Apple silicon and Intel in one program |
| `windows` | `tools/package-windows.sh`: a zip and a setup.exe. Inno Setup 6 is installed when the runner has none |
| `linux` | `tools/package-linux.sh`: a tar.gz for x86_64 and one for aarch64, each on a runner of its architecture |
| `linux-test` | Checks the Linux packages in containers of the distributions they support (`tools/package-linux-test.sh`) |
| `checksums` | `SHA256SUMS` of every package, and the release's notes (`tools/release-notes.sh`) |
| `publish` | Makes a draft release with the packages and `SHA256SUMS`. It runs for a tag only |

- Rust is `rust-version` in `Cargo.toml`, as in CI.
- The release's notes are the subjects of the commits after the tag of the release before, grouped by their `Area:`, and the notes every release has (the packages are not signed, the Linux distributions supported). The first release has no list of commits.
- The release is made as a draft. The workflow does not publish it.
- When there is a draft for the same tag already, `publish` fails. Delete that draft to run it again.
- The packages are not signed. The macOS app has an ad hoc signature and is not notarised by Apple, and the Windows programs and the setup.exe have no signature ([macOS](design/macos.md), [Windows](design/windows.md#distribution)).

### The Linux packages

- `tools/package-linux.sh` builds for glibc 2.35 with `cargo zigbuild`. The result is the same whatever glibc the runner has, so one program runs on Ubuntu 22.04, Debian 12, Arch Linux and the versions after them.
- The libwayland-client, libwayland-egl and libxkbcommon the window uses are linked from the machine that builds, and on the machine the programs run on they are that distribution's own. EGL is opened at run time. The package holds no libraries.
- Each architecture is built on a runner of that architecture. The libraries to link are then the runner's own, and the check runs in containers on the same runner.
- `linux-test` installs, in `ubuntu:22.04`, `debian:12` and `archlinux` containers, only the run-time libraries that [Install](install.md#installing-from-a-release) lists, and checks the package. The image of Arch Linux is x86_64 only.
- NixOS is not supported by these packages. It has no loader in the place distributions keep it (`/lib64/ld-linux-x86-64.so.2`), so the programs do not start. NixOS installs with the flake.

### Attestations

- `publish` makes GitHub's artifact attestations, which say that the packages were made by this repository's workflow. A downloaded file is checked with `gh attestation verify FILE --repo joonhoekim/subline-terminal`.
- They are made only when the repository is public. A private repository of a user account cannot have attestations.

### Dry run

- Started by hand (Actions, "Release" → Run workflow, or `gh workflow run release.yml --ref BRANCH`), the workflow is a dry run.
- It makes and checks the packages the same and keeps them as the run's artifacts. No release and no attestations are made.
- `version` does not check the version. It runs on a branch with a `-dev` version too.
