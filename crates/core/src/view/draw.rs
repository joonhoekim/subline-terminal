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
        let ui = self.ui();
        let (cw, ch) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let (w, h) = (unicode_width::UnicodeWidthStr::width(text.as_str()) as f32 * cw + 2.0 * cw, ch * 1.6);
        let tile = a.tile(id);
        let body = tile.body;
        let margin = 2.0 * self.pad();
        let above = a.lines.over(id, tile).map_or(0.0, |(_, r)| body.bottom() - r.y);
        let rect = Rect::new(body.right() - w - margin, body.bottom() - h - margin - above, w, h);
        Some(Label { lettering: ui.text(14.0, false), text, rect, bg: self.shared.palette.cursor, fg: self.shared.palette.background, bold: true, alpha: 1.0 })
    }

    /// The pane whose badge is at a surface point.
    pub(super) fn badge_at(&self, at: (f64, f64)) -> Option<PaneId> {
        let a = self.arrangement();
        a.tiles.tiles.iter().filter(|(_, t)| !t.folded).map(|(id, _)| *id).find(|&id| self.badge(&a, id).is_some_and(|b| self.inside(at, b.rect)))
    }

    pub(super) fn labels(&self, a: &Arrangement) -> Vec<Label> {
        let bar = self.topbar().into_iter().flat_map(|t| t.words.into_iter().chain(t.buttons.into_iter().map(|(_, l)| l)));
        let ids: Vec<PaneId> = a.tiles.tiles.iter().filter(|(_, t)| !t.folded).map(|(id, _)| *id).collect();
        let preview = self.settings_preview().map(|area| {
            let candidate = self.page.as_ref().and_then(picker::Picker::edition_preview);
            let ui = candidate.map_or_else(|| self.ui(), |c| Ui::new(c, &c.palette, self.shared.scale as f32));
            let y = self.bar_height();
            Label {
                lettering: ui.text(12.0, true),
                text: format!(
                    "{} · {}",
                    lang::t().preview,
                    match candidate.map(|c| c.edition.name()) {
                        Some(name) => name,
                        None => match self.shared.config.edition {
                            crate::edition::Edition::Custom => ui.style.name(),
                            edition => edition.name(),
                        },
                    }
                ),
                rect: Rect::new(area.x, y, area.w, area.y - y),
                bg: ui.surface,
                fg: ui.accent,
                bold: true,
                alpha: 1.0,
            }
        });
        bar.chain(preview)
            .chain(ids.iter().flat_map(|&id| self.scrollbar_labels(a, id)))
            .chain(ids.iter().filter_map(|&id| self.fresh_line(a, id)))
            .chain(ids.iter().filter_map(|&id| self.badge(a, id)))
            .chain(self.palette_rows().into_iter().flatten().flat_map(|(_, l)| l))
            .chain(ids.iter().flat_map(|&id| self.history_body(a, id).into_iter().chain(self.history_rows(a, id).into_iter().flatten().flat_map(|r| r.labels))))
            .chain(self.asked_rows())
            .chain(self.context_lines(a).into_iter().flat_map(|l| l.labels))
            .chain(self.menu_labels())
            .chain(self.tip_label())
            .collect()
    }

    fn menu_labels(&self) -> Vec<Label> {
        let p = &self.shared.palette;
        let ui = self.ui();
        let mut labels = Vec::new();
        for (item, rect) in self.pointer.menu.iter().flat_map(|m| &m.items) {
            let bg = if self.styled() { ui.surface } else { p.mix(0.16) };
            labels.push(Label { lettering: ui.text(14.0, false), text: item.words().into(), rect: *rect, bg, fg: p.foreground, bold: false, alpha: 0.97 });
            if self.styled() {
                let unit = ui.px(2.0);
                let line = if ui.style == config::Style::Editorial { Rect { y: rect.bottom() - unit, h: unit, ..*rect } } else { Rect { w: unit, ..*rect } };
                labels.push(Label::patch(line, ui.accent, 1.0));
            }
        }
        labels
    }

    /// Over the panes when there are more than one: each one's header, the borders between
    /// them, those without the keys dimmed, the marks of what passes between them, and where a
    /// pane dragged would dock.
    pub(super) fn chrome(&self, a: &Arrangement) -> Vec<Label> {
        if self.page.is_some() {
            return Vec::new();
        }
        let meter = self.instruments(a);
        if a.tiles.tiles.len() < 2 {
            return meter.into_iter().chain(self.dock_label()).collect();
        }
        let p = &self.shared.palette;
        let patch = Label::patch;
        let headers = a.tiles.tiles.iter().filter_map(|(id, tile)| tile.header.map(|rect| self.header(*id, rect, rect.x + self.pad())));
        let rule = if self.styled() { self.ui().rule } else { p.mix(0.25) };
        let borders = a.tiles.borders.iter().map(|b| patch(b.line, rule, 1.0));
        // Between the headers of a window too narrow for its panes, which have no borders.
        let area = self.area();
        let titles: Vec<Rect> = if self.alone() { a.tiles.tiles.iter().filter_map(|(_, t)| t.header).collect() } else { Vec::new() };
        let between = titles.into_iter().flat_map(|r| {
            let under = Rect { y: r.bottom(), h: 1.0, ..r };
            let left = Rect { w: 1.0, ..r };
            [Some(under), (r.x > area.x).then_some(left)].into_iter().flatten().map(|r| patch(r, rule, 1.0))
        });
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
        let marks = self.flow_labels(a);
        meter
            .into_iter()
            .chain(headers.flatten())
            .chain(dimmed)
            .chain(borders)
            .chain(between)
            .chain(marks)
            .chain(framed.into_iter().flatten())
            .chain(self.dock_label())
            .collect()
    }

    /// Pane `id`'s header in `rect`, its words from `x`: how its session stands, its name, its
    /// note or title, a badge when it wants looking at, and the button that closes it; strong
    /// while the pane has the keys.
    fn header(&self, id: PaneId, rect: Rect, x: f32) -> Vec<Label> {
        let pane = &self.panes.all[&id];
        let p = &self.shared.palette;
        let ui = self.ui();
        let cw = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height)).0;
        let (bg, fg, dim) = if id == self.panes.focus { (p.mix(0.16), p.foreground, p.mix(0.6)) } else { (p.mix(0.06), p.mix(0.6), p.mix(0.4)) };
        let close = drag::close_button(rect);
        let active = id == self.panes.focus;
        let machine = ui.style == config::Style::Workstation;
        let quiet = ui.style == config::Style::Silence;
        let pocket = ui.style == config::Style::Gameboy;
        let garden = ui.style == config::Style::Garden;
        let (bg, fg, dim) = if pocket && active {
            (p.foreground, p.background, p.mix(0.18))
        } else if quiet {
            (p.background, if active { p.foreground } else { ui.muted }, ui.muted)
        } else if self.styled() {
            let paper = if active { ui.surface } else { p.mix(0.02) };
            (paper, if active { ui.accent } else { p.foreground }, ui.muted)
        } else {
            (bg, fg, dim)
        };
        let mut out = vec![Label::patch(rect, bg, 1.0)];
        let unit = ui.px(1.0).min(rect.h);
        let mut x = if self.styled() { rect.x + ui.px(if machine { 8.0 } else { 14.0 }) } else { x };
        if !quiet && !garden && self.styled() {
            out.push(Label::patch(Rect::new(rect.x, rect.bottom() - unit, rect.w, unit), ui.rule, 1.0));
            if pocket {
                out.push(Label::patch(Rect::new(rect.x, rect.bottom() - 3.0 * unit, rect.w, unit), if active { p.mix(0.72) } else { ui.rule }, 1.0));
            } else if machine {
                out.push(Label::patch(Rect { w: unit.min(close.w), ..close }, ui.rule, 1.0));
            } else if active {
                out.push(Label::patch(Rect { w: ui.px(3.0).min(rect.w), ..rect }, ui.accent, 1.0));
            }
        }
        if garden || (quiet && active) {
            let side = ui.px(if garden { 16.0 } else { 5.0 });
            if x + side + cw < close.x {
                let shape = if garden { crate::style::Shape::Leaf } else { crate::style::Shape::Disc };
                let r = Rect::new(x, rect.y + ((rect.h - side) / 2.0).round(), side, side);
                let growth = self.focus_transition.as_ref().filter(|_| active && garden).map_or(1.0, |t| t.fraction);
                out.push(Label::shape(r.inset(side * 0.32 * (1.0 - growth)), if active { ui.accent } else { ui.muted }, shape));
                x += side + cw;
            }
        }
        let mut right = close.x;
        if pane.alerted && right - x >= 2.0 * cw {
            right -= 2.0 * cw;
            out.push(Label {
                lettering: ui.title(),
                text: "!".into(),
                rect: Rect::new(right, rect.y, 2.0 * cw, rect.h),
                bg,
                fg: if pocket && active { fg } else { p.rgb(tui::YELLOW) },
                bold: true,
                alpha: 0.0,
            });
        }
        let info = self.info_of(id);
        let doing = info.and_then(|i| self.sidebar.list.indicator(i));
        let note = doing.zip(info).and_then(|(status, session)| status.note(session));
        let mark = doing.map(|i| (self.sidebar.list.mark(i), p.rgb(i.colour), true));
        let mark = if pocket && active {
            Some((mark.map_or("▶", |m| m.0), fg, true))
        } else if machine {
            let side = ui.px(8.0).min(rect.h);
            if right - x > side + cw {
                let lamp = Rect::new(x, (rect.y + (rect.h - side) / 2.0).round(), side, side);
                let alpha = doing.map_or(1.0, |i| self.sidebar.list.lamp(i.state));
                out.push(Label::patch(lamp, mark.map_or(if active { ui.accent } else { ui.rule }, |m| m.1), alpha));
                x += side + cw;
            }
            mark.filter(|_| doing.is_some_and(|i| i.source.is_some()))
        } else {
            mark
        };
        let words = [mark, Some((pane.name.as_str(), fg, true)), Some((note.unwrap_or(&pane.title), dim, false))];
        for (text, fg, bold) in words.into_iter().flatten().filter(|(text, ..)| !text.is_empty()) {
            if ui.style == config::Style::Editorial || garden || quiet {
                let rect = Rect { x, w: (right - cw - x).max(0.0), ..rect };
                let size = match (bold, quiet, garden) {
                    (false, ..) => 12.0,
                    (_, true, _) => 14.0,
                    (_, _, true) => 19.0,
                    _ => 18.0,
                };
                let lettering = ui.inline(size, !bold, 9.0, false);
                out.push(Label { lettering, text: text.into(), rect, bg, fg, bold, alpha: 0.0 });
                continue;
            }
            let room = ((right - cw - x) / cw).floor().max(0.0) as usize;
            if room < 2 {
                break;
            }
            let text = tui::fit(text, room);
            let w = tui::width(&text) as f32 * cw;
            out.push(Label {
                lettering: if bold { ui.title() } else { ui.text(12.0, true) },
                text,
                rect: Rect::new(x, rect.y, w, rect.h),
                bg,
                fg,
                bold,
                alpha: 0.0,
            });
            x += w + cw;
        }
        out.push(Label { lettering: Lettering::Icon(ui.style), text: crate::boxes::CLOSE.into(), rect: close, bg, fg: dim, bold: true, alpha: 0.0 });
        out
    }

    /// The frame to draw now, glyphs put into the atlas on the way.
    pub fn frame(&mut self, atlas: &mut scene::Atlas, texture: &mut dyn scene::Texture) -> scene::Frame {
        let motion = self.shared.config.ui_motion.then(|| self.activity_frame());
        self.sidebar.list.set_palette(&self.shared.palette);
        self.sidebar.list.begin_frame(motion);
        if let Some(page) = &mut self.page {
            page.set_palette(&self.shared.palette);
            page.begin_frame(motion);
        }
        self.bars_linger();
        let a = self.arrangement();
        let (mut labels, chrome) = (self.labels(&a), self.chrome(&a));
        self.viewer_labels(&mut labels);
        let over = self.over();
        let typing = self.typing_at(&a);
        self.report_ime_cursor(&a, &over, &typing);

        let paged = over.page.is_some();
        let hint = (self.shared.config.hint_style, self.shared.config.hint_color.color());
        let open: Vec<PaneId> = a.tiles.tiles.iter().filter(|(_, t)| !t.folded).map(|(id, _)| *id).collect();
        let placed: Vec<Placed> = open.iter().map(|id| self.placed(&a, *id, paged)).collect();
        let mut dressed: Vec<Dressed> = open.iter().map(|id| self.panes.dress(*id, over.page.as_ref(), self.sidebar.browse.as_ref(), hint)).collect();
        if !paged
            && let Some(gap) = self.active_gap()
            && let Some(d) = dressed.iter_mut().find(|d| d.live && d.id == self.panes.focus)
            && let Some(screen) = d.screen
        {
            gap.apply(d.lined.get_or_insert_with(|| screen.clone()));
            if let Some((start, end)) = &mut d.selected {
                start.0 = gap.displayed(start.0, start.1);
                end.0 = gap.displayed(end.0, end.1);
            }
            for (row, col, _, _) in &mut d.found {
                *row = gap.displayed(*row, *col);
            }
        }
        let focused = self.focused && !(self.sidebar.focused && (over.side.is_some() || over.panel.is_some())) && self.sidebar.browse.is_none();
        let cursor_on = self.cursor_on();
        let composed = |at: TypingAt| if typing == at { self.ime.preedit.as_str() } else { "" };
        let look = self.shared.config.look();
        let panes = dressed
            .iter()
            .zip(placed)
            .map(|(d, placed)| {
                let here = d.id == self.panes.focus;
                scene::PaneContent {
                    id: d.id.0,
                    screen: d.lined.as_ref().or(d.screen),
                    grid: placed.grid,
                    clip: placed.clip,
                    magnify: placed.magnify,
                    focused: here && focused,
                    cursor_on: !here || cursor_on || paged,
                    preedit: if here { composed(TypingAt::Pane) } else { "" },
                    selected: d.selected,
                    found: &d.found,
                    boxed: &d.boxed,
                    box_color: hint.1,
                    pictures: &self.panes.all[&d.id].pictures,
                    pictured: d.live,
                    look: if here && paged { scene::Look::default() } else { look },
                }
            })
            .collect();
        let preview_palette = self.page.as_ref().and_then(picker::Picker::edition_preview).map(|c| &c.palette);
        let side = over.side.as_ref().map(|screen| scene::Sidebar {
            screen,
            palette: preview_palette,
            grid: {
                let mut grid = self.window_cell_grid();
                if let Some(area) = self.settings_preview() {
                    grid.origin.0 += area.x;
                    grid.origin.1 = area.y + grid.pad;
                    grid.top = area.y;
                }
                grid
            },
            preedit: composed(TypingAt::List),
            over: !paged && self.side_cols() == 0,
            headings: &over.headings,
        });
        let content = scene::Content { size: self.buffer_size(), panes, chrome: &chrome, labels: &labels, side, panel: over.panel.as_ref() };
        let mut frame = scene::build(atlas, texture, &mut self.shared.fonts, &self.shared.palette, &content);
        if self.viewer.is_some() {
            self.draw_viewer(&mut frame);
        } else {
            self.draw_attachments(&mut frame);
        }
        self.frames += 1;
        self.shared.dirty = false;
        self.schedule_activity();
        frame
    }

    /// The bar along a pane's bottom shows for a while after the pane moved along its lines.
    fn bars_linger(&mut self) {
        for pane in self.panes.all.values_mut().filter(|p| p.hscroll.px != p.along_seen) {
            pane.along_seen = pane.hscroll.px;
            pane.along_until = Some(std::time::Instant::now() + BAR_LINGER);
        }
    }

    /// The window's own screens as this frame draws them: the page and the list, lit where the
    /// pointer is over them or presses.
    fn over(&mut self) -> Over {
        let lit = |side: bool| match self.pointer.pressed.map(|t| (t, true)).or(self.pointer.hover.map(|t| (t, false))) {
            Some((Target::Side(h), p)) if side => Some((h, p)),
            Some((Target::Picker(h), p)) if !side => Some((h, p)),
            _ => None,
        };
        let (in_list, in_page) = (lit(true), lit(false));
        self.sidebar.list.lit = in_list;
        if let Some(page) = &mut self.page {
            page.lit = in_page;
        }
        let grid = self.page_grid();
        let page = self.page.as_ref().map(|p| Self::surfaced(p.screen(grid.cols, grid.rows), &self.shared.palette));
        let preview = self.settings_preview();
        let candidate = self.page.as_ref().and_then(picker::Picker::edition_preview);
        let config = candidate.unwrap_or(&self.shared.config);
        let palette = candidate.map_or(&self.shared.palette, |c| &c.palette);
        let styled = config.style != config::Style::Classic;
        let cols = match (preview, styled, page.is_some()) {
            (Some(area), false, _) if candidate.is_some() => ((area.w - self.pad()) / self.shared.fonts.cell_width).floor() as usize,
            (Some(_), false, _) => config.sidebar_width as usize,
            (_, _, true) => 0,
            _ => self.side_shown(),
        };
        let mut headings = Vec::new();
        let side = (cols > 0).then(|| {
            let rows = preview.map_or(grid.rows, |area| ((area.h - 2.0 * self.pad()) / self.shared.fonts.cell_height).floor() as u16);
            let (screen, titles) = self.sidebar.list.side_layout(cols as u16, rows, self.sidebar.focused, self.shared.fonts.has_ui());
            headings = titles;
            Self::surfaced(screen, palette)
        });
        let mut panel = if let Some(area) = preview.filter(|_| styled) {
            let mut panel = self.sidebar.list.panel(area, self.shared.scale as f32, config, palette, false, "");
            panel.preview_fonts = candidate.map(|c| [c.ui_font.clone(), c.font.clone()]);
            Some(panel)
        } else {
            self.panel()
        };
        if let Some(p) = &mut panel {
            p.place_query(&mut self.shared.fonts, self.shared.palette.foreground, self.shared.scale as f32);
        }
        Over { page, side, headings, panel }
    }

    /// `screen` with the colours its surfaces are named by (`tui::SURFACE` and the two raised
    /// from it) as the palette has them.
    fn surfaced(mut screen: Screen, palette: &Palette) -> Screen {
        let mix = |by: f32| {
            let [r, g, bl] = palette.mix(by).map(|v| (v * 255.0).round() as u8);
            proto::Color::Rgb(r, g, bl)
        };
        let (plain, raised, pressed) = (mix(0.12), mix(0.2), mix(0.28));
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
    }

    /// Where what is typed shows: on a context line that takes it, else in the list while it
    /// has the keys, else in the focused pane.
    fn typing_at(&self, a: &Arrangement) -> TypingAt {
        match self.context_caret(a) {
            Some(caret) => TypingAt::Line(caret),
            None if self.list_has_keys() && self.page.is_none() => TypingAt::List,
            None => TypingAt::Pane,
        }
    }

    /// The cursor where typing shows told to the input method (and the compositor, which may
    /// lift the window to keep it above an on-screen keyboard). The focused pane's only while
    /// it is in sight: looking back in the history it is far below the window.
    fn report_ime_cursor(&mut self, a: &Arrangement, over: &Over, typing: &TypingAt) {
        let rect = match typing {
            TypingAt::Line(caret) => Some(*caret),
            TypingAt::List => over.panel.as_ref().and_then(|p| p.caret).map(|r| self.logical_cell((r.x, r.y), (r.w, r.h))).or_else(|| {
                over.side.as_ref().map(|side| {
                    let ((ox, oy), cell, c) = (self.side_origin(), self.window_cell_grid().cell, side.cursor);
                    self.logical_cell((ox + c.col as f32 * cell.0, oy + c.row as f32 * cell.1), cell)
                })
            }),
            TypingAt::Pane => self.pane().screen.as_ref().filter(|s| s.cursor.visible && self.pane().history.offset() == 0).map(|screen| {
                let (cells, c) = (self.cell_grid_in(a), screen.cursor);
                let row = self.active_gap().map_or(c.row as usize, |g| g.displayed(c.row as usize, c.col as usize));
                let y = cells.origin.1 + (row as f32 - screen.above as f32) * cells.cell.1 + cells.shift;
                self.logical_cell((cells.origin.0 + c.col as f32 * cells.cell.0, y), cells.cell)
            }),
        };
        if let Some(rect) = rect {
            self.tell_ime(rect);
        }
    }

    /// Where pane `id`'s screen is drawn: in its tile through how far it is magnified, or the
    /// page's over the whole terminal area in the focused pane's place (`paged`).
    fn placed(&self, a: &Arrangement, id: PaneId, paged: bool) -> Placed {
        let (pane, tile, here) = (&self.panes.all[&id], a.tile(id), id == self.panes.focus);
        let (grid, clip) = if here && paged {
            let (window, (w, h)) = (self.window_cell_grid(), self.buffer_size());
            let (across, down) = (w as f32 - 2.0 * window.pad, h as f32 - 2.0 * window.pad - window.top);
            (window, Rect::new(window.pad, window.pad + window.top, across.max(0.0), down.max(0.0)))
        } else {
            (self.pane_cell_grid_in(a, id), tile.text)
        };
        let (z, body) = (pane.magnified, tile.body);
        let sharp = pane.sharp && z != 1.0 && !(here && self.touch.pinch.is_some());
        Placed { grid, clip, magnify: scene::Magnify { view: (z, pane.pan.0 + body.x * (1.0 - z), pane.pan.1 + body.y * (1.0 - z)), sharp } }
    }

    /// A cell at physical `at`, `cell` big, in logical pixels.
    fn logical_cell(&self, at: (f32, f32), cell: (f32, f32)) -> (i32, i32, i32, i32) {
        let s = self.shared.scale as f32;
        ((at.0 / s) as i32, (at.1 / s) as i32, (cell.0 / s) as i32, (cell.1 / s) as i32)
    }
}

