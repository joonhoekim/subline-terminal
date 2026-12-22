use std::{io::Read, path::Path};

use alacritty_terminal::{
    event::VoidListener,
    term::{Config, test::TermSize},
    vte::ansi::{Color, Processor, Rgb, StdSyncHandler},
};
use base64::Engine;

use super::*;

fn term(cols: usize, rows: usize) -> Term<VoidListener> {
    Term::new(Config { scrolling_history: 100, ..Config::default() }, &TermSize::new(cols, rows), VoidListener)
}

fn write(t: &mut Term<VoidListener>, text: &str) {
    Processor::<StdSyncHandler>::new().advance(t, text.as_bytes());
}

fn pictures() -> Pictures {
    Pictures { cell: (10, 20), ..Pictures::default() }
}

fn base64(data: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(data)
}

fn run(p: &mut Pictures, t: &mut Term<VoidListener>, control: &str, data: &[u8]) -> Option<String> {
    p.command(t, format!("{control};{}", base64(data)).as_bytes())
}

fn answer(text: &str) -> Option<String> {
    Some(format!("\x1b_G{text}\x1b\\"))
}

/// `w` by `h` pixels, each its own number.
fn pixels(w: usize, h: usize) -> Vec<u8> {
    (0..w * h).flat_map(|i| [i as u8, (i >> 8) as u8, 7, 255]).collect()
}

fn png_of(w: u32, h: u32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header().unwrap().write_image_data(data).unwrap();
    out
}

/// The pictures' cells that have marks, as (line, column, id, row, column in the picture).
fn cells(t: &Term<VoidListener>) -> Vec<(i32, usize, u32, usize, usize)> {
    let grid = t.grid();
    let mut out = Vec::new();
    for line in -(grid.history_size() as i32)..grid.screen_lines() as i32 {
        for col in 0..grid.columns() {
            let cell = &grid[Line(line)][Column(col)];
            if let (Some(id), Some(marks)) = (id_of(cell), cell.zerowidth()) {
                out.push((line, col, id, image::number(marks[0]).unwrap(), image::number(marks[1]).unwrap()));
            }
        }
    }
    out
}

fn cursor(t: &Term<VoidListener>) -> (i32, usize) {
    (t.grid().cursor.point.line.0, t.grid().cursor.point.column.0)
}

fn pieces(chunks: &[&[u8]]) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut split = Split::default();
    let (mut text, mut commands) = (Vec::new(), Vec::new());
    for mut chunk in chunks.iter().copied() {
        while let Some(piece) = split.next(&mut chunk) {
            match piece {
                Piece::Text(t) => text.extend_from_slice(t),
                Piece::Command(_, c) => commands.push(c),
            }
        }
    }
    (text, commands)
}

#[test]
fn graphics_commands_are_cut_out_of_the_text_wherever_the_bytes_are_cut() {
    let all = b"a\x1b[1mb\x1b_Ga=q,i=1;AAAA\x1b\\c\x1b_Xnot ours\x1b\\\x1b_Gi=2\x1b\\\x1b";
    let want = (b"a\x1b[1mbc\x1b_Xnot ours\x1b\\\x1b".to_vec(), vec![b"a=q,i=1;AAAA".to_vec(), b"i=2".to_vec()]);
    for at in 0..=all.len() {
        let (mut text, commands) = pieces(&[&all[..at], &all[at..]]);
        // An escape at the very end is held until what follows it comes.
        if !text.ends_with(b"\x1b") {
            text.push(0x1b);
        }
        assert_eq!((text, commands), want, "cut at {at}");
    }
    assert_eq!(
        pieces(&[b"\x1b_Gcut\x1b_Gi=3\x1b\\\x1b_Gshort\x1b[m"]),
        (b"\x1b[m".to_vec(), vec![b"i=3".to_vec()]),
        "a command another escape cuts short goes"
    );
}

