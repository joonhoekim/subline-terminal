//! The small menu a held finger (or the right button) brings up: a row of buttons over where it
//! was pressed, with what can be done there (on the terminal, or on a session in the sidebar).

use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    OpenLink(crate::links::Link),
    Copy,
    Paste,
    NewWindow,
    RenameSession(String),
    EndSession(String),
    RemoveSession(String),
}

impl Item {
    pub fn words(&self) -> &'static str {
        match self {
            Item::OpenLink(_) => crate::lang::t().open_link,
            Item::Copy => crate::lang::t().copy,
            Item::Paste => crate::lang::t().paste,
            Item::NewWindow => crate::lang::t().new_window,
            Item::RenameSession(_) => crate::lang::t().rename_session,
            Item::EndSession(_) => crate::lang::t().end_session,
            Item::RemoveSession(_) => crate::lang::t().remove_session,
        }
    }
}

/// The buttons and where each is, buffer pixels.
pub struct Menu {
    pub items: Vec<(Item, (f32, f32, f32, f32))>,
}

impl Menu {
    /// The row centred over `at`, a little above it to stay clear of the finger, or below when
    /// there is no room above; kept within the window under `top`.
    pub fn at(items: Vec<Item>, at: (f32, f32), cell: (f32, f32), size: (f32, f32), top: f32, scale: f32) -> Self {
        let (cw, ch) = cell;
        let h = (ch * 2.2).max(40.0 * scale).round();
        let gap = scale.round().max(1.0);
        let widths: Vec<f32> = items.iter().map(|i| (i.words().width() as f32 * cw + 3.0 * cw).max(h * 1.4).round()).collect();
        let total = widths.iter().sum::<f32>() + gap * (widths.len().saturating_sub(1)) as f32;
        let margin = 8.0 * scale;
        let x = (at.0 - total / 2.0).min(size.0 - total - margin).max(margin);
        let above = at.1 - h - 1.5 * ch;
        let y = if above >= top + margin { above } else { (at.1 + 1.5 * ch).min(size.1 - h - margin) };
        let mut left = x;
        let items = items
            .into_iter()
            .zip(widths)
            .map(|(item, w)| {
                let rect = (left, y, w, h);
                left += w + gap;
                (item, rect)
            })
            .collect();
        Self { items }
    }

    pub fn hit(&self, (x, y): (f32, f32)) -> Option<&Item> {
        self.items.iter().find(|(_, (rx, ry, rw, rh))| x >= *rx && x <= rx + rw && y >= *ry && y <= ry + rh).map(|(item, _)| item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn over_the_press_within_the_window_and_below_at_the_top() {
        let items = || vec![Item::Copy, Item::Paste, Item::NewWindow];
        let m = Menu::at(items(), (400.0, 300.0), (10.0, 20.0), (800.0, 600.0), 0.0, 1.0);
        let (x, y, ..) = m.items[0].1;
        let (lx, _, lw, lh) = m.items[2].1;
        assert!(y + lh < 300.0, "above the finger");
        assert!(((x + lx + lw) / 2.0 - 400.0).abs() < 1.0, "centred");
        assert_eq!(m.hit((x + 1.0, y + 1.0)), Some(&Item::Copy));
        assert_eq!(m.hit((x + 1.0, y - 1.0)), None);
        let m = Menu::at(items(), (790.0, 10.0), (10.0, 20.0), (800.0, 600.0), 0.0, 1.0);
        let (_, y, ..) = m.items[0].1;
        let (lx, _, lw, _) = m.items[2].1;
        assert!(y > 10.0 && lx + lw <= 800.0, "below, kept in");
    }
}
