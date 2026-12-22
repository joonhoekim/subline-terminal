use subline_terminal_proto::{Color, Cursor, Modes};

use super::*;
use crate::tui::Canvas;

#[derive(Default)]
struct Counted {
    uploads: usize,
    clears: usize,
}

impl Texture for Counted {
    fn upload(&mut self, x: i32, y: i32, w: i32, h: i32, pixels: &[u8]) {
        assert!(x + w <= ATLAS && y + h <= ATLAS && pixels.len() == (w * h * 4) as usize);
        self.uploads += 1;
    }

    fn clear(&mut self) {
        self.clears += 1;
    }
}

/// Pane 0 showing `screen` from `grid`, clipped to its margin in a window 400 × 200.
fn shown<'a>(screen: Option<&'a Screen>, grid: CellGrid, pictures: &'a Pictures) -> PaneContent<'a> {
    let clip = Rect::new(grid.pad, grid.pad + grid.top, 400.0 - 2.0 * grid.pad, 200.0 - 2.0 * grid.pad - grid.top);
    PaneContent {
        id: 0,
        screen,
        grid,
        clip,
        magnify: Magnify::NONE,
        focused: true,
        cursor_on: true,
        preedit: "",
        selected: None,
        found: &[],
        boxed: &[],
        box_color: Color::Indexed(3),
        pictures,
        pictured: false,
        look: Look::default(),
    }
}

fn window<'a>(panes: Vec<PaneContent<'a>>, labels: &'a [Label]) -> Content<'a> {
    Content { panel: None, size: (400, 200), panes, chrome: &[], labels, side: None }
}

fn screen(text: &str) -> Screen {
    let mut canvas: Canvas<()> = Canvas::new(10, 2);
    canvas.put(0, 0..10, text, Color::Foreground, Color::Indexed(4), 0);
    let cursor = Cursor { col: 3, row: 1, shape: CursorShape::Block, visible: true, blinking: false };
    Screen {
        cols: 10,
        rows: 2,
        cells: canvas.cells,
        cursor,
        modes: Modes::default(),
        offset: 0,
        history: 0,
        above: 0,
        links: vec![],
        scrolled: 0,
        images: vec![],
    }
}

#[test]
fn a_frame_has_its_quads_and_each_glyph_goes_into_the_atlas_once() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
    let none = Pictures::default();
    let grid = CellGrid { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (fonts.cell_width, fonts.cell_height), scale: 2.0, shift: 0.0 };
    let labels = [Label {
        lettering: crate::style::Lettering::Cell,
        text: "×".into(),
        rect: Rect::new(0.0, 0.0, 30.0, 30.0),
        bg: palette.background,
        fg: palette.foreground,
        bold: true,
        alpha: 1.0,
    }];
    let shown = screen("abba");
    let content = |labels| window(vec![self::shown(Some(&shown), grid, &none)], labels);
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&labels));
    let [pane] = &frame.panes[..] else { panic!("one pane") };
    // Four cells of background, four glyphs, the cursor's block.
    assert_eq!(pane.vertices.len(), (4 + 4 + 1) * 6 * FLOATS);
    assert_eq!(frame.labels.len(), 2 * 6 * FLOATS);
    assert_eq!(texture.uploads, 3, "a, b and ×");
    assert_eq!((pane.clip, pane.view, pane.smooth), ((4, 34, 392, 162), (1.0, 0.0, 0.0), false));
    build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&[]));
    assert_eq!(texture.uploads, 3, "drawn again from the atlas");
    atlas.forget(&mut texture);
    assert_eq!(texture.clears, 1);
}

