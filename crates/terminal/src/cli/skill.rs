//! The skill that teaches an agent these commands, in the Agent Skills format (a folder named
//! as the skill with a `SKILL.md` in it): `skill` prints it, `skill members` its part on leading
//! other agents, and `skill install DIR` writes it
//! into a folder an agent reads its skills from.

use std::path::Path;

use super::Result;

/// The skill's file, as the repository has it.
pub const SKILL: &str = include_str!("../../../../skills/subline-terminal/SKILL.md");

/// What the skill leaves to be read when it is needed: running other agents as members.
pub const MEMBERS: &str = include_str!("../../../../skills/subline-terminal/members.md");

/// The skill's name, which the format has as the name of its folder too.
const NAME: &str = "subline-terminal";

const FILE: &str = "SKILL.md";

/// The value of `key` in the frontmatter `text` begins with, when it is on the key's line.
fn frontmatter<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let mut lines = text.lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    lines.take_while(|line| line.trim_end() != "---").find_map(|line| line.strip_prefix(key)?.strip_prefix(':')).map(str::trim)
}

/// Writes the skill as `DIR/subline-terminal/SKILL.md` and prints that path. A copy of this
/// skill that is there is replaced; a folder of that name that holds anything else is left as
/// it is, which is an error.
pub fn install(dir: &Path) -> Result<()> {
    let folder = dir.join(NAME);
    let file = folder.join(FILE);
    match std::fs::read_to_string(&file) {
        Ok(old) if frontmatter(&old, "name") == Some(NAME) => {}
        Ok(_) => return Err(format!("{} is not this skill: left as it is", file.display()).into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if std::fs::read_dir(&folder).is_ok_and(|mut entries| entries.next().is_some()) {
                return Err(format!("{} holds something that is not this skill: left as it is", folder.display()).into());
            }
        }
        Err(e) => return Err(format!("{}: {e}", file.display()).into()),
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    std::fs::write(&file, SKILL).map_err(|e| format!("{}: {e}", file.display()))?;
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
    fn frontmatter_is_read_only_at_the_start() {
        assert_eq!(frontmatter("---\nname: a\ndescription: b c\n---\nname: d\n", "name"), Some("a"));
        assert_eq!(frontmatter("---\nname: a\ndescription: b c\n---\n", "description"), Some("b c"));
        assert_eq!(frontmatter("---\nname: a\n---\nlicense: x\n", "license"), None);
        assert_eq!(frontmatter("# Notes\nname: a\n", "name"), None);
        assert_eq!(frontmatter("", "name"), None);
    }
}
