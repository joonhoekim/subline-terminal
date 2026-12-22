//! The small menu a held finger (or the right button) brings up: rows of buttons over where it
//! was pressed, with what can be done there (on the terminal, or on a session in the sidebar).

use subline_terminal_proto::SessionId;

use crate::rect::Rect;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Item {
    OpenLink(crate::links::Link),
    CopyLink(crate::links::Link),
    Reply(String),
    Copy,
    /// Without the indentation the selected lines share, when they share any.
    CopyWithoutIndent,
    /// The selection to a session that is chosen in the list.
    SendSelection,
    Paste,
    NewWindow,
    Split,
    SplitRight,
    SplitDown,
    Promote,
    Zoom,
    Unzoom,
    /// The focused pane to be folded, or not any more.
    FoldPane,
    Unfold,
    ClosePane,
    OpenBeside(String),
    /// The session in the focused pane, the view as it is.
    ShowHere(String),
    RenameSession(String),
    EndSession(String),
    OpenWindow(String),
    /// The session's pane in this window closed, as `close-pane` closes it.
    TakeOut(String),
    CopyName(String),
    /// The session's number, as the commands take it.
    CopyNumber(SessionId),
    /// The session, and whether it is muted now.
    Mute(String, bool),
    /// The session's group folded to its row (true), or unfolded.
    Fold(String, bool),
    /// The sessions marked in the sidebar ended, those already ended taken off the list.
    EndSessions(Vec<String>),
    /// The sessions marked that run, in a new window in master stack in this order.
    OpenMarked(Vec<String>),
    /// As `OpenMarked`, and their panes in this window closed, their parents kept.
    MoveMarked(Vec<String>),
}

impl Item {
    pub(crate) fn words(&self) -> &'static str {
        match self {
            Item::OpenLink(_) => crate::lang::t().open_link,
            Item::CopyLink(link) if std::path::Path::new(&link.target).is_absolute() => crate::lang::t().copy_path,
            Item::CopyLink(_) => crate::lang::t().copy_link,
            Item::Reply(_) => "Reply",
            Item::Copy => crate::lang::t().copy,
            Item::CopyWithoutIndent => crate::lang::t().copy_without_indent,
            Item::SendSelection => crate::lang::t().send_selection,
            Item::Paste => crate::lang::t().paste,
            Item::NewWindow => crate::lang::t().new_window,
            Item::Split => crate::lang::t().split,
            Item::SplitRight => crate::lang::t().split_right,
            Item::SplitDown => crate::lang::t().split_down,
            Item::Promote => crate::lang::t().promote,
            Item::Zoom => crate::lang::t().zoom,
            Item::Unzoom => crate::lang::t().unzoom,
            Item::FoldPane => crate::lang::t().fold_pane,
            Item::Unfold => crate::lang::t().unfold_pane,
            Item::ClosePane => crate::lang::t().close_pane,
            Item::OpenBeside(_) => crate::lang::t().open_beside,
            Item::ShowHere(_) => crate::lang::t().show_here,
            Item::RenameSession(_) => crate::lang::t().rename_session,
            Item::EndSession(_) => crate::lang::t().end_session,
            Item::OpenWindow(_) => crate::lang::t().open_window,
            Item::TakeOut(_) => crate::lang::t().take_out,
            Item::CopyName(_) => crate::lang::t().copy_name,
            Item::CopyNumber(_) => crate::lang::t().copy_number,
            Item::Mute(_, false) => crate::lang::t().mute,
            Item::Mute(_, true) => crate::lang::t().unmute,
            Item::Fold(_, true) => crate::lang::t().fold,
            Item::Fold(_, false) => crate::lang::t().unfold,
            Item::EndSessions(_) => crate::lang::t().end_marked,
            Item::OpenMarked(_) => crate::lang::t().open_window,
            Item::MoveMarked(_) => crate::lang::t().move_window,
        }
    }
}

/// The buttons and where each is, buffer pixels.
pub(crate) struct Menu {
    pub(crate) items: Vec<(Item, Rect)>,
}

