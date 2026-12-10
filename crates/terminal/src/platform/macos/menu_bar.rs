//! The menu bar: the app's menu, what the terminal does under File, Edit and View, the Window
//! menu and Help. An item of the terminal's shows the key the keymap has for it with Cmd, and a
//! press of that key is still the view's to do, as it does the key anywhere (the settings may be
//! writing it down, the sessions may have the keys): only a click runs the item itself.

use std::cell::Cell;

use objc2::{MainThreadMarker, MainThreadOnly, rc::Retained, runtime::Sel, sel};
use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem};
use objc2_foundation::NSString;
use subline_terminal_core::{
    bindings::{ACTIONS, Action, Combo, Keymap},
    keys::Keysym,
    lang::t,
};

thread_local! {
    /// Set by an item of the terminal's when a key chose it.
    static LEFT_TO_VIEW: Cell<bool> = const { Cell::new(false) };
}

/// Whether the menu did `event`'s key: an item of AppKit's (Quit, Hide, Minimize). An item of
/// the terminal's leaves its key to the view.
pub fn did_key(mtm: MainThreadMarker, event: &NSEvent) -> bool {
    let Some(menu) = NSApplication::sharedApplication(mtm).mainMenu() else { return false };
    LEFT_TO_VIEW.set(false);
    menu.performKeyEquivalent(event) && !LEFT_TO_VIEW.take()
}

/// The action of the terminal's item chosen, when a click chose it; a key is left to the view.
pub fn chosen(mtm: MainThreadMarker, item: &NSMenuItem) -> Option<Action> {
    if NSApplication::sharedApplication(mtm).currentEvent().is_some_and(|e| e.r#type() == NSEventType::KeyDown) {
        LEFT_TO_VIEW.set(true);
        return None;
    }
    ACTIONS.get(usize::try_from(item.tag()).ok()?).map(|b| b.action)
}

/// A combination as a menu item's key: its character and the modifiers held with it. Shift and
/// a key that types another character with it are that character (`?`, not Shift and `/`).
fn equivalent(combo: &Combo) -> Option<(String, NSEventModifierFlags)> {
    let key = match combo.key {
        Keysym::Return => '\r',
        Keysym::Tab => '\t',
        Keysym::BackSpace => '\u{8}',
        Keysym::Delete => '\u{7f}',
        Keysym::Up => '\u{f700}',
        Keysym::Down => '\u{f701}',
        Keysym::Left => '\u{f702}',
        Keysym::Right => '\u{f703}',
        key => key.key_char().filter(|c| !c.is_control())?.to_lowercase().next()?,
    };
    let shifted = combo.shifted();
    let mut flags = NSEventModifierFlags::empty();
    for (on, flag) in [
        (combo.logo, NSEventModifierFlags::Command),
        (combo.shift && shifted.is_none(), NSEventModifierFlags::Shift),
        (combo.ctrl, NSEventModifierFlags::Control),
        (combo.alt, NSEventModifierFlags::Option),
    ] {
        if on {
            flags |= flag;
        }
    }
    Some((shifted.unwrap_or(key).to_string(), flags))
}

struct Builder<'a> {
    mtm: MainThreadMarker,
    keymap: &'a Keymap,
}

impl Builder<'_> {
    fn item(&self, title: &str, action: Option<Sel>, key: &str) -> Retained<NSMenuItem> {
        // Safety: a new menu item with an action the responder chain answers.
        unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(self.mtm), &NSString::from_str(title), action, &NSString::from_str(key)) }
    }

    /// An item that does `action`, with the key the keymap has for it with Cmd.
    fn action(&self, action: Action) -> Retained<NSMenuItem> {
        let item = self.item((t().action)(action), Some(sel!(menuAction:)), "");
        item.setTag(ACTIONS.iter().position(|b| b.action == action).map_or(-1, |i| i as isize));
        if let Some((key, flags)) = self.keymap.combos(action).find(|c| c.logo).and_then(equivalent) {
            item.setKeyEquivalent(&NSString::from_str(&key));
            item.setKeyEquivalentModifierMask(flags);
        }
        item
    }

    /// A menu of the bar titled `title`: each group of actions under a separator.
    fn menu(&self, bar: &NSMenu, title: &str, groups: &[&[Action]]) -> Retained<NSMenu> {
        let menu = NSMenu::new(self.mtm);
        menu.setTitle(&NSString::from_str(title));
        for (n, group) in groups.iter().enumerate() {
            if n > 0 {
                menu.addItem(&NSMenuItem::separatorItem(self.mtm));
            }
            for &action in *group {
                menu.addItem(&self.action(action));
            }
        }
        let item = self.item(title, None, "");
        item.setSubmenu(Some(&menu));
        bar.addItem(&item);
        menu
    }
}