#[test]
fn pixels_come_whole_in_pieces_packed_and_as_png() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    let rgba = pixels(3, 2);
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=3,v=2,i=1", &rgba), answer("i=1;OK"));
    let first = p.get(1).unwrap();
    assert_eq!((first.version, first.width, first.height, &first.rgba), (1, 3, 2, &rgba));

    let rgb: Vec<u8> = rgba.chunks(4).flat_map(|c| c[..3].to_vec()).collect();
    assert_eq!(run(&mut p, &mut t, "f=24,s=3,v=2,i=1", &rgb), answer("i=1;OK"), "the action is to send it when none is said");
    assert_eq!((p.get(1).unwrap().version, &p.get(1).unwrap().rgba), (2, &rgba), "the same id again is another version");

    let text = base64(&rgba);
    let (a, b) = text.split_at(8);
    assert_eq!(p.command(&mut t, format!("a=t,f=32,s=3,v=2,i=2,m=1;{a}").as_bytes()), None);
    assert!(p.get(2).is_none());
    assert_eq!(p.command(&mut t, format!("m=1;{}", &b[..4]).as_bytes()), None);
    assert_eq!(p.command(&mut t, format!("m=0;{}", &b[4..]).as_bytes()), answer("i=2;OK"));
    assert_eq!(p.get(2).unwrap().rgba, rgba);

    let mut packed = Vec::new();
    flate2::read::ZlibEncoder::new(&rgba[..], flate2::Compression::default()).read_to_end(&mut packed).unwrap();
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=3,v=2,o=z,i=3", &packed), answer("i=3;OK"));
    assert_eq!(p.get(3).unwrap().rgba, rgba);

    assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=4", &png_of(3, 2, png::ColorType::Rgba, &rgba)), answer("i=4;OK"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=5", &png_of(3, 2, png::ColorType::Rgb, &rgb)), answer("i=5;OK"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=6", &png_of(2, 1, png::ColorType::Grayscale, &[9, 200])), answer("i=6;OK"));
    assert_eq!((&p.get(4).unwrap().rgba, &p.get(5).unwrap().rgba), (&rgba, &rgba));
    assert_eq!(p.get(6).unwrap().rgba, [9, 9, 9, 255, 200, 200, 200, 255]);
    assert!(cells(&t).is_empty(), "sent, not put");
}