impl Menu {
    /// The buttons in rows centred over `at`, as many to a row as the window's width holds, a
    /// little above it to stay clear of the finger, or below when there is no room above; kept
    /// within the window under `top`.
    pub(crate) fn at(items: Vec<Item>, at: (f32, f32), cell: (f32, f32), size: (f32, f32), top: f32, scale: f32) -> Self {
        let (cw, ch) = cell;
        let h = (ch * 2.2).max(40.0 * scale).round();
        let gap = scale.round().max(1.0);
        let margin = 8.0 * scale;
        let room = (size.0 - 2.0 * margin).max(0.0);
        let mut rows: Vec<Vec<(Item, f32)>> = vec![Vec::new()];
        for item in items {
            let w = (item.words().width() as f32 * cw + 3.0 * cw).max(h * 1.4).round();
            let row = rows.last_mut().expect("a row");
            let used: f32 = row.iter().map(|(_, w)| w + gap).sum();
            if !row.is_empty() && used + w > room {
                rows.push(vec![(item, w)]);
            } else {
                row.push((item, w));
            }
        }
        let tall = h * rows.len() as f32 + gap * (rows.len() - 1) as f32;
        let above = at.1 - tall - 1.5 * ch;
        let y = if above >= top + margin { above } else { (at.1 + 1.5 * ch).min(size.1 - tall - margin) };
        let mut items = Vec::new();
        for (i, row) in rows.into_iter().enumerate() {
            let total = row.iter().map(|(_, w)| *w).sum::<f32>() + gap * row.len().saturating_sub(1) as f32;
            let mut left = (at.0 - total / 2.0).min(size.0 - total - margin).max(margin);
            let y = y + (h + gap) * i as f32;
            for (item, w) in row {
                items.push((item, Rect::new(left, y, w, h)));
                left += w + gap;
            }
        }
        Self { items }
    }

    pub(crate) fn hit(&self, (x, y): (f32, f32)) -> Option<&Item> {
        self.items.iter().find(|(_, r)| x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom()).map(|(item, _)| item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_the_press_within_the_window_and_below_at_the_top() {
        let items = || vec![Item::Copy, Item::Paste, Item::NewWindow];
        let m = Menu::at(items(), (400.0, 300.0), (10.0, 20.0), (800.0, 600.0), 0.0, 1.0);
        let (x, y, ..) = m.items[0].1.tuple();
        let (lx, _, lw, lh) = m.items[2].1.tuple();
        assert!(y + lh < 300.0, "above the finger");
        assert!(((x + lx + lw) / 2.0 - 400.0).abs() < 1.0, "centred");
        assert_eq!(m.hit((x + 1.0, y + 1.0)), Some(&Item::Copy));
        assert_eq!(m.hit((x + 1.0, y - 1.0)), None);
        let m = Menu::at(items(), (790.0, 10.0), (10.0, 20.0), (800.0, 600.0), 0.0, 1.0);
        let (_, y, ..) = m.items[0].1.tuple();
        let (lx, _, lw, _) = m.items[2].1.tuple();
        assert!(y > 10.0 && lx + lw <= 800.0, "below, kept in");
    }

    #[test]
    fn buttons_the_width_does_not_hold_go_on_in_another_row() {
        let items = vec![Item::Paste, Item::NewWindow, Item::Split, Item::SplitRight, Item::SplitDown, Item::ClosePane];
        let m = Menu::at(items, (200.0, 500.0), (10.0, 20.0), (400.0, 600.0), 0.0, 1.0);
        let rows: Vec<f32> = m.items.iter().map(|(_, r)| r.y).collect();
        assert!(rows.windows(2).all(|w| w[0] <= w[1]) && rows[0] < rows[rows.len() - 1], "{rows:?}");
        assert!(m.items.iter().all(|(_, r)| r.x >= 8.0 && r.right() <= 392.0), "within the window");
        let last = m.items.last().unwrap().1;
        assert!(last.bottom() < 500.0, "all above the press");
    }
}
