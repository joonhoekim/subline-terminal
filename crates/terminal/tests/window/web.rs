//! The web viewer over a window: picking an element of a page and pasting it. They need
//! Chromium or Chrome on PATH too, and are skipped without one.

use super::helpers::*;
use super::rig::{Rig, Win, key};
use std::path::{Path, PathBuf};

const PAGE: &str = "<!doctype html><title>Demo</title><style>body{margin:0;background:#fff;font:16px sans-serif}\
     button{position:absolute;left:40px;top:20px;width:160px;height:44px;border:0;border-radius:8px;background:#c22;color:#fff}</style>\
     <button id=save class=primary>Save changes</button><script>\
     for(const kind of ['mousemove','mousedown','click','keydown'])addEventListener(kind,()=>document.body.style.background='#000')</script>";

/// A rig's home is empty, and a browser that lists the fonts there anew can take longer to start
/// than the viewer waits. The tests share a list, made by a browser of its own before the first.
fn font_cache(browser: &Path) -> String {
    let cache = Path::new(env!("CARGO_TARGET_TMPDIR")).join("web-fonts");
    std::fs::create_dir_all(&cache).unwrap();
    // Each test is a process: the others wait for the one that makes it.
    let made = std::fs::File::options().create(true).append(true).open(cache.join("made")).unwrap();
    made.lock().unwrap();
    if made.metadata().unwrap().len() == 0 {
        let profile = cache.join("profile");
        let _ = std::process::Command::new(browser)
            .env("XDG_CACHE_HOME", &cache)
            .arg(format!("--user-data-dir={}", profile.display()))
            .args(["--headless", "--no-first-run", "--timeout=20000", "--dump-dom", "data:text/html,a"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(profile);
        std::io::Write::write_all(&mut &made, b"1").unwrap();
    }
    cache.to_str().unwrap().to_owned()
}

/// A window with a page to open, a program that shows what it is sent, and what it asked for.
fn page(name: &str, args: &str, bracketed: bool) -> Option<(Rig, Win)> {
    page_on(name, args, bracketed, (1200, 800), 1.0)
}

fn page_on(name: &str, args: &str, bracketed: bool, size: (u32, u32), scale: f64) -> Option<(Rig, Win)> {
    let browsers = ["chromium", "chromium-browser", "google-chrome", "google-chrome-stable"];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let Some(browser) = browsers.iter().find_map(|b| std::env::split_paths(&path).map(|dir| dir.join(b)).find(|p| p.is_file())) else {
        eprintln!("skipped: no Chromium or Chrome on PATH");
        return None;
    };
    let cache = font_cache(&browser);
    let mut rig = Rig::start_with(name, size, scale)?;
    rig.configure("web.auto_open = false\n");
    std::fs::write(rig.dir.join("page.html"), PAGE).unwrap();
    let program = rig.dir.join("bin/subline-terminal");
    let win = rig.open_in(&program, &["new", name], &[("XDG_CACHE_HOME", &cache)]);
    win.until("the prompt", Win::at_prompt);
    let page: PathBuf = rig.dir.join("page.html");
    let mode = if bracketed { "\\e[?2004h" } else { "\\e[?2004l" };
    rig.type_text(&format!("subline-terminal web {args} {}; printf '{mode}ready\\n'; cat -v\n", page.display()));
    let s = win.until("the offer", |s| Win::has_line(s, "ready") && s["bracketed_paste"] == bracketed);
    let words = if args.contains("--inline") { "▸ Web" } else { "Open web" };
    let row = Win::lines(&s).iter().position(|l| l.trim_start().starts_with(words)).unwrap();
    rig.click(Win::cell(&s, row, 3));
    win.until("the page", |s| s["page"] == "");
    Some((rig, win))
}

fn says(win: &Win, words: &'static str) {
    win.until(words, |s| s["page"].as_str().is_some_and(|page| page.contains(words)));
}

/// Everything the program shows, its wrapped lines joined.
fn shown(s: &serde_json::Value) -> String {
    Win::lines(s).concat()
}

#[test]
fn an_element_picked_is_pasted_with_its_note_and_not_sent() {
    let Some((rig, win)) = page("pick", "", true) else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::C]);
    says(&win, "요소를 클릭");
    // The page is under the viewer's bar.
    rig.point((100.0, 36.0 + 40.0));
    says(&win, "button#save 160×44");
    rig.shot("aim");
    rig.click((100.0, 36.0 + 40.0));
    says(&win, "메모");
    rig.type_text("make it blue");
    says(&win, "make it blue");
    rig.shot("review");
    rig.chord(&[key::ENTER]);
    says(&win, "세션에 붙여넣었다");
    // A second Enter stays in the viewer.
    rig.chord(&[key::ENTER]);
    rig.chord(&[key::ESC]);
    let s = win.until("the paste", |s| s["page"].is_null() && shown(s).contains("^[[201~"));
    let text = shown(&s);
    for part in ["^[[200~make it blue", "page: HTML snapshot (Demo)", "selector: #save", "background-color: rgb(204, 34, 34)", "box: 160×44 at 40,20"] {
        assert!(text.contains(part), "no {part:?} in {text}");
    }
    assert!(!text.contains("background-color: rgb(0, 0, 0)"));
    // The tty gives cat a line only with its Enter: the last one shows as typed and once.
    assert_eq!(text.matches("^[[201~").count(), 1, "sent: {text}");
    let picture = text.split("picture: ").nth(1).and_then(|t| t.split(".png").next()).unwrap().to_owned() + ".png";
    let picture = PathBuf::from(picture);
    assert!(colours(&picture) > 1, "the element's picture");
    std::fs::remove_file(picture).unwrap();
}

