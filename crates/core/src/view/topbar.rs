//! The topbar: the session's name, folder and program, the other sessions' marks, its buttons
//! and their tooltips.

use super::*;

/// The topbar: its background and words, then its buttons.
pub(super) struct Topbar {
    pub(super) words: Vec<Label>,
    pub(super) buttons: Vec<(TopButton, Label)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum TopButton {
    Sidebar,
    Fold,
    Resize,
    Split,
    History,
    Find,
    Remote,
    Slc,
    Reply,
    More,
    Close,
}

impl TopButton {
    fn text(self) -> String {
        match self {
            Self::Reply => return "Reply".into(),
            Self::Slc => return "slc".into(),
            Self::Sidebar => crate::boxes::SIDEBAR,
            Self::Fold => crate::boxes::FOLD,
            Self::Resize => crate::boxes::RESIZE,
            Self::Remote => crate::boxes::MACHINE,
            Self::Split => crate::boxes::SPLIT,
            Self::History => crate::boxes::HISTORY,
            Self::Find => crate::boxes::FIND,
            Self::More => crate::boxes::PALETTE,
            Self::Close => crate::boxes::CLOSE,
        }
        .into()
    }

    /// What the probe calls it.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Sidebar => "sidebar",
            Self::Fold => "fold",
            Self::Resize => "resize",
            Self::Remote => "remote",
            Self::Reply => "reply",
            Self::Slc => "slc",
            Self::Split => "split",
            Self::History => "history",
            Self::Find => "find",
            Self::More => "palette",
            Self::Close => "close",
        }
    }

    fn action(self) -> Option<bindings::Action> {
        Some(match self {
            Self::Slc | Self::Reply => return None,
            Self::Sidebar => bindings::Action::Sidebar,
            Self::Fold => bindings::Action::FoldPanes,
            Self::Resize => bindings::Action::ResizePanes,
            Self::Remote => bindings::Action::Remote,
            Self::Split => bindings::Action::Split,
            Self::History => bindings::Action::History,
            Self::Find => bindings::Action::Find,
            Self::More => bindings::Action::Palette,
            Self::Close => bindings::Action::CloseWindow,
        })
    }
}

impl View {
    pub(super) fn response_link(&self) -> Option<&str> {
        let (id, link) = self.response.as_ref()?;
        (self.shown_info()?.id == *id).then_some(link)
    }

