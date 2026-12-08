//! The layouts of windows that closed, kept for windows opened later to take back: batches of
//! those that closed together, the newest first. They live as long as the daemon, and go over
//! a hot restart.

use std::collections::VecDeque;

use subline_terminal_proto::SavedLayout;

/// The batches kept at most: an older one goes as another comes.
const BATCHES: usize = 8;

#[derive(Debug, Default)]
pub struct KeptLayouts(VecDeque<Vec<SavedLayout>>);

impl KeptLayouts {
    /// Batches as an older self left them, the newest first.
    #[cfg(unix)]
    pub fn from_saved(batches: Vec<Vec<SavedLayout>>) -> Self {
        Self(batches.into_iter().filter(|b| !b.is_empty()).take(BATCHES).collect())
    }

    #[cfg(any(unix, test))]
    pub fn saved(&self) -> Vec<Vec<SavedLayout>> {
        self.0.iter().cloned().collect()
    }

    /// `batch` kept as the newest, with only the panes of sessions `there` has; a layout left
    /// without panes goes, and a batch left without layouts is not kept.
    pub fn keep(&mut self, mut batch: Vec<SavedLayout>, there: impl Fn(&str) -> bool) {
        batch.retain_mut(|layout| layout.retain(&there));
        if batch.is_empty() {
            return;
        }
        self.0.push_front(batch);
        self.0.truncate(BATCHES);
    }

    /// The newest batch, no longer kept; empty when none is.
    pub fn take(&mut self) -> Vec<SavedLayout> {
        self.0.pop_front().unwrap_or_default()
    }

    /// Session `from` is called `to` now.
    pub fn renamed(&mut self, from: &str, to: &str) {
        self.0.iter_mut().flatten().for_each(|layout| layout.rename(from, to));
    }

    /// Session `name` is gone: its panes are taken out, and what is left without panes goes.
    pub fn removed(&mut self, name: &str) {
        for batch in &mut self.0 {
            batch.retain_mut(|layout| layout.retain(|n| n != name));
        }
        self.0.retain(|batch| !batch.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use subline_terminal_proto::layout::{Dir, Mode, SavedNode};

    use super::*;

    fn layout(names: &[&str]) -> SavedLayout {
        let root = match names {
            [one] => SavedNode::Pane(one.to_string()),
            _ => SavedNode::Split { dir: Dir::Row, children: names.iter().map(|n| (1000 / names.len() as u16, SavedNode::Pane(n.to_string()))).collect() },
        };
        SavedLayout { mode: Mode::Bsp, root, focus: 0, zoom: false }
    }

    fn names(batch: &[SavedLayout]) -> Vec<Vec<&str>> {
        batch.iter().map(SavedLayout::names).collect()
    }

    #[test]
    fn the_newest_batch_is_taken_once_and_only_so_many_are_kept() {
        let mut kept = KeptLayouts::default();
        for i in 0..10 {
            kept.keep(vec![layout(&[&format!("a{i}"), "b"])], |_| true);
        }
        assert_eq!(names(&kept.take()), [["a9", "b"]]);
        assert_eq!(names(&kept.take()), [["a8", "b"]]);
        assert_eq!((2..8).map(|_| kept.take().len()).sum::<usize>(), 6);
        assert!(kept.take().is_empty(), "the two oldest went as newer ones came");
    }

    #[test]
    fn panes_follow_their_sessions_renamed_and_go_with_them() {
        let mut kept = KeptLayouts::default();
        kept.keep(vec![layout(&["a", "b"])], |_| true);
        kept.keep(vec![layout(&["a", "c"]), layout(&["d"])], |n| n != "gone");
        kept.renamed("a", "x");
        kept.removed("d");
        assert_eq!(names(&kept.saved()[0]), [["x", "c"]], "the layout left without panes went");
        kept.removed("x");
        kept.removed("c");
        assert_eq!(kept.saved().iter().map(|b| names(b)).collect::<Vec<_>>(), [[["b"]]], "the batch left without layouts went");
    }

    #[test]
    fn panes_of_sessions_not_there_are_not_kept() {
        let mut kept = KeptLayouts::default();
        kept.keep(vec![layout(&["a", "gone"]), layout(&["gone"])], |n| n != "gone");
        assert_eq!(names(&kept.take()), [["a"]]);
        kept.keep(vec![layout(&["gone"])], |n| n != "gone");
        assert!(kept.take().is_empty(), "nothing left: nothing kept");
    }
}