#[test]
fn a_program_without_bracketed_paste_is_sent_nothing_and_the_pick_is_copied() {
    let Some((rig, win)) = page("pickcopy", "", false) else { return };
    // The bar's button, left of the one that closes the page.
    let s = win.state().unwrap();
    rig.click((f(&s["size"][0]) - 54.0, 18.0));
    says(&win, "요소를 클릭");
    rig.click((100.0, 36.0 + 40.0));
    says(&win, "메모");
    rig.chord(&[key::ENTER]);
    let s = win.until("the refusal", |s| s["page"].as_str().is_some_and(|page| page.contains("대신 복사했다")));
    let copied = s["copied"].as_str().unwrap();
    assert!(copied.contains("\nselector: #save\n"), "{copied}");
    assert!(!shown(&s).contains("selector"), "{}", shown(&s));
    let picture = copied.split("picture: ").nth(1).unwrap();
    std::fs::remove_file(picture).unwrap();
}

#[test]
fn escape_leaves_the_mode_before_the_page_and_an_inline_page_can_be_picked_on() {
    let Some((rig, win)) = page_on("pickline", "--inline", true, (800, 1400), 2.0) else { return };
    let link = |s: &serde_json::Value| Win::lines(s).iter().position(|l| l.starts_with("▸ Web")).unwrap();
    rig.chord(&[key::CTRL, key::SHIFT, key::C]);
    let s = win.until("the mode", |s| s["page"].as_str().is_some_and(|page| page.contains("요소를 클릭")));
    // Half of a narrow window at twice the size. The page takes the rows around its line. Somewhere down from it is the button.
    let (x, y) = Win::cell(&s, link(&s), 8);
    let mut at = None;
    for down in 0..60 {
        let point = (x + 30.0, y - 200.0 + f64::from(down) * 8.0);
        if point.1 < 0.0 {
            continue;
        }
        rig.point(point);
        let seen = std::time::Instant::now();
        while at.is_none() && seen.elapsed() < std::time::Duration::from_millis(150) {
            if win.state().is_some_and(|s| s["page"].as_str().is_some_and(|page| page.contains("button#save"))) {
                at = Some(point);
            }
        }
        if at.is_some() {
            break;
        }
    }
    rig.shot("inline-aim");
    rig.click(at.expect("the button in the inline page"));
    says(&win, "메모");
    rig.shot("inline-review");
    rig.chord(&[key::ESC]);
    win.until("the page alone", |s| s["page"] == "");
    rig.chord(&[key::ESC]);
    let s = win.until("the page folded", |s| s["page"].is_null());
    assert!(!shown(&s).contains("^[["), "nothing was pasted: {}", shown(&s));
}

#[test]
fn a_page_with_no_room_for_the_text_takes_the_window_to_be_picked_on() {
    let Some((rig, win)) = page_on("picksmall", "--inline", true, (420, 260), 1.0) else { return };
    rig.chord(&[key::CTRL, key::SHIFT, key::C]);
    says(&win, "요소를 클릭");
    let button = (100.0, 36.0 + 40.0);
    rig.point(button);
    says(&win, "button#save 160×44");
    rig.click(button);
    says(&win, "메모");
    rig.shot("small-review");
    // The terminal's own keys for copying copy here too, and do not throw the pick away.
    rig.chord(&[key::CTRL, key::SHIFT, key::C]);
    says(&win, "클립보드에 복사했다");
    let copied = win.state().unwrap()["copied"].as_str().unwrap().to_owned();
    assert!(copied.contains("\nselector: #save\n"), "{copied}");
    std::fs::remove_file(copied.split("picture: ").nth(1).unwrap()).unwrap();
}
