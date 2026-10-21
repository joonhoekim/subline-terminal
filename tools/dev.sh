#!/usr/bin/env bash
# Builds the work tree in the flake's dev environment (NixOS) and opens a window on a daemon of
# its own, so the sessions in use stay on the installed one. Arguments go to subline-terminal.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)

nix develop --option warn-dirty false "$root#subline-terminal" -c cargo build --manifest-path "$root/Cargo.toml"

libgl=$(nix build --option warn-dirty false --no-link --print-out-paths --inputs-from "$root" nixpkgs#libGL)
export LD_LIBRARY_PATH="$libgl/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export SUBLINE_TERMINAL_SOCKET=${SUBLINE_TERMINAL_SOCKET:-$XDG_RUNTIME_DIR/subline-terminal-dev.sock}
exec "$root/target/debug/subline-terminal" "$@"
