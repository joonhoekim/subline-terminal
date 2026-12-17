#!/usr/bin/env python3
"""Compare two terminal settings on the same offline scenes (macOS and Metal)."""

import argparse
import html
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]


def build():
    command = ['cargo', 'build', '--example', 'design-lab', '--message-format=json-render-diagnostics']
    messages = subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout
    for message in map(json.loads, messages.splitlines()):
        if message.get('executable') and message['target']['name'] == 'design-lab':
            return message['executable']
    raise SystemExit('Cargo did not report the Design Lab executable')


def draw(binary, config, folder, args):
    with tempfile.TemporaryDirectory() as home:
        settings = Path(home) / 'subline-terminal' / 'config.toml'
        settings.parent.mkdir()
        if isinstance(config, Path):
            colours = config.parent / 'colors'
            if colours.is_dir():
                settings.with_name('colors').symlink_to(colours.resolve(), target_is_directory=True)
            config = config.read_text(encoding='utf-8')
        settings.write_text(config, encoding='utf-8')
        env = dict(os.environ, XDG_CONFIG_HOME=home, LC_ALL='C')
        folder.mkdir(parents=True, exist_ok=True)
        subprocess.run([binary, folder, str(args.width), str(args.height), str(args.scale), args.appearance], env=env, check=True)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('config', type=Path, nargs='*', help='one TOML file against the defaults, or two against each other')
    p.add_argument('--out', type=Path, default=ROOT / 'target/design-lab', help='gallery folder (default: target/design-lab)')
    p.add_argument('--width', type=int, default=1024, help='logical width (default: 1024)')
    p.add_argument('--height', type=int, default=594, help='logical height (default: 594)')
    p.add_argument('--scale', type=int, choices=[1, 2], default=2)
    p.add_argument('--appearance', choices=['light', 'dark', 'neutral'], default='neutral', help='select a mode-specific theme')
    args = p.parse_args()
    if sys.platform != 'darwin':
        p.error('Design Lab needs macOS and Metal')
    if len(args.config) > 2:
        p.error('give at most two settings files')
    if not (480 <= args.width <= 2560 and 320 <= args.height <= 1600):
        p.error('use a width of 480–2560 and a height of 320–1600')
    variants = [('Default', ''), ('Golden Tree Light', '[colors]\ntheme = "golden-tree-light"\n')]
    for i, path in enumerate(args.config, 2 - len(args.config)):
        variants[i] = (path.name, path)
    binary = build()
    page = Path(__file__).with_suffix('.html').read_text(encoding='utf-8')
    with tempfile.TemporaryDirectory() as tmp:
        for slot, (name, config) in zip('ab', variants):
            print(f'{slot.upper()}  {name}', flush=True)
            draw(binary, config, Path(tmp) / slot, args)
        args.out.mkdir(parents=True, exist_ok=True)
        for image in Path(tmp).glob('*/*.png'):
            (args.out / f'{image.parent.name}-{image.name}').write_bytes(image.read_bytes())
    page = page.replace('@size@', f'{args.width} × {args.height}　{args.scale}×　{args.appearance}')
    page = page.replace('@a@', html.escape(variants[0][0])).replace('@b@', html.escape(variants[1][0]))
    gallery = args.out / 'index.html'
    gallery.write_text(page, encoding='utf-8')
    print(gallery.resolve().as_uri())


if __name__ == '__main__':
    try:
        main()
    except (subprocess.CalledProcessError, UnicodeError, OSError) as error:
        sys.exit(str(error))