/// The window's own screens in a frame: the page drawn in the panes' place, and the list beside
/// them (none under a page).
struct Over {
    page: Option<Screen>,
    side: Option<Screen>,
    headings: Vec<tui::Heading>,
    panel: Option<picker::panel::Panel>,
}

/// Where what is typed shows in a frame, which the input method's cursor follows and where
/// what it composes is drawn.
#[derive(PartialEq)]
enum TypingAt {
    /// On a context line: its caret's rectangle, logical pixels.
    Line((i32, i32, i32, i32)),
    /// In the list's search.
    List,
    /// At the focused pane's cursor.
    Pane,
}

/// Where a pane's screen is drawn in a frame.
struct Placed {
    grid: CellGrid,
    clip: Rect,
    magnify: scene::Magnify,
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

impl PaneSet {
    /// What pane `id` shows in a frame. The page (`page`) and the session looked at from the
    /// list (`browse`, its screen once it came) are shown in the focused pane's place, the
    /// page alone.
    fn dress<'a>(
        &'a self,
        id: PaneId,
        page: Option<&'a Screen>,
        browse: Option<&'a (String, Option<Screen>)>,
        hint: (crate::hints::Style, proto::Color),
    ) -> Dressed<'a> {
        let (pane, here) = (&self.all[&id], id == self.focus);
        let live = page.is_none() && !(here && browse.is_some());
        let browsed = browse.and_then(|(_, screen)| screen.as_ref()).filter(|_| page.is_none());
        let screen = match (here, page) {
            (true, _) => page.or(browsed).or(pane.screen.as_ref().filter(|_| browse.is_none())),
            (false, Some(_)) => None,
            (false, None) => pane.screen.as_ref(),
        };
        pane.dressed(id, screen, live, hint)
    }
}

