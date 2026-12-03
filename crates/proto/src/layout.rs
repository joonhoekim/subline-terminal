//! A window's panes as the window hands them on: to the daemon when it closes, and to the
//! program that takes its place on a hot restart.

use serde::{Deserialize, Serialize};

/// Where a new pane goes, and the shape the panes are tiled back into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Mode {
    /// A big pane at the left, the others stacked at its right.
    #[default]
    MasterStack,
    /// The focused pane halved along its longer side.
    Bsp,
}

impl Mode {
    pub const ALL: [Self; 2] = [Self::MasterStack, Self::Bsp];

    pub fn name(self) -> &'static str {
        match self {
            Self::MasterStack => "master-stack",
            Self::Bsp => "bsp",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.name() == name)
    }
}

/// How a split lays its children out: side by side, or stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dir {
    Row,
    Column,
}

impl Dir {
    pub fn name(self) -> &'static str {
        match self {
            Self::Row => "row",
            Self::Column => "column",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Row, Self::Column].into_iter().find(|d| d.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Node {
    /// A pane, by the name of the session it shows.
    Pane(String),
    /// Each child with its share of the split's length, permille; shares that do not add up to
    /// 1000 are taken in proportion.
    Split { dir: Dir, children: Vec<(u16, Node)> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    pub mode: Mode,
    pub root: Node,
    /// The focused pane, its place in front order (left to right and top to bottom through
    /// the tree) from 0.
    pub focus: u32,
    /// The focused pane alone fills the terminal area.
    pub zoom: bool,
}
