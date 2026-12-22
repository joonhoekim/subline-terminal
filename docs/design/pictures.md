# Pictures

[← Design](../design.md) · [한국어](pictures.ko.md)

subline-terminal takes the kitty graphics protocol. It is the protocol that fastfetch, yazi, chafa and timg use. A picture is bound to cells, so it scrolls as text does, stays in the scrollback, and passes through a hot restart with its session.

Sixel (DCS q) and iTerm2 inline files (OSC 1337 with `inline=1`) use the same picture store and cells.

- Single-file iTerm2 transfers use the same image formats as local previews. Sizes may be in cells, pixels, percentages or auto. No file is written to disk.
- Sixel uses a 256-entry palette. The primary device attributes reply includes 4 for Sixel support. Repainting a column counts toward the decoding budget.
- Both formats accept sequences up to 8 MiB. The usual pixel and session storage limits apply.

## Local image links

With `pictures.link_previews` on (the default), the window looks for up to four distinct image destinations from the bottom of the focused screen. A local OSC 8 file URL takes precedence over its label. Visible absolute paths also work. The window uses no program history or hooks. A remote connection or a foreground ssh or mosh session disables the lookup.

One background job per window checks both the written and resolved paths against the session folder or `~/Pictures/Subline`. The same decoder as the image command limits each file to 32 MiB and 16 × 2²⁰ pixels. The window keeps up to 64 MiB of decoded link previews. It discards results when the session or destinations change. The thumbnails use empty cells only and never enter the PTY, screen capture text or scrollback.

## Captured commands

The `image` command checks the bytes before writing anything. On a terminal it sends a static PNG in its original form (`f=100`). For the other [supported formats](../guide.md) it sends the decoded RGBA pixels and dimensions (`f=32`, `s`, `v`). This also works when a file has no name. Animated images contribute one frame.

When stdout is a pipe or file, the local `image` command puts the validated dimensions and RGBA pixels in a private temporary file beside the daemon socket. Only the focused session's window can collect it. A workbench holds a lock naming its attached session so the window can also check that session. Remote connections do not take part.

The command publishes the file under a random name with a shared lock. The window checks the lock, dimensions and length, then removes the file to acknowledge receipt. A timeout removes the offer. The window keeps the pixels with its clickable thumbnails. They never enter the session's input or scrollback.

## Pictures are bound to cells

- When the daemon places a picture, it writes kitty's Unicode placeholder (U+10EEEE) in the cells of that place. A cell's combining characters say the row and the column inside the picture, and its foreground says the lower 24 bits of the picture id. When the id is over 24 bits, a third combining character says the upper 8 bits.
- So scrolling, the scrollback, cutting the screen, the dump and hot restart carry the picture with the cells.
- When the primary screen narrows, the daemon cuts picture cells at the new right edge before it wraps text, including in scrollback. The original pixels remain available to the viewer. Widening the screen needs a redraw by the program to fill the missing cells.
- A placeholder the program wrote itself (`U=1`) is shown in the same way.
- The format of a cell (`Cell`) has nothing for pictures. The combining characters go in `extra`.

## The daemon reads the graphics commands

- The parser (`alacritty_terminal`) drops APC. So the daemon picks the graphics commands out of the PTY's output itself.
- Placing a picture needs the cursor of that moment and `&mut Term`. So the daemon has the loop that reads the PTY (`EventLoop`), interprets up to the graphics command, writes the cells into the locked Term and goes on.
- Turning a graphics command into the bytes of placeholders and putting them into the output stream is not done. This is because the SGR cannot be put back, and with the cursor's column unknown the text would wrap at the right end.
- A graphics command inside synchronized output ends that update early. This is so that the picture is placed at the cursor of the text before it.

## Kitty commands

| What | What is taken |
| --- | --- |
| Transmission | `t=d`, `t=f`, `t=t` |
| Format | `f=24`, `f=32`, `f=100` (PNG) |
| Chunks | `m=1` |
| Compression | `o=z` (zlib) |
| Sending only | `a=t` (also when there is no `a`) |
| Placing | `a=T`, `a=p` |
| Deleting | `a=d` |
| Query | `a=q` |

- Only a command that gave an id (`i`) or a number (`I`) is answered. Deleting is not answered. With `q=1` an answer of success is not made, and with `q=2` no answer is made.
- A picture sent in chunks is answered once, at the last chunk.
- A transmission that gave `i` and `I` together is refused (`EINVAL`).
- A picture named by a number (`I`) is the newest of those sent with that number.
- When the client that last used the session is a client attached by bytes ([passthrough attach](attach-here.md)), no answer is made. This is because the outer terminal answers.
- To a picture sent without an id the daemon gives an id that is not in use, going down from 0xFFFFFF. This is because an id larger than that can be written in a cell only with the third combining character.
- With `C=1` the cursor stays in its place after the placing. Otherwise the cursor goes just after the picture on its last row. When the picture reached the right end, it goes to the start of the next row.
- Transmission by shared memory (`t=s`) is not taken (`ENOTSUP`).
- Animated pictures, and laying a picture under the text (`z` < 0), are not there ([Roadmap](../roadmap.md)).