#[test]
fn a_block_cursor_covers_both_cells_after_their_backgrounds() {
    let mut fonts = Fonts::new(None, 18.0, 1.2);
    let mut atlas = Atlas::default();
    let palette = Palette::default();
    let none = Pictures::default();
    let grid = CellGrid { origin: (0.0, 0.0), pad: 0.0, top: 0.0, cell: (10.0, 20.0), scale: 1.0, shift: 0.0 };
    let mut s = screen("가B");
    s.cursor.row = 0;
    for (col, left, right) in [(0, 0.0, 20.0), (1, 0.0, 20.0), (2, 20.0, 30.0)] {
        s.cursor.col = col;
        let content = window(vec![shown(Some(&s), grid, &none)], &[]);
        let frame = build(&mut atlas, &mut Counted::default(), &mut fonts, &palette, &content);
        let pane = &frame.panes[0];
        let backgrounds = &pane.vertices[..pane.under];
        let last = &backgrounds[backgrounds.len() - 6 * FLOATS..];
        assert_eq!(&last[4..7], &palette.cursor);
        assert_eq!((last[0], last[FLOATS]), (left, right));
    }
}

#[test]
fn only_edge_backgrounds_fill_the_fraction_of_a_cell_inside_each_pane() {
    let mut fonts = Fonts::new(None, 18.0, 1.2);
    let palette = Palette::default();
    let none = Pictures::default();
    let grid = CellGrid { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (10.0, 20.0), scale: 1.0, shift: 0.0 };
    let mut s = screen("");
    s.cursor.visible = false;
    for i in [8, 9, 18, 19] {
        s.cells[i].bg = Color::Indexed(i as u8);
    }
    let left = PaneContent { clip: Rect::new(4.0, 34.0, 107.0, 49.0), ..shown(Some(&s), grid, &none) };
    let right = PaneContent { id: 1, grid: CellGrid { origin: (120.0, 34.0), ..grid }, clip: Rect::new(120.0, 34.0, 100.0, 40.0), ..left };
    let content = window(vec![left, right], &[]);
    let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &palette, &content);
    let rects = |p: &PaneFrame| quads(&p.vertices[..p.under]).into_iter().map(|q| q.0).collect::<Vec<_>>();
    assert_eq!(rects(&frame.panes[0]), [(84., 34., 10., 20.), (94., 34., 17., 20.), (84., 54., 10., 29.), (94., 54., 17., 29.)]);
    assert_eq!(rects(&frame.panes[1]), [(200., 34., 10., 20.), (210., 34., 10., 20.), (200., 54., 10., 20.), (210., 54., 10., 20.)]);
}

#[test]
fn a_wide_cursor_selection_and_search_stay_in_their_cells_above_the_extended_background() {
    let mut fonts = Fonts::new(None, 18.0, 1.2);
    let palette = Palette::default();
    let none = Pictures::default();
    let grid = CellGrid { origin: (0.0, 0.0), pad: 0.0, top: 0.0, cell: (10.0, 20.0), scale: 1.0, shift: 0.0 };
    let mut s = screen("");
    s.above = 1;
    s.cursor.col = 8;
    s.cells[18].c = '가';
    s.cells[18].flags = flags::WIDE;
    s.cells[19].flags = flags::WIDE_SPACER;
    s.cells[18].bg = Color::Indexed(4);
    let pane =
        PaneContent { clip: Rect::new(0.0, 0.0, 105.0, 23.0), selected: Some(((1, 0), (1, 0))), found: &[(1, 1, 1, true)], ..shown(Some(&s), grid, &none) };
    let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &palette, &window(vec![pane], &[]));
    let p = &frame.panes[0];
    let bg = &p.vertices[..p.under];
    let rects: Vec<_> = quads(bg).into_iter().map(|q| q.0).collect();
    assert_eq!(rects, [(0., 0., 10., 20.), (10., 0., 10., 20.), (80., 0., 25., 23.), (80., 0., 20., 20.)]);
    let colours: Vec<_> = bg.chunks(6 * FLOATS).map(|q| &q[4..7]).collect();
    assert_eq!(colours, [palette.selection, palette.cursor, palette.rgb(Color::Indexed(4)), palette.cursor]);
}

