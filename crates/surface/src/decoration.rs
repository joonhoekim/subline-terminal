//! Cell decorations in the host's drawing units. Patterns start at the grid's left edge.

use subline_terminal_proto::flags;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Underline,
    Foreground,
}

/// Emit each stroke as (x, y, width, height). `cell` is one column, including for wide glyphs.
pub fn strokes(flags: u16, origin: f32, cell: (f32, f32, f32, f32), line: f32, mut emit: impl FnMut((f32, f32, f32, f32), Ink)) {
    let (x, y, cw, ch) = cell;
    if cw <= 0.0 || line <= 0.0 {
        return;
    }
    let w = if flags & flags::WIDE != 0 { 2.0 * cw } else { cw };
    let low = y + ch - 2.0 * line;
    let mut pieces = |on: f32, every: f32, curl: bool| {
        let first = ((x - origin) / every).ceil() as i32;
        let end = ((x + w - origin) / every).ceil() as i32;
        for i in first..end {
            let at = origin + i as f32 * every;
            let rise = if curl && i % 2 != 0 { line } else { 0.0 };
            emit((at, low - rise, on.min(x + w - at), line), Ink::Underline);
        }
    };
    if flags & flags::UNDERCURL != 0 {
        pieces(2.0 * line, 2.0 * line, true);
    } else if flags & flags::DOTTED_UNDERLINE != 0 {
        pieces(line, 2.0 * line, false);
    } else if flags & flags::DASHED_UNDERLINE != 0 {
        pieces((cw * 0.5).round(), cw, false);
    } else if flags & (flags::UNDERLINE | flags::DOUBLE_UNDERLINE) != 0 {
        emit((x, low, w, line), Ink::Underline);
    }
    if flags & flags::DOUBLE_UNDERLINE != 0 {
        emit((x, y + ch - 4.0 * line, w, line), Ink::Underline);
    }
    if flags & flags::STRIKEOUT != 0 {
        emit((x, y + (ch / 2.0).round(), w, line), Ink::Foreground);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wide_double_line_and_strike_have_independent_inks() {
        let mut out = Vec::new();
        strokes(flags::WIDE | flags::DOUBLE_UNDERLINE | flags::STRIKEOUT, 0., (8., 2., 8., 17.), 1., |r, c| out.push((r, c)));
        assert_eq!(out, [((8., 17., 16., 1.), Ink::Underline), ((8., 15., 16., 1.), Ink::Underline), ((8., 11., 16., 1.), Ink::Foreground)]);
    }
    #[test]
    fn curl_phase_continues_across_columns() {
        let mut out = Vec::new();
        for x in [3., 9.] {
            strokes(flags::UNDERCURL, 3., (x, 0., 6., 16.), 1., |(_, y, _, _), _| out.push(y));
        }
        assert_eq!(out, [14., 13., 14., 13., 14., 13.]);
    }
}