#[test]
fn what_cannot_be_read_is_answered_with_what_is_wrong() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    assert_eq!(p.command(&mut t, b"a=t,f=32,s=1,v=1,i=1;!!!!"), answer("i=1;EINVAL:not base64"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=2,v=2,i=1", &[0; 15]), answer("i=1;ENODATA:fewer pixels than its size"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,i=1", &[0; 16]), answer("i=1;EINVAL:no size"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=100000,v=100000,i=1", &[0; 16]), answer("i=1;EFBIG:the picture is too large"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=100,i=1", b"not a png"), answer("i=1;EBADPNG:not a PNG that can be read"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,o=z,i=1", b"not zlib"), answer("i=1;EINVAL:not zlib"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=7,s=1,v=1,i=1", &[0; 4]), answer("i=1;EINVAL:an unknown format"));
    assert_eq!(run(&mut p, &mut t, "a=t,t=s,f=32,s=1,v=1,i=1", b"/name"), answer("i=1;ENOTSUP:shared memory is not read"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,i=1,I=2", &[0; 4]), answer("i=1,I=2;EINVAL:both an id and a number"));
    assert_eq!(run(&mut p, &mut t, "a=p,i=9", b""), answer("i=9;ENOENT:no such picture"));
    assert_eq!(run(&mut p, &mut t, "a=f,i=9", b""), answer("i=9;EINVAL:not supported"));
    assert!(p.get(1).is_none() && cells(&t).is_empty());
    assert_eq!(p.command(&mut t, b"\xff\xfe"), None, "nothing to answer where no picture is named");
}

#[test]
fn a_picture_is_put_at_the_cursor_as_cells_and_the_cursor_goes_after_it() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    write(&mut t, "ab");
    // 25 by 30 pixels in cells of 10 by 20: 3 columns, 2 rows.
    assert_eq!(run(&mut p, &mut t, "a=T,f=32,s=25,v=30,i=7", &pixels(25, 30)), answer("i=7;OK"));
    assert_eq!(cells(&t), [(0, 2, 7, 0, 0), (0, 3, 7, 0, 1), (0, 4, 7, 0, 2), (1, 2, 7, 1, 0), (1, 3, 7, 1, 1), (1, 4, 7, 1, 2)]);
    assert_eq!(cursor(&t), (1, 5));
    assert_eq!(t.grid()[Line(0)][Column(2)].fg, Color::Indexed(7));
    assert_eq!(p.get(7).unwrap().grid, (3, 2));

    // Put again with its columns told: the rows keep its shape (40 pixels wide, 48 high).
    write(&mut t, "\x1b[3;1H");
    assert_eq!(run(&mut p, &mut t, "a=p,i=7,c=4,C=1,p=3", b""), answer("i=7,p=3;OK"));
    assert_eq!(cells(&t).iter().filter(|c| c.0 >= 2).count(), 12);
    assert_eq!((cursor(&t), p.get(7).unwrap().grid), ((2, 0), (4, 3)), "the cursor stays when asked");

    // Its cells are the program's to write: only how many they are is kept.
    let before = cells(&t);
    assert_eq!(run(&mut p, &mut t, "a=p,i=7,c=2,r=1,U=1,q=1", b""), None);
    assert_eq!((cells(&t), cursor(&t), p.get(7).unwrap().grid), (before, (2, 0), (2, 1)));
}

#[test]
fn a_picture_is_cut_at_the_right_edge_and_moves_the_screen_up_at_the_bottom() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    write(&mut t, "top\x1b[5;9H");
    assert_eq!(run(&mut p, &mut t, "a=T,f=32,s=1,v=1,c=4,r=3", &[0; 4]), None, "no answer without an id");
    let id = FIRST;
    assert_eq!(cells(&t), [(1, 8, id, 0, 0), (1, 9, id, 0, 1), (2, 8, id, 1, 0), (2, 9, id, 1, 1), (3, 8, id, 2, 0), (3, 9, id, 2, 1)]);
    assert_eq!(t.grid().history_size(), 3, "two rows for the picture and one for the cursor");
    assert_eq!(cursor(&t), (4, 0));
    assert_eq!(t.grid()[Line(1)][Column(8)].fg, Color::Spec(Rgb { r: 0xff, g: 0xff, b: 0xff }));
    assert_eq!(p.get(id).unwrap().grid, (4, 3));

    // An id of more than three bytes has its highest in a third mark.
    let (mut p, mut t) = (pictures(), term(10, 5));
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=33554437", &[0; 4]);
    let cell = &t.grid()[Line(0)][Column(0)];
    assert_eq!((cell.fg, cell.zerowidth().unwrap()[2]), (Color::Spec(Rgb { r: 0, g: 0, b: 5 }), image::mark(2).unwrap()));
    assert_eq!(cells(&t), [(0, 0, 33554437, 0, 0)]);
}

#[test]
fn the_session_preview_keeps_the_caption_above_a_tall_picture() {
    let (mut p, mut t) = (pictures(), term(12, 10));
    write(&mut t, "Dock layout\r\n");
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=7,c=8,r=6", &[0; 4]);
    assert_eq!(crate::text::tail(&t, 2), ["Dock layout", "[IMAGE]"]);
    assert_eq!(crate::text::tail(&t, 1), ["[IMAGE]"]);
    assert_eq!(cells(&t).len(), 48);
    write(&mut t, "\r\nDone");
    assert_eq!(crate::text::tail(&t, 3), ["Dock layout", "[IMAGE]", "Done"]);
}