#[test]
fn the_sidebars_lines_go_on_to_the_windows_edges() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
    let none = Pictures::default();
    let cell = (fonts.cell_width, fonts.cell_height);
    let grid = CellGrid { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell, scale: 2.0, shift: 0.0 };
    let mut canvas: Canvas<()> = Canvas::new(2, 2);
    canvas.put(0, 0..2, "─┤", Color::Foreground, Color::Background, 0);
    canvas.put(1, 1..2, "│", Color::Foreground, Color::Background, 0);
    let cursor = Cursor { col: 0, row: 0, shape: CursorShape::Beam, visible: false, blinking: false };
    let side = Screen {
        cols: 2,
        rows: 2,
        cells: canvas.cells,
        cursor,
        modes: Modes::default(),
        offset: 0,
        history: 0,
        above: 0,
        links: vec![],
        scrolled: 0,
        images: vec![],
    };
    let content = Content {
        side: Some(Sidebar { screen: &side, palette: None, grid, preedit: "", over: false, headings: &[] }),
        ..window(vec![shown(None, grid, &none)], &[])
    };
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
    let quads: Vec<(f32, f32, f32, f32)> = frame.labels.chunks(6 * FLOATS).map(|q| (q[0], q[1], q[4 * FLOATS], q[4 * FLOATS + 1])).collect();
    assert!(quads.iter().any(|q| q.0 == 0.0), "from the left edge: {quads:?}");
    assert!(quads.iter().any(|q| q.1 == 30.0), "from under the topbar: {quads:?}");
    assert!(quads.iter().any(|q| q.3 == 200.0), "to the bottom: {quads:?}");
}

#[test]
fn an_icon_label_is_drawn_in_its_colour_without_the_atlas() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
    let none = Pictures::default();
    let grid = CellGrid { origin: (0.0, 30.0), pad: 0.0, top: 30.0, cell: (fonts.cell_width, fonts.cell_height), scale: 1.0, shift: 0.0 };
    let fg = [0.25, 0.5, 0.75];
    let rect = Rect::new(60.0, 0.0, 30.0, 30.0);
    let labels: Vec<Label> = [crate::boxes::SIDEBAR, crate::boxes::HISTORY, crate::boxes::FIND, crate::boxes::PALETTE, crate::boxes::CLOSE]
        .into_iter()
        .map(|c| Label { lettering: crate::style::Lettering::Cell, text: c.into(), rect, bg: palette.background, fg, bold: true, alpha: 1.0 })
        .collect();
    let content = window(vec![shown(None, grid, &none)], &labels);
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
    assert_eq!(texture.uploads, 0);
    let vertices: Vec<&[f32]> = frame.labels.chunks(FLOATS).collect();
    assert!(vertices.len() > labels.len() * 6 * 2, "the patches and the strokes");
    for v in vertices.iter().skip(6) {
        assert_eq!(v[8], 0.0, "flat");
        assert!(v[0] >= rect.x && v[0] <= rect.right() && v[1] >= rect.y && v[1] <= rect.bottom());
    }
    assert!(vertices.iter().filter(|v| v[4..7] == fg).count() >= 5 * 6);
}

#[test]
fn faint_text_goes_halfway_to_its_background_on_a_light_theme_too() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let none = Pictures::default();
    let grid = CellGrid { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (fonts.cell_width, fonts.cell_height), scale: 2.0, shift: 0.0 };
    let mut shown = screen("a");
    shown.cells[0].bg = Color::Background;
    shown.cells[0].flags = flags::DIM;
    shown.cursor.visible = false;
    for (fg, bg) in [([0.8, 0.8, 0.9], [0.1, 0.1, 0.2]), ([0.2, 0.2, 0.3], [0.9, 0.9, 1.0])] {
        let mut palette = Palette::default();
        (palette.foreground, palette.background) = (fg, bg);
        let content = window(vec![PaneContent { cursor_on: false, ..self::shown(Some(&shown), grid, &none) }], &[]);
        let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &palette, &content);
        let halfway: Vec<f32> = (0..3).map(|i| (fg[i] + bg[i]) / 2.0).collect();
        let drawn = frame.panes[0].vertices.chunks(FLOATS).next().expect("the glyph");
        for i in 0..3 {
            assert!((drawn[4 + i] - halfway[i]).abs() < 1e-6, "{:?} is not {halfway:?}", &drawn[4..7]);
        }
    }
}

/// A quad's place (x, y, width, height) and atlas positions.
type Quad = ((f32, f32, f32, f32), [f32; 4]);