    /// The topbar: the session's name, folder, the program in front and how it stands, the
    /// other sessions' marks while the list is folded away, and the buttons; buffer pixels.
    pub(super) fn topbar(&self) -> Option<Topbar> {
        let h = self.bar_height();
        if h == 0.0 {
            return None;
        }
        let (w, _) = self.buffer_size();
        let w = w as f32;
        let p = &self.shared.palette;
        let ui = self.ui();
        let machine = ui.style == config::Style::Workstation;
        let pocket = ui.style == config::Style::Gameboy;
        let bg = if self.styled() { ui.surface } else { p.mix(0.08) };
        let dim = if self.styled() { ui.muted } else { p.mix(0.55) };
        let cw = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height)).0;
        let lead = (self.title_lead.unwrap_or(0.0) * self.shared.scale).round() as f32;
        let workbench = self.slc_mode();
        let mut right = Vec::new();
        if !workbench {
            if self.panes.all.len() > 1 {
                right.extend([TopButton::Fold, TopButton::Resize]);
            }
            right.extend([TopButton::Split, TopButton::History, TopButton::Find, TopButton::More]);
        }
        if self.shared.config.decorations == config::Decorations::Client {
            right.push(TopButton::Close);
        }
        let slc = self.offers_slc();
        let icons = right.len() + if workbench { 0 } else { 2 };
        let (step, slc_w) = button_widths((w - lead).max(0.0), icons, h, slc.then_some(5.0 * cw));
        let unit = ui.px(1.0);
        let width = |s: &str| unicode_width::UnicodeWidthStr::width(s) as f32 * cw;
        let idle = if pocket {
            p.background
        } else if machine {
            p.mix(0.17)
        } else {
            bg
        };
        let lit = |which| {
            let pressed = self.pointer.pressed == Some(Target::Top(which));
            p.mix(match (machine, pressed) {
                (true, true) => 0.38,
                (true, false) => 0.27,
                (false, true) => 0.26,
                (false, false) => 0.16,
            })
        };
        let button = |at: f32, which: TopButton| {
            let unfold = which == TopButton::Fold && self.others_folded();
            let on = unfold || which == TopButton::Slc && workbench;
            let selected = on || self.pointer.pressed.or(self.pointer.hover) == Some(Target::Top(which));
            let bg = if pocket && selected {
                p.foreground
            } else if selected {
                lit(which)
            } else {
                idle
            };
            let text = if unfold { crate::boxes::UNFOLD.into() } else { which.text() };
            let inset = if pocket {
                ui.px(5.0)
            } else if machine {
                ui.px(3.0)
            } else {
                0.0
            };
            let width = if which == TopButton::Slc { slc_w } else { step };
            let rect = Rect::new(at, 0.0, width, h).inset(inset);
            let fg = if pocket && selected {
                p.background
            } else if self.styled() && (on || which == TopButton::Sidebar) {
                ui.accent
            } else {
                p.foreground
            };
            let lettering =
                if which == TopButton::Slc { Lettering::Text { size: ui.px(13.0).min(rect.w * 0.5), mono: true } } else { Lettering::Icon(ui.style) };
            (which, Label { lettering, text, rect, bg, fg, bold: true, alpha: 1.0 })
        };
        let right_buttons = right.iter().rev().enumerate().map(|(i, which)| button(w - step * (i + 1) as f32, *which));
        if workbench {
            let mut buttons = vec![button(lead, TopButton::Slc)];
            buttons.extend(right_buttons);
            return Some(Topbar { words: vec![Label::patch(Rect::new(0.0, 0.0, w, h), bg, 1.0)], buttons });
        }
        let mut buttons = vec![button(lead, TopButton::Sidebar)];
        // Beside the list's button, which machine the window is on: the host in the accent on a
        // window on another machine (and that it connects again), an icon on this machine's.
        let remote = match &self.machine {
            Some(host) => {
                let again = if self.conns.reconnecting.is_some() { format!(" · {}", lang::t().remote_again) } else { String::new() };
                let text = format!("⇄ {host}{again}");
                let rect = Rect::new(lead + step, 0.0, width(&text) + 2.0 * cw, h);
                let accent = if self.styled() { ui.accent } else { p.rgb(proto::Color::Indexed(12)) };
                let bg = if self.pointer.pressed == Some(Target::Top(TopButton::Remote)) { lit(TopButton::Remote) } else { accent };
                (TopButton::Remote, Label { lettering: ui.text(13.0, true), text, rect, bg, fg: p.background, bold: true, alpha: 1.0 })
            }
            None => button(lead + step, TopButton::Remote),
        };
        let remote_w = remote.1.rect.w;
        buttons.push(remote);
        let mut left = lead + step + remote_w;
        if slc {
            buttons.push(button(lead + step * 2.0, TopButton::Slc));
            left = lead + step * 2.0 + slc_w;
        }
        buttons.extend(right_buttons);
        let reply_width = 7.0 * cw;
        if self.response_link().is_some() && left + reply_width <= w - step * right.len() as f32 {
            let rect = Rect::new(left, 0.0, reply_width, h).inset(ui.px(2.0));
            buttons.push((
                TopButton::Reply,
                Label { lettering: ui.text(13.0, true), text: TopButton::Reply.text(), rect, bg: ui.accent, fg: ui.surface, bold: true, alpha: 1.0 },
            ));
            left += reply_width;
        }
        let room = (w - left - step * right.len() as f32 - cw).max(0.0);
        let info = self.shown_info();
        let pane = self.pane();
        let name = if pane.name.is_empty() { self.window_title.clone() } else { pane.name.clone() };
        let cwd = info.and_then(|i| i.cwd.as_deref()).map(|c| last_folders(&tui::tilde(c), self.shared.config.topbar_folders));
        let progress = info.and_then(|i| i.progress);
        let program = match (info.and_then(|i| i.program.clone()), progress.map(crate::activity::progress_text)) {
            (Some(program), Some(far)) => Some(format!("{program} {far}")),
            (program, far) => program.or(far),
        };
        let ended = pane.ended.or(info.and_then(|i| i.ended)).map(|exit| (lang::t().ended_bar)(exit.code));
        let alone = (self.alone() && self.titled().is_none()).then(|| {
            let order = self.panes.tree.panes();
            (lang::t().alone_mark)(order.iter().position(|p| *p == self.panes.focus).unwrap_or_default() + 1, order.len())
        });
        let marks = if self.docked_width() == 0.0 {
            let others = self.sidebar.list.sessions.iter().filter(|s| !self.shows(&s.name));
            let (mut asking, mut bells, mut unseen) = (0, 0, 0);
            for s in others {
                use proto::activity::State;
                match (self.sidebar.list.own_activity(s), s.bell, s.unseen) {
                    (Some(State::Waiting | State::Done | State::Error), ..) => asking += 1,
                    (_, true, _) => bells += 1,
                    (_, false, true) => unseen += 1,
                    _ => {}
                }
            }
            [alone, (asking > 0).then(|| format!("? {asking}")), (bells > 0).then(|| format!("! {bells}")), (unseen > 0).then(|| format!("• {unseen}"))]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join("  ")
        } else {
            alone.unwrap_or_default()
        };
        let deck = ui.style == config::Style::Instrument && self.meter().is_some() && self.page.is_none();
        let (name, cwd) = if deck
            && self.machine.is_none()
            && let Some(folder) = &cwd
        {
            let cells = ((room - width(&marks)) / cw).max(4.0) as usize;
            (tui::fit_end(folder, cells - 4), None)
        } else {
            (name, cwd)
        };
        let name = if let Some(i) = info.and_then(|s| self.sidebar.list.indicator(s))
            && let Some(source) = &i.source
        {
            format!("{} {name} {source}", i.mark)
        } else if pocket {
            format!("▶ {name}")
        } else {
            name
        };
        let rest = fit_parts([cwd, program, ended], &name, &marks, room, cw);
        let name_w = (width(&name) + 2.0 * cw).min(room);
        let rest_w = width(&rest).min((room - name_w).max(0.0));
        let badges = !marks.is_empty() && name_w + rest_w + width(&marks) + cw <= room;
        let mut words = vec![Label::patch(Rect::new(0.0, 0.0, w, h), bg, 1.0)];
        if deck {
            let end = if badges { room - width(&marks) - 2.0 * cw } else { room };
            let rect = Rect::new(left + cw, 0.0, (end - cw).max(0.0), h);
            words.push(Label { lettering: ui.inline(14.0, true, 6.0, false), text: name, rect, bg, fg: p.foreground, bold: true, alpha: 0.0 });
            words.push(Label { lettering: ui.inline(13.0, true, 6.0, false), text: rest, rect, bg, fg: dim, bold: false, alpha: 0.0 });
        } else if matches!(ui.style, config::Style::Editorial | config::Style::Garden) {
            let garden = ui.style == config::Style::Garden;
            words.push(Label::patch(Rect::new(0.0, h - unit, w, unit), ui.rule, 1.0));
            let end = if badges { room - width(&marks) - 2.0 * cw } else { room };
            let mut rect = Rect::new(left + cw, 0.0, (end - cw).max(0.0), h);
            if garden && rect.w > ui.px(90.0) {
                let side = ui.px(18.0);
                words.push(Label::shape(Rect::new(rect.x, ((h - side) / 2.0).round(), side, side), ui.accent, crate::style::Shape::Leaf));
                rect.x += side + cw;
                rect.w -= side + cw;
            }
            words.push(Label {
                lettering: ui.inline(if garden { 20.0 } else { 18.0 }, false, 8.0, !garden),
                text: name,
                rect,
                bg,
                fg: p.foreground,
                bold: true,
                alpha: 0.0,
            });
            words.push(Label { lettering: ui.inline(13.0, true, 8.0, false), text: rest, rect, bg, fg: dim, bold: false, alpha: 0.0 });
        } else {
            words.push(Label { lettering: ui.title(), text: name, rect: Rect::new(left, 0.0, name_w, h), bg, fg: p.foreground, bold: true, alpha: 0.0 });
            words.push(Label {
                lettering: ui.text(13.0, true),
                text: rest,
                rect: Rect::new(left + name_w - cw, 0.0, rest_w, h),
                bg,
                fg: dim,
                bold: false,
                alpha: 0.0,
            });
        }
        if badges {
            let mw = width(&marks) + 2.0 * cw;
            words.push(Label {
                lettering: ui.text(13.0, true),
                text: marks,
                rect: Rect::new(left + room - mw, 0.0, mw, h),
                bg,
                fg: p.rgb(proto::Color::Indexed(3)),
                bold: true,
                alpha: 0.0,
            });
        }
        if pocket {
            let edge = ui.px(2.0);
            words.push(Label::patch(Rect::new(0.0, h - edge, w, edge), p.foreground, 1.0));
            for (_, button) in &buttons {
                let r = button.rect;
                if r.w > edge {
                    words.push(Label::patch(Rect::new(r.x - edge, r.y - edge, r.w + 2.0 * edge, r.h + 2.0 * edge), p.foreground, 1.0));
                    words.push(Label::patch(Rect::new(r.x + edge, r.bottom() + edge, r.w, unit), ui.rule, 1.0));
                }
            }
        }
        if machine {
            words.push(Label::patch(Rect::new(0.0, h - unit, w, unit), ui.rule, 1.0));
            for (_, button) in &buttons {
                let r = button.rect;
                words.push(Label::patch(Rect::new(r.x, r.bottom(), r.w, unit), ui.rule, 1.0));
            }
        }
        // How far the program says it has come, along the bar's lower edge.
        if let Some(far) = progress.filter(|_| !deck) {
            let colour = p.rgb(proto::Color::Indexed(match far.kind {
                proto::ProgressKind::Error => 1,
                proto::ProgressKind::Paused => 3,
                _ => 4,
            }));
            let (part, alpha) = match far.kind {
                proto::ProgressKind::Indeterminate => (1.0, 0.45),
                _ => (far.percent as f32 / 100.0, 1.0),
            };
            let t = (2.0 * self.shared.scale as f32).round().max(1.0);
            words.push(Label {
                lettering: Lettering::Cell,
                text: String::new(),
                rect: Rect::new(0.0, h - t, (w * part).round(), t),
                bg: colour,
                fg: colour,
                bold: false,
                alpha,
            });
        }
        Some(Topbar { words, buttons })
    }

    /// The tooltip under the topbar button the pointer rested on: what it does, and its key.
    pub(super) fn tip_label(&self) -> Option<Label> {
        let Some(Target::Top(which)) = self.pointer.hover.filter(|_| self.pointer.tip.is_some_and(|(_, shown)| shown)) else { return None };
        let bar = self.topbar()?;
        let (_, button) = bar.buttons.iter().find(|(b, _)| *b == which)?;
        let text = if let Some(action) = which.action() {
            let name = (lang::t().action)(action);
            match self.shared.config.keys.short_of(action) {
                Some(key) => format!("{name}  {key}"),
                None => name.to_owned(),
            }
        } else if which == TopButton::Reply {
            which.text()
        } else if self.showing_slc() {
            lang::t().slc_back.to_owned()
        } else {
            lang::t().slc_show.to_owned()
        };
        let ui = self.ui();
        let (cw, ch) = ui.unit((self.shared.fonts.cell_width, self.shared.fonts.cell_height));
        let (bw, _) = self.buffer_size();
        let w = ((unicode_width::UnicodeWidthStr::width(text.as_str()) + 2) as f32 * cw).min(bw as f32);
        let x = (button.rect.x + (button.rect.w - w) / 2.0).clamp(0.0, bw as f32 - w);
        let rect = Rect::new(x, button.rect.bottom() + (ch * 0.25).round(), w, (ch * 1.5).round());
        let p = &self.shared.palette;
        let bg = p.background.map(|c| c + (1.0 - c) * 0.16);
        Some(Label { lettering: ui.text(14.0, false), text, rect, bg: if self.styled() { ui.surface } else { bg }, fg: p.foreground, bold: false, alpha: 0.97 })
    }
}