#[test]
fn narrowing_cuts_each_picture_row_in_place_including_rows_in_history() {
    let (mut p, mut t) = (pictures(), term(8, 3));
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=7,c=8,r=3", &[0; 4]);
    assert_eq!(t.grid().history_size(), 1);

    crate::screen::resize(&mut t, TermSize::new(2, 3));
    assert_eq!(t.grid().history_size(), 1);
    assert_eq!(cells(&t), [(-1, 0, 7, 0, 0), (-1, 1, 7, 0, 1), (0, 0, 7, 1, 0), (0, 1, 7, 1, 1), (1, 0, 7, 2, 0), (1, 1, 7, 2, 1)]);
    assert_eq!(p.get(7).unwrap().grid, (8, 3));
    assert_eq!(cursor(&t), (2, 0));
}

#[test]
fn narrowing_reflows_text_but_keeps_the_cursor_after_the_cut_picture() {
    let (mut p, mut t) = (pictures(), term(8, 4));
    write(&mut t, "abcdef\r\n");
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=7,c=6,r=2", &[0; 4]);
    assert_eq!(cursor(&t), (2, 6));

    crate::screen::resize(&mut t, TermSize::new(3, 4));
    let screen = crate::screen::snapshot(&t, 0, 1, &p);
    assert_eq!(screen.history, 1);
    assert_eq!(screen.cells[..6].iter().map(|c| c.c).collect::<String>(), "abcdef");
    assert_eq!(cells(&t), [(1, 0, 7, 0, 0), (1, 1, 7, 0, 1), (1, 2, 7, 0, 2), (2, 0, 7, 1, 0), (2, 1, 7, 1, 1), (2, 2, 7, 1, 2)]);
    assert_eq!(cursor(&t), (2, 2));
    assert!(t.grid().cursor.input_needs_wrap);
}

#[test]
fn narrowing_keeps_the_cursor_with_text_to_the_right_of_a_picture() {
    let (mut p, mut t) = (pictures(), term(8, 3));
    write(&mut t, "\r\n");
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=7,c=6,r=1", &[0; 4]);
    write(&mut t, "xy\r\x1b[6C");

    crate::screen::resize(&mut t, TermSize::new(4, 3));
    assert_eq!(cursor(&t), (1, 2));
    assert_eq!(t.grid()[t.grid().cursor.point].c, 'x');
    assert_eq!(t.grid()[Line(1)][Column(3)].c, 'y');
    assert_eq!(cells(&t), [(0, 0, 7, 0, 0), (0, 1, 7, 0, 1), (0, 2, 7, 0, 2), (0, 3, 7, 0, 3)]);
}

#[test]
fn narrowing_keeps_virtual_picture_rows_with_implicit_columns_together() {
    let (mut p, mut t) = (pictures(), term(4, 3));
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=7,c=4,r=2,U=1", &[0; 4]);
    write(&mut t, "\x1b[38;5;7m\u{10eeee}\u{305}\u{10eeee}\u{10eeee}\u{10eeee}\r\n\u{10eeee}\u{30d}\u{10eeee}\u{10eeee}\u{10eeee}");

    crate::screen::resize(&mut t, TermSize::new(2, 3));
    let screen = crate::screen::snapshot(&t, 0, 0, &p);
    let places: Vec<_> = image::places(&screen).into_iter().map(|(i, cell)| (i, cell.id, cell.row, cell.col)).collect();
    assert_eq!(screen.history, 0);
    assert_eq!(places, [(0, 7, 0, 0), (1, 7, 0, 1), (2, 7, 1, 0), (3, 7, 1, 1)]);
}

