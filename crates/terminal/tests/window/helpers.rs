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

pub fn picker_rows(s: &serde_json::Value) -> Vec<String> {
    s["picker"].as_array().map(|r| r.iter().map(|v| v.as_str().unwrap().to_owned()).collect()).unwrap_or_default()
}
