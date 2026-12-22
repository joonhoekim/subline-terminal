//! Where in a picture a cell is: kitty's row and column marks (its
//! `gen/rowcolumn-diacritics.txt`, GPL-3.0, made from Unicode 6.0.0's `UnicodeData.txt`), the
//! n-th mark being the number n.

#[rustfmt::skip]
pub const MARKS: [char; 297] = [
    '\u{0305}', '\u{030D}', '\u{030E}', '\u{0310}', '\u{0312}', '\u{033D}', '\u{033E}', '\u{033F}', '\u{0346}', '\u{034A}', '\u{034B}', '\u{034C}',
    '\u{0350}', '\u{0351}', '\u{0352}', '\u{0357}', '\u{035B}', '\u{0363}', '\u{0364}', '\u{0365}', '\u{0366}', '\u{0367}', '\u{0368}', '\u{0369}',
    '\u{036A}', '\u{036B}', '\u{036C}', '\u{036D}', '\u{036E}', '\u{036F}', '\u{0483}', '\u{0484}', '\u{0485}', '\u{0486}', '\u{0487}', '\u{0592}',
    '\u{0593}', '\u{0594}', '\u{0595}', '\u{0597}', '\u{0598}', '\u{0599}', '\u{059C}', '\u{059D}', '\u{059E}', '\u{059F}', '\u{05A0}', '\u{05A1}',
    '\u{05A8}', '\u{05A9}', '\u{05AB}', '\u{05AC}', '\u{05AF}', '\u{05C4}', '\u{0610}', '\u{0611}', '\u{0612}', '\u{0613}', '\u{0614}', '\u{0615}',
    '\u{0616}', '\u{0617}', '\u{0657}', '\u{0658}', '\u{0659}', '\u{065A}', '\u{065B}', '\u{065D}', '\u{065E}', '\u{06D6}', '\u{06D7}', '\u{06D8}',
    '\u{06D9}', '\u{06DA}', '\u{06DB}', '\u{06DC}', '\u{06DF}', '\u{06E0}', '\u{06E1}', '\u{06E2}', '\u{06E4}', '\u{06E7}', '\u{06E8}', '\u{06EB}',
    '\u{06EC}', '\u{0730}', '\u{0732}', '\u{0733}', '\u{0735}', '\u{0736}', '\u{073A}', '\u{073D}', '\u{073F}', '\u{0740}', '\u{0741}', '\u{0743}',
    '\u{0745}', '\u{0747}', '\u{0749}', '\u{074A}', '\u{07EB}', '\u{07EC}', '\u{07ED}', '\u{07EE}', '\u{07EF}', '\u{07F0}', '\u{07F1}', '\u{07F3}',
    '\u{0816}', '\u{0817}', '\u{0818}', '\u{0819}', '\u{081B}', '\u{081C}', '\u{081D}', '\u{081E}', '\u{081F}', '\u{0820}', '\u{0821}', '\u{0822}',
    '\u{0823}', '\u{0825}', '\u{0826}', '\u{0827}', '\u{0829}', '\u{082A}', '\u{082B}', '\u{082C}', '\u{082D}', '\u{0951}', '\u{0953}', '\u{0954}',
    '\u{0F82}', '\u{0F83}', '\u{0F86}', '\u{0F87}', '\u{135D}', '\u{135E}', '\u{135F}', '\u{17DD}', '\u{193A}', '\u{1A17}', '\u{1A75}', '\u{1A76}',
    '\u{1A77}', '\u{1A78}', '\u{1A79}', '\u{1A7A}', '\u{1A7B}', '\u{1A7C}', '\u{1B6B}', '\u{1B6D}', '\u{1B6E}', '\u{1B6F}', '\u{1B70}', '\u{1B71}',
    '\u{1B72}', '\u{1B73}', '\u{1CD0}', '\u{1CD1}', '\u{1CD2}', '\u{1CDA}', '\u{1CDB}', '\u{1CE0}', '\u{1DC0}', '\u{1DC1}', '\u{1DC3}', '\u{1DC4}',
    '\u{1DC5}', '\u{1DC6}', '\u{1DC7}', '\u{1DC8}', '\u{1DC9}', '\u{1DCB}', '\u{1DCC}', '\u{1DD1}', '\u{1DD2}', '\u{1DD3}', '\u{1DD4}', '\u{1DD5}',
    '\u{1DD6}', '\u{1DD7}', '\u{1DD8}', '\u{1DD9}', '\u{1DDA}', '\u{1DDB}', '\u{1DDC}', '\u{1DDD}', '\u{1DDE}', '\u{1DDF}', '\u{1DE0}', '\u{1DE1}',
    '\u{1DE2}', '\u{1DE3}', '\u{1DE4}', '\u{1DE5}', '\u{1DE6}', '\u{1DFE}', '\u{20D0}', '\u{20D1}', '\u{20D4}', '\u{20D5}', '\u{20D6}', '\u{20D7}',
    '\u{20DB}', '\u{20DC}', '\u{20E1}', '\u{20E7}', '\u{20E9}', '\u{20F0}', '\u{2CEF}', '\u{2CF0}', '\u{2CF1}', '\u{2DE0}', '\u{2DE1}', '\u{2DE2}',
    '\u{2DE3}', '\u{2DE4}', '\u{2DE5}', '\u{2DE6}', '\u{2DE7}', '\u{2DE8}', '\u{2DE9}', '\u{2DEA}', '\u{2DEB}', '\u{2DEC}', '\u{2DED}', '\u{2DEE}',
    '\u{2DEF}', '\u{2DF0}', '\u{2DF1}', '\u{2DF2}', '\u{2DF3}', '\u{2DF4}', '\u{2DF5}', '\u{2DF6}', '\u{2DF7}', '\u{2DF8}', '\u{2DF9}', '\u{2DFA}',
    '\u{2DFB}', '\u{2DFC}', '\u{2DFD}', '\u{2DFE}', '\u{2DFF}', '\u{A66F}', '\u{A67C}', '\u{A67D}', '\u{A6F0}', '\u{A6F1}', '\u{A8E0}', '\u{A8E1}',
    '\u{A8E2}', '\u{A8E3}', '\u{A8E4}', '\u{A8E5}', '\u{A8E6}', '\u{A8E7}', '\u{A8E8}', '\u{A8E9}', '\u{A8EA}', '\u{A8EB}', '\u{A8EC}', '\u{A8ED}',
    '\u{A8EE}', '\u{A8EF}', '\u{A8F0}', '\u{A8F1}', '\u{AAB0}', '\u{AAB2}', '\u{AAB3}', '\u{AAB7}', '\u{AAB8}', '\u{AABE}', '\u{AABF}', '\u{AAC1}',
    '\u{FE20}', '\u{FE21}', '\u{FE22}', '\u{FE23}', '\u{FE24}', '\u{FE25}', '\u{FE26}', '\u{10A0F}', '\u{10A38}', '\u{1D185}', '\u{1D186}', '\u{1D187}',
    '\u{1D188}', '\u{1D189}', '\u{1D1AA}', '\u{1D1AB}', '\u{1D1AC}', '\u{1D1AD}', '\u{1D242}', '\u{1D243}', '\u{1D244}',
];