impl Pane {
    /// `screen` in this pane's place as a frame draws it: when it is the session's own (`live`),
    /// the link under the pointer underlined or the hints over it, and what is selected and
    /// found on it.
    fn dressed<'a>(&self, id: PaneId, screen: Option<&'a Screen>, live: bool, (hint_style, hint_color): (crate::hints::Style, proto::Color)) -> Dressed<'a> {
        let lined = self.link_under.as_ref().filter(|_| live).zip(screen).map(|(link, screen)| {
            let mut screen = screen.clone();
            for &(row, col) in &link.cells {
                if let Some(cell) = screen.cells.get_mut(row * screen.cols as usize + col) {
                    cell.flags |= proto::flags::UNDERLINE;
                }
            }
            screen
        });
        let (lined, boxed) = match (self.hints.as_ref().filter(|_| live), screen) {
            (Some(hints), Some(screen)) => {
                let (over, boxed) = hints.over(screen, hint_style, hint_color);
                (Some(over), boxed)
            }
            _ => (lined, Vec::new()),
        };
        let shown = lined.as_ref().or(screen);
        let selected = self.selection.filter(|_| live).zip(shown).map(|(sel, screen)| sel.span(screen));
        let selected = if self.select.is_some() && live { shown.and_then(|screen| self.select_span(screen)) } else { selected };
        let found = self.find.as_ref().zip(shown.filter(|_| live)).map(|(f, s)| f.on_screen(s)).unwrap_or_default();
        Dressed { id, screen, lined, boxed, found, selected, live }
    }
}

