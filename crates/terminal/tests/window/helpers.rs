//! What the tests share: a window on a shell, and what they read of its state and its
//! screenshots.

use super::rig::{Rig, Win};

/// A shell in a window, at its prompt.
pub fn shell(name: &str) -> Option<(Rig, Win)> {
    let mut rig = Rig::start(name)?;
    let win = rig.open(&["new", name]);
    win.until("the prompt", Win::at_prompt);
    Some((rig, win))
}

/// As `shell`, for a test that needs only what the probe offers: it runs on macOS too.
pub fn shell_anywhere(name: &str) -> Option<(Rig, Win)> {
    let mut rig = Rig::anywhere(name)?;
    let win = rig.open(&["new", name]);
    win.until("the prompt", Win::at_prompt);
    Some((rig, win))
}

/// As `shell`, with no on-screen keyboard to take a part of the window, and `settings` written
/// before the window opens.
pub fn shell_without_keyboard(name: &str, settings: Option<&str>) -> Option<(Rig, Win)> {
    let mut rig = Rig::start_without_keyboard(name)?;
    if let Some(settings) = settings {
        rig.configure(settings);
    }
    let win = rig.open(&["new", name]);
    win.until("the prompt", Win::at_prompt);
    Some((rig, win))
}

pub fn f(v: &serde_json::Value) -> f64 {
    v.as_f64().unwrap()
}

pub fn middle(state: &serde_json::Value) -> (f64, f64) {
    (f(&state["size"][0]) / 2.0, f(&state["size"][1]) / 2.0)
}

/// Distinct colours in a screenshot.
pub fn colours(path: &std::path::Path) -> usize {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    let px = info.color_type.samples();
    let mut seen = std::collections::HashSet::new();
    for p in buf[..info.buffer_size()].chunks(px).step_by(7) {
        seen.insert(p[..3].to_vec());
        if seen.len() > 16 {
            break;
        }
    }
    seen.len()
}

/// The panes' sessions, in front order.
pub fn pane_names(s: &serde_json::Value) -> Vec<String> {
    s["panes"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap().to_owned()).collect()
}

/// The middle of a menu item, logical pixels.
pub fn menu_item(s: &serde_json::Value, words: &str) -> (f64, f64) {
    let item = s["menu"].as_array().unwrap().iter().find(|i| i[0] == words).unwrap_or_else(|| panic!("no {words:?} in {:?}", s["menu"]));
    let r: Vec<f64> = item[1].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).collect();
    (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0)
}

/// The middle of a session's row in the list beside the panes, logical pixels: the row whose
/// first word past the tree's lines and the status mark is the name. None while it is not
/// shown there.
pub fn side_row(s: &serde_json::Value, name: &str) -> Option<(f64, f64)> {
    let rows = s["sidebar"].as_array()?;
    let first_word = |r: &str| r.split_whitespace().find(|w| w.chars().any(char::is_alphanumeric)).map(str::to_owned);
    let row = rows.iter().position(|r| r.as_str().and_then(first_word).as_deref() == Some(name))? as f64;
    let (cw, ch) = (f(&s["cell"][0]), f(&s["cell"][1]));
    Some((f(&s["side_origin"][0]) + 6.5 * cw, f(&s["side_origin"][1]) + (row + 0.5) * ch))
}

pub fn picker_rows(s: &serde_json::Value) -> Vec<String> {
    s["picker"].as_array().map(|r| r.iter().map(|v| v.as_str().unwrap().to_owned()).collect()).unwrap_or_default()
}

/// Whether the settings page is open: its Text group is listed, in the column of groups beside
/// the entries or, when the page is narrow, as a heading over them.
pub fn settings_page(s: &serde_json::Value) -> bool {
    picker_rows(s).iter().any(|r| r.contains("글자"))
}