/// The icons keep their square when there is room. The text button can use spare width,
/// but in a narrow window it shares the available width with the icons.
fn button_widths(room: f32, icons: usize, height: f32, text: Option<f32>) -> (f32, f32) {
    let slots = icons + usize::from(text.is_some());
    let step = height.min((room / slots as f32).floor());
    (step, text.map_or(0.0, |w| w.max(height).min(room - icons as f32 * step)))
}

/// The topbar's words after the name (` · folder · program · ended`) in `room` pixels beside
/// the name and the marks, `cw` a cell: what does not fit goes, the folder's start first (down
/// to 12 cells), then the folder, then the program.
fn fit_parts(mut parts: [Option<String>; 3], name: &str, marks: &str, room: f32, cw: f32) -> String {
    let cells = |s: &str| unicode_width::UnicodeWidthStr::width(s);
    let width = |s: &str| cells(s) as f32 * cw;
    loop {
        let rest: String = parts.iter().flatten().map(|p| format!(" · {p}")).collect();
        let marks_w = if marks.is_empty() { 0.0 } else { width(marks) + 2.0 * cw };
        let over = width(name) + width(&rest) + 2.0 * cw + marks_w - room;
        if over <= 0.0 {
            return rest;
        }
        if let Some(cwd) = parts[0].as_mut().filter(|c| cells(c) > 12) {
            *cwd = tui::fit_end(cwd, cells(cwd).saturating_sub((over / cw).ceil() as usize).max(12));
            continue;
        }
        match parts[..2].iter_mut().find(|p| p.is_some()) {
            Some(p) => *p = None,
            None => return rest,
        }
    }
}

