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
    rig.configure("size = 20\n[keys]\nfont-bigger = \"Ctrl+Shift+B\"\n");
    win.until("the colour back", |s| s["background"] == "1e1e2e");
    rig.chord(&[key::CTRL, key::EQUAL]);
    rig.chord(&[key::CTRL, key::SHIFT, key::B]);
    win.until("the new key, the old one off", |s| font(s) == 21.0);
    rig.chord(&[key::CTRL, key::ZERO]);
    win.until("back to the file's size", |s| font(s) == 20.0);
}

#[test]
fn a_colour_theme_from_its_list_colours_the_window_at_once() {
    let Some((rig, win)) = shell("color-theme") else { return };
    rig.type_text("printf '\\e[31mred\\e[0m \\e[34mblue\\e[0m\\n'\n");
    win.until("the colours", |s| Win::has_line(s, "red blue"));
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    rig.type_text("colors.theme");
    rig.chord(&[key::ENTER]);
    win.until("the colour themes", |s| picker_rows(s).iter().any(|r| r.contains("색 테마 찾기")));
    // P: the window in the theme chosen as it is chosen, Esc back to its own, nothing written.
    rig.type_text("p");
    rig.chord(&[key::DOWN]);
    win.until("previewed", |s| s["background"] == "24273a");
    rig.shot("color-theme-preview");
    rig.chord(&[key::ESC]);
    win.until("its own again", |s| s["background"] == "1e1e2e");
    assert!(!std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap().contains("latte"));
    rig.chord(&[key::ENTER]);
    win.until("the colour themes again", |s| picker_rows(s).iter().any(|r| r.contains("색 테마 찾기")));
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

#[test]
fn a_font_from_its_list_is_the_windows_as_it_is_chosen() {
    let Some((rig, win)) = shell("font") else { return };
    let own = win.state().unwrap()["font"].as_str().unwrap().to_owned();
    rig.chord(&[key::CTRL, key::SHIFT, key::COMMA]);
    win.until("the settings page", |s| picker_rows(s).iter().any(|r| r.contains("── 글자")));
    rig.type_text("font");
    rig.chord(&[key::ENTER]);
    let listed = win.until("the fonts", |s| picker_rows(s).iter().any(|r| r.contains("글꼴 찾기")));
    assert!(picker_rows(&listed).iter().any(|r| r.contains("시스템 기본") && r.contains(&own)), "the system's first, named: {:?}", picker_rows(&listed));
    // Down the list the window follows; with one family of one width alone there is no other.
    let mut other = None;
    for _ in 0..3 {
        rig.chord(&[key::DOWN]);
        std::thread::sleep(std::time::Duration::from_millis(300));
        other = win.state().map(|s| s["font"].as_str().unwrap().to_owned()).filter(|f| *f != own);
        if other.is_some() {
            break;
        }
    }
    rig.shot("font-gallery");
    rig.chord(&[key::ESC]);
    win.until("its own again", |s| s["font"] == own.as_str());
    assert!(!std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap().contains("font ="));
    let Some(other) = other else { return };
    rig.chord(&[key::ENTER]);
    win.until("the fonts again", |s| picker_rows(s).iter().any(|r| r.contains("글꼴 찾기")));
    rig.type_text(&other);
    rig.chord(&[key::ENTER]);
    win.until("written and the window's", |s| s["font"] == other.as_str());
    assert!(std::fs::read_to_string(rig.dir.join("cfg/subline-terminal/config.toml")).unwrap().contains(&format!("font = \"{other}\"")));
}

#[test]
fn config_check_and_schema() {
    let Some(rig) = Rig::start("check") else { return };
    rig.configure("size = 200\nfnt = 1\n");
    let (ok, out) = rig.try_cli(&["config", "check"]);
    assert!(!ok && out.contains("size: 200 is outside") && out.contains("fnt: no such setting"), "{out}");
    rig.configure("size = 16\n[keys]\ncopy = \"Ctrl+Shift+C\"\n");
    assert!(rig.try_cli(&["config", "check"]).0);
    let schema = rig.cli(&["config", "schema"]);
    assert!(schema.contains("`window.decorations`") && schema.contains("`keys.select-all`"));
}