fn quads(vertices: &[f32]) -> Vec<Quad> {
    let quads = vertices.chunks(6 * FLOATS);
    quads.map(|q| ((q[0], q[1], q[4 * FLOATS] - q[0], q[4 * FLOATS + 1] - q[1]), [q[2], q[3], q[4 * FLOATS + 2], q[4 * FLOATS + 3]])).collect()
}

#[test]
fn a_pictures_cells_are_quads_of_its_texture_and_never_text() {
    use crate::picture::tests::{picture, placed, screen};
    use subline_terminal_proto::ImageRef;
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
    let (cw, ch) = (fonts.cell_width, fonts.cell_height);
    let grid = CellGrid { origin: (4.0, 34.0), pad: 4.0, top: 30.0, cell: (cw, ch), scale: 2.0, shift: 0.0 };
    let mut cells = placed(1, 4, 2, 6);
    // The second row told by its first cell alone.
    for cell in &mut cells[7..10] {
        cell.extra = None;
    }
    cells[6].extra = Some(subline_terminal_proto::image::mark(1).unwrap().to_string());
    let shown = screen(6, cells, vec![ImageRef { id: 1, version: 1, width: 40, height: 20, cols: 0, rows: 0 }]);
    let (mut waiting, mut pictures) = (Pictures::default(), Pictures::default());
    waiting.screen(&shown);
    pictures.screen(&shown);
    assert!(pictures.arrived(1, picture(1, 40, 20)));
    let content = |pictures, pictured, selected| window(vec![PaneContent { selected, pictured, ..self::shown(Some(&shown), grid, pictures) }], &[]);
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&waiting, true, None));
    let pane = &frame.panes[0];
    assert!(pane.vertices.is_empty() && pane.pictures.is_empty(), "not here yet: its cells are blank");
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, true, None));
    assert!(frame.panes[0].vertices.is_empty());
    let [drawn] = &frame.panes[0].pictures[..] else { panic!("one picture") };
    assert_eq!((drawn.id, drawn.version, drawn.width, drawn.height, drawn.rgba.len()), (1, 1, 40, 20, 40 * 20 * 4));
    let got = quads(&drawn.vertices);
    assert_eq!(got.len(), 8);
    assert_eq!(got[0], ((4.0, 34.0, cw, ch), [0.0, 0.0, 0.25, 0.5]));
    assert_eq!(got[6], ((4.0 + 2.0 * cw, 34.0 + ch, cw, ch), [0.5, 0.5, 0.75, 1.0]), "the row's first cell told the others theirs");
    assert!(drawn.vertices.chunks(FLOATS).all(|v| v[4..] == [1.0, 1.0, 1.0, 1.0, 2.0]), "its own colours");
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, true, Some(((0, 3), (0, 4)))));
    let pane = &frame.panes[0];
    assert_eq!((pane.under, pane.vertices.len()), (2 * 6 * FLOATS, 3 * 6 * FLOATS), "the selection under the picture, and over its cell");
    assert_eq!(pane.vertices[pane.under + 7], 0.5, "seen through");
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content(&pictures, false, None));
    let pane = &frame.panes[0];
    assert!(pane.vertices.is_empty() && pane.pictures[0].vertices.is_empty(), "another session's cells: kept, not drawn");
    assert_eq!(texture.uploads, 0, "no glyph for the cells");
}