/// The mark for row or column `n`.
pub fn mark(n: usize) -> Option<char> {
    MARKS.get(n).copied()
}

/// The row or column a mark stands for.
pub fn number(mark: char) -> Option<usize> {
    MARKS.iter().position(|&m| m == mark)
}

#[cfg(test)]
#[test]
fn the_marks_count_up_and_back() {
    assert_eq!((mark(0), mark(1), mark(296), mark(297)), (Some('\u{305}'), Some('\u{30D}'), Some('\u{1D244}'), None));
    assert!((0..297).all(|n| number(mark(n).unwrap()) == Some(n)));
    assert_eq!(number('a'), None);
}

use super::{Cell, Color, IMAGE_CELL, Screen};

/// A text-only session preview keeps one label for a run of picture cells,
/// including when its first visible cell is partway through the picture.
pub fn preview(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains(IMAGE_CELL) {
        return text.into();
    }
    let mut out = String::new();
    let mut picture = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != IMAGE_CELL {
            if !ch.is_whitespace() {
                picture = false;
            }
            out.push(ch);
            continue;
        }
        // A new origin can follow the previous picture without intervening text.
        let mut mark = || chars.next_if(|c| MARKS.binary_search(c).is_ok());
        let (row, col, _) = (mark(), mark(), mark());
        if !picture || (row == Some(MARKS[0]) && col == Some(MARKS[0])) {
            out.push_str("[IMAGE]");
        }
        picture = true;
    }
    out.into()
}