#[test]
fn a_picture_with_a_number_gets_an_id_and_is_put_by_the_number() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,I=4", &[0; 4]), answer(&format!("i={FIRST},I=4;OK")));
    assert_eq!(run(&mut p, &mut t, "a=t,f=32,s=1,v=1,I=4", &[0; 4]), answer(&format!("i={},I=4;OK", FIRST - 1)));
    assert_eq!(run(&mut p, &mut t, "a=p,I=4", b""), answer(&format!("i={},I=4;OK", FIRST - 1)), "the newest of that number");
    assert_eq!(cells(&t), [(0, 0, FIRST - 1, 0, 0)]);
}

#[test]
fn cells_a_program_writes_itself_are_kept_as_it_wrote_them() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    run(&mut p, &mut t, "a=t,f=32,s=1,v=1,i=300,q=2", &[0; 4]);
    run(&mut p, &mut t, "a=t,f=32,s=2,v=1,i=6,q=2", &[0; 8]);
    write(&mut t, "\x1b[38;2;0;1;44m\u{10EEEE}\u{305}\u{30D}\u{10EEEE}\x1b[38;5;6m\u{10EEEE}\u{30D}\u{305}\x1b[39mx");
    assert_eq!(cells(&t)[0], (0, 0, 300, 0, 1));
    assert_eq!(cells(&t)[1], (0, 2, 6, 1, 0));
    let second = &t.grid()[Line(0)][Column(1)];
    assert_eq!((id_of(second), second.zerowidth()), (Some(300), None), "one without marks goes on from the cell before");
    let screen = crate::screen::snapshot(&t, 0, 0, &p);
    assert_eq!(
        screen.images,
        [ImageRef { id: 300, version: 1, width: 1, height: 1, cols: 0, rows: 0 }, ImageRef { id: 6, version: 2, width: 2, height: 1, cols: 0, rows: 0 }]
    );
    assert_eq!((screen.cells[0].c, screen.cells[0].extra.as_deref(), screen.cells[0].fg), (IMAGE_CELL, Some("\u{305}\u{30D}"), proto::Color::Rgb(0, 1, 44)));
    assert_eq!(screen.cells[2].fg, proto::Color::Indexed(6));
}

#[test]
fn deleting_blanks_the_cells_and_in_capitals_forgets_the_picture() {
    let (mut p, mut t) = (pictures(), term(10, 3));
    for id in 1..=3 {
        run(&mut p, &mut t, &format!("a=T,f=32,s=1,v=1,i={id},q=2"), &[0; 4]);
        write(&mut t, "\r\n\r\n");
    }
    // 1 is in the history, 2 on the screen's first row.
    assert_eq!(cells(&t).iter().map(|c| (c.0, c.2)).collect::<Vec<_>>(), [(-4, 1), (-2, 2), (0, 3)]);
    assert_eq!(run(&mut p, &mut t, "a=d,d=i,i=1", b""), None);
    assert_eq!(cells(&t).iter().map(|c| c.2).collect::<Vec<_>>(), [2, 3]);
    assert!(p.get(1).is_some());
    run(&mut p, &mut t, "a=d,d=I,i=2", b"");
    assert!(p.get(2).is_none() && cells(&t).len() == 1);

    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=1,q=2", &[0; 4]);
    write(&mut t, "\r\n\r\n\r\n");
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=1,q=2", &[0; 4]);
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=4,q=2", &[0; 4]);
    run(&mut p, &mut t, "a=d", b"");
    assert!(cells(&t).iter().all(|c| c.0 < 0), "all on the screen, none of the history");
    assert!(p.get(4).is_some());
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=4,q=2", &[0; 4]);
    run(&mut p, &mut t, "a=T,f=32,s=1,v=1,i=1,q=2", &[0; 4]);
    run(&mut p, &mut t, "a=d,d=A", b"");
    assert!(p.get(4).is_none(), "shown nowhere any more");
    assert!(p.get(1).is_some() && p.get(3).is_some(), "the history shows them still");
    assert_eq!(t.grid()[Line(2)][Column(0)].c, ' ');
}

