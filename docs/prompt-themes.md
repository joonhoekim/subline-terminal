# Prompt themes

[← Design](design.md) · [Shell integration](design/shell-integration.md) · [한국어](prompt-themes.ko.md)

The format of the themes with which `subline-terminal prompt` draws bash's PS1. One theme is one TOML file: those the terminal has are `crates/core/themes/NAME.toml` (entered in `THEMES` of `crates/core/src/prompt.rs`), a theme of your own is `themes/NAME.toml` beside the settings file. The setting is `prompt.theme = "NAME"` (in the settings page ←→ changes it, and Enter chooses from a list in which the themes are drawn).

- The default `shell` is not a theme: the terminal draws nothing and leaves bash's prompt as it is.
- A theme of your own with the same name as a theme the terminal has is not read.
- When a theme that cannot be read (a file that is not there, a key that is not in the table below, a missing `about`, `style`, `segments` or `char`) is written in the settings, the setting does not take that value and says why.

## Format

| Key | Meaning | Value |
| --- | --- | --- |
| `about` | A one-line description (shown in the settings page and in the demo) | Text |
| `style` | The shape that joins the segments | `ribbon` (coloured bands, joined by arrows), `pill` (bands with round ends, apart), `text` (coloured text, with a separator) |
| `separator` | Between segments | ribbon: the joining character (default ``), pill: the gap (default a space), text: the gap (default ` · `) |
| `begin`, `end` | The shape of the very front and the very end of a ribbon | A character (default: none at the front, the joining character at the end) |
| `lines` | 1: one line, 2: the input line under the line of segments | 1 (default), 2 |
| `start`, `input_start` | Before the first line, before the mark character of the input line (`input_start` only when `lines` is 2) | Text (box characters and so on) |
| `space_before` | An empty line above the prompt | true, false (default) |
| `bold` | The segments of the text style and the mark character in bold (default) | true, false |
| `segments` | The segments and their order | `dir`, `git`, `status` (only after a failure), `duration` (only when it took 2 seconds or more), `time`, `session`, `host` (only over SSH) |
| `dir` | Shortening the folder | `full` (~/git/subline-terminal/crates), `short` (default. The folders on the way are their first character only, two characters when they begin with `.`: ~/g/s/crates), `base` (the last folder only: crates) |
| `char` | The mark before the cursor | Text |
| `[prefix]` | A prefix for each segment | For example: `git = "⎇ "`, `status = "✘ "` (default) |
| `[colors]` | For each segment `[text, background]` (for the text style `[text]`, and one text colour without an array will do), `char`, `char_error` (the mark character after a failure), `frame` (`start`, `input_start` and the separator of the text style) | 0–15 are the palette's named colours (they follow the terminal's colours), 16–255, or `"#rrggbb"`. Default: segments are text 0 on background 12, `char` 10, `char_error` 9, `frame` 8 |

The text of the segments: `git` is the branch name (the first seven characters of the commit when it is not on a branch), `session` the session's name, `host` `user@host`, `time` `HH:MM`, and `duration` has the forms `3.2s`, `2m 5s` and `1h 3m`. A segment name that is not in the table is not drawn.

The characters the terminal draws itself (fitting the cell even without a font): powerline ``–`` (arrows and chevrons), ``·`` (half circles), ``·``·``·`` (triangles), box drawing U+2500–257F (round corners included), blocks U+2580–259F. Other icons depend on the font (a Nerd Font is not assumed).

## Comparing

`subline-terminal prompt --demo [NAME…]` shows the themes one after another at the same three moments (an ordinary one inside git; a command that failed and took long; a deep folder outside git, entered over SSH). Without a name it is every theme but `shell`. The empty line of `space_before` is left out, and for a theme that cannot be read its reason is written. To see it on the screen:

```sh
THEMES=FOLDER SIZE=1200x900 tools/shot.sh out.png "$(printf 'clear; "$SUBLINE_TERMINAL_BIN" prompt --demo\r')"
```

The session's `SUBLINE_TERMINAL_BIN` is the `subline-terminal` beside the daemon, that is, the work tree's build. How to use `tools/shot.sh` is in [Testing](testing.md#screenshots).