impl View {
    /// Logical x, y, width and height of a live document, then the visible
    /// top and bottom in window coordinates. Scrolling clips the document,
    /// keeping its layout stable even when its first row leaves the screen.
    pub fn web_area(&self, link: &str) -> Option<[f64; 6]> {
        let (base, fragment) = link.split_once('#')?;
        let single = proto::inline_height(fragment).is_some();
        let pane = self.pane();
        let screen = pane.screen.as_ref()?;
        let cols = usize::from(screen.cols);
        if cols == 0 || !screen.links.iter().any(|url| url.starts_with(base)) {
            return None;
        }
        let a = self.arrangement();
        let id = self.panes.focus;
        let Placed { grid, clip, magnify } = self.placed(&a, id, false);
        let (zoom, dx, dy) = magnify.view;
        let (cw, ch) = (grid.cell.0 * zoom, grid.cell.1 * zoom);
        let covered = self.page.is_some()
            || self.viewer.is_some()
            || self.pointer.menu.is_some()
            || self.palette.is_some()
            || self.sidebar.drawer
            || self.sidebar.browse.is_some()
            || pane.command_history.is_some()
            || pane.hints.is_some()
            || !self.previews().is_empty();
        if single {
            let gap = self.web_gap(link, ch, clip.h)?;
            let left = (grid.origin.0 * zoom + dx + cw * gap.left as f32).max(clip.x);
            let right = (grid.origin.0 * zoom + dx + cw * gap.right as f32).min(clip.right());
            let y = (grid.origin.1 + grid.shift) * zoom + dy + ch * (gap.row as f32 - gap.up as f32 - screen.above as f32);
            let h = ch * gap.rows() as f32;
            let gutter = (16. * self.shared.scale as f32).min((right - left) * 0.06);
            let top = y.max(clip.y + self.place_in(&a, id).covered as f32 * grid.cell.1);
            let bottom = (y + h).min(clip.bottom());
            if right <= left || bottom <= top {
                return None;
            }
            return Some(
                [left + gutter, y, right - left - 2. * gutter, h, top, if covered { top } else { bottom }].map(|px| f64::from(px) / self.shared.scale),
            );
        }
        let (_, height) = proto::web_row(fragment)?;
        let mut first = None;
        let mut end = cols;
        let mut last = 0;
        for (row, cells) in screen.cells.chunks_exact(cols).enumerate() {
            let marker = |col: usize| {
                let url = screen.links.get(cells[col].link? as usize)?;
                let (key, fragment) = url.split_once('#')?;
                let (index, rows) = proto::web_row(fragment)?;
                (key == base && rows == height).then_some(index)
            };
            let Some((col, index)) = (0..cols).find_map(|col| marker(col).map(|i| (col, i))) else { continue };
            let (start, x, offset) = *first.get_or_insert((row, col, index));
            if x != col || row - start + offset != index || row > last + 1 && row != start {
                return None;
            }
            last = row;
            // In a nested terminal a neighbouring panel can start mid-row.
            if let Some(next) = (col + 1..end).find(|&i| marker(i).is_none() && !matches!(cells[i].c, ' ' | '\0')) {
                end = next;
            }
        }
        let (first, col, offset) = first?;
        let x = (grid.origin.0 * zoom + dx + cw * col as f32).max(clip.x);
        let right = (grid.origin.0 * zoom + dx + cw * end as f32).min(clip.right());
        let y = (grid.origin.1 + grid.shift) * zoom + dy + ch * (first as f32 - screen.above as f32 - offset as f32);
        let h = ch * height as f32;
        let top = (y + ch * offset as f32).max(clip.y + self.place_in(&a, id).covered as f32 * grid.cell.1);
        let bottom = (y + ch * (last - first + offset + 1) as f32).min(clip.bottom());
        if right <= x || bottom <= top {
            return None;
        }
        Some([x, y, right - x, h, top, if covered { top } else { bottom }].map(|px| f64::from(px) / self.shared.scale))
    }
}
