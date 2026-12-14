//! A link or a file in the desktop's app for it, in a new window of that app when it is a
//! browser or an editor known to take `--new-window`; any other app gets it through `xdg-open`.
//! A single-instance app given the target alone opens it in a window it already has, which may
//! be on another screen.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use subline_terminal_core::window::spawn_detached;
use subline_terminal_proto as proto;

/// The desktop files' names (without `.desktop`) and the programs that take `--new-window`.
#[rustfmt::skip]
const NEW_WINDOW: &[&str] = &[
    "google-chrome", "google-chrome-stable", "google-chrome-beta", "google-chrome-unstable", "com.google.Chrome",
    "chromium", "chromium-browser", "org.chromium.Chromium",
    "brave-browser", "com.brave.Browser",
    "microsoft-edge", "microsoft-edge-stable", "com.microsoft.Edge",
    "vivaldi", "vivaldi-stable", "com.vivaldi.Vivaldi",
    "firefox", "firefox-esr", "org.mozilla.firefox",
    "librewolf", "io.gitlab.librewolf-community",
    "code", "code-oss", "codium", "com.visualstudio.code", "com.vscodium.codium", "cursor",
    "sublime_text", "subl", "com.sublimetext.three",
    "gnome-text-editor", "org.gnome.TextEditor",
];

/// Opens `target` (a link, or a file's full path) apart from the window: asking `xdg-mime` for
/// the app takes a moment.
pub fn open(target: String) {
    std::thread::spawn(move || {
        let new = desktop_app(&target).and_then(|(id, exec)| new_window(&id, &exec, &target));
        let started = new.as_deref().and_then(<[String]>::split_first).is_some_and(|(program, args)| spawn_detached(Command::new(program).args(args)).is_ok());
        if !started {
            drop(spawn_detached(Command::new("xdg-open").arg(&target)));
        }
    });
}

/// The desktop file's name the desktop opens `target` with, and its `Exec` line.
fn desktop_app(target: &str) -> Option<(String, String)> {
    let mime = if Path::new(target).is_absolute() { xdg_mime(&["query", "filetype", target])? } else { format!("x-scheme-handler/{}", scheme(target)?) };
    let id = xdg_mime(&["query", "default", &mime])?;
    let file = data_dirs().into_iter().flat_map(|d| desktop_files(&d, &id)).find(|p| p.is_file())?;
    Some((id, exec(&std::fs::read_to_string(file).ok()?)?))
}

fn xdg_mime(args: &[&str]) -> Option<String> {
    let out = Command::new("xdg-mime").args(args).stderr(std::process::Stdio::null()).output().ok()?;
    let said = String::from_utf8(out.stdout).ok()?.trim().to_owned();
    (out.status.success() && !said.is_empty()).then_some(said)
}

fn scheme(link: &str) -> Option<String> {
    let (scheme, _) = link.split_once(':')?;
    let ok = scheme.starts_with(|c: char| c.is_ascii_alphabetic()) && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c));
    ok.then(|| scheme.to_ascii_lowercase())
}

/// `$XDG_DATA_HOME` and `$XDG_DATA_DIRS`, in the order they are looked in.
fn data_dirs() -> Vec<PathBuf> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let home = set("XDG_DATA_HOME").map(PathBuf::from).or_else(|| set("HOME").map(|h| PathBuf::from(h).join(".local/share")));
    let rest = set("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    home.into_iter().chain(std::env::split_paths(&rest)).collect()
}

/// Where desktop file `id` may be under `dir`: a `-` in its name may stand for a folder.
fn desktop_files(dir: &Path, id: &str) -> Vec<PathBuf> {
    let apps = dir.join("applications");
    let mut files = vec![apps.join(id)];
    if let Some((folder, rest)) = id.split_once('-') {
        files.push(apps.join(folder).join(rest));
    }
    files
}

/// The `Exec` line of a desktop file's `[Desktop Entry]`.
fn exec(desktop: &str) -> Option<String> {
    let mut entry = false;
    for line in desktop.lines().map(str::trim) {
        if line.starts_with('[') {
            entry = line == "[Desktop Entry]";
        } else if let Some(value) = line.strip_prefix("Exec").map(str::trim_start).and_then(|l| l.strip_prefix('='))
            && entry
        {
            return Some(value.trim().to_owned());
        }
    }
    None
}

