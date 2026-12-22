//! The skill that teaches an agent these commands, in the Agent Skills format (a folder named
//! as the skill with a `SKILL.md` in it): `skill` prints it, `skill members` its part on leading
//! other agents and `skill tools` its part on other programs, `skill install` writes it into the
//! folders the agents found read their skills from, or into one given, `skill check` shows how
//! the copies there differ from it, and `skill update` writes it over those.

use std::path::{Path, PathBuf};

use subline_terminal_proto::program::which;

use super::Result;
use super::change::Change;

/// The skill's file, as the repository has it.
pub const SKILL: &str = include_str!("../../../../skills/subline-terminal/SKILL.md");

/// What the skill leaves to be read when it is needed: running other agents as members.
pub const MEMBERS: &str = include_str!("../../../../skills/subline-terminal/members.md");

/// What else it leaves to be read: programs of others that go well with sessions.
pub const TOOLS: &str = include_str!("../../../../skills/subline-terminal/tools.md");

/// The skill's name, which the format has as the name of its folder too.
const NAME: &str = "subline-terminal";

const FILE: &str = "SKILL.md";

/// The text as it was installed, beside it. A copy that is another text has been edited.
const INSTALLED: &str = ".installed";

/// The value of `key` in the frontmatter `text` begins with, when it is on the key's line.
fn frontmatter<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    lines.take_while(|line| line.trim_end() != "---").find_map(|line| line.strip_prefix(key)?.strip_prefix(':')).map(str::trim)
}

/// Agents that read skills: the program, the folder under the home that it keeps its settings
/// in, and the one it reads skills from. `.agents/skills` is the one agents share; an agent that
/// does not read it has its own.
const AGENTS: &[(&str, &str, &str)] = &[
    ("claude", CLAUDE, ".claude/skills"),
    ("codex", ".codex", SHARED),
    ("freehand", ".freehand", ".freehand/skills"),
    ("gemini", ".gemini", SHARED),
    ("copilot", ".copilot", SHARED),
    ("opencode", ".config/opencode", SHARED),
];

const CLAUDE: &str = ".claude";
const SHARED: &str = ".agents/skills";

/// Folders under the home a copy may be in besides.
const ELSEWHERE: &[&str] = &[".gemini/skills", ".copilot/skills", ".config/opencode/skills"];

/// `folder`, as [`AGENTS`] has it, where it is for this user.
fn at_home(folder: &str) -> Result<PathBuf> {
    if let Some(rest) = folder.strip_prefix(CLAUDE)
        && let Some(moved) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty())
    {
        return Ok(PathBuf::from(moved).join(rest.trim_start_matches('/')));
    }
    let home = std::env::var_os("HOME").or_else(|| if cfg!(windows) { std::env::var_os("USERPROFILE") } else { None });
    Ok(PathBuf::from(home.ok_or("no home folder ($HOME)")?).join(folder))
}

/// Does `each` to every folder, whatever became of the others; what went wrong is told, and
/// the last of it is the result.
fn every(folders: Vec<PathBuf>, each: impl Fn(&Path) -> Result<()>) -> Result<()> {
    let mut result = Ok(());
    for folder in folders {
        if let Err(err) = each(&folder)
            && let Err(before) = std::mem::replace(&mut result, Err(err))
        {
            eprintln!("subline-terminal: {before}");
        }
    }
    result
}

/// Installs the skill for the agents found: by their program on PATH, or their settings.
pub fn install_for_agents() -> Result<()> {
    let path = std::env::var_os("PATH");
    let mut folders = Vec::new();
    for (program, settings, skills) in AGENTS {
        let found = which(Path::new(program), path.as_deref()).is_some() || at_home(settings)?.is_dir();
        let skills = at_home(skills)?;
        if found && !folders.contains(&skills) {
            folders.push(skills);
        }
    }
    if folders.is_empty() {
        return Err("no agent found: skill install DIR writes the skill into the folder an agent reads skills from".into());
    }
    every(folders, install)
}

/// The copies of the skill in the folders agents read: the folder of skills and the text.
fn copies() -> Result<Vec<(PathBuf, String)>> {
    let mut copies: Vec<(PathBuf, String)> = Vec::new();
    for skills in AGENTS.iter().map(|(_, _, skills)| skills).chain(ELSEWHERE) {
        let folder = at_home(skills)?;
        let text = std::fs::read_to_string(folder.join(NAME).join(FILE)).unwrap_or_default();
        if frontmatter(&text, "name") == Some(NAME) && !copies.iter().any(|(f, _)| *f == folder) {
            copies.push((folder, text));
        }
    }
    if copies.is_empty() {
        eprintln!("no agent has the skill: `subline-terminal skill install` gives it to those found");
    }
    Ok(copies)
}

/// `skill check`: a line for each copy, and what `skill update` would change in one that
/// differs. 1 when one does. Nothing is written.
pub fn check() -> Result<i32> {
    let mut differs = false;
    for (folder, text) in copies()? {
        let file = folder.join(NAME).join(FILE);
        if text == SKILL {
            println!("{}: as in this version", file.display());
        } else {
            differs = true;
            match link(&folder) {
                Some(link) => {
                    let to = std::fs::canonicalize(&link).unwrap_or(link);
                    println!("{}: differs from this version's, and is a link to {}", file.display(), to.display());
                }
                None => println!("{}: differs from this version's (subline-terminal skill update replaces it)", file.display()),
            }
            print!("{}", super::change::diff(&text, SKILL));
        }
    }
    Ok(i32::from(differs))
}