/// `path` as its last `n` folders after an ellipsis, when that is shorter; whole at 0.
fn last_folders(path: &str, n: usize) -> String {
    let folders: Vec<&str> = path.split('/').filter(|f| !f.is_empty()).collect();
    if n == 0 || folders.len() <= n {
        return path.to_owned();
    }
    let last = format!("…/{}", folders[folders.len() - n..].join("/"));
    if tui::width(&last) < tui::width(path) { last } else { path.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::{button_widths, fit_parts, last_folders};

    #[test]
    fn slc_shares_a_narrow_topbar_without_displacing_the_window_controls() {
        assert_eq!(button_widths(600.0, 9, 40.0, None), (40.0, 0.0));
        assert_eq!(button_widths(600.0, 9, 40.0, Some(50.0)), (40.0, 50.0));
        for width in 10..420 {
            let (step, text) = button_widths(width as f32, 9, 40.0, Some(50.0));
            assert!(step >= 1.0 && text >= step);
            assert!(step * 9.0 + text <= width as f32);
        }
    }

    #[test]
    fn the_topbars_folder_is_its_last_folders_when_the_settings_ask() {
        assert_eq!(last_folders("/private/tmp/work/deep/here", 0), "/private/tmp/work/deep/here", "whole unless asked");
        assert_eq!(last_folders("/private/tmp/work/deep/here", 2), "…/deep/here");
        assert_eq!(last_folders("~/git/subline-terminal", 1), "…/subline-terminal");
        assert_eq!(last_folders("~/git", 2), "~/git", "no more folders than asked for");
        assert_eq!(last_folders("~/a", 1), "~/a", "no shorter cut");
        assert_eq!(last_folders("/", 1), "/");
    }

    #[test]
    fn the_topbar_cuts_the_folder_then_drops_it_then_the_program() {
        let parts = || [Some("~/a/long/way/down/to/here".to_owned()), Some("vim".to_owned()), None];
        let fit = |room: usize| fit_parts(parts(), "s", "", room as f32, 1.0);
        assert_eq!(fit(80), " · ~/a/long/way/down/to/here · vim", "all of it fits");
        let cut = fit(30);
        assert!(cut.ends_with(" · vim") && cut.chars().count() + 3 <= 30, "the folder cut from its start: {cut:?}");
        assert_eq!(fit(15), " · vim", "the folder gone, cut to 12 cells it still did not fit");
        assert_eq!(fit(4), "", "then the program");
        let ended = fit_parts([None, None, Some("ended".into())], "s", "", 4.0, 1.0);
        assert_eq!(ended, " · ended", "what ended stays");
    }
}
