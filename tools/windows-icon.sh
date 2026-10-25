#!/usr/bin/env bash
# Draws crates/terminal/icon/subline-terminal.ico, the programs' icon on Windows, from the SVG:
# each size drawn at its own (resvg: cargo install resvg), packed by Pillow.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
sizes=(16 20 24 32 40 48 64 256)
for size in "${sizes[@]}"; do
    resvg -w "$size" -h "$size" "$root/tools/io.github.joonhoekim.SublineTerminal.svg" "$work/$size.png"
done
python - "$work" "$root/crates/terminal/icon/subline-terminal.ico" "${sizes[@]}" << 'PY'
import sys
from PIL import Image
work, out, sizes = sys.argv[1], sys.argv[2], [int(s) for s in sys.argv[3:]]
images = [Image.open(f"{work}/{s}.png").convert("RGBA") for s in sizes]
images[-1].save(out, sizes=[(s, s) for s in sizes], append_images=images[:-1])
PY
rm -rf "$work"
