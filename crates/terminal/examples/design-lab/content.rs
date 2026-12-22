//! Offline session snapshots for a small type design project.

use std::time::{SystemTime, UNIX_EPOCH};

use subline_terminal_proto::{Activity, Cell, Color, Cursor, CursorShape, Progress, ProgressKind, Screen, SessionId, SessionInfo, Size, Status, flags};
use unicode_width::UnicodeWidthChar;

type Line = &'static [(Color, &'static str)];
const TEXT: Color = Color::Foreground;
const RED: Color = Color::Indexed(1);
const GREEN: Color = Color::Indexed(2);
const AMBER: Color = Color::Indexed(3);
const VIOLET: Color = Color::Indexed(5);
const CYAN: Color = Color::Indexed(6);
const MUTED: Color = Color::Indexed(8);
const PROMPT: Line = &[(CYAN, "maru-mono  "), (VIOLET, "git:spacing")];

/// A running proof build and its preceding commands, newest first.
pub(super) fn history() -> Vec<subline_terminal_proto::Command> {
    [
        ("git switch spacing", Some(0), Some(36)),
        ("just proof '한글과 영문'", Some(1), Some(1230)),
        ("git diff -U1 -- font/metrics.toml", Some(0), Some(15)),
        ("just test spacing", Some(0), Some(935)),
        ("just build variable", None, None),
    ]
    .into_iter()
    .rev()
    .enumerate()
    .map(|(line, (text, status, ms))| subline_terminal_proto::Command { line, text: text.into(), status, ms, done: status.is_some(), n: None })
    .collect()
}

const STUDIO: &[Line] = &[
    PROMPT,
    &[(GREEN, "❯ "), (TEXT, "git diff -U1 -- font/metrics.toml")],
    &[(MUTED, "--- a/font/metrics.toml")],
    &[(MUTED, "+++ b/font/metrics.toml")],
    &[(CYAN, "@@ -2,2 +2,2 @@ [advance]")],
    &[(TEXT, "  latin = 500")],
    &[(RED, "- hangul = 1200")],
    &[(GREEN, "+ hangul = 1000")],
    &[],
    PROMPT,
    &[(GREEN, "❯ "), (TEXT, "just test spacing")],
    &[(CYAN, "  CELL PROOF"), (MUTED, "  /  1000 UPM")],
    &[(MUTED, "  ┌────────────────────┐")],
    &[(MUTED, "  │ "), (TEXT, "Aa  0123  가나다  "), (MUTED, " │")],
    &[(MUTED, "  │ "), (TEXT, "[]  != →  고른 폭 "), (MUTED, " │")],
    &[(MUTED, "  └────────────────────┘")],
    &[(GREEN, "  ✓ "), (TEXT, "Hangul spans two cells")],
    &[(GREEN, "  ✓ "), (TEXT, "Latin and Hangul share a baseline")],
    &[(MUTED, "    24 passed · 0 failed")],
    &[],
    PROMPT,
    &[(GREEN, "❯ ")],
];

const BUILD: &[Line] = &[
    &[(CYAN, "❯ "), (TEXT, "just build variable")],
    &[],
    &[(VIOLET, "  MARU MONO"), (MUTED, "  /  v0.4.0")],
    &[(GREEN, "  ✓ "), (TEXT, "Merge masters")],
    &[(CYAN, "  ▸ "), (TEXT, "Compile Hangul outlines")],
    &[],
    &[(CYAN, "  ━━━━━━━"), (MUTED, "━━━━━  "), (TEXT, "58%")],
    &[(MUTED, "  Batch 7/12 · 글리프 컴파일")],
];

const REVIEW: &[Line] = &[
    &[(CYAN, "❯ "), (TEXT, "just proof 14")],
    &[],
    &[(VIOLET, "  SCREEN PROOF"), (MUTED, "  /  14 px")],
    &[(TEXT, "  Hamburgefonts · 반듯한 줄")],
    &[(TEXT, "  [0O] [1Il] · 맑고 고운 글")],
    &[],
    &[(AMBER, "  ? "), (TEXT, "Check the width of 물.")],
    &[(TEXT, "    작은 크기에서 여백 확인")],
    &[(AMBER, "  Approve spacing? "), (MUTED, "[y/N] ")],
];

