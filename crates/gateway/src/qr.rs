//! A link as a QR code in a terminal, two rows of its squares to a row of text.

use qrcodegen::{QrCode, QrCodeEcc};

/// The colours it is drawn in, of the 256.
const DARK: u8 = 16;
const LIGHT: u8 = 231;

/// Whether `run`, of `capture --json`, is a piece of a code drawn here.
pub fn drew(run: &serde_json::Value) -> bool {
    run["fg"] == DARK && run["bg"] == LIGHT && run["text"].as_str().is_some_and(|t| t.chars().all(|c| "█▀▄ ".contains(c)))
}

/// The light border a reader needs around the code.
const BORDER: i32 = 2;

/// The rows of the code of `text`, dark on light whatever the terminal's colours; none when it
/// is too long for one.
pub fn rows(text: &str) -> Option<Vec<String>> {
    let code = QrCode::encode_text(text, QrCodeEcc::Low).ok()?;
    let side = -BORDER..code.size() + BORDER;
    let row = |y: i32| {
        let half = |x| match (code.get_module(x, y), code.get_module(x, y + 1)) {
            (true, true) => '█',
            (true, false) => '▀',
            (false, true) => '▄',
            (false, false) => ' ',
        };
        format!("\x1b[38;5;{DARK};48;5;{LIGHT}m{}\x1b[0m", side.clone().map(half).collect::<String>())
    };
    Some(side.clone().step_by(2).map(row).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_fits_a_small_terminal() {
        let rows = rows("https://machine.some-name.ts.net/#pair=AAAAAAAAAAAAAAAAAAAAAA").unwrap();
        assert!(rows.len() <= 20, "{}", rows.len());
        assert!(rows[0].contains("    "), "a border");
        assert!(super::rows(&"a".repeat(5000)).is_none());
    }
}