/// The link the copy in the folder of skills `dir` is behind: the file, its folder or `dir`. What
/// a link leads to is kept by another tool or belongs to a checkout.
fn link(dir: &Path) -> Option<PathBuf> {
    let folder = dir.join(NAME);
    [folder.join(FILE), folder.join(INSTALLED), folder, dir.to_owned()].into_iter().find(|p| p.is_symlink())
}

/// Writes the skill over the copies of it in the folders agents read, those that differ from it.
/// One behind a link is named and left.
pub fn update() -> Result<()> {
    let mut old = Vec::new();
    for (folder, _) in copies()?.into_iter().filter(|(_, text)| text != SKILL) {
        match link(&folder) {
            Some(link) => {
                let to = std::fs::canonicalize(&link).unwrap_or_default();
                eprintln!("{} is a link to {}: left as it is", link.display(), to.display());
            }
            None => old.push(folder),
        }
    }
    every(old, install)
}

/// Writes the skill as `DIR/subline-terminal/SKILL.md` and prints that path. A copy of this
/// skill that is there is replaced, and kept beside it when the user edited it; one that is a
/// link stays, which is an error unless it leads to this very text; a folder of that name that holds anything else is left as
/// it is, which is an error.
pub fn install(dir: &Path) -> Result<()> {
    let folder = dir.join(NAME);
    let file = folder.join(FILE);
    let ours = |name: &std::ffi::OsStr| name == INSTALLED || name.to_string_lossy().starts_with(FILE);
    let old = match std::fs::read_to_string(&file) {
        Ok(old) if frontmatter(&old, "name") == Some(NAME) => Some(old),
        Ok(_) => return Err(format!("{} is not this skill: left as it is", file.display()).into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::read_dir(&folder).is_ok_and(|mut entries| entries.any(|e| e.is_ok_and(|e| !ours(&e.file_name())))) {
                return Err(format!("{} holds something that is not this skill: left as it is", folder.display()).into());
            }
            None
        }
        Err(e) => return Err(format!("{}: {e}", file.display()).into()),
    };
    if let Some(link) = link(dir).filter(|link| link != dir) {
        if old.as_deref() == Some(SKILL) {
            println!("{}", file.display());
            return Ok(());
        }
        return Err(format!("{} is a link: left as it is", link.display()).into());
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let installed = folder.join(INSTALLED);
    match old {
        None => std::fs::write(&file, SKILL).map_err(|e| format!("{}: {e}", file.display()))?,
        Some(old) if old == SKILL => {}
        Some(old) => {
            let edited = std::fs::read_to_string(&installed).ok().as_deref() != Some(old.as_str());
            let change = Change { path: file.clone(), old: Some(old), new: Some(SKILL.to_owned()), copy: edited };
            if let Some(copy) = change.make()? {
                eprintln!("{} as it was is kept in {}", file.display(), copy.display());
            }
        }
    }
    // After the file: when only one of the two was written, the next update keeps a copy.
    std::fs::write(&installed, SKILL).map_err(|e| format!("{}: {e}", installed.display()))?;
    println!("{}", file.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys of the frontmatter `text` begins with.
    fn keys(text: &str) -> Vec<&str> {
        let lines = text.lines().skip(1).take_while(|line| line.trim_end() != "---");
        lines.filter(|line| !line.starts_with([' ', '#'])).filter_map(|line| line.split(':').next()).collect()
    }

    #[test]
    fn the_skill_keeps_the_rules_of_its_format() {
        assert!(SKILL.starts_with("---\n"), "the frontmatter comes first");
        assert!(SKILL.lines().skip(1).any(|line| line == "---"), "and ends");
        for key in keys(SKILL) {
            assert!(["name", "description", "license", "compatibility", "metadata", "allowed-tools"].contains(&key), "{key} is no field of the format");
        }

        let name = frontmatter(SKILL, "name").expect("a name");
        assert_eq!(name, NAME);
        assert!((1..=64).contains(&name.len()), "{name}");
        assert!(name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{name}");
        assert!(!name.starts_with('-') && !name.ends_with('-') && !name.contains("--"), "{name}");
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills").join(name);
        assert_eq!(std::fs::read_to_string(folder.join(FILE)).ok().as_deref(), Some(SKILL), "the folder has the skill's name");

        let description = frontmatter(SKILL, "description").expect("a description");
        assert!((1..=1024).contains(&description.chars().count()), "{} characters", description.chars().count());
        // A plain YAML value: no quotes round it, and nothing in it that would end or change it.
        assert!(!description.starts_with(['"', '\'', '|', '>', '[', '{', '&', '*', '!', '%', '@', '`']), "{description}");
        assert!(!description.contains(": ") && !description.contains(" #"), "{description}");
        let compatibility = frontmatter(SKILL, "compatibility").expect("what it needs");
        assert!((1..=500).contains(&compatibility.chars().count()));
        assert!(!compatibility.contains(": ") && !compatibility.contains(" #"), "{compatibility}");

        assert!(SKILL.lines().count() < 500, "the format asks for a short file");
    }

    #[test]
    fn the_skill_names_the_short_form_before_an_agent_loads_it() {
        let description = frontmatter(SKILL, "description").unwrap();
        assert!(description.contains("subline-terminal (slt)"));
    }

    #[test]
    fn frontmatter_is_read_only_at_the_start() {
        assert_eq!(frontmatter("---\nname: a\ndescription: b c\n---\nname: d\n", "name"), Some("a"));
        assert_eq!(frontmatter("---\nname: a\ndescription: b c\n---\n", "description"), Some("b c"));
        assert_eq!(frontmatter("---\nname: a\n---\nlicense: x\n", "license"), None);
        assert_eq!(frontmatter("# Notes\nname: a\n", "name"), None);
        assert_eq!(frontmatter("", "name"), None);
    }
}