const DEPLOY: &[Line] = &[
    &[(CYAN, "❯ "), (TEXT, "just package 0.3.2")],
    &[],
    &[(GREEN, "  ✓ "), (TEXT, "MaruMono-0.3.2.zip")],
    &[(GREEN, "  ✓ "), (TEXT, "Checksums verified")],
    &[(MUTED, "    Release archive ready")],
    &[(CYAN, "❯ ")],
];

pub(super) fn sessions() -> Vec<SessionInfo> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    [
        ("studio", "Maru Mono", Activity::Idle, "", ["Latin + 한글 spacing", "24 tests passed"], 2),
        ("build", "Variable font", Activity::Busy, "Compiling", ["Hangul outlines", "Batch 7 of 12"], 4),
        ("review", "Screen proof", Activity::Waiting, "Spacing approval", ["14 px screen proof", "작은 크기에서 여백 확인"], 8),
        ("deploy", "Release archive", Activity::Done, "Packaged v0.3.2", ["Checksums verified", "Release archive ready"], 23),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, title, state, note, tail, minutes))| {
        let active_ms = now.saturating_sub(minutes * 60_000);
        SessionInfo {
            name: name.into(),
            title: title.into(),
            attached: u32::from(i == 0),
            ended: None,
            active_ms,
            used_ms: active_ms.saturating_sub(u64::from(i != 0) * 60_000),
            unseen: matches!(state, Activity::Waiting | Activity::Done),
            bell: false,
            cwd: Some("/workspace/maru-mono".into()),
            program: (state == Activity::Busy).then(|| "fontmake".into()),
            id: SessionId(i as u64 + 1),
            status: (state != Activity::Idle).then(|| Status { state, note: note.into(), since_ms: active_ms }),
            notified_ms: 0,
            progress: (state == Activity::Busy).then_some(Progress { kind: ProgressKind::Normal, percent: 58 }),
            parent: (i != 0).then_some(SessionId(1)),
            tail: tail.map(str::to_owned).into(),
            folded: false,
            pid: None,
            dir: None,
            said_ms: None,
            told: None,
            hook_ms: None,
            agents: vec![],
            locks: vec![],
            permissions: vec![],
            taken_ms: None,
            muted: false,
            out_of_memory: false,
            background: None,
        }
    })
    .collect()
}

pub(super) fn screen(name: &str, Size { cols, rows, .. }: Size) -> Screen {
    let lines = match name {
        "studio" => STUDIO,
        "build" => BUILD,
        "review" => REVIEW,
        "deploy" => DEPLOY,
        _ => &[],
    };
    let blank = Cell { c: ' ', extra: None, fg: TEXT, bg: Color::Background, flags: 0, underline: None, link: None };
    let mut cells = vec![blank; usize::from(cols) * usize::from(rows)];
    let lines = &lines[lines.len().saturating_sub(usize::from(rows))..];
    let mut cursor = Cursor { col: 0, row: 0, shape: CursorShape::Block, visible: cols > 0 && rows > 0, blinking: false };
    for (r, line) in lines.iter().enumerate() {
        let start = r * usize::from(cols);
        let last = r + 1 == lines.len();
        let room = usize::from(cols.saturating_sub(u16::from(last)));
        let col = put(&mut cells[start..start + room], line);
        (cursor.row, cursor.col) = (r as u16, col as u16);
    }
    Screen { cols, rows, cells, cursor, modes: Default::default(), offset: 0, history: 0, above: 0, links: vec![], scrolled: 0, images: vec![] }
}

/// Clips whole glyphs at the right edge and returns the next column.
fn put(cells: &mut [Cell], line: Line) -> usize {
    let mut col = 0;
    for &(fg, text) in line {
        for c in text.chars() {
            let Some(width @ 1..) = c.width() else { continue };
            if col + width > cells.len() {
                return col;
            }
            (cells[col].c, cells[col].fg) = (c, fg);
            if width == 2 {
                cells[col].flags = flags::WIDE;
                cells[col + 1].flags = flags::WIDE_SPACER;
            }
            col += width;
        }
    }
    col
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_glyphs_take_two_cells_and_are_clipped_whole() {
        let mut cells = screen("", Size { cols: 5, rows: 1, cell_width: 0, cell_height: 0 }).cells;
        assert_eq!(put(&mut cells, &[(CYAN, "A한B글")]), 4);
        assert_eq!(cells.iter().map(|c| c.c).collect::<String>(), "A한 B ");
        assert_eq!(cells[1].flags, flags::WIDE);
        assert_eq!(cells[2].flags, flags::WIDE_SPACER);
    }
}
