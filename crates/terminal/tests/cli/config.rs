//! `config`: the settings read, checked and described from the command line.

use std::path::Path;

use subline_terminal_testkit::{Scratch, output};

use crate::helpers::{alone, said, terminal, text};

/// The settings' folder `dir` with `settings` in its file.
fn configure(dir: &Path, settings: &str) {
    let folder = dir.join("subline-terminal");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("config.toml"), settings).unwrap();
}

#[test]
fn config_get_prints_a_setting_as_the_file_has_it_and_its_default_without_one() {
    let dir = Scratch::new("cli-config-get");
    let get = |key: &str| said(terminal().args(["config", "get", key]).env("XDG_CONFIG_HOME", &*dir));
    assert_eq!(get("agents.answers").unwrap(), "agent\n");
    configure(&dir, "[agents]\nanswers = \"user\"\n");
    assert_eq!(get("agents.answers").unwrap(), "user\n");
    assert!(get("agents.nothing").unwrap_err().contains("no such setting"));
}

#[test]
fn config_check_names_what_is_wrong_in_the_file_and_fails_until_nothing_is() {
    let dir = Scratch::new("cli-config-check");
    let check = || output(terminal().args(["config", "check"]).env("XDG_CONFIG_HOME", &*dir));
    configure(&dir, "size = 200\nfnt = 1\n");
    let wrong = check();
    let said = text(&wrong.stdout) + &text(&wrong.stderr);
    assert!(!wrong.status.success() && said.contains("size: 200 is outside") && said.contains("fnt: no such setting"), "{said}");
    configure(&dir, "size = 16\n[keys]\ncopy = \"Ctrl+Shift+C\"\n");
    let right = check();
    assert!(right.status.success(), "{right:?}");
}

#[test]
fn config_schema_describes_the_settings_and_the_keys() {
    let schema = alone(&["config", "schema"]).unwrap();
    assert!(schema.contains("`window.decorations`") && schema.contains("`keys.select-all`"));
}

#[test]
fn config_colors_are_those_of_each_mode() {
    let dir = Scratch::new("cli-config-colors");
    configure(&dir, "[colors]\ntheme = \"nord\"\ntheme_light = \"one-light\"\n");
    let printed = said(terminal().args(["config", "colors"]).env("XDG_CONFIG_HOME", &*dir)).unwrap();
    let colors: serde_json::Value = serde_json::from_str(&printed).unwrap();
    assert_eq!(colors["dark"]["background"], "#2e3440");
    assert_eq!(colors["light"]["background"], "#fafafa");
    assert_eq!(colors["dark"]["palette"].as_array().unwrap().len(), 256);
}