#[test]
fn each_pane_is_clipped_to_its_rectangle_and_zoomed_by_its_own_view() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
    let none = Pictures::default();
    let cell = (fonts.cell_width, fonts.cell_height);
    let left = CellGrid { origin: (4.0, 4.0), pad: 4.0, top: 0.0, cell, scale: 1.0, shift: 0.0 };
    let right = CellGrid { origin: (204.0, 4.0), ..left };
    let shown = screen("a");
    let magnify = Magnify { view: (2.0, -204.0, -4.0), sharp: false };
    let panes = |sharp| {
        vec![
            PaneContent { clip: Rect::new(4.0, 4.0, 191.5, 192.0), ..self::shown(Some(&shown), left, &none) },
            PaneContent { id: 7, clip: Rect::new(204.0, 4.0, 192.0, 192.0), magnify: Magnify { sharp, ..magnify }, ..self::shown(Some(&shown), right, &none) },
        ]
    };
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(false), &[]));
    let [one, two] = &frame.panes[..] else { panic!("two panes") };
    assert_eq!((one.id, one.clip, one.view, one.smooth), (0, (4, 4, 192, 192), (1.0, 0.0, 0.0), false), "the clip rounded outward");
    assert_eq!((two.id, two.clip, two.view, two.smooth), (7, (204, 4, 192, 192), magnify.view, true), "stretched by its view");
    assert_eq!(quads(&two.vertices)[0].0, (204.0, 4.0, cell.0, cell.1), "its cells where its grid puts them");
    assert_eq!(texture.uploads, 1, "one glyph at the font's size");
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(true), &[]));
    let [one, two] = &frame.panes[..] else { panic!("two panes") };
    assert_eq!((one.view, two.view, two.smooth), ((1.0, 0.0, 0.0), (1.0, 0.0, 0.0), false), "drawn at the magnify");
    let ((x, y, w, h), _) = quads(&two.vertices)[0];
    assert_eq!((x, y, w, h), (204.0 * 2.0 - 204.0, 4.0 * 2.0 - 4.0, cell.0 * 2.0, cell.1 * 2.0), "its cells twice as big where the view puts them");
    assert_eq!(quads(&one.vertices)[0].0, (4.0, 4.0, cell.0, cell.1), "the other pane as it was");
    assert_eq!(texture.uploads, 2, "the glyph again at twice the size, for that pane only");
}

/// The images glyph `c` has at `size`.
fn glyph(fonts: &mut Fonts, c: &str, size: f32) -> (i32, i32) {
    fonts.draw = size;
    let key = fonts.shape(c, Face { bold: false, italic: false })[0].key;
    let image = fonts.image(key).expect("an image");
    let size = (image.placement.width as i32, image.placement.height as i32);
    fonts.draw = fonts.size;
    size
}

#[test]
fn a_full_atlas_starts_over_after_the_frame_and_the_frame_is_built_again() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let (mut atlas, mut texture) = (Atlas::default(), Counted::default());
    let none = Pictures::default();
    let grid = CellGrid { origin: (4.0, 4.0), pad: 4.0, top: 0.0, cell: (fonts.cell_width, fonts.cell_height), scale: 1.0, shift: 0.0 };
    let mut shown = screen("ab");
    shown.cursor.visible = false;
    let content = window(vec![self::shown(Some(&shown), grid, &none)], &[]);
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
    let all = frame.panes[0].vertices.clone();
    // Earlier frames' glyphs fill it.
    atlas.slots.clear();
    atlas.y = atlas.side;
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &content);
    assert_eq!(texture.clears, 1, "started over once");
    assert_eq!(frame.panes[0].vertices, all, "no glyph left out, none where another went");
    assert_eq!(texture.uploads, 4, "a and b, then again");
}

#[test]
fn when_the_zoomed_glyphs_do_not_fit_at_all_their_pane_is_stretched_from_the_fonts_size() {
    let mut fonts = Fonts::new(None, 26.0, 1.2);
    let palette = Palette::default();
    let big = [glyph(&mut fonts, "a", 104.0), glyph(&mut fonts, "b", 104.0)];
    // Room for either magnified glyph, not both; the font's fit.
    let side = big.iter().map(|(w, h)| *w.max(h)).max().unwrap() + 2;
    let (mut atlas, mut texture) = (Atlas::sized(side), Counted::default());
    let none = Pictures::default();
    let grid = CellGrid { origin: (4.0, 4.0), pad: 4.0, top: 0.0, cell: (fonts.cell_width, fonts.cell_height), scale: 1.0, shift: 0.0 };
    let mut shown = screen("ab");
    shown.cursor.visible = false;
    let magnify = Magnify { view: (4.0, -12.0, -12.0), sharp: true };
    let panes = |magnify| vec![self::shown(Some(&shown), grid, &none), PaneContent { id: 1, magnify, ..self::shown(Some(&shown), grid, &none) }];
    let frame = build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(magnify), &[]));
    assert_eq!(texture.clears, 2, "started over, then over again for the font's size alone");
    let [one, two] = &frame.panes[..] else { panic!("two panes") };
    assert_eq!((two.view, two.smooth), (magnify.view, true), "stretched");
    let glyphs = |vertices: &[f32]| vertices.chunks(6 * FLOATS).filter(|q| q[8] != 0.0).count();
    assert_eq!((glyphs(&one.vertices), glyphs(&two.vertices)), (2, 2), "every glyph drawn");
    assert_eq!(fonts.draw, fonts.size);
    build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(magnify), &[]));
    assert_eq!(texture.clears, 2, "stretched at once while the magnify stays");
    let uploads = texture.uploads;
    build(&mut atlas, &mut texture, &mut fonts, &palette, &window(panes(Magnify { view: (3.0, -8.0, -8.0), ..magnify }), &[]));
    assert!(texture.uploads > uploads, "another magnify tried sharp again");
}

