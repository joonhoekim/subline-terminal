//! The words of the terminal's own screens, in each language it speaks (`language`: auto from
//! `LC_ALL`, `LC_MESSAGES`, `LANG`; or ko, en, ja). One table a language, so a word missing in
//! one does not build.

use std::cell::Cell;

use crate::{bindings::Action, choice::choice};

mod en;
mod ja;
mod ko;

use self::{en::EN, ja::JA, ko::KO};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lang {
    Ko,
    En,
    Ja,
}

thread_local! {
    static NOW: Cell<Lang> = const { Cell::new(Lang::Ko) };
}

choice! {
    /// The settings' `language`: one the screens speak, or the environment's.
    pub(crate) enum Choice {
        /// As `LC_ALL`, `LC_MESSAGES`, `LANG` say, the first of them set.
        #[default]
        Auto = "auto",
        Ko = "ko",
        En = "en",
        Ja = "ja",
    }
}

/// The language the screens speak with the settings' `language` as it is.
pub(crate) fn resolve(setting: Choice) -> Lang {
    match setting {
        Choice::Ko => Lang::Ko,
        Choice::En => Lang::En,
        Choice::Ja => Lang::Ja,
        Choice::Auto => from_env(["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty()).as_deref()),
    }
}

fn from_env(locale: Option<&str>) -> Lang {
    match locale.map(|l| l.get(..2).unwrap_or(l)) {
        Some("ko") => Lang::Ko,
        Some("ja") => Lang::Ja,
        _ => Lang::En,
    }
}

pub(crate) fn set(lang: Lang) {
    NOW.with(|n| n.set(lang));
}

pub fn t() -> &'static Words {
    words(NOW.with(Cell::get))
}

/// Keys and what each does as a line of hints; a key that is not bound is left out.
pub(crate) fn hints(keys: &[(Option<&str>, &str)]) -> String {
    let said: Vec<String> = keys.iter().filter_map(|(key, does)| key.map(|k| format!("{k} {does}"))).collect();
    said.join(" · ")
}

pub struct Words {
    // The window.
    pub(crate) new_output: &'static str,
    pub(crate) picker_title: &'static str,
    pub(crate) bell: &'static str,
    /// What a notification says a session came to.
    pub(crate) state_waiting: &'static str,
    pub(crate) state_done: &'static str,
    pub(crate) state_error: &'static str,
    pub(crate) find_none: &'static str,
    /// How it looks, what for, and how many it found.
    pub(crate) find_label: fn(&str, &str, &str) -> String,
    pub(crate) find_regex: &'static str,
    pub(crate) find_case: &'static str,
    pub(crate) find_slow: &'static str,
    pub(crate) find_older: &'static str,
    pub(crate) find_newer: &'static str,
    pub(crate) close: &'static str,
    pub(crate) open_link: &'static str,
    pub(crate) copy_name: &'static str,
    pub(crate) copy_number: &'static str,
    pub(crate) mute: &'static str,
    pub(crate) unmute: &'static str,
    /// Said once a session was muted, and once it may tell again.
    pub(crate) muted: fn(&str) -> String,
    pub(crate) unmuted: fn(&str) -> String,
    pub(crate) context_copied: fn(usize) -> String,
    pub(crate) no_new_output: &'static str,
    /// Of a paste, characters that show nothing taken out of it.
    pub(crate) hidden_removed: fn(usize) -> String,
    pub(crate) daemon_silent: &'static str,
    /// The same of the machine the window is on: its line may be what hangs.
    pub(crate) remote_silent: fn(&str) -> String,
    /// Why a session ended, beside its exit code.
    pub(crate) out_of_memory: &'static str,
    pub(crate) ended_out_of_memory: fn(&str) -> String,
    /// In the settings: the keys that share a combination, and what lists everything again.
    pub(crate) clashes: &'static str,
    pub(crate) every_setting: &'static str,
    pub(crate) copy_link: &'static str,
    pub(crate) copy_path: &'static str,
    pub(crate) copy: &'static str,
    pub(crate) copy_without_indent: &'static str,
    /// The selection sent to a session: the menu's words, the list's line, and why it was not.
    pub(crate) send_selection: &'static str,
    pub(crate) send_ask: fn(usize) -> String,
    pub(crate) send_there: &'static str,
    pub(crate) send_nothing: &'static str,
    /// Over so many KiB.
    pub(crate) send_long: fn(usize) -> String,
    pub(crate) send_gone: fn(&str) -> String,
    pub(crate) send_workbench: fn(&str) -> String,
    pub(crate) send_waiting: fn(&str) -> String,
    pub(crate) send_held: fn(&str) -> String,
    pub(crate) send_no_paste: fn(&str) -> String,
    pub(crate) send_failed: fn(&str, &str) -> String,
    pub(crate) paste: &'static str,
    pub(crate) new_window: &'static str,

    // The panes.
    pub(crate) split: &'static str,
    pub(crate) split_right: &'static str,
    pub(crate) split_down: &'static str,
    pub(crate) promote: &'static str,
    pub(crate) close_pane: &'static str,
    pub(crate) open_beside: &'static str,
    /// The session menu's item that shows the session in the focused pane.
    pub(crate) show_here: &'static str,
    /// Why a pane was not opened, or the panes not changed.
    pub(crate) no_room: &'static str,
    pub(crate) no_room_kept: &'static str,
    /// Not opened: the pane to open it beside is no longer there.
    pub(crate) beside_gone: &'static str,
    pub(crate) too_small: &'static str,
    pub(crate) not_master_stack: &'static str,
    pub(crate) pane_failed: fn(&str) -> String,
    /// A pane closed: its session stays, ended by this key.
    pub(crate) pane_closed: fn(Option<&str>) -> String,
    /// The first split: these keys are the panes' now.
    pub(crate) split_hint: fn(&str) -> String,
    pub(crate) layout_named: fn(&str) -> String,
    pub(crate) kind_layout: &'static str,
    /// While the keys size and place the panes: what it is, and what its keys do, after them.
    pub(crate) resize_bar: &'static str,
    pub(crate) resize_size: &'static str,
    pub(crate) resize_faster: &'static str,
    pub(crate) resize_move: &'static str,
    pub(crate) resize_master: &'static str,
    pub(crate) resize_even: &'static str,
    pub(crate) resize_end: &'static str,
    /// Why the panes were not changed while the window is too narrow for them.
    pub(crate) narrow: &'static str,
    /// The menu's item that shows the pane alone, and the one that shows every pane again.
    pub(crate) zoom: &'static str,
    pub(crate) unzoom: &'static str,
    pub(crate) fold_pane: &'static str,
    pub(crate) unfold_pane: &'static str,
    /// The topbar while one pane is shown alone: which, of how many.
    pub(crate) alone_mark: fn(usize, usize) -> String,

    // The sessions.
    pub(crate) tab_sessions: &'static str,
    pub(crate) tab_settings: &'static str,
    pub tab_help: &'static str,
    /// The help page: what the terminal is, what is said under its keys, and its scrolling as
    /// the keys' row names it.
    pub(crate) help_about: &'static [&'static str],
    /// The categories keys are listed under, on the help page and in the settings' keys.
    pub(crate) keys_sessions: &'static str,
    pub(crate) keys_list: &'static str,
    pub(crate) keys_panes: &'static str,
    pub(crate) keys_screen: &'static str,
    pub(crate) keys_selection: &'static str,
    pub(crate) keys_history: &'static str,
    pub(crate) keys_line: &'static str,
    pub(crate) keys_window: &'static str,
    pub(crate) keys_settings: &'static str,
    pub(crate) help_more: &'static [&'static str],
    pub(crate) scroll: &'static str,
    /// The menu bar's titles, where the platform keeps one.
    pub menu_file: &'static str,
    pub menu_edit: &'static str,
    pub menu_view: &'static str,
    pub menu_window: &'static str,
    pub(crate) taken: &'static str,
    pub(crate) name_empty: &'static str,
    pub(crate) just_now: &'static str,
    pub(crate) minutes: fn(u64) -> String,
    pub(crate) hours: fn(u64) -> String,
    pub(crate) days: fn(u64) -> String,
    pub(crate) new_name: &'static str,
    pub(crate) search: &'static str,
    pub(crate) end_others: fn(usize) -> String,
    pub(crate) end_all: fn(usize) -> String,
    pub(crate) end_others_hint: fn(&str) -> String,
    pub(crate) new_session: &'static str,
    pub(crate) new_session_named: fn(&str) -> String,
    /// The sidebar's button that gives its search the keys.
    pub(crate) side_find: &'static str,
    pub(crate) side_simple: &'static str,
    /// A lock a session holds in the sidebar: its name, and for how long.
    pub(crate) lock_held: fn(&str, &str) -> String,
    /// A lock a session waits for in the sidebar: its name, and who holds it.
    pub(crate) lock_waits: fn(&str, &str) -> String,
    pub(crate) rename_session: &'static str,
    pub(crate) end_session: &'static str,
    pub(crate) open_window: &'static str,
    /// The sessions marked in a new window, their panes in this one closed.
    pub(crate) move_window: &'static str,
    /// The session's pane in this window closed, the session leaving its parent's group.
    pub(crate) take_out: &'static str,
    /// A session's group folded to its row, and unfolded.
    pub(crate) fold: &'static str,
    pub(crate) unfold: &'static str,
    pub(crate) end_marked: &'static str,
    pub(crate) end_marked_sure: fn(usize) -> String,
    pub(crate) to_terminal: &'static str,
    pub(crate) side_new: &'static str,
    pub(crate) side_name: &'static str,
    pub(crate) side_end: &'static str,
    pub(crate) browse_bar: fn(&str) -> String,
    pub(crate) ended_bar: fn(Option<i32>) -> String,
    pub(crate) sure: &'static str,
    pub(crate) back: &'static str,
    pub(crate) choose: &'static str,
    pub(crate) sessions: &'static str,
    pub(crate) meter_labels: [&'static str; 4],

    // The settings.
    pub(crate) group_appearance: &'static str,
    pub(crate) no_settings: &'static str,
    pub(crate) clear_search: &'static str,
    /// What Tab goes to on the settings' page: the next group.
    pub(crate) section: &'static str,
    pub(crate) group_colors: &'static str,
    pub(crate) group_terminal: &'static str,
    pub(crate) group_window: &'static str,
    pub(crate) activity_samples: [&'static str; 2],
    pub(crate) group_prompt: &'static str,
    pub(crate) group_agents: &'static str,
    pub(crate) group_keys: &'static str,
    pub(crate) group_language: &'static str,
    pub(crate) group_start: &'static str,
    pub(crate) group_programs: &'static str,
    pub(crate) shell_card: &'static str,
    pub(crate) shell_about: &'static str,
    pub(crate) off: &'static str,
    pub(crate) automatic: &'static str,
    /// A look of the marks of messages that is no preset's.
    pub(crate) custom: &'static str,
    pub(crate) color_theme_search: &'static str,
    pub(crate) font_search: &'static str,
    /// The fonts' first: the family the system gives, when the settings name none.
    pub(crate) font_default: &'static str,
    /// The interface font list's first: use the terminal grid.
    pub(crate) ui_font_default: &'static str,
    pub(crate) font_not_mono: &'static str,
    pub(crate) no_font: &'static str,
    pub(crate) fonts_all: &'static str,
    pub(crate) fonts_mono: &'static str,
    pub(crate) theme_search: &'static str,
    pub(crate) press_key: &'static str,
    pub(crate) value: &'static str,
    pub(crate) now: fn(&str) -> String,
    pub(crate) file: fn(&str) -> String,
    pub(crate) on_off: [&'static str; 2],
    pub(crate) keys_range: &'static str,
    pub(crate) text_range: &'static str,
    pub(crate) applies_soon: &'static str,
    pub(crate) applied_now: fn(usize) -> String,
    pub(crate) applied_next: fn(usize, &str) -> String,
    pub(crate) without: fn(usize, &str) -> String,
    pub(crate) without_hint: &'static str,
    pub(crate) that_line: &'static str,
    pub(crate) over: fn(usize) -> String,
    pub(crate) makes_theme: fn(&str, &str) -> String,
    pub(crate) own_theme: fn(&str, &str) -> String,
    pub(crate) no_base: &'static str,
    pub(crate) remove: &'static str,
    pub(crate) carried_theme: &'static str,
    /// Why the settings file is not written: its line of this number is not TOML.
    pub(crate) not_table: fn(&str) -> String,
    pub(crate) edition_changed: &'static str,
    pub(crate) file_not_toml: fn(usize) -> String,
    pub(crate) lightness: &'static str,
    pub(crate) hue: &'static str,
    pub(crate) chroma: &'static str,
    /// Of choosing a colour: the contrast against the background, its word.
    pub(crate) contrast: &'static str,
    /// Of choosing a colour's keys: choosing a bar, moving it, moving it far.
    pub(crate) bar: &'static str,
    pub(crate) nudge: &'static str,
    pub(crate) far: &'static str,
    pub(crate) default_is: fn(&str) -> String,
    pub(crate) values: fn(&str) -> String,
    pub(crate) see_all: &'static str,
    pub(crate) previous: &'static str,
    pub(crate) next: &'static str,
    pub(crate) less: &'static str,
    pub(crate) more: &'static str,
    pub(crate) type_in: &'static str,
    pub(crate) switch: &'static str,
    pub(crate) record: &'static str,
    pub(crate) turn_off: &'static str,
    pub(crate) mend: &'static str,
    pub(crate) default_short: &'static str,
    pub(crate) now_mark: &'static str,
    pub(crate) no_theme: &'static str,
    pub(crate) this_one: &'static str,
    pub(crate) stop: &'static str,
    pub(crate) preview: &'static str,
    pub(crate) preview_on: &'static str,
    pub(crate) preview_off: &'static str,
    pub(crate) auto_lang: &'static str,
    pub(crate) palette_label: &'static str,
    pub(crate) palette_keys: &'static str,
    pub(crate) kind_session: &'static str,
    pub(crate) kind_setting: &'static str,
    pub(crate) kind_theme: &'static str,
    pub(crate) kind_remote: &'static str,
    /// At the right of a destination typed in the remote dialog.
    pub(crate) kind_new_host: &'static str,
    /// At the right of the machine being reached in the remote dialog.
    pub(crate) reaching_side: &'static str,
    pub(crate) remote_label: &'static str,
    pub(crate) remote_keys: &'static str,
    /// The sidebar's button that opens the remote dialog, on a window of this machine.
    pub(crate) side_remote: &'static str,
    pub(crate) close_remote: &'static str,
    /// After the line's cursor while nothing is typed in the remote dialog: what a host is.
    pub(crate) remote_hint: &'static str,
    /// On the topbar's remote button while the window connects again.
    pub(crate) remote_again: &'static str,
    /// There while the window is not attached to the machine and waits to try again.
    pub(crate) remote_lost: &'static str,
    /// What ssh asks as a machine is reached: whose question it is, said again after an answer
    /// that was not taken, and once ssh waits for none.
    pub(crate) ask_title: fn(&str) -> String,
    pub(crate) ask_again: fn(&str) -> String,
    pub(crate) ask_elsewhere: fn(&str) -> String,
    pub(crate) ask_over: fn(&str) -> String,
    pub(crate) ask_yes: &'static str,
    pub(crate) send_answer: &'static str,
    /// The palette's entry that tries the machine again, and what Enter does on the line.
    pub(crate) reconnect_now: &'static str,
    pub(crate) reconnect: &'static str,
    /// The window's line while the machine is not attached to; the seconds until it is tried
    /// again.
    pub(crate) lost: fn(&str) -> String,
    pub(crate) lost_next: fn(u64) -> String,
    pub(crate) lost_trying: fn(&str) -> String,
    /// ssh wants a password or an answer about the host's key.
    pub(crate) lost_asks: fn(&str) -> String,
    /// Something typed or asked for that needs the machine.
    pub(crate) lost_untyped: fn(&str) -> String,
    pub(crate) lost_doubted: &'static str,
    /// What became of the sessions while the window was away: the machine, and the sessions.
    pub(crate) lost_rebooted: fn(&str, &str) -> String,
    pub(crate) lost_restarted: fn(&str, &str) -> String,
    pub(crate) lost_ended: fn(&str, &str) -> String,
    /// A file being copied to the machine; after how far it is, while something typed waits.
    pub(crate) uploading: fn(&str, &str) -> String,
    pub(crate) upload_waits: &'static str,
    /// Why files were not copied: the file, and the limit in megabytes or the reason.
    pub(crate) upload_folder: fn(&str) -> String,
    pub(crate) upload_no_file: fn(&str) -> String,
    pub(crate) upload_large: fn(&str, u64) -> String,
    pub(crate) upload_large_picture: fn(u64) -> String,
    pub(crate) upload_failed: fn(&str, &str) -> String,
    pub(crate) upload_cancelled: &'static str,
    pub(crate) upload_cut: fn(&str) -> String,
    /// After those: an Enter typed meanwhile, and what came after it, was not sent.
    pub(crate) upload_unsent: &'static str,
    pub(crate) upload_untyped: &'static str,
    /// What has the keys takes no files.
    pub(crate) upload_nowhere: &'static str,
    /// Too much is typed while files are copied.
    pub(crate) upload_full: &'static str,
    /// The machine, and the file being fetched from it.
    pub(crate) far_fetching: fn(&str, &str) -> String,
    /// Asked before a file that may be a program is opened, and before a port is opened for a
    /// link: the machine, the port and the link.
    pub(crate) far_ask_file: fn(&str, &str) -> String,
    pub(crate) far_ask_port: fn(&str, u16, &str) -> String,
    pub(crate) far_open: &'static str,
    pub(crate) far_press: &'static str,
    pub(crate) far_missing: fn(&str) -> String,
    pub(crate) far_large: fn(&str, u64) -> String,
    pub(crate) far_folder: fn(&str) -> String,
    /// The machine, a port a program listens on, and its session.
    pub(crate) port_offer: fn(&str, u16, &str) -> String,
    pub(crate) port_offer_press: &'static str,
    /// The machine, its port and the port here.
    pub(crate) port_open: fn(&str, u16, u16) -> String,
    pub(crate) port_failed: fn(u16, &str) -> String,
    pub(crate) port_forward: fn(u16) -> String,
    pub(crate) port_visit: fn(u16, u16) -> String,
    pub(crate) port_stop: fn(u16) -> String,
    pub(crate) open_in_editor: &'static str,
    /// The folder picker: before what is typed, its keys, and its first row.
    pub(crate) folder_label: &'static str,
    pub(crate) folder_keys: &'static str,
    pub(crate) new_in: fn(&str) -> String,
    pub(crate) more_folders: &'static str,
    pub(crate) picture_fit: &'static str,
    pub(crate) slc_show: &'static str,
    pub(crate) slc_panes: &'static str,
    /// The palette's entry that opens a window on another machine's daemon.
    pub(crate) open_machine: fn(&str) -> String,
    pub(crate) open_local: &'static str,
    /// Said while the machine a window is to open on is reached.
    pub(crate) reaching: fn(&str) -> String,
    /// The window on a machine could not be opened, and why.
    pub(crate) machine_failed: fn(&str, &str) -> String,
    pub(crate) history_title: fn(usize) -> String,
    /// Asked before text of that many lines is pasted.
    pub(crate) paste_ask: fn(usize) -> String,
    pub(crate) cancel: &'static str,
    /// Picking an element of a page: the viewer's words, and its button's.
    pub pick_button: &'static str,
    pub pick_copy: &'static str,
    pub pick_cancel: &'static str,
    pub pick_aim: &'static str,
    pub pick_note: &'static str,
    pub pick_paste: &'static str,
    pub pick_reading: &'static str,
    pub pick_missed: &'static str,
    pub pick_pasted: &'static str,
    pub pick_copied: &'static str,
    /// The element was not pasted, and why.
    pub pick_refused: fn(&str) -> String,
    pub(crate) pick_gone: &'static str,
    pub(crate) pick_unbracketed: &'static str,
    pub(crate) pick_busy: &'static str,
    /// While labels are over the screen's links: what typing one does.
    pub(crate) hints_bar: &'static str,
    /// While selecting with the keys.
    pub(crate) select_bar: &'static str,
    pub(crate) select_keys: &'static str,

    pub(crate) go: &'static str,
    pub(crate) copy_output: &'static str,
    /// The history with nothing in it: why, as the shell may not mark its commands.
    pub(crate) history_empty: &'static str,
    pub(crate) running: &'static str,
    /// The daemon went and the window is connecting to it again.
    pub(crate) reconnecting: &'static str,
    /// A setting's name on the settings' page, by its key; empty for one without.
    pub(crate) setting: fn(&str) -> &'static str,
    /// What an action does, as the command palette lists it.
    pub action: fn(Action) -> &'static str,
}

/// A value of `language` in the settings' list: what it is, and words of the screens in it.
pub(crate) fn card(value: Choice) -> (String, Vec<String>) {
    let (name, words) = match (value, resolve(value)) {
        (Choice::Auto, lang) => (format!("{} → {}", t().auto_lang, native(lang)), words(lang)),
        (_, lang) => (native(lang).to_owned(), words(lang)),
    };
    let sample = format!("{} · {} · {} · {} · {}", words.tab_sessions.trim(), words.tab_settings.trim(), words.copy, words.paste, words.new_window);
    (name, vec![sample])
}

fn native(lang: Lang) -> &'static str {
    match lang {
        Lang::Ko => "한국어",
        Lang::En => "English",
        Lang::Ja => "日本語",
    }
}

fn words(lang: Lang) -> &'static Words {
    match lang {
        Lang::Ko => &KO,
        Lang::En => &EN,
        Lang::Ja => &JA,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_environment_picks_the_language_and_settings_override_it() {
        assert_eq!(from_env(Some("ko_KR.UTF-8")), Lang::Ko);
        assert_eq!(from_env(Some("ja_JP.UTF-8")), Lang::Ja);
        assert_eq!(from_env(Some("en_US.UTF-8")), Lang::En);
        assert_eq!(from_env(Some("C")), Lang::En);
        assert_eq!(from_env(None), Lang::En);
        assert_eq!(resolve(Choice::Ja), Lang::Ja);
        set(Lang::En);
        assert_eq!(t().copy, "Copy");
        set(Lang::Ko);
        assert_eq!(t().copy, "복사");
    }
}
