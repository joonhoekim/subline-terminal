#!/usr/bin/env bash
# tools/shot.sh on NixOS: builds the work tree in the flake's dev environment and gives the
# window libGL, as tools/dev.sh does. Arguments and environment as shot.sh's.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
nix develop --option warn-dirty false "$root#subline-terminal" -c cargo build --manifest-path "$root/Cargo.toml"
libgl=$(nix build --option warn-dirty false --no-link --print-out-paths --inputs-from "$root" nixpkgs#libGL)
export LD_LIBRARY_PATH="$libgl/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
exec "$root/tools/shot.sh" "$@"
