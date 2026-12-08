# License and notices

## License

subline-terminal is free software under the GNU General Public License, version 3 or (at your option) any later version (GPL-3.0-or-later). The full text is in [LICENSE](LICENSE). The documentation and the website in this repository are under the same license.

## Trademarks

Apple, macOS and Mac are trademarks of Apple Inc. Microsoft and Windows are trademarks of the Microsoft group of companies. Claude and Claude Code are trademarks of Anthropic, PBC. GitHub is a trademark of GitHub, Inc. Other product and company names are trademarks of their owners. They are used only to name the systems subline-terminal runs on, the programs it works with and the origin of a colour theme; subline-terminal is not affiliated with or endorsed by any of them.

## Built on

- [alacritty_terminal](https://github.com/alacritty/alacritty) (Apache-2.0): the daemon reads what a session's programs write with it.
- The other Rust dependencies and their licenses are listed in `Cargo.lock`. `tools/notices.sh OUT TARGET...` writes them with the text of each license for the targets named (it runs [cargo-about](https://github.com/EmbarkStudios/cargo-about) with `about.toml` and `tools/notices.hbs`). The macOS and Windows packages carry that file as `THIRD-PARTY-NOTICES.txt`, each for its own targets.
- The website is built with open-source packages; their license texts are in `third-party-licenses.txt` on the site.

## Derived material

- `crates/daemon/src/event_loop.rs` is adapted from `src/event_loop.rs` of alacritty_terminal 0.26 (Apache-2.0, Copyright 2020 The Alacritty Project). The file's header says what was changed. The license is in [LICENSES/Apache-2.0.txt](LICENSES/Apache-2.0.txt).
- `MARKS` in `crates/proto/src/wire/image.rs` is the list of row and column diacritics of the kitty graphics protocol, the same code points in the same order as `gen/rowcolumn-diacritics.txt` of [kitty](https://github.com/kovidgoyal/kitty) (GPL-3.0). That file is made from `UnicodeData.txt` of Unicode 6.0.0.
- The colour themes below hold colour values of other projects.

## Bundled colour themes

The themes in `crates/core/colors` are built into the program. Each holds a background, a foreground, a cursor colour, a selection colour and sixteen palette colours.

"From" names the file a theme's values were taken from. "Palette by" is written where that file was not recorded: the values were compared with the file named and are the same, but for the colours noted. The copyright notices and the MIT license text these projects ask to be kept are in [LICENSES/colour-themes.txt](LICENSES/colour-themes.txt), which the packages carry in `THIRD-PARTY-NOTICES.txt`.

| Theme | Source | License |
| --- | --- | --- |
| `catppuccin-mocha`, `catppuccin-latte` | Palette by [Catppuccin](https://github.com/catppuccin/wezterm): `dist/catppuccin-mocha.toml`, `dist/catppuccin-latte.toml`. The selection is the palette's lavender. | MIT |
| `catppuccin-macchiato`, `catppuccin-frappe` | From [catppuccin/wezterm](https://github.com/catppuccin/wezterm) `dist/catppuccin-macchiato.toml`, `dist/catppuccin-frappe.toml` | MIT |
| `dracula` | Palette by [Dracula Theme](https://github.com/dracula/kitty): `dracula.conf` | MIT |
| `nord` | Palette by [Nord](https://github.com/nordtheme/alacritty): `src/nord.yaml` | MIT |
| `gruvbox-dark`, `gruvbox-light` | Palette by [gruvbox](https://github.com/morhetz/gruvbox): `colors/gruvbox.vim` | MIT/X11 as its README says; the repository has no license file |
| `solarized-dark`, `solarized-light` | Palette by [Solarized](https://github.com/altercation/solarized): the values in its README. In the dark theme bright black is base01. | MIT |
| `tokyo-night` | Palette by [tokyonight.nvim](https://github.com/folke/tokyonight.nvim): `extras/kitty/tokyonight_night.conf` as of v1.0.0 | Apache-2.0 |
| `tokyo-night-storm`, `tokyo-night-day` | From [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) `extras/kitty/tokyonight_storm.conf`, `extras/kitty/tokyonight_day.conf` | Apache-2.0 |
| `one-dark` | Palette by Atom's [one-dark-syntax](https://github.com/atom/one-dark-syntax): the hsl values of `styles/colors.less`. Palette 0, the selection and bright white are not from it. | MIT |
| `one-light` | From Atom's [one-light-syntax](https://github.com/atom/one-light-syntax) `styles/colors.less`, its hsl values; the yellow is not one of them. The selection is that of [kitty-themes](https://github.com/kovidgoyal/kitty-themes) `themes/AtomOneLight.conf`. | MIT |
| `rose-pine` | Palette by [Rosé Pine](https://github.com/rose-pine/kitty): `dist/rose-pine.conf` | MIT |
| `rose-pine-moon`, `rose-pine-dawn` | From [rose-pine/kitty](https://github.com/rose-pine/kitty) `dist/rose-pine-moon.conf`, `dist/rose-pine-dawn.conf`; the cursor is the text colour | MIT |
| `everforest` | Palette by [Everforest](https://github.com/sainnhe/everforest): the dark medium palette in `palette.md` | MIT |
| `everforest-light` | From [alacritty-theme](https://github.com/alacritty/alacritty-theme) `themes/everforest_light_medium.toml`; the cursor and bright black from [kitty-themes](https://github.com/kovidgoyal/kitty-themes) `themes/everforest_light_medium.conf`. The palette is Everforest's. | MIT (Everforest), Apache-2.0 (alacritty-theme) |
| `kanagawa` | From [rebelot/kanagawa.nvim](https://github.com/rebelot/kanagawa.nvim) `extras/kitty/kanagawa.conf` | MIT |
| `nightfox` | From [EdenEast/nightfox.nvim](https://github.com/EdenEast/nightfox.nvim) `extra/nightfox/kitty.conf` | MIT |
| `night-owl` | From [sdras/night-owl-vscode-theme](https://github.com/sdras/night-owl-vscode-theme) `themes/Night Owl-color-theme.json` | MIT |
| `ayu-dark`, `ayu-light` | From [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) `kitty/Ayu.conf`, `kitty/Ayu Light.conf`, but for the selection. The palette is [ayu](https://github.com/ayu-theme/ayu-colors)'s. | MIT |
| `github-dark`, `github-light` | From [kitty-themes](https://github.com/kovidgoyal/kitty-themes) `themes/GitHub_Dark.conf`, `themes/GitHub_Light.conf`, which name GitHub as the author and MIT as the license. The light theme's selection is from [alacritty-theme](https://github.com/alacritty/alacritty-theme) `themes/github_light.toml`. | MIT, Apache-2.0 (alacritty-theme) |
| `monokai` | From [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) `kitty/Monokai Classic.conf`; the selection from [monokai.tmbundle](https://github.com/textmate/monokai.tmbundle) `Themes/Monokai.tmTheme`. Monokai is by Wimer Hazenberg. | No license found for the palette. The collection is MIT and leaves each theme's license to its author; monokai.tmbundle has no license file. |
| `material` | From [iTerm2-Color-Schemes](https://github.com/mbadolato/iTerm2-Color-Schemes) `kitty/Material Darker.conf`. The palette is the Darker variant of Material Theme by Mattia Astorino. | No license found for the palette. The collection is MIT and leaves each theme's license to its author; Material Theme's own repository is no longer public. |

## Projects that informed the design

subline-terminal's design looked at these projects for ideas and for how others solved the same problems. Apart from what is listed under Derived material, no code was taken from them.

| Project | License | What it informed |
| --- | --- | --- |
| [tmux](https://github.com/tmux/tmux) | ISC | sessions that outlive their windows, reached by `new`, `ls` and `attach`; the commands and formats the `tmux` stand-in of `subline-terminal claude` answers |
| [kitty](https://github.com/kovidgoyal/kitty) | GPL-3.0 | the keyboard protocol and the graphics protocol; notifications (OSC 99) and those of finished commands, paste protection, hints, shell integration over ssh, output into an editor. No code was taken; the diacritics list is under Derived material. |
| [Ghostty](https://github.com/ghostty-org/ghostty) | MIT | notifications of finished commands, paste protection, shell integration over ssh, output into an editor |
| [Alacritty](https://github.com/alacritty/alacritty) | Apache-2.0 | hints, selecting text with the keyboard |
| [Windows Terminal](https://github.com/microsoft/terminal) | MIT | paste protection, selecting text with the keyboard |
| [Tabby](https://github.com/Eugeny/tabby) | MIT | paste protection, links on file paths |
| [Zellij](https://github.com/zellij-org/zellij) | MIT | a program's status, the key to a session that waits, the `wait` command, output into an editor |
| [Warp](https://github.com/warpdotdev/warp) | AGPL-3.0 (its UI framework crates MIT) | notifications of finished commands, shell integration over ssh, actions on one command and its output. No code was taken. |
| [cmux](https://github.com/manaflow-ai/cmux) | GPL-3.0-or-later (its server parts BUSL-1.1) | a program's status and notes in the sidebar, the key to a session that waits, the `wait` command. No code was taken. |
| [Kaku](https://github.com/tw93/Kaku) | MIT | a program's status, the key to a session that waits, the `wait` command, links on file paths |
| [herdr](https://github.com/herdrdev/herdr) | Apache-2.0 | a program's status and notes in the sidebar, the `wait` command |
| [orca](https://github.com/stablyai/orca) | MIT | a program's status and notes in the sidebar |
| [powerline](https://github.com/powerline/powerline) | MIT | the separator glyphs (U+E0B0–E0BF), which the terminal draws itself and the prompt themes use |
| [subline](https://github.com/joonhoekim/subline) | GPL-3.0-or-later | scrolling that follows the finger and springs when let go, the icon's dot grid; the window tests run in a headless subline |