/// The menu bar, its keys as `keymap` has them now.
pub fn build(mtm: MainThreadMarker, keymap: &Keymap) {
    use Action::*;
    let app = NSApplication::sharedApplication(mtm);
    let b = Builder { mtm, keymap };
    let bar = NSMenu::new(mtm);

    let app_menu = b.menu(&bar, "", &[&[OpenConfig]]);
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&b.item("Hide subline-terminal", Some(sel!(hide:)), "h"));
    let others = b.item("Hide Others", Some(sel!(hideOtherApplications:)), "h");
    others.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Option);
    app_menu.addItem(&others);
    app_menu.addItem(&b.item("Show All", Some(sel!(unhideAllApplications:)), ""));
    app_menu.addItem(&NSMenuItem::separatorItem(mtm));
    app_menu.addItem(&b.item("Quit subline-terminal", Some(sel!(terminate:)), "q"));

    b.menu(&bar, t().menu_file, &[&[NewWindow, NewSession], &[Split, SplitRight, SplitDown], &[RenameSession, ClosePane, EndSession]]);
    b.menu(&bar, t().menu_edit, &[&[Copy, Paste, SelectAll], &[Find, CopyOutput, ClearHistory]]);
    b.menu(&bar, t().menu_view, &[&[Sidebar, Sessions, History, Palette], &[FontBigger, FontSmaller, FontReset], &[ZoomPane, ToggleWrap]]);

    let window_menu = b.menu(&bar, t().menu_window, &[]);
    window_menu.addItem(&b.item("Minimize", Some(sel!(performMiniaturize:)), "m"));
    window_menu.addItem(&b.item("Zoom", Some(sel!(performZoom:)), ""));

    let help_menu = b.menu(&bar, t().tab_help.trim(), &[&[Help]]);

    app.setMainMenu(Some(&bar));
    app.setWindowsMenu(Some(&window_menu));
    app.setHelpMenu(Some(&help_menu));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_combination_is_a_menus_key_with_shift_as_the_character_it_types() {
        let of = |text: &str| equivalent(&Combo::parse(text).unwrap());
        let cmd = NSEventModifierFlags::Command;
        assert_eq!(of("Cmd+,"), Some((",".into(), cmd)));
        assert_eq!(of("Cmd+Shift+/"), Some(("?".into(), cmd)), "as menus write it");
        assert_eq!(of("Cmd+Shift+D"), Some(("d".into(), cmd | NSEventModifierFlags::Shift)));
        assert_eq!(of("Cmd+Shift+Enter"), Some(("\r".into(), cmd | NSEventModifierFlags::Shift)));
        assert_eq!(of("Ctrl+Cmd+Left"), Some(("\u{f702}".into(), cmd | NSEventModifierFlags::Control)));
        assert_eq!(of("Cmd+F5"), None, "no character for it");
    }

    #[test]
    fn the_items_keys_are_the_keymaps_with_cmd_and_none_without() {
        let keymap = Keymap::default();
        let key = |action| keymap.combos(action).find(|c| c.logo).and_then(equivalent).map(|k| k.0);
        assert_eq!(key(Action::OpenConfig).as_deref(), Some(","));
        assert_eq!(key(Action::Help).as_deref(), Some("?"));
        assert_eq!(key(Action::NewSession), None, "Ctrl+Shift+T only: the menu shows no key");
    }
}
