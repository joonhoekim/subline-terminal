use super::*;

#[test]
fn the_help_page_scrolls_and_esc_leaves_it() {
    let mut p = picker();
    let (row, col) = find(&p, "? 도움말");
    assert_eq!(row, 18, "over the settings");
    assert_eq!(p.side_tap(row, col, 30, 20, Press::Plain), Some(Choice::Help));
    p.show(Tab::Help);
    let page = p.screen(80, 12);
    assert!(page.text()[0].contains(" 도움말 ") && !page.cursor.visible, "{:?}", page.text()[0]);
    let first = page.text()[3].clone();
    typing(&mut p, "x");
    assert_eq!(p.typed("y"), None);
    assert_eq!(p.query(), "", "nothing is typed into it");
    key(&mut p, Keysym::Down, None, false, false);
    assert_ne!(p.screen(80, 12).text()[3], first, "a row down");
    key(&mut p, Keysym::End, None, false, false);
    p.scroll(500.0);
    let end = p.screen(80, 12).text();
    p.scroll(-1.0);
    assert_ne!(p.screen(80, 12).text(), end, "held at the end, a row back from it");
    p.show(Tab::Settings);
    let settings = p.screen(80, 12).text();
    p.scroll(3.0);
    assert_ne!(p.screen(80, 12).text(), settings, "the settings' list turns too");
    p.show(Tab::Help);
    key(&mut p, Keysym::End, None, false, false);
    key(&mut p, Keysym::Home, None, false, false);
    assert_eq!(p.screen(80, 12).text()[3], first);
    assert_eq!(key(&mut p, Keysym::Escape, None, false, false), Some(Choice::Close));
    assert_eq!(key(&mut p, Keysym::Tab, Some("\t"), true, false), None);
    assert_eq!(p.tab, Tab::Sessions, "the settings' key for the sessions");
}

#[test]
fn the_list_says_its_words_in_the_language_set_from_the_next_draw() {
    use crate::lang::{self, Lang};

    let mut p = picker();
    let said = |p: &Picker| side(p).join("\n");
    let before = said(&p);
    assert!(before.contains("설정"), "{before}");
    lang::set(Lang::En);
    let english = said(&p);
    assert!(english.contains("Settings") && !english.contains("설정"), "the same list, drawn again: {english}");
    assert_eq!(key(&mut p, Keysym::x, Some("\u{18}"), true, false), None);
    assert_eq!(p.say(), Say::Alarm(lang::t().sure.into()), "what it asks too");
    lang::set(Lang::Ja);
    assert!(said(&p).contains("設定"));
}

#[test]
fn a_page_over_the_window_says_its_title_in_the_language_set() {
    use crate::lang::{self, Lang};

    let mut page = picker();
    page.show(Tab::Help);
    let title = |page: &Picker| page.screen(80, 12).text()[0].clone();
    lang::set(Lang::En);
    let en = title(&page);
    lang::set(Lang::Ja);
    let ja = title(&page);
    assert!(en.contains(" Help ") && ja.contains(" ヘルプ ") && !ja.contains(" Help "), "{en:?} {ja:?}");
}
