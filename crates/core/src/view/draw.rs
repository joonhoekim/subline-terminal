//! Drawing a frame: the panes' screens and what lies over them, the badge, the menu, and the
//! panes' headers and borders.

use super::*;

impl View {
    /// "New output" at pane `id`'s bottom right while it looks back, buffer pixels.
    pub(super) fn badge(&self, a: &Arrangement, id: PaneId) -> Option<Label> {
        if !self.panes.all[&id].unseen || self.page.is_some() {
            return None;
        }
        let text = lang::t().new_output.to_owned();
        let (cw, ch) = (self.shared.fonts.cell_width, self.shared.fonts.cell_height);
        let (w, h) = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * cw + 2.0 * cw, ch * 1.6);
        let tile = a.tile(id);
        let body = tile.body;
        let margin = 2.0 * self.pad();
        let above = a.lines.over(id, tile).map_or(0.0, |(_, r)| body.bottom() - r.y);
        let rect = Rect::new(body.right() - w - margin, body.bottom() - h - margin - above, w, h);
        Some(Label { text, rect, bg: self.shared.palette.cursor, fg: self.shared.palette.background, bold: true, alpha: 1.0 })
    }

    /// The pane whose badge is at a surface point.
    pub(super) fn badge_at(&self, at: (f64, f64)) -> Option<PaneId> {
        let a = self.arrangement();
        a.tiles.tiles.iter().map(|(id, _)| *id).find(|&id| self.badge(&a, id).is_some_and(|b| self.inside(at, b.rect)))
    }

    pub(super) fn labels(&self, a: &Arrangement) -> Vec<Label> {
        let bar = self.topbar().into_iter().flat_map(|t| t.words.into_iter().chain(t.buttons.into_iter().map(|(_, l)| l)));
        let ids: Vec<PaneId> = a.tiles.tiles.iter().map(|(id, _)| *id).collect();
        bar.chain(ids.iter().flat_map(|&id| self.scrollbar_labels(a, id)))
            .chain(ids.iter().filter_map(|&id| self.badge(a, id)))
            .chain(self.palette_rows().into_iter().flatten().flat_map(|(_, l)| l))
            .chain(ids.iter().flat_map(|&id| self.history_body(a, id).into_iter().chain(self.history_rows(a, id).into_iter().flatten().flat_map(|r| r.labels))))
            .chain(self.context_lines(a).into_iter().flat_map(|l| l.labels))
            .chain(self.menu_labels())
            .chain(self.tip_label())
            .collect()
    }

    fn menu_labels(&self) -> Vec<Label> {
        let p = &self.shared.palette;
        self.pointer
            .menu
            .iter()
            .flat_map(|m| &m.items)
            .map(|(item, rect)| Label { text: item.words().into(), rect: *rect, bg: p.mix(0.16), fg: p.foreground, bold: false, alpha: 0.97 })
            .collect()
    }

    /// Over the panes when there are more than one: each one's header, the borders between
    /// them, those without the keys dimmed, and where a pane dragged would dock.
    pub(super) fn chrome(&self, a: &Arrangement) -> Vec<Label> {
        if a.tiles.tiles.len() < 2 || self.page.is_some() {
            return Vec::new();
        }
        let p = &self.shared.palette;
        let patch = |rect: Rect, bg, alpha| Label { text: String::new(), rect, bg, fg: bg, bold: false, alpha };
        let headers = a.tiles.tiles.iter().filter_map(|(id, tile)| tile.header.map(|rect| self.header(*id, rect, tile.text.x)));
        let borders = a.tiles.borders.iter().map(|b| patch(b.line, p.mix(0.25), 1.0));
        let dim = self.shared.config.dim;
        let dimmed = a.tiles.tiles.iter().filter(|(id, _)| *id != self.panes.focus && dim > 0.0).map(|(_, tile)| patch(tile.body, p.background, dim));
        // The session chosen on the list is another pane's: that pane is framed, not looked at.
        let chosen = self.sidebar.list.chosen_name().filter(|_| self.sidebar.focused).and_then(|n| self.pane_showing(&n)).filter(|id| *id != self.panes.focus);
        let framed = chosen.and_then(|id| a.tiles.tile(id)).map(|t| {
            let (r, w) = (t.rect, (2.0 * self.shared.scale as f32).round());
            [(r.x, r.y, r.w, w), (r.x, r.bottom() - w, r.w, w), (r.x, r.y, w, r.h), (r.right() - w, r.y, w, r.h)]
                .map(|(x, y, w, h)| patch(Rect { x, y, w, h }, p.cursor, 1.0))
        });
        // The borders lie on the first pixels of the pane after them: over its dimming.
        headers.flatten().chain(dimmed).chain(borders).chain(framed.into_iter().flatten()).chain(self.dock_label()).collect()
    }

    /// Pane `id`'s header in `rect`, its words from `x`: how its session stands, its name, its
    /// note or title, a badge when it wants looking at, and the button that closes it; strong
    /// while the pane has the keys.
    fn header(&self, id: PaneId, rect: Rect, x: f32) -> Vec<Label> {
        let pane = &self.panes.all[&id];
        let p = &self.shared.palette;
        let cw = self.shared.fonts.cell_width;
        let (bg, fg, dim) = if id == self.panes.focus { (p.mix(0.16), p.foreground, p.mix(0.6)) } else { (p.mix(0.06), p.mix(0.6), p.mix(0.4)) };
        let close = drag::close_button(rect);
        let mut out = vec![Label { text: String::new(), rect, bg, fg, bold: false, alpha: 1.0 }];
        let mut right = close.x;
        if pane.alerted {
            right -= 2.0 * cw;
            out.push(Label { text: "!".into(), rect: Rect::new(right, rect.y, 2.0 * cw, rect.h), bg, fg: p.rgb(tui::YELLOW), bold: true, alpha: 0.0 });
        }
        let info = self.info_of(id);
        let doing = info.and_then(crate::activity::shown);
        let note = info.and_then(|i| i.status.as_ref()).map(|said| said.note.as_str()).filter(|n| doing.is_some() && !n.is_empty());
        let mark = doing.map(|(state, mark)| {
            let colour = match state {
                proto::Activity::Waiting => tui::YELLOW,
                proto::Activity::Done => tui::GREEN,
                proto::Activity::Error => tui::RED,
                proto::Activity::Busy | proto::Activity::Idle => tui::ACCENT,
            };
            (mark, p.rgb(colour), true)
        });
        let words = [mark, Some((pane.name.as_str(), fg, true)), Some((note.unwrap_or(&pane.title), dim, false))];
        let mut x = x;
        for (text, fg, bold) in words.into_iter().flatten().filter(|(text, ..)| !text.is_empty()) {
            let room = ((right - cw - x) / cw).floor().max(0.0) as usize;
            if room < 2 {
                break;
            }
            let text = tui::fit(text, room);
            let w = tui::width(&text) as f32 * cw;
            out.push(Label { text, rect: Rect::new(x, rect.y, w, rect.h), bg, fg, bold, alpha: 0.0 });
            x += w + cw;
        }
        out.push(Label { text: crate::boxes::CLOSE.into(), rect: close, bg, fg: dim, bold: true, alpha: 0.0 });
        out
    }

    /// The frame to draw now, glyphs put into the atlas on the way.
    pub fn frame(&mut self, atlas: &mut scene::Atlas, texture: &mut dyn scene::Texture) -> scene::Frame {
        for pane in self.panes.all.values_mut().filter(|p| p.hscroll.px != p.along_seen) {
            pane.along_seen = pane.hscroll.px;
            pane.along_until = Some(std::time::Instant::now() + BAR_LINGER);
        }
        let a = self.arrangement();
        let labels = self.labels(&a);
        let chrome = self.chrome(&a);
        let grid = self.full_grid();
        let size = self.buffer_size();
        let cells = self.cell_grid_in(&a);
        // The cursor told to the input method (and the compositor, which may lift the window to
        // keep it above an on-screen keyboard) only while it is in sight: looking back in the
        // history it is far below the window.
        let side_keys = self.sidebar.focused && self.side_shown() > 0 && self.page.is_none();
        let caret = self.context_caret(&a);
        if let Some(rect) = caret {
            self.tell_ime(rect);
        } else if let Some(c) = self.pane().screen.as_ref().map(|s| s.cursor).filter(|c| c.visible && self.pane().offset == 0 && !side_keys) {
            let above = self.pane().screen.as_ref().map_or(0.0, |s| s.above as f32);
            let y = cells.origin.1 + (c.row as f32 - above) * cells.cell.1 + cells.shift;
            self.tell_ime(self.logical_cell((cells.origin.0 + c.col as f32 * cells.cell.0, y), cells.cell));
        }
        let mix = |by: f32| {
            let [r, g, bl] = self.shared.palette.mix(by).map(|v| (v * 255.0).round() as u8);
            proto::Color::Rgb(r, g, bl)
        };
        let (plain, raised, pressed) = (mix(0.12), mix(0.2), mix(0.28));
        let surface = |mut screen: Screen| {
            for cell in &mut screen.cells {
                for c in [&mut cell.bg, &mut cell.fg] {
                    match *c {
                        tui::SURFACE => *c = plain,
                        tui::RAISED => *c = raised,
                        tui::PRESSED => *c = pressed,
                        _ => {}
                    }
                }
            }
            screen
        };
        let lit = |side: bool| match self.pointer.pressed.map(|t| (t, true)).or(self.pointer.hover.map(|t| (t, false))) {
            Some((Target::Side(h), p)) if side => Some((h, p)),
            Some((Target::Picker(h), p)) if !side => Some((h, p)),
            _ => None,
        };
        self.sidebar.list.lit = lit(true);
        if let Some(picker) = &mut self.page {
            picker.lit = lit(false);
        }
        let picked = self.page.as_ref().map(|p| surface(p.screen(grid.cols, grid.rows)));
        let side_cols = self.side_shown();
        let side = (side_cols > 0 && picked.is_none()).then(|| surface(self.sidebar.list.side_screen(side_cols as u16, grid.rows, self.sidebar.focused)));
        // The sidebar has the keys: the input method composes on its search line.
        if let Some(c) = side.as_ref().map(|s| s.cursor).filter(|_| side_keys && caret.is_none()) {
            let ((ox, oy), cell) = (self.side_origin(), self.window_cell_grid().cell);
            self.tell_ime(self.logical_cell((ox + c.col as f32 * cell.0, oy + c.row as f32 * cell.1), cell));
        }
        let browsed = self.sidebar.browse.as_ref().and_then(|(_, s)| s.as_ref()).filter(|_| picked.is_none());
        let config = &self.shared.config;
        let (hint_style, hint_color) = (config.hint_style, config.hint_color.color());
        let dressed: Vec<Dressed> = a
            .tiles
            .tiles
            .iter()
            .map(|(id, _)| {
                let pane = &self.panes.all[id];
                let here = *id == self.panes.focus;
                // The settings and the session looked at from the list are shown in the focused
                // pane's place, the settings alone.
                let live = picked.is_none() && !(here && self.sidebar.browse.is_some());
                let screen = match (here, &picked) {
                    (true, _) => picked.as_ref().or(browsed).or(pane.screen.as_ref().filter(|_| self.sidebar.browse.is_none())),
                    (false, Some(_)) => None,
                    (false, None) => pane.screen.as_ref(),
                };
                let lined = pane.link_under.as_ref().filter(|_| live).zip(screen).map(|(link, screen)| {
                    let mut screen = screen.clone();
                    for &(row, col) in &link.cells {
                        if let Some(cell) = screen.cells.get_mut(row * screen.cols as usize + col) {
                            cell.flags |= proto::flags::UNDERLINE;
                        }
                    }
                    screen
                });
                let (lined, boxed) = match (pane.hints.as_ref().filter(|_| live), screen) {
                    (Some(hints), Some(screen)) => {
                        let (over, boxed) = hints.over(screen, hint_style, hint_color);
                        (Some(over), boxed)
                    }
                    _ => (lined, Vec::new()),
                };
                let shown = lined.as_ref().or(screen);
                let selected = pane.selection.filter(|_| live).zip(shown).map(|(sel, screen)| sel.span(screen));
                let selected = if pane.select.is_some() && live { shown.and_then(|screen| pane.select_span(screen)) } else { selected };
                let found = pane.find.as_ref().zip(shown.filter(|_| live)).map(|(f, s)| f.on_screen(s)).unwrap_or_default();
                Dressed { id: *id, screen, lined, boxed, found, selected, live }
            })
            .collect();
        let focused = self.focused && !(self.sidebar.focused && side.is_some()) && self.sidebar.browse.is_none();
        let preedit = if side_keys || caret.is_some() { "" } else { self.preedit.as_str() };
        let window = self.window_cell_grid();
        let (w, h) = (size.0 as f32, size.1 as f32);
        let whole = Rect::new(window.pad, window.pad + window.top, (w - 2.0 * window.pad).max(0.0), (h - 2.0 * window.pad - window.top).max(0.0));
        let grids: Vec<CellGrid> = dressed.iter().map(|d| self.pane_cell_grid_in(&a, d.id)).collect();
        let panes = dressed
            .iter()
            .zip(grids)
            .map(|(d, grid)| {
                let pane = &self.panes.all[&d.id];
                let tile = a.tile(d.id);
                let here = d.id == self.panes.focus;
                let (grid, clip) = if here && picked.is_some() { (window, whole) } else { (grid, tile.text) };
                let (z, body) = (pane.magnified, tile.body);
                let sharp = pane.sharp && z != 1.0 && !(here && self.touch.pinch.is_some());
                scene::PaneContent {
                    id: d.id.0,
                    screen: d.lined.as_ref().or(d.screen),
                    grid,
                    clip,
                    magnify: scene::Magnify { view: (z, pane.pan.0 + body.x * (1.0 - z), pane.pan.1 + body.y * (1.0 - z)), sharp },
                    focused: here && focused,
                    cursor_on: !here || self.blink_on || picked.is_some(),
                    preedit: if here { preedit } else { "" },
                    selected: d.selected,
                    found: &d.found,
                    boxed: &d.boxed,
                    box_color: hint_color,
                    pictures: &pane.pictures,
                    pictured: d.live,
                }
            })
            .collect();
        let side_grid = self.window_cell_grid();
        let over = self.side_cols() == 0;
        let content = scene::Content {
            size,
            panes,
            chrome: &chrome,
            labels: &labels,
            side: side.as_ref().map(|s| (s, side_grid, if side_keys && caret.is_none() { self.preedit.as_str() } else { "" }, over)),
        };
        let frame = scene::build(atlas, texture, &mut self.shared.fonts, &self.shared.palette, &content);
        self.frames += 1;
        self.shared.dirty = false;
        frame
    }

    /// The cursor's rectangle, logical pixels, told to the input method when it moved.
    fn tell_ime(&mut self, rect: (i32, i32, i32, i32)) {
        if self.ime_cursor != Some(rect) {
            self.ime_cursor = Some(rect);
            self.shared.out.push(Effect::ImeCursor(rect));
        }
    }

    /// A cell at physical `at`, `cell` big, in logical pixels.
    fn logical_cell(&self, at: (f32, f32), cell: (f32, f32)) -> (i32, i32, i32, i32) {
        let s = self.shared.scale as f32;
        ((at.0 / s) as i32, (at.1 / s) as i32, (cell.0 / s) as i32, (cell.1 / s) as i32)
    }
}

/// What a pane shows in a frame besides its own: the screen in its place (the settings, or the
/// session looked at from the list), that screen with its links underlined or hints over it,
/// and what is found and selected on it.
struct Dressed<'a> {
    id: PaneId,
    screen: Option<&'a Screen>,
    lined: Option<Screen>,
    boxed: Vec<(usize, usize, usize)>,
    found: Vec<(usize, usize, usize, bool)>,
    selected: Option<((usize, usize), (usize, usize))>,
    /// Its own session's screen, live.
    live: bool,
}