## Reading from a file

- Only an absolute path is taken. It is judged by the path after symbolic links are resolved.
- `t=f` refuses what is under `/proc`, `/sys` and `/dev` (`EPERM`).
- `t=t` takes only a file that is under the temporary folder, `/tmp`, `/var/tmp` or `/dev/shm` and has `tty-graphics-protocol` in its path (otherwise `EPERM`). It is deleted after it is read.
- When `S` (the size) and `O` (the starting position) are given, only that part of the file is read.

## Caps

- One picture is taken up to 16 × 2²⁰ (about 16 million) pixels. Past that it is refused with `EFBIG`.
- The data of one picture is read up to 90 MB (the base64 gathered from the chunks, the file, what zlib unpacks to). Past that it is `EFBIG`. When one graphics command is over 90 MB, that command is dropped and not answered.
- Keep the decoded pixels for the viewer. A picture whose RGBA bytes would leave less than 64 bytes for the notice in a 64 MiB frame is reduced by a whole-number factor. A texture wider or taller than the device supports is reduced for drawing.
- Each session keeps up to 64 MB.
  - Past a quarter of it, the pictures that no cell points at are dropped, the oldest first. While a full-screen program is up, the pictures of the screen under it are not dropped.
  - Past 64 MB, pictures that show are dropped too, the oldest first.
  - The picture just received is not dropped.
  - Pictures are dropped only when a picture is received.

## The number of cells

- Without `c` and `r` it is the picture's pixels ÷ the cell's pixels (rounded up).
- When only one is given, the other follows the picture's ratio.
- The cell's pixels are what the window told. When the window has not told them, a cell is counted as 8×16.
- Columns and rows both go up to 297 (the number the placeholder's combining characters can count).
- Columns past the right end are cut. Past the bottom end, the screen is scrolled up.
- Placed with `U=1`, no cells are written and only the number of cells is remembered.
- A picture is drawn stretched over the cells it is placed in. The ratio is not kept.
- The number of cells a picture takes is set by the PTY's cell size (in pixels) when it is placed. Each window draws it stretched or shrunk to fit those cells at its own text size.

## Deleting

- `d=a` and `d=A` delete only the pictures on the screen that shows. So does a command without `d`.
- `d=i` and `d=I` delete that picture from the scrollback too.
- The cells the picture was placed in become spaces.
- The capitals (`A`, `I`) also drop the pixels when no cell points at that picture any more.
- The other values of `d` are not taken.

## Sending again with the same id

- When a picture is sent again with the same id, the cells are left as they are and show the new pixels.
- `version` comes from one number for each session. So the same (id, version) is always the same pixels.

## Handing over to the window

- `Screen.images` carries the pictures that the cells that show point at: `ImageRef { id, version, width, height, cols, rows }`.
- The window asks with `Request::Image` only for an (id, version) it does not know.
- `cols` and `rows` are the number of cells the picture was last placed in (one placed with `U=1` counts too). For a picture never placed they are 0, and the window guesses from the placeholders it saw.
- When the daemon has no picture of that id, it answers with an empty picture (size 0).

## The window draws

- There is one texture for each picture. One over the maximum texture size is uploaded shrunk.
- The longest side of a texture is the value the GPU gives for GLES, 16384 for Metal and 8192 for Direct3D.
- The windows of all three platforms (GLES, Metal, Direct3D) draw them.
- Pictures that the screen no longer points at are kept up to 32 MB. This is so that a picture that scrolled out and came back is not asked for again. Past that, those pointed at longest ago are dropped first.
- When a pane changes the session it shows or connects to the daemon again, all are dropped.
- A picture is drawn over the cells' backgrounds and under the text.
- A picture's cell is not drawn as text. When text selected with the mouse is copied, that cell is a space.
- A picture's cell that is selected or a match, or is under a block cursor, is covered with that colour half transparent.

## Passthrough attach and hot restart

- [passthrough attach](attach-here.md): the graphics commands are sent to the outer terminal as they were received. In the dump at attaching, the placeholders are turned into spaces. So the pictures from before the attaching do not show outside.
- [Hot restart](sessions.md): the pictures are in the state handed over, with each session.

## Limits

- Cropping and offsets (`x`, `y`, `w`, `h`, `X`, `Y`) and `z` are not there.
- While another session is looked at in the [sidebar](sidebar.md), that session's pictures do not show.
- When the window is narrowed and the lines wrap again, the pieces of a picture scatter.
- When two windows show the same session, the cell's pixels are those of the window that last used that session ([Sessions and the daemon](sessions.md)).

### Nested sessions

A client that draws an attached session in an SLT window can use the protocol crate's relay. It requests visible images one at a time, then writes their decoded pixels as virtual Kitty placements and draws the corresponding cells with fresh ids. It forwards no escape sequences from the child. An image that leaves the screen before its reply arrives is discarded.