#[test]
fn a_query_is_answered_without_keeping_the_picture_and_quiet_commands_are_not() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    assert_eq!(run(&mut p, &mut t, "a=q,f=24,s=1,v=1,i=31", &[0; 3]), answer("i=31;OK"));
    assert_eq!(run(&mut p, &mut t, "a=q,f=24,s=1,v=1,i=31", &[0; 2]), answer("i=31;ENODATA:fewer pixels than its size"));
    assert!(p.get(31).is_none());
    assert_eq!(run(&mut p, &mut t, "a=q,f=24,s=1,v=1", &[0; 3]), None);
    assert_eq!(run(&mut p, &mut t, "a=t,f=24,s=1,v=1,i=1,q=1", &[0; 3]), None);
    assert_eq!(run(&mut p, &mut t, "a=t,f=24,s=1,v=1,i=1,q=1", &[0; 2]), answer("i=1;ENODATA:fewer pixels than its size"));
    assert_eq!(run(&mut p, &mut t, "a=t,f=24,s=1,v=1,i=1,q=2", &[0; 2]), None);
}

#[test]
fn files_are_read_but_not_the_kernels_and_temporary_ones_only_where_they_belong() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    let dir = std::env::temp_dir().join(format!("subline-terminal-pictures-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (plain, temporary, other) = (dir.join("picture.rgba"), dir.join("tty-graphics-protocol-1.rgba"), dir.join("other.rgba"));
    for file in [&plain, &temporary, &other] {
        std::fs::write(file, pixels(2, 2)).unwrap();
    }
    let name = |path: &Path| path.to_string_lossy().into_owned().into_bytes();

    assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=1", &name(&plain)), answer("i=1;OK"));
    assert_eq!(p.get(1).unwrap().rgba, pixels(2, 2));
    assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=1,v=1,i=2,S=4,O=4", &name(&plain)), answer("i=2;OK"));
    assert_eq!(p.get(2).unwrap().rgba, pixels(2, 2)[4..8]);
    assert!(plain.exists());

    assert_eq!(run(&mut p, &mut t, "a=t,t=t,f=32,s=2,v=2,i=3", &name(&temporary)), answer("i=3;OK"));
    assert!(!temporary.exists(), "a temporary file is deleted");
    assert_eq!(run(&mut p, &mut t, "a=t,t=t,f=32,s=2,v=2,i=4", &name(&other)), answer("i=4;EPERM:not a file pictures are read from"));
    assert!(other.exists());

    assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=4", &name(&dir.join("none"))), answer("i=4;EBADF:the file cannot be read"));
    assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=4", &name(&dir)), answer("i=4;EBADF:the file cannot be read"));
    assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=2,v=2,i=4", b"picture.rgba"), answer("i=4;EINVAL:not a whole path"));
    #[cfg(target_os = "linux")]
    for kernel in ["/proc/self/cmdline", "/dev/zero", "/sys/kernel/notes"] {
        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=1,v=1,i=4", kernel.as_bytes()), answer("i=4;EPERM:not a file pictures are read from"), "{kernel}");
    }
    // A link is followed before it is looked at.
    #[cfg(target_os = "linux")]
    {
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero")).unwrap();
        assert_eq!(run(&mut p, &mut t, "a=t,t=f,f=32,s=1,v=1,i=4", &name(&dir.join("zero"))), answer("i=4;EPERM:not a file pictures are read from"));
    }
    assert!(p.get(4).is_none());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pictures_no_cell_shows_go_first_and_then_the_oldest() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    p.cap = 4000;
    // 25 by 10 pixels: 1000 bytes, 3 cells.
    let send = |p: &mut Pictures, t: &mut Term<VoidListener>, action: char, id: u32| {
        run(p, t, &format!("a={action},f=32,s=25,v=10,i={id},q=2"), &pixels(25, 10));
        let mut ids: Vec<u32> = p.map.keys().copied().collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(send(&mut p, &mut t, 'T', 1), [1]);
    assert_eq!(send(&mut p, &mut t, 't', 2), [1, 2], "the one just sent stays: its cells may come yet");
    assert_eq!(send(&mut p, &mut t, 't', 3), [1, 3], "over a quarter the one no cell shows goes");
    assert_eq!(send(&mut p, &mut t, 'T', 4), [1, 4]);
    assert_eq!(send(&mut p, &mut t, 'T', 5), [1, 4, 5]);
    assert_eq!(send(&mut p, &mut t, 'T', 6), [1, 4, 5, 6]);
    assert_eq!(send(&mut p, &mut t, 'T', 7), [4, 5, 6, 7], "over the cap the oldest goes though cells show it");
    assert_eq!(cells(&t).iter().filter(|c| c.2 == 1).count(), 3);

    // Under a full-screen program the screen it covers is not seen: nothing goes for having no cell.
    write(&mut t, "\x1b[?1049h");
    assert_eq!(send(&mut p, &mut t, 't', 8), [5, 6, 7, 8]);
}

#[test]
fn a_picture_at_the_frame_limit_leaves_room_for_the_notice() {
    let (w, h) = (4096, 4096);
    let row: Vec<u8> = [[0, 0, 0, 255]; 2048].into_iter().chain([[200, 100, 50, 255]; 2048]).flatten().collect();
    let (sw, sh, small) = smaller(w as u32, h as u32, row.repeat(h));
    assert_eq!((sw, sh, small.len()), (2048, 2048, 2048 * 2048 * 4));
    assert_eq!((&small[..4], &small[small.len() - 4..]), (&[0, 0, 0, 255][..], &[200, 100, 50, 255][..]));
}

#[test]
fn a_picture_that_is_small_enough_is_kept_as_it_is() {
    assert_eq!(smaller(3, 1, vec![1; 12]), (3, 1, vec![1; 12]));
}

#[test]
fn a_large_picture_retains_the_pixels_the_program_sent() {
    let (mut p, mut t) = (pictures(), term(10, 5));
    let big = png_of(4096, 2048, png::ColorType::Grayscale, &vec![80; 4096 * 2048]);
    assert_eq!(run(&mut p, &mut t, "a=T,f=100,i=1,U=1", &big), answer("i=1;OK"));
    let kept = p.get(1).unwrap();
    assert_eq!((kept.width, kept.height, kept.natural), (4096, 2048, (4096, 2048)));
    assert_eq!(kept.grid, (297, 103), "the cells count the pixels sent, as far as the marks go");
}

#[test]
fn inline_strings_leave_other_osc_and_dcs_intact_across_every_read_boundary() {
    let sample = b"before\x1b]1337;Other=x\x07\x1bP1$rtest\x1b\\\x1b]1337;File=inline=1:ab\x07\x1bP0;1q#1~\x1b\\\x1b]1337;File=inline=1:cd\x1b\\after";
    for cut in 0..=sample.len() {
        assert_eq!(
            pieces(&[&sample[..cut], &sample[cut..]]),
            (b"before\x1b]1337;Other=x\x07\x1bP1$rtest\x1b\\after".to_vec(), vec![b"inline=1:ab".to_vec(), b"0;1q#1~".to_vec(), b"inline=1:cd".to_vec()])
        );
    }
    let (text, commands) = pieces(&[b"\x1b]1337;File=inline=1:", &vec![b'A'; 8 << 20], b"\x07done"]);
    assert!(commands.is_empty());
    assert_eq!(text, b"done");
}

#[test]
fn iterm_only_places_inline_files_and_fits_the_requested_box() {
    let mut p = pictures();
    let mut t = term(20, 8);
    let pixel = pixels(2, 1);
    let png = base64(&png_of(2, 1, png::ColorType::Rgba, &pixel));
    for header in ["name=dGVzdA==", "inline=0", "inline=1;width=99999999999999"] {
        p.receive(&mut t, Format::Iterm, format!("{header}:{png}").as_bytes());
    }
    assert!(p.map.is_empty());
    let body = format!("name=dGVzdA==;inline=1;width=50%;height=40px:{png}");
    p.receive(&mut t, Format::Iterm, body.as_bytes());
    let pic = p.get(FIRST).unwrap();
    assert_eq!(pic.rgba, pixel);
    assert_eq!(pic.grid, (8, 2));
    assert_eq!(cells(&t).len(), 16);
    assert_eq!(cursor(&t), (1, 8));
}

#[test]
fn sixel_palette_runs_and_overpainting_share_the_sessions_picture_cells() {
    let mut p = pictures();
    let mut t = term(20, 8);
    for malformed in [b"q!4294967295~" as &[u8], b"q#999999~", b"q\"1;1;65535;65535?", b"q#1;2;250;0;0~", b"q!10"] {
        p.receive(&mut t, Format::Sixel, malformed);
    }
    assert!(p.map.is_empty());
    p.receive(&mut t, Format::Sixel, b"0;1q\"1;1;2;2#0;2;100;0;0!2@$#1;2;0;100;0A");
    let pic = p.get(FIRST).unwrap();
    assert_eq!(pic.natural, (2, 2));
    assert_eq!(pic.rgba, [255, 0, 0, 255, 255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 0, 0]);
    assert_eq!(cells(&t), [(0, 0, FIRST, 0, 0)]);
    assert_eq!(cursor(&t), (0, 1));
}

#[test]
fn a_client_relays_the_pixels_once_and_places_them_in_its_own_cells() {
    let mut relay = proto::relay::Relay::default();
    let (mut src, mut t) = (pictures(), term(16, 4));
    let pixels = vec![177; 32 * 32 * 4];
    run(&mut src, &mut t, "a=T,f=32,s=32,v=32,c=2,r=1,i=7", &pixels);
    let mut screen = crate::screen::snapshot(&t, 0, 0, &src);
    let mut bytes = vec![];
    relay.request(&screen, |_| false);
    relay.request(&screen, |r| matches!(r, proto::Request::Image { id: 7 }));
    relay.request(&screen, |_| panic!("only one request in flight"));
    let mut reply = proto::Notice::Image { id: 7, version: screen.images[0].version, width: 32, height: 32, rgba: pixels.clone() };
    assert!(relay.receive(&screen, &reply, &mut bytes).unwrap());
    relay.request(&screen, |_| panic!("already transferred"));
    let (mut dst, mut host) = (pictures(), term(16, 4));
    let text = String::from_utf8(bytes).unwrap();
    for command in text.split_terminator("\x1b\\") {
        assert_eq!(dst.command(&mut host, command.strip_prefix("\x1b_G").unwrap().as_bytes()), None);
    }
    assert!(cells(&host).is_empty());
    for (_, place) in proto::image::places(&screen) {
        let (symbol, proto::Color::Rgb(r, g, b)) = relay.cell(place).unwrap() else { panic!() };
        write(&mut host, &format!("\x1b[38;2;{r};{g};{b}m{symbol}"));
    }
    let view = crate::screen::snapshot(&host, 0, 0, &dst);
    let [pic] = view.images.as_slice() else { panic!() };
    assert_ne!(pic.id, 7);
    assert_eq!((pic.cols, pic.rows), (2, 1));
    assert_eq!(dst.get(pic.id).unwrap().rgba, pixels);
    assert_eq!(proto::image::places(&view)[1].1.col, 1);
    screen.images[0].version += 1;
    relay.request(&screen, |_| true);
    if let proto::Notice::Image { version, .. } = &mut reply {
        *version += 1;
    }
    screen.images.clear();
    assert!(!relay.receive(&screen, &reply, Vec::new()).unwrap());
}
