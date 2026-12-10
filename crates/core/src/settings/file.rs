//! The settings file as the page reads and writes it: a change is made to the file as it is
//! now, checked as the terminal would read it, and written in the file's place whole. A file
//! that is not TOML is never written.

use toml_edit::{DocumentMut, Item, Value};

use super::{
    Done, Settings,
    themes::{Theme, theme_color},
};
use crate::{config, lang::t};

/// The settings file at `path` (none: an empty one), or why it cannot be read as settings.
pub(super) fn read(path: &std::path::Path) -> Result<DocumentMut, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(DocumentMut::default()),
        Err(err) => return Err(err.to_string()),
    };
    text.parse::<DocumentMut>().map_err(|err| {
        let at = err.span().map_or(0, |span| span.start.min(text.len()));
        (t().file_not_toml)(1 + text.as_bytes()[..at].iter().filter(|b| **b == b'\n').count())
    })
}

/// `key` set in `doc` (none: taken out), tables made as needed. A value there already is
/// changed in place, with the comments round it.
pub(super) fn put(doc: &mut DocumentMut, key: &str, value: Option<Value>) {
    let parts: Vec<&str> = key.split('.').collect();
    let (last, tables) = parts.split_last().expect("a key");
    let mut table = doc.as_table_mut() as &mut dyn toml_edit::TableLike;
    for t in tables {
        if value.is_none() && !table.contains_key(t) {
            return;
        }
        let entry = table.entry(t).or_insert(toml_edit::table());
        if let Some(inner) = entry.as_table_mut() {
            inner.set_implicit(false);
        }
        table = entry.as_table_like_mut().expect("a table");
    }
    match value {
        Some(mut v) => {
            match table.get_mut(last) {
                // In place, the key (and the comment before it) kept.
                Some(item) => {
                    if let Some(old) = item.as_value() {
                        *v.decor_mut() = old.decor().clone();
                    }
                    *item = Item::Value(v);
                }
                None => {
                    table.insert(last, Item::Value(v));
                }
            }
        }
        None => {
            table.remove(last);
        }
    }
}

impl Settings {
    /// The file read again, so that a change is made to what it has now and not to what it had
    /// when the page opened. A file that cannot be read as settings is left alone: why is said
    /// and nothing is changed.
    pub(super) fn reread(&mut self) -> Option<()> {
        match read(&self.path) {
            Ok(doc) => {
                let config = config::Config::parse(&doc.to_string()).0;
                self.hold(doc, config);
                Some(())
            }
            Err(why) => {
                self.line_error = Some(why);
                None
            }
        }
    }

    /// The file with `key` set to `value` (none: taken out), checked and written; refused, the
    /// file stays as it was and why is said. A colour goes into the colour theme.
    pub(super) fn set(&mut self, key: &str, value: Option<Value>) -> Option<Done> {
        self.reread()?;
        if theme_color(key) {
            return self.set_color(key, value.as_ref().and_then(Value::as_str));
        }
        let mut doc = self.doc.clone();
        put(&mut doc, key, value);
        // A preset chosen is the look as it is, the keys that would go over it taken out.
        if key == super::FLOW_PRESET {
            for look in config::FLOW_LOOK {
                put(&mut doc, look, None);
            }
        }
        self.store(doc, key)?;
        if key == "prompt.theme" {
            self.redrawn = None;
            return Some(Done::Prompt);
        }
        Some(Done::Written)
    }

    /// `doc`, made from the file as [`Self::reread`] found it, as the file from now on:
    /// written when what it has at `key` is taken; else why not is said.
    pub(super) fn store(&mut self, doc: DocumentMut, key: &str) -> Option<()> {
        let text = doc.to_string();
        let (config, warnings) = config::Config::parse(&text);
        if let Some(w) = warnings.iter().find(|w| w.starts_with(&format!("{key}:"))) {
            self.line_error = Some(w.split_once(": ").map_or(w.as_str(), |(_, why)| why).to_owned());
            return None;
        }
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let new = self.path.with_extension("toml.new");
        if let Err(err) = std::fs::write(&new, &text).and_then(|_| std::fs::rename(&new, &self.path)) {
            self.line_error = Some(err.to_string());
            return None;
        }
        self.hold(doc, config);
        self.line_error = None;
        Some(())
    }

    /// `doc` as what the file has, `config` the settings it makes.
    fn hold(&mut self, doc: DocumentMut, config: config::Config) {
        self.theme = Theme::of(&doc, self.appearance);
        self.doc = doc;
        self.config = config;
    }

