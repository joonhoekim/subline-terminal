//! The settings: the file followed as it changes, the keys that change the font's size, and
//! the lists a colour theme and a font are chosen from.

use super::helpers::*;
use super::rig::{Rig, Win, key};

fn font(s: &serde_json::Value) -> f64 {
    f(&s["font_size"])
}

#[test]
fn the_font_keys_change_the_size_and_put_it_back() {
    let Some((rig, win)) = shell("font") else { return };
    let cols = win.state().unwrap()["cols"].as_u64().unwrap();
    rig.chord(&[key::CTRL, key::EQUAL]);
    win.until("bigger", |s| font(s) == 15.0);
    rig.chord(&[key::CTRL, key::SHIFT, key::EQUAL]);
    let big = win.until("bigger with Shift", |s| font(s) == 16.0);
    assert!(big["cols"].as_u64().unwrap() < cols, "fewer columns fit");
    rig.chord(&[key::CTRL, key::MINUS]);
    win.until("smaller", |s| font(s) == 15.0);
    rig.chord(&[key::CTRL, key::ZERO]);
    win.until("back", |s| font(s) == 14.0 && s["cols"].as_u64() == Some(cols));
}

#[test]
fn the_window_follows_the_settings_file_as_it_changes() {
    let Some((rig, win)) = shell("reload") else { return };
    rig.configure("size = 20\n[colors]\nbackground = \"#102030\"\n");
    win.until("the new size and colour", |s| font(s) == 20.0 && s["background"] == "102030");
    rig.configure("size = 20\n");
    win.until("the colour back", |s| font(s) == 20.0 && s["background"] == "1e1e2e");
}

#[test]
fn a_key_set_in_the_settings_file_takes_the_place_of_the_actions_own() {
    let Some((rig, win)) = shell("rebind") else { return };
    rig.configure("size = 20\n[keys]\nfont-bigger = \"Ctrl+Shift+B\"\n");
    win.until("the file read", |s| font(s) == 20.0);
    rig.chord(&[key::CTRL, key::EQUAL]);
    rig.chord(&[key::CTRL, key::SHIFT, key::B]);
    win.until("the new key, the old one off", |s| font(s) == 21.0);
    rig.chord(&[key::CTRL, key::ZERO]);
    win.until("back to the file's size", |s| font(s) == 20.0);
}

/// The settings page opened at `entry`, and the list its value is chosen from, which has
/// `heading`; the state with the list.
fn listed(rig: &Rig, win: &Win, entry: &str, heading: &str) -> serde_json::Value {
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", settings_page);
    rig.type_text(entry);
    rig.chord(&[key::ENTER]);
    win.until("the list", |s| picker_rows(s).iter().any(|r| r.contains(heading)))
}

/// The settings file as it is now.
fn written(rig: &Rig) -> String {
    std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap()
}

#[test]
fn a_colour_theme_previewed_in_its_list_is_not_written() {
    let Some((rig, win)) = shell("color-preview") else { return };
    listed(&rig, &win, "colors.theme", "색 테마 찾기");
    // P: the window in the theme chosen as it is chosen, Esc back to its own, nothing written.
    rig.type_text("p");
    rig.chord(&[key::DOWN]);
    win.until("previewed", |s| s["background"] == "24273a");
    rig.shot("color-theme-preview");
    rig.chord(&[key::ESC]);
    win.until("its own again", |s| s["background"] == "1e1e2e");
    assert!(!written(&rig).contains("[colors]"), "{}", written(&rig));
}

#[test]
fn a_colour_theme_chosen_from_its_list_colours_the_window_at_once() {
    let Some((rig, win)) = shell("color-theme") else { return };
    rig.type_text("printf '\\e[31mred\\e[0m \\e[34mblue\\e[0m\\n'\n");
    win.until("the colours", |s| Win::has_line(s, "red blue"));
    listed(&rig, &win, "colors.theme", "색 테마 찾기");
    rig.type_text("latte");
    rig.shot("color-theme-gallery");
    rig.chord(&[key::ENTER]);
    win.until("light at once", |s| s["background"] == "eff1f5");
    rig.shot("color-theme-light-settings");
    rig.chord(&[key::ESC]);
    rig.chord(&[key::ESC]);
    win.until("back", |s| s["picker"].is_null());
    rig.shot("color-theme-light");
}

/// Whether there are two font families of one width to go between; said when there are not.
fn has_two_fonts() -> bool {
    let Ok(out) = std::process::Command::new("fc-list").args([":mono", "family"]).output() else { return true };
    let families: std::collections::HashSet<_> = String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect();
    if families.len() < 2 {
        eprintln!("skipped: no two font families of one width");
    }
    families.len() >= 2
}

/// Goes down the fonts' list until the window is in another family than `own`.
fn down_to_another_font(rig: &Rig, win: &Win, own: &str) {
    // Once for each frame: the window shows a family before the next is asked for.
    let mut frames = None;
    win.until("another font", |s| {
        let another = s["font"] != own;
        if !another && frames != s["frames"].as_u64() {
            frames = s["frames"].as_u64();
            rig.chord(&[key::DOWN]);
        }
        another
    });
}

#[test]
fn the_window_follows_the_fonts_list_and_esc_puts_its_own_back() {
    let Some((rig, win)) = shell("font-preview").filter(|_| has_two_fonts()) else { return };
    let own = win.state().unwrap()["font"].as_str().unwrap().to_owned();
    let list = listed(&rig, &win, "font", "글꼴 찾기");
    assert!(picker_rows(&list).iter().any(|r| r.contains("시스템 기본") && r.contains(&own)), "the system's first, named: {:?}", picker_rows(&list));
    down_to_another_font(&rig, &win, &own);
    rig.shot("font-gallery");
    rig.chord(&[key::ESC]);
    win.until("its own again", |s| s["font"] == own.as_str());
    assert!(!written(&rig).contains("font ="));
}

#[test]
fn a_font_chosen_from_its_list_is_written_and_the_windows() {
    let Some((rig, win)) = shell("font-chosen").filter(|_| has_two_fonts()) else { return };
    let own = win.state().unwrap()["font"].as_str().unwrap().to_owned();
    listed(&rig, &win, "font", "글꼴 찾기");
    down_to_another_font(&rig, &win, &own);
    rig.chord(&[key::ENTER]);
    win.until("the list gone", |s| !picker_rows(s).iter().any(|r| r.contains("글꼴 찾기")));
    let font = win.state().unwrap()["font"].as_str().unwrap().to_owned();
    assert_ne!(font, own);
    assert!(written(&rig).contains(&format!("font = \"{font}\"")), "{}", written(&rig));
}