/// A picture of `side` pixels a side, with `quads` quads' worth of vertices.
fn drawn(id: u32, version: u32, side: u32, quads: usize) -> Drawn {
    Drawn { id, version, width: side, height: side, rgba: Arc::new(vec![id as u8; (side * side * 4) as usize]), vertices: vec![id as f32; quads * 6 * FLOATS] }
}

fn pane_frame(id: u32, pictures: Vec<Drawn>) -> PaneFrame {
    let quad = 6 * FLOATS;
    let vertices: Vec<f32> = (0..3 * quad).map(|i| (i / quad) as f32).collect();
    PaneFrame { id, vertices, view: (2.0, id as f32, 5.0), clip: (10 * id as i32, 20, 300, 200), smooth: id == 2, pictures, under: quad }
}

#[test]
fn a_frames_passes_are_each_panes_backgrounds_pictures_and_rest_then_the_labels() {
    let quad = 6 * FLOATS;
    let frame = Frame {
        clear: [0.0; 4],
        panes: vec![pane_frame(1, vec![drawn(7, 1, 2, 1), drawn(8, 1, 2, 0), drawn(9, 1, 2, 2)]), pane_frame(2, Vec::new())],
        labels: vec![9.0; quad],
    };
    let passes: Vec<Pass> = frame.passes().collect();
    let told: Vec<_> = passes.iter().map(|p| (p.texture, p.vertices.len() / quad, p.vertices[0], p.smooth, p.clip)).collect();
    let (first, second) = (Some((10, 20, 300, 200)), Some((20, 20, 300, 200)));
    assert_eq!(
        told,
        [
            (Tex::Atlas, 1, 0.0, false, first),
            (Tex::Picture((1, 7)), 1, 7.0, true, first),
            (Tex::Picture((1, 9)), 2, 9.0, true, first),
            (Tex::Atlas, 2, 1.0, false, first),
            (Tex::Atlas, 1, 0.0, true, second),
            (Tex::Atlas, 2, 1.0, true, second),
            (Tex::Atlas, 1, 9.0, false, None),
        ],
        "a picture with no quads has no pass, a pane stretched is smoothed, the labels are not clipped"
    );
    assert_eq!(passes[1].view, (2.0, 1.0, 5.0), "a picture through its pane's view");
    assert_eq!(passes[6].view, (1.0, 0.0, 0.0), "the labels as they are");

    let bare = Frame { clear: [0.0; 4], panes: vec![PaneFrame { vertices: Vec::new(), under: 0, ..pane_frame(1, Vec::new()) }], labels: Vec::new() };
    assert_eq!(bare.passes().count(), 0, "nothing to draw, no pass");
    let all_under = Frame { clear: [0.0; 4], panes: vec![PaneFrame { under: 99 * quad, ..pane_frame(1, Vec::new()) }], labels: Vec::new() };
    assert_eq!(all_under.passes().map(|p| p.vertices.len() / quad).collect::<Vec<_>>(), [3], "an `under` past the end is the whole");
}