    /// `key` written to the settings file as `value`, or why it was not.
    pub(crate) fn write(key: &str, value: Value) -> Result<(), String> {
        let mut page = Self::load(config::Appearance::Unknown);
        match page.set(key, Some(value)) {
            Some(_) => Ok(()),
            None => Err(page.line_error.unwrap_or_default()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::tests::{choose, key, page, recolor};
    use crate::{
        color_themes,
        keys::{Keysym, Modifiers},
    };

    #[test]
    fn a_file_that_is_not_toml_is_never_written_over() {
        let was = "# mine\nsize = 14\nwrap = false\n[window\nopacity = 0.9\n[keys]\ncopy = \"Ctrl+Shift+Y\"\n";
        let why = (t().file_not_toml)(4);
        std::fs::write(config::path(), was).unwrap();
        assert_eq!(Settings::write("sessions.sidebar_width", Value::from(30)), Err(why.clone()), "as the window writes one");
        assert_eq!(std::fs::read_to_string(config::path()).unwrap(), was);

        let (mut s, path) = page(was);
        assert_eq!(s.line_error.as_ref(), Some(&why), "said as the page opens");
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), None);
        assert_eq!(s.line_error.as_ref(), Some(&why));
        recolor(&mut s, "colors.cursor", "#ff0000");
        assert_eq!(s.line_error.as_ref(), Some(&why), "nor a colour, which would make a theme");
        assert!(!color_themes::names().iter().any(|n| n.ends_with("-custom")), "{:?}", color_themes::names());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), was);

        std::fs::write(&path, was.replace("[window\n", "[window]\n")).unwrap();
        s.editing = None;
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written), "mended, it is written again");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\nsize = 15\n") && text.contains("opacity = 0.9") && text.contains("Ctrl+Shift+Y"), "{text}");
    }

    #[test]
    fn every_setting_put_into_a_file_is_read_from_it_and_taken_out_is_the_default() {
        let defaults = config::Config::default();
        for knob in config::KNOBS {
            for value in config::other_values(knob) {
                let written: Value = value.to_string().parse().expect("a value");
                let mut doc: DocumentMut = "# mine\n[keys]\ncopy = \"Ctrl+Shift+Y\" # as before\n".parse().unwrap();
                put(&mut doc, knob.key, Some(written.clone()));
                let (c, warnings) = config::Config::parse(&doc.to_string());
                assert!(warnings.is_empty(), "{} = {value}: {warnings:?}", knob.key);
                assert_eq!(knob.value(&c), Some(value.clone()), "{}", knob.key);
                put(&mut doc, knob.key, None);
                let text = doc.to_string();
                assert_eq!(knob.value(&config::Config::parse(&text).0), knob.value(&defaults), "{} taken out", knob.key);
                assert!(text.starts_with("# mine\n") && text.contains("copy = \"Ctrl+Shift+Y\" # as before"), "{text}");
                // The page writes it as it is, but a colour, which goes into the theme.
                if !theme_color(knob.key) {
                    let (mut s, path) = page("");
                    assert!(s.set(knob.key, Some(written)).is_some(), "{} = {value}: {:?}", knob.key, s.line_error);
                    let (c, warnings) = config::Config::parse(&std::fs::read_to_string(&path).unwrap());
                    assert!(warnings.is_empty(), "{} = {value}: {warnings:?}", knob.key);
                    assert_eq!(knob.value(&c), Some(value), "{}", knob.key);
                }
            }
        }
    }

    #[test]
    fn a_change_goes_onto_what_the_file_has_now() {
        let (mut s, path) = page("size = 14\n");
        std::fs::write(&path, "# by hand\nsize = 20\nwrap = false\n").unwrap();
        choose(&mut s, "window.topbar");
        assert_eq!(key(&mut s, Keysym::Return, Some("\r"), Modifiers::default()), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# by hand\nsize = 20\nwrap = false\n") && text.contains("topbar = false"), "{text}");
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written));
        assert!(std::fs::read_to_string(&path).unwrap().contains("size = 21"), "a step from what the file had");
    }

    #[test]
    fn steps_and_switches_write_the_file_keeping_its_comments() {
        let (mut s, path) = page("# mine\nsize = 14 # the text\n");
        choose(&mut s, "size");
        assert_eq!(key(&mut s, Keysym::Right, None, Modifiers::default()), Some(Done::Written));
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("# mine\n") && text.contains("size = 15"), "{text}");
        choose(&mut s, "wrap");
        key(&mut s, Keysym::Return, Some("\r"), Modifiers::default());
        assert!(std::fs::read_to_string(&path).unwrap().contains("wrap = false"));
        choose(&mut s, "window.decorations");
        key(&mut s, Keysym::Right, None, Modifiers::default());
        assert!(std::fs::read_to_string(&path).unwrap().contains("[window]\ndecorations = \"client\""), "{}", std::fs::read_to_string(&path).unwrap());
        assert_eq!(key(&mut s, Keysym::Delete, None, Modifiers::default()), Some(Done::Written));
        assert!(!std::fs::read_to_string(&path).unwrap().contains("decorations"), "back to the default");
    }
}
