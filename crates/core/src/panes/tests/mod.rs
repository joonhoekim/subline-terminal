use super::{saved::permille, *};

mod arrange;
mod borders;
mod bsp;
mod docking;
mod even;
mod folding;
mod master_stack;
mod neighbours;
mod retile;
mod roles;
mod routes;
mod saved;

const CELL: (f32, f32) = (10.0, 20.0);
const PAD: f32 = 4.0;
const AREA: Rect = Rect { x: 30.0, y: 40.0, w: 1003.0, h: 611.0 };
const ROOM: Room = Room { area: AREA, cell: CELL, pad: PAD, header: CELL.1 };

fn split(dir: Dir, children: Vec<(f32, Node<u32>)>) -> Node<u32> {
    Node::Split { dir, children }
}

fn arranged(root: Node<u32>) -> Arranged<u32> {
    Layout::with_root(Mode::MasterStack, root).arrange(ROOM)
}

fn restore(shown: proto::SavedLayout, retile: bool) -> Restore {
    Restore { shown: shown.into(), left: Vec::new(), retile, follow: None }
}

fn rect(a: &Arranged<u32>, pane: u32) -> Rect {
    a.tile(pane).unwrap().rect
}

const MASTER: Tiling = Tiling { share: 0.667, stack: Stack::Right, line: Line::Auto };
/// The stack below the master.
const BELOW: Tiling = Tiling { stack: Stack::Below, ..MASTER };

fn pane(p: u32) -> Node<u32> {
    Node::Pane(p)
}

/// The tree written out, each share in permille: `row(667:1 333:2)`.
fn shape(node: &Node<u32>) -> String {
    match node {
        Node::Pane(p) => p.to_string(),
        Node::Split { dir, children } => {
            let shares = permille(children);
            let parts: Vec<String> = shares.iter().zip(children).map(|(p, (_, c))| format!("{p}:{}", shape(c))).collect();
            format!("{}({})", dir.name(), parts.join(" "))
        }
    }
}

fn stacked(count: u32) -> Layout<u32> {
    stacked_as(MASTER, count)
}

/// Panes 1 to `count` added one after another in master stack, as `master` has it.
fn stacked_as(master: Tiling, count: u32) -> Layout<u32> {
    let mut l = Layout::new(Mode::MasterStack, 1);
    for p in 2..=count {
        l.add(p, 1, ROOM, master).unwrap();
    }
    l
}

/// A terminal area taller than wide.
const TALL: Room = Room { area: Rect { x: 0.0, y: 0.0, w: 500.0, h: 900.0 }, ..ROOM };

/// `ROOM` with an area `w` × `h`.
fn sized(w: f32, h: f32) -> Room {
    Room { area: Rect { w, h, ..AREA }, ..ROOM }
}