#[test]
fn the_picture_cache_makes_a_texture_for_a_new_picture_or_version_and_gives_back_those_no_longer_wanted() {
    let frame = |pictures: Vec<(u32, Vec<Drawn>)>| Frame {
        clear: [0.0; 4],
        panes: pictures.into_iter().map(|(id, p)| pane_frame(id, p)).collect(),
        labels: Vec::new(),
    };
    let mut cache = PictureCache::<String>::default();
    let mut made = Vec::new();
    let mut sync = |cache: &mut PictureCache<String>, frame: &Frame, max: u32| {
        cache.sync(frame, max, |pixels, w, h| {
            assert_eq!(pixels.len(), (w * h * 4) as usize);
            made.push((pixels[0], w, h));
            Some(format!("{}@{w}x{h}#{}", pixels[0], made.len()))
        })
    };
    // The same picture id in two panes is two textures.
    let first = frame(vec![(1, vec![drawn(7, 1, 4, 1), drawn(8, 3, 2, 0)]), (2, vec![drawn(7, 1, 4, 1)])]);
    assert!(sync(&mut cache, &first, 64).is_empty());
    assert_eq!(cache.held(), [(7, 1), (7, 1), (8, 3)], "one with no quads to draw is kept too");
    assert_eq!(cache.get((1, 7)).map(String::as_str), Some("7@4x4#1"));
    assert_eq!(cache.get((2, 7)).map(String::as_str), Some("7@4x4#3"));
    assert!(sync(&mut cache, &first, 64).is_empty());
    assert_eq!(cache.get((2, 7)).map(String::as_str), Some("7@4x4#3"), "nothing made again while the versions stay");

    // A new version takes the old one's place, and a picture gone is given back.
    let second = frame(vec![(1, vec![drawn(7, 2, 4, 1)]), (2, vec![drawn(7, 1, 4, 1)])]);
    let mut unwanted = sync(&mut cache, &second, 64);
    unwanted.sort();
    assert_eq!(unwanted, ["7@4x4#1", "8@2x2#2"]);
    assert_eq!(cache.held(), [(7, 1), (7, 2)]);
    assert_eq!(cache.get((1, 7)).map(String::as_str), Some("7@4x4#4"));
    assert_eq!(cache.get((1, 8)), None);

    // One with a side longer than the renderer takes is made smaller first.
    let big = frame(vec![(1, vec![drawn(5, 1, 8, 1)])]);
    sync(&mut cache, &big, 4);
    assert_eq!(cache.get((1, 5)).map(String::as_str), Some("5@4x4#5"));

    // What cannot be made keeps the texture it had, and pixels short of their size make none.
    let newer = frame(vec![(1, vec![drawn(5, 2, 8, 1)])]);
    assert!(cache.sync(&newer, 4, |_, _, _| None).is_empty());
    assert_eq!((cache.held(), cache.get((1, 5)).map(String::as_str)), (vec![(5, 1)], Some("5@4x4#5")));
    let short = frame(vec![(1, vec![Drawn { rgba: Arc::new(vec![0; 8]), ..drawn(6, 1, 4, 1) }, Drawn { width: 0, ..drawn(4, 1, 4, 1) }])]);
    let unwanted = cache.sync(&short, 64, |_, _, _| panic!("not asked to make them"));
    assert_eq!(unwanted, ["5@4x4#5"]);
    assert!(cache.held().is_empty());
}

#[test]
fn ui_glyphs_are_clipped_to_the_labels_hit_area() {
    let mut fonts = Fonts::new(None, 24.0, 1.25);
    let family = fonts.family.clone();
    fonts.set_ui(Some(&family), 1.5);
    let rect = Rect::new(11.0, 2.0, 40.0, 18.0);
    let palette = Palette::default();
    let label =
        Label { lettering: crate::style::Lettering::Cell, text: "WWW".into(), rect, bg: palette.background, fg: palette.foreground, bold: true, alpha: 1.0 };
    let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &palette, &window(vec![], &[label]));
    assert!(frame.labels.len() > 6 * FLOATS);
    for v in frame.labels.chunks(FLOATS).skip(6) {
        assert!((rect.x..=rect.right()).contains(&v[0]) && (rect.y..=rect.bottom()).contains(&v[1]));
    }
}

