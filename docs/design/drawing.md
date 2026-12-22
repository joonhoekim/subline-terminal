# Drawing

[← Design](../design.md) · [한국어](drawing.ko.md)

The grid of cells (columns × rows) is the size the program sees, and the window shows that grid moved and zoomed by the pixel. Scrolling and pinch zoom change only the place looked at and do not change the grid.

What fingers and the mouse do is in [Input](input.md), pictures in [Pictures](pictures.md), and the layout of panes in [Panes](panes.md).

## Scrolling

- Scrolling is by the pixel. The page follows the finger exactly.
- When the finger is let go, the page glides at the speed it was let go at and stops by friction. When the finger stood still for more than 0.08 seconds before it was let go, it does not glide.
- Dragged past the end of the scrollback, the page moves only 0.35 times the finger, and on letting go a spring returns it to the end. The feel follows that of [subline](https://github.com/joonhoekim/subline).
- One step of the wheel and a move made with keys do not glide and go straight to that place.
- The terminal has its own scroll physics (`Scroller`). Scrolling the scrollback, the sideways move of unwrapped lines, and the sideways and vertical moves of a page under pinch zoom use the same physics.
- The finger's speed is measured by the times of the input events.

## Following the bottom and new output

- A pane that is at the bottom follows new output.
- A pane that is scrolled up stays at the place looked at, and a "New output" mark is shown at the lower right of the pane. The daemon sends with the screen the number of lines that new output pushed up, and the window looks that many lines further up ([Protocol](protocol.md)).
- Pressing the mark gives that pane the focus and goes to the bottom. At the bottom the mark goes away.
- Typing returns to the bottom.

### Where new output begins

- A thin line is drawn above the first row of the output the user cannot have seen: what came while no visible window showed the session, or while the user was away. Only the daemon knows every window, so the daemon decides the place and tells it with `Notice::New`, as rows up from the bottom.
- A window that is visible without the focus counts as seen. On a tiling desktop the user watches such a window while typing in another, and a line on each return would say nothing.
- Each pane tells whether it can be seen (`Request::Visible`). A folded pane and one behind a zoomed pane cannot. For the window, Wayland tells it with the `suspended` state of `xdg_toplevel`, macOS with the window's occlusion state, and Windows when the window is minimised. Many compositors do not send `suspended` for a window on another workspace. A window of which nothing is told is taken to be visible, so no line is drawn.
- The user is away when a window has the focus and was not used for `push.away_after` (`Presence::Unused`). When something else has the focus, the terminal cannot know whether they are at that, and takes them to be there. Sending states to the phone judges this the other way: there, nobody at a window is enough.
- The line stays until something is typed into the session. Taken away on return alone, it would be gone before it is read.
- It is not drawn over a full-screen program (alt screen). Such a screen is redrawn in place and has no beginning.

## Scrollbar

- It shows thin at the right edge of the pane while scrolling and while scrolled up. At the bottom it goes away 1.2 seconds after it last moved.
- It does not show when there is no scrollback or a full-screen program (alt screen) is up.
- It shows the prompts (OSC 133, [Shell integration](shell-integration.md)) and the matches as ticks. The places of the prompts are asked of the daemon when the bar comes up, and asked again every 0.5 seconds while it is up.
- Dragging the thumb or pressing the track goes to that place. Both the mouse and a finger do it.

## Pinch zoom

It is for working in small text and seeing only the part of interest larger. It zooms what is shown, not the font size, so the columns × rows stay as they are.

- The PTY size does not change. The program knows nothing of the zoom.
- While the pinch moves, what is already drawn is shown stretched. On letting go it is drawn again sharp at the text size of that scale.
- The scale is from 1 to 4 times. When it is near 1 on letting go (less than 1.05 times), it returns to 1.
- The point that was under the middle of the two fingers when the pinch started stays under it.
- A zoomed page does not go outside its pane.
- Each pane has its own zoom. A pinch belongs to the pane it started in.
- One finger while zoomed, the double tap and the trackpad's pinch are in [Input](input.md).

## Unwrapping lines

`toggle-wrap` (default Ctrl+Shift+G) and the setting `wrap` (default `true`: shown wrapped) set whether lines longer than the window are shown wrapped or whole.

- The width the program sees (the PTY) is left as it is. The program does not know of the change.
- The daemon sends a screen in which only the lines the terminal wrapped because they overflowed are joined. It is turned on and off for each pane's connection with `Request::Unwrap`.
- `toggle-wrap` changes only the pane that has the focus. The setting `wrap` is the starting value of a new pane, and when the value changes every open pane follows.
- A joined line shows up to 2000 cells. Past that it is cut.
- The scroll position, find, the prompts and a command's output are counted in joined lines.
- Lines the program itself printed as separate lines, and the screen of a full-screen program, are not unwrapped.
- While unwrapped, it also moves sideways. A finger moves it sideways when the finger's first movement is sideways, and the mouse moves it with the horizontal wheel or Shift+wheel.
- While it moves and while it stays moved, a horizontal bar shows at the bottom of the pane, and it can be dragged. Back at the left end, it goes away after 1.2 seconds.
- While a line is typed it follows the cursor sideways, so that the cursor shows. After Enter it follows as far as the next line and not the output after it. Moved sideways by hand, it stays there until something is typed. Going to a match moves it until the match shows.
- On turning it on or off, what is shown returns to the bottom and the left end.

## Fonts

- The font database includes `fonts` beside the settings file. Fonts for the terminal alone need no system installation.
- At integer multiples of 16 physical pixels, aligned NeoDunggeunmo glyphs use a 16-pixel mask enlarged by pixel replication. A mask with intermediate coverage uses the normal raster at the requested size instead. Fallback glyphs keep their own raster.
- The terminal gets the list of fonts and the system's default font itself (the font database and fontconfig).
- Setting the global font is the work of the desktop (subline and others). The terminal takes that result through fontconfig.
- Whether that result is used is the terminal's setting. When `font` is empty, the system's monospace font is followed.
- The system's monospace is the answer of `fc-match monospace`. This is because the monospace the font database reads from the fontconfig settings differs from fontconfig's answer.
- macOS and Windows have no system default, so the first of the built-in list that is installed is used. On Linux too this is done when fontconfig does not answer or the font it answers is not installed. When the font written in `font` is not installed, it is the same as when `font` is empty.
- The built-in list is, in order, JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono, SF Mono, Menlo, Cascadia Mono, Consolas.
- A font family is monospace only when all of its faces are monospace.
- A character that the chosen font does not have is filled in by another font. The slanted faces of another font are not used. So a character filled in is always upright.
- Emoji are drawn with a colour emoji font when one is installed. Unicode sets the default presentation. VS15 requests text and VS16 requests emoji for an emoji base.
- A glyph wider than 1.2 times its cells is drawn shrunk to the width of the cells. This is so that it does not cover the next cell.
- The list of installed fonts is read once only. A newly installed font shows after the terminal is started again.

When `ui.font` names an installed family, labels such as the top bar and pane titles, the sidebar heading and session names are shaped as whole lines. They use the font's advances and kerning and shrink to fit the space reserved for them. Hit areas and terminal cells keep their sizes. Without that family the labels follow the terminal grid, except in the `editorial` and `workstation` [sidebars](sidebar.md), which use a sans serif for titles.

## Characters the terminal draws itself

- Box drawing (U+2500–257F), block (U+2580–259F) and powerline (U+E0B0–E0BF) characters are not taken from the font and are drawn to fit the cell. So there is no seam between cells.
- Of the powerline range, those drawn directly are U+E0B0–E0B4, E0B6, E0B8, E0BA, E0BC and E0BE. The font draws the rest.

## Emoji that join

- Flags (🇰🇷), emoji joined with ZWJ (👨‍👩‍👧) and emoji with a skin tone (👩🏽‍🚀) are divided into cells in the grid. When drawn they are joined into one glyph drawn at the first cell, and the other cells are left empty.
- The number of cells stays as it is. So it does not disagree with the width the program counts.
- They are not joined across rows.

## The contrast of selected text and matches

- Selected text and the text of a match are drawn in whichever of the text's own colour and the colour theme's background has the higher contrast (WCAG) on the colour behind it at that place (the selection colour, the colour that marks a match).

## The least contrast of text

- Text whose contrast (WCAG) with what is behind it is lower than `text.minimum_contrast` is mixed with white or black, no further than it takes to have that contrast. Text lighter than what is behind it tries white first. When neither gets there, it is drawn in whichever of white and black has the higher contrast.
- Shapes that fill a cell (block characters, box drawing, powerline) and pictures are left alone. Their colours are not text to read but surfaces that join the background of the next cell.
- With 1 (the default) nothing is computed.

## Colour themes and the OS's light or dark mode

- Three keys set the colour theme: `colors.theme`, `colors.theme_light` and `colors.theme_dark`.
- When the OS is in light mode the theme of `colors.theme_light` is used, in dark mode that of `colors.theme_dark`. When that key is not there or the OS's mode is not known, the theme of `colors.theme` is used. This document calls the one so chosen "the theme in use".
- Writing one of the two alone is enough. With `colors.theme = "paper"` and `colors.theme_dark = "golden-tree-dark"`, it is paper when light and golden-tree-dark when dark. A file that writes only `colors.theme` has that theme whatever the mode.
- There is no switch for following the mode. Writing the pair is saying that it is followed, and on a platform that does not know the mode the same file runs with `colors.theme`.
- When the OS's mode changes, open windows follow at once. They read the settings again as when the file changes, and tell the sessions the new colours.
- Colours written by hand in `[colors]` go over the theme in use, whichever it is. To have different colours for each mode, make a theme of one's own for each mode.
- The colours on the settings page (`colors.foreground`…`colors.palette.15`) are the theme in use's. Changed, they are written into the theme in use. When it is a carried theme, `NAME-custom` is made and the key that set the theme in use (`colors.theme_dark` and the like) is changed to that name.
- On the settings page, when `colors.theme_light` or `colors.theme_dark` is not there, the value of `colors.theme` is shown dim. This is because that is the theme used in that mode. Enter opens the same list of themes as `colors.theme`, and Delete removes the key.
- A theme chosen in the command palette is written to the key that set the theme in use. This is so that the theme chosen shows in the window at once.
- When a theme of one's own is renamed or removed, whichever of the three keys names it follows.
- The preview in the list of themes shows the chosen theme whatever the mode. When the mode changes during a preview, the previewed theme stays, and the new mode's theme shows once the preview ends. A preview is what the user chose to look at now, and a mode that turns by itself at dusk does not take it away. While a colour is being chosen or typed, that colour shows over the new mode's theme.

| Platform | Where the mode is read | When a change is known |
| --- | --- | --- |
| macOS | The app's and the view's `effectiveAppearance`. The nearer of Aqua and Dark Aqua (high contrast is one of the two as well) | The view's `viewDidChangeEffectiveAppearance` |
| Windows | `AppsUseLightTheme` in the registry key `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`. 0 is dark mode; no value is not known | Read again at every `WM_SETTINGCHANGE` |
| Linux | `color-scheme` of `org.freedesktop.appearance`, told by the XDG desktop portal on the session bus (`org.freedesktop.portal.Settings`). 1 is dark mode and 2 is light mode; any other value, and no portal, is not known | The portal's signal `SettingChanged`. Read again when the portal starts |

## Choosing a colour

On the settings page, Enter on a colour (`colors.foreground`, `colors.background`, `colors.cursor`, `colors.selection`, the 16 colours), or a press on the chosen colour once more, opens choosing a colour. It is for refining a theme a little at a time.

- Choosing a colour is also the line where that colour is typed. The line shows `Value › #rrggbb`, and deleting and typing the hex value is as it is without the picker. Once what is typed reads as a colour, the bars move to that colour.
- There are three bars: lightness (L), chroma (C) and hue (H). They are OKLCH's values. OKLCH is a colour space made so that the same distance looks like about the same difference to the eye, so a step looks alike from any colour. In HSL the same step looks very different in yellow and in blue.
- The terminal converts between OKLab or OKLCH and sRGB itself.

| Bar | Range | One step of ←→ | With Shift |
| --- | --- | --- | --- |
| Lightness | 0 to 1 | 0.01 | 0.05 |
| Chroma | 0 to 0.33 (the deepest colours of sRGB are about 0.32) | 0.005 | 0.025 |
| Hue | 0 to 360° (round) | 2° | 10° |

The bars:

- ↑↓ choose a bar, and ←→ move the chosen bar's value.
- A bar is a strip that colours its range cell by cell. A cell's colour is the colour with the other two values as they are now. The cell of the present value has a `┃` mark.
- Pressing a cell of a bar with the pointer or a finger gives that value, and dragging while pressed follows. A finger takes the bar as it touches it, so a drag begun on a bar does not scroll the page.

Colours outside sRGB:

- OKLCH's three values make colours sRGB does not have too. Such a colour is brought into sRGB by reducing its chroma at the same lightness and hue. Lightness and hue are what the eye sees first.
- The cells of a bar outside sRGB are drawn with `░`. Where the reducing begins shows.
- The picker keeps the three values chosen. While the lightness moves the chroma may be reduced, and where it can be brought back it returns to the chroma chosen. While it is reduced, the value actually used shows beside the chroma's (`→ 0.120`).
- A grey (chroma 0) has no hue. When the colour typed is a grey, the hue keeps its value before.

What shows beside the bars:

- The present colour's hex value.
- The contrast (WCAG, `4.8:1`) against the background. For the background itself, against the foreground.
- When the contrast is under its threshold, a yellow `⚠` is put beside it. It is 4.5 for the foreground and the background (WCAG's normal text), and 3 for the cursor and the 16 colours (WCAG's large text and what is not text). The 16 colours are used for emphasis, so 3 is used.
- The selection has no threshold. The text over it is drawn in whichever has the higher contrast ([The contrast of selected text and matches](#the-contrast-of-selected-text-and-matches)).

Keeping and putting back:

- While a value moves, the whole window and the page show the colour. Nothing is written to the file.
- Enter keeps the colour. It is written the same way as a colour typed ([Colour themes and the OS's light or dark mode](#colour-themes-and-the-oss-light-or-dark-mode): the theme in use, `NAME-custom` when it is a carried theme, and the key that set that theme).
- Esc, and pressing another entry, go back to the colour before it was opened.

Keys:

- ↑↓←→ are `settings-color-up`, `settings-color-down`, `settings-color-less` and `settings-color-more` in `[keys]`, keys of the settings page in the Keys group of the settings.
- A key pressed with Shift, when no key is bound with Shift that way, does what the key without Shift does by a big step. It is the same rule as resizing panes.
- Enter, Esc and Backspace cannot be changed ([Keys](keys.md#the-keys-of-each-screen)).

Where:

- On a wide page (72 cells or more) it is drawn in the chosen entry's column at the right; on a narrow one over the bottom rows of the list.

## Fractional scale

- On Linux, when the compositor gives a fractional scale (`wp_fractional_scale_v1`, viewporter), it is drawn at buffer scale 1 on the pixels of that scale and fitted to the window's size with the viewport.

## Frames

- A frame (`scene::Frame`) has, for each pane, the vertices, the pictures, the transform, the clip, and whether to smooth when drawn stretched (`smooth`).
- The three backends (GLES, Metal, Direct3D 11) draw by changing the scissor and the transform for each pane. Inside a pane the order is the cells' backgrounds, the pictures, then the text and the rest.
- After that the headers, the borders, the dimming cover, the place a drop would go, the sidebar and the labels are drawn over the whole window. These are not zoomed.
- A picture's texture is told apart by (pane, picture id).
- The sharp text size of pinch zoom is set for each pane. Only a pane whose scale is not 1 adds text of its own size to the glyph atlas.

## The glyph atlas

- The glyph atlas is one texture with a side of 2048 pixels.
- The glyph atlas is not emptied in the middle of making a frame. This is because, emptied in the middle, the text drawn earlier in that frame would point at places that were erased.
- When there is no room, that character is passed over and the frame is marked. After the whole frame is made, the atlas is emptied and the frame is made once more.
- When there is still no room, a pane under pinch zoom is drawn stretched from text of the default size. It stays so until the scale or the text size changes.
