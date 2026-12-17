#!/usr/bin/env python3
"""Compare terminal settings on the same offline scenes (macOS and Metal)."""

import argparse
import html
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unicodedata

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
        if args.fonts:
            library = Path(home) / 'Library/Fonts'
            library.mkdir(parents=True)
            installed = Path.home() / 'Library/Fonts'
            if installed.is_dir():
                (library / 'installed').symlink_to(installed, target_is_directory=True)
            (library / 'samples').symlink_to(args.fonts.resolve(), target_is_directory=True)
            env['HOME'] = home
        folder.mkdir(parents=True, exist_ok=True)
        subprocess.run([binary, folder, str(args.width), str(args.height), str(args.scale), args.appearance], env=env, check=True)


def display_name(path):
    stem = re.sub(r'(?<=[a-z0-9])(?=[A-Z])', ' ', path.stem)
    words = re.sub(r'[-_.]+', ' ', stem).split()
    return ' '.join(word[:1].upper() + word[1:] for word in words) or path.stem


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('config', type=Path, nargs='*', help='compare settings TOMLs (one file is compared with the defaults)')
    p.add_argument('--fonts', type=Path, help='add fonts from this directory for this run only')
    p.add_argument('--out', type=Path, default=ROOT / 'target/design-lab', help='gallery folder (default: target/design-lab)')
    p.add_argument('--width', type=int, default=1024, help='logical width (default: 1024)')
    p.add_argument('--height', type=int, default=594, help='logical height (default: 594)')
    p.add_argument('--scale', type=int, choices=[1, 2], default=2)
    p.add_argument('--appearance', choices=['light', 'dark', 'neutral'], default='neutral', help='select a mode-specific theme')
    args = p.parse_args()
    if sys.platform != 'darwin':
        p.error('Design Lab needs macOS and Metal')
    if args.fonts and not args.fonts.is_dir():
        p.error(f'not a font directory: {args.fonts}')
    if not (480 <= args.width <= 2560 and 320 <= args.height <= 1600):
        p.error('use a width of 480–2560 and a height of 320–1600')
    builtins = [('Default', ''), ('Golden Tree Light', '[colors]\ntheme = "golden-tree-light"\n')]
    variants = builtins[:max(0, 2 - len(args.config))]
    labels = {name.casefold(): name for name, _ in variants}
    sources = set()
    for path in args.config:
        if not path.is_file():
            p.error(f'not a settings file: {path}')
        source = path.resolve()
        if source in sources:
            p.error(f'settings file given twice: {path}')
        sources.add(source)
        name = display_name(path)
        key = unicodedata.normalize('NFC', name).casefold()
        if key in labels:
            p.error(f'{path} and {labels[key]} share the label {name!r}; rename the settings file')
        labels[key] = path
        variants.append((name, path))
    variants = [('ab'[i] if i < 2 else f'v{i + 1}', name, config)
                for i, (name, config) in enumerate(variants)]
    binary = build()
    page = Path(__file__).with_suffix('.html').read_text(encoding='utf-8')
    gallery = args.out / 'index.html'
    with tempfile.TemporaryDirectory() as tmp:
        for slot, name, config in variants:
            print(f'{slot.upper()}  {name}', flush=True)
            draw(binary, config, Path(tmp) / slot, args)
        args.out.mkdir(parents=True, exist_ok=True)
        images = [(image, args.out / f'{image.parent.name}-{image.name}')
                  for image in Path(tmp).glob('*/*.png')]
        for output in [gallery, *(output for _, output in images)]:
            if output.is_symlink() or output.resolve() in sources:
                p.error(f'gallery output would overwrite a settings file or symlink: {output}')
        for image, output in images:
            output.write_bytes(image.read_bytes())
    page = page.replace('@size@', f'{args.width} × {args.height}　{args.scale}×　{args.appearance}')
    page = page.replace('@pixels@', f'{args.width * args.scale} {args.height * args.scale}')
    page = page.replace('@variants@', '\n  '.join(
        f'<option value="{slot}">{html.escape(name)}</option>' for slot, name, _ in variants
    ))
    gallery.write_text(page, encoding='utf-8')
    print(gallery.resolve().as_uri())


if __name__ == '__main__':
    try:
        main()
    except (subprocess.CalledProcessError, UnicodeError, OSError) as error:
        sys.exit(str(error))