#[test]
fn inline_words_use_the_shaped_advance_and_stop_at_the_edge() {
    let mut inline = builder::Inline::default();
    let clip = Rect::new(15.0, 10.0, 100.0, 30.0);
    let title = inline.advance(clip, 43.2, 9.0);
    let note = inline.advance(clip, 89.2, 9.0);
    assert_eq!((title.x, title.w), (clip.x, 44.0));
    assert_eq!(note.x, title.right() + 9.0);
    assert_eq!(note.right(), clip.right());
    assert_eq!(inline.advance(clip, 42.0, 9.0).w, 0.0);
}

/// The quads after the cells' backgrounds of `s` drawn with `look`, 10 × 20 cells.
fn quads_of(s: &Screen, look: Look, focused: bool) -> (Vec<Vec<f32>>, Vec<Vec<f32>>) {
    let mut fonts = Fonts::new(None, 18.0, 1.2);
    let grid = CellGrid { origin: (0.0, 0.0), pad: 0.0, top: 0.0, cell: (10.0, 20.0), scale: 1.0, shift: 0.0 };
    let none = Pictures::default();
    let content = window(vec![PaneContent { look, focused, ..shown(Some(s), grid, &none) }], &[]);
    let frame = build(&mut Atlas::default(), &mut Counted::default(), &mut fonts, &Palette::default(), &content);
    let quads = |v: &[f32]| v.chunks(6 * FLOATS).map(<[f32]>::to_vec).collect::<Vec<_>>();
    let pane = &frame.panes[0];
    (quads(&pane.vertices[..pane.under]), quads(&pane.vertices[pane.under..]))
}

#[test]
fn the_settings_shape_and_opacity_are_the_cursors_where_the_program_chose_no_shape() {
    let mut s = screen("");
    s.cells.iter_mut().for_each(|c| c.bg = Color::Background);
    let look = Look { cursor: CursorShape::Beam, opacity: 0.5, ..Look::default() };
    s.cursor.shape = CursorShape::Default;
    let (_, front) = quads_of(&s, look, true);
    assert_eq!(front.len(), 1, "the beam alone");
    assert_eq!((front[0][0], front[0][FLOATS], front[0][7]), (30.0, 32.0, 0.5), "a beam two pixels wide, half opaque");
    s.cursor.shape = CursorShape::Block;
    let (back, front) = quads_of(&s, look, true);
    let block = back.last().unwrap();
    assert_eq!((front.len(), block[0], block[FLOATS], block[7]), (0, 30.0, 40.0, 0.5), "the program's own block, as opaque as the settings say");
}

#[test]
fn text_too_close_to_what_is_behind_it_is_corrected_and_shapes_are_not() {
    let palette = Palette::default();
    let ink = |c: char, attrs: u16, least: f32| {
        let mut s = screen("");
        s.cursor.visible = false;
        s.cells.iter_mut().for_each(|c| c.bg = Color::Background);
        (s.cells[0].c, s.cells[0].fg, s.cells[0].bg, s.cells[0].flags) = (c, Color::Rgb(40, 40, 60), Color::Rgb(30, 30, 46), attrs);
        let (_, front) = quads_of(&s, Look { contrast: least, ..Look::default() }, true);
        <[f32; 3]>::try_from(&front[0][4..7]).unwrap()
    };
    let own = palette.rgb(Color::Rgb(40, 40, 60));
    let behind = palette.rgb(Color::Rgb(30, 30, 46));
    let ratio = |c| crate::palette::contrast(c, behind);
    assert_eq!(ink('a', 0, 1.0), own, "off, as the program chose it");
    assert!(ratio(ink('a', 0, 4.5)) >= 4.5);
    let faint = ratio(ink('a', flags::DIM, 4.5));
    assert!((2.25..3.0).contains(&faint), "faint text is still fainter: {faint}");
    for shape in ['█', '▄', '│', '\u{e0b0}'] {
        assert_eq!(ink(shape, 0, 4.5), own, "{shape}");
    }
}
