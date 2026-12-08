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
- Typing moves it sideways until the cursor shows. Going to a match does the same.
- On turning it on or off, what is shown returns to the bottom and the left end.

## Fonts

- The terminal gets the list of fonts and the system's default font itself (the font database and fontconfig).
- Setting the global font is the work of the desktop (subline and others). The terminal takes that result through fontconfig.
- Whether that result is used is the terminal's setting. When `font` is empty, the system's monospace font is followed.
- The system's monospace is the answer of `fc-match monospace`. This is because the monospace the font database reads from the fontconfig settings differs from fontconfig's answer.
- macOS and Windows have no system default, so the first of the built-in list that is installed is used. On Linux too this is done when fontconfig does not answer or the font it answers is not installed. When the font written in `font` is not installed, it is the same as when `font` is empty.
- The built-in list is, in order, JetBrains Mono, DejaVu Sans Mono, Noto Sans Mono, Liberation Mono, SF Mono, Menlo, Cascadia Mono, Consolas.
- A font family is monospace only when all of its faces are monospace.
- A character that the chosen font does not have is filled in by another font. The slanted faces of another font are not used. So a character filled in is always upright.
- Emoji are drawn with a colour emoji font when one is installed.
- A glyph wider than 1.2 times its cells is drawn shrunk to the width of the cells. This is so that it does not cover the next cell.
- The list of installed fonts is read once only. A newly installed font shows after the terminal is started again.

## Characters the terminal draws itself

- Box drawing (U+2500–257F), block (U+2580–259F) and powerline (U+E0B0–E0BF) characters are not taken from the font and are drawn to fit the cell. So there is no seam between cells.
- Of the powerline range, those drawn directly are U+E0B0–E0B4, E0B6, E0B8, E0BA, E0BC and E0BE. The font draws the rest.

## Emoji that join

- Flags (🇰🇷), emoji joined with ZWJ (👨‍👩‍👧) and emoji with a skin tone (👩🏽‍🚀) are divided into cells in the grid. When drawn they are joined into one glyph drawn at the first cell, and the other cells are left empty.
- The number of cells stays as it is. So it does not disagree with the width the program counts.
- They are not joined across rows.

## The contrast of selected text and matches

- Selected text and the text of a match are drawn in whichever of the text's own colour and the colour theme's background has the higher contrast (WCAG) on the colour behind it at that place (the selection colour, the colour that marks a match).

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