#[test]
fn preview_keeps_text_and_combining_marks_around_pictures() {
    let cell = |row: usize, col: usize| format!("{IMAGE_CELL}{}{}{}", MARKS[row], MARKS[col], MARKS[3]);
    let first = cell(0, 0);
    let middle = cell(3, 1);
    let text = format!("a\u{301} {middle}{IMAGE_CELL}\n{middle}\n{first} 한글");
    assert_eq!(preview(&text), "a\u{301} [IMAGE]\n\n[IMAGE] 한글");
    assert_eq!(preview(&format!("{IMAGE_CELL}a{IMAGE_CELL}b")), "[IMAGE]a[IMAGE]b");
    assert_eq!(preview(&format!("{IMAGE_CELL}{}", MARKS[2])), "[IMAGE]");
}

/// The part of a picture a cell shows: the row and column of the picture's grid of cells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub id: u32,
    pub row: usize,
    pub col: usize,
}

/// Whether the cell is a kitty Unicode placeholder.
pub fn is_picture(cell: &Cell) -> bool {
    cell.c == IMAGE_CELL
}

/// The screen's picture cells, by their place in `cells`, in order. A cell without all its
/// marks goes on from the picture cell at its left of the same colours, as kitty has it.
pub fn places(screen: &Screen) -> Vec<(usize, Place)> {
    let cols = screen.cols.max(1) as usize;
    let mut out = Vec::new();
    for (r, row) in screen.cells.chunks(cols).enumerate() {
        let mut left: Option<(&Cell, usize, usize, u32)> = None;
        for (c, cell) in row.iter().enumerate() {
            if !is_picture(cell) {
                left = None;
                continue;
            }
            let mut marks = cell.extra.iter().flat_map(|e| e.chars()).map(number);
            let mut mark = || marks.next().flatten();
            let (m_row, m_col, m_high) = (mark(), mark(), mark());
            let left_same = left.filter(|(l, ..)| l.fg == cell.fg && l.underline == cell.underline);
            let (row, col, high) = match (m_row, m_col, m_high) {
                (None, ..) => left_same.map_or((0, 0, 0), |(_, row, col, high)| (row, col + 1, high)),
                (Some(row), None, _) => left_same.filter(|l| l.1 == row).map_or((row, 0, 0), |(_, _, col, high)| (row, col + 1, high)),
                (Some(row), Some(col), None) => (row, col, left_same.filter(|l| l.1 == row && l.2 + 1 == col).map_or(0, |l| l.3)),
                (Some(row), Some(col), Some(high)) => (row, col, high as u32 & 0xff),
            };
            let low = match cell.fg {
                Color::Indexed(n) => n as u32,
                Color::Rgb(r, g, b) => (r as u32) << 16 | (g as u32) << 8 | b as u32,
                _ => 0,
            };
            left = Some((cell, row, col, high));
            out.push((r * cols + c, Place { id: low | high << 24, row, col }));
        }
    }
    out
}