/// The command that opens `target` in a new window of the app desktop file `id` runs with
/// `exec`; none when that app is not known to take `--new-window`.
fn new_window(id: &str, exec: &str, target: &str) -> Option<Vec<String>> {
    let words = proto::program::words(exec);
    let program = words.iter().find(|w| !w.contains('=') && *w != "env")?;
    let named = |name: &str| NEW_WINDOW.contains(&name);
    let program_name = Path::new(program).file_name()?.to_str()?;
    if !named(id.strip_suffix(".desktop").unwrap_or(id)) && !named(program_name) {
        return None;
    }
    let mut out = Vec::with_capacity(words.len() + 2);
    let mut placed = false;
    for word in words {
        match word.as_str() {
            "%u" | "%U" | "%f" | "%F" if !placed => {
                out.extend(["--new-window".to_owned(), target.to_owned()]);
                placed = true;
            }
            w if w.len() == 2 && w.starts_with('%') && w != "%%" => {}
            w if w.starts_with("@@") => {}
            _ => out.push(word.replace("%%", "%")),
        }
    }
    if !placed {
        out.extend(["--new-window".to_owned(), target.to_owned()]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_known_browser_or_editor_gets_a_new_window_in_place_of_the_field_code() {
        assert_eq!(
            new_window("google-chrome.desktop", "/usr/bin/google-chrome-stable %U", "https://x.org").unwrap(),
            ["/usr/bin/google-chrome-stable", "--new-window", "https://x.org"]
        );
        assert_eq!(
            new_window("code.desktop", "/usr/share/code/code --unity-launch %F", "/a b.rs").unwrap(),
            ["/usr/share/code/code", "--unity-launch", "--new-window", "/a b.rs"]
        );
        assert_eq!(
            new_window("firefox.desktop", "firefox --name firefox", "https://x.org").unwrap(),
            ["firefox", "--name", "firefox", "--new-window", "https://x.org"],
            "no field code: last"
        );
        assert_eq!(
            new_window("my-chrome.desktop", "/nix/store/abc-chrome/bin/google-chrome-stable %U", "https://x.org").unwrap()[1],
            "--new-window",
            "known by its program"
        );
    }

    #[test]
    fn a_flatpak_app_is_known_by_its_desktop_file_and_its_markers_are_dropped() {
        let exec = "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=firefox --file-forwarding org.mozilla.firefox @@u %u @@";
        assert_eq!(
            new_window("org.mozilla.firefox.desktop", exec, "https://x.org").unwrap(),
            [
                "/usr/bin/flatpak",
                "run",
                "--branch=stable",
                "--arch=x86_64",
                "--command=firefox",
                "--file-forwarding",
                "org.mozilla.firefox",
                "--new-window",
                "https://x.org"
            ]
        );
    }

    #[test]
    fn other_field_codes_go_and_an_app_not_known_is_left_to_xdg_open() {
        assert_eq!(new_window("code.desktop", "env A=1 code --icon %i %c %k %F", "/a").unwrap(), ["env", "A=1", "code", "--icon", "--new-window", "/a"]);
        assert_eq!(new_window("org.gnome.Nautilus.desktop", "nautilus --new-window %U", "/a"), None);
        assert_eq!(new_window("gimp.desktop", "gimp-2.10 %U", "/a.png"), None);
    }

    #[test]
    fn the_exec_line_is_the_desktop_entrys() {
        let file = "[Desktop Entry]\nName=Chrome\nExec=chrome %U\n\n[Desktop Action new-window]\nExec=chrome --new-window\n";
        assert_eq!(exec(file).as_deref(), Some("chrome %U"));
        assert_eq!(exec("[Desktop Action x]\nExec=other\n[Desktop Entry]\nExec = this %f\n").as_deref(), Some("this %f"));
        assert_eq!(exec("[Desktop Entry]\nName=x\n"), None);
    }

    #[test]
    fn a_links_scheme_names_its_handler_and_a_folder_may_stand_for_a_dash() {
        assert_eq!(scheme("HTTPS://x.org").as_deref(), Some("https"));
        assert_eq!(scheme("mailto:me@x.org").as_deref(), Some("mailto"));
        assert_eq!(scheme("relative/path"), None);
        assert_eq!(
            desktop_files(Path::new("/d"), "kde-kate.desktop"),
            [PathBuf::from("/d/applications/kde-kate.desktop"), PathBuf::from("/d/applications/kde/kate.desktop")]
        );
    }
}
