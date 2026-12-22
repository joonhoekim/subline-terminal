//! `skill`: the skill printed and installed.

use std::path::{Path, PathBuf};

use subline_terminal_testkit::{Scratch, output};

use crate::helpers::{alone, terminal, text};

const SKILL: &str = include_str!("../../../../skills/subline-terminal/SKILL.md");

#[test]
fn skill_prints_the_skill_and_each_of_its_pages() {
    assert_eq!(alone(&["skill"]).as_deref(), Ok(SKILL));
    assert_eq!(alone(&["skill", "members"]).as_deref(), Ok(include_str!("../../../../skills/subline-terminal/members.md")));
    assert_eq!(alone(&["skill", "tools"]).as_deref(), Ok(include_str!("../../../../skills/subline-terminal/tools.md")));
}

#[test]
fn skill_tells_how_it_is_used_when_asked_and_at_a_word_it_does_not_take() {
    assert!(alone(&["help", "skill"]).unwrap().contains("skill install [DIR]"));
    assert!(alone(&["skill", "instal"]).unwrap_err().starts_with("usage: subline-terminal skill ..."));
}

/// The skill's file in the folder of skills `skills`.
fn file_in(skills: &Path) -> PathBuf {
    skills.join("subline-terminal").join("SKILL.md")
}

fn install_into(skills: &Path) -> Result<String, String> {
    alone(&["skill", "install", skills.to_str().unwrap()])
}

/// `text` as the skill's file in the folder of skills `skills`.
fn put(skills: &Path, text: &str) {
    let file = file_in(skills);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, text).unwrap();
}

#[test]
fn the_skill_is_installed_into_a_folder_of_skills_which_is_made() {
    let dir = Scratch::new("cli-skill");
    let skills = dir.join("agent").join("skills");
    assert_eq!(install_into(&skills), Ok(format!("{}\n", file_in(&skills).display())));
    assert_eq!(std::fs::read_to_string(file_in(&skills)).unwrap(), SKILL);
}

#[test]
fn an_install_replaces_an_earlier_copy_of_the_skill() {
    let dir = Scratch::new("cli-skill-earlier");
    put(&dir, "---\nname: subline-terminal\ndescription: an earlier one\n---\n");
    assert_eq!(install_into(&dir), Ok(format!("{}\n", file_in(&dir).display())));
    assert_eq!(std::fs::read_to_string(file_in(&dir)).unwrap(), SKILL);
}

#[test]
fn an_install_leaves_another_skill_of_its_name_as_it_is() {
    let dir = Scratch::new("cli-skill-other");
    let other = "---\nname: something-else\ndescription: not this skill\n---\n";
    put(&dir, other);
    assert!(install_into(&dir).unwrap_err().contains("is not this skill"));
    assert_eq!(std::fs::read_to_string(file_in(&dir)).unwrap(), other);
}

#[test]
fn an_install_takes_an_empty_folder_of_its_name_and_not_one_that_holds_something_else() {
    let dir = Scratch::new("cli-skill-folder");
    let own = dir.join("subline-terminal");
    std::fs::create_dir(&own).unwrap();
    assert!(install_into(&dir).is_ok(), "an empty folder of its name is its own");
    std::fs::remove_file(file_in(&dir)).unwrap();
    std::fs::write(own.join("notes.txt"), "kept").unwrap();
    assert!(install_into(&dir).unwrap_err().contains("holds something that is not this skill"));
    assert!(!file_in(&dir).exists());
}

#[test]
fn an_install_does_not_write_over_a_file_of_its_name() {
    let dir = Scratch::new("cli-skill-file");
    std::fs::write(dir.join("subline-terminal"), "a file").unwrap();
    assert!(install_into(&dir).is_err());
    assert_eq!(std::fs::read_to_string(dir.join("subline-terminal")).unwrap(), "a file");
}

/// A home with no agent in it and nothing on its PATH.
struct Home(Scratch);

impl Home {
    fn new(name: &str) -> Self {
        let home = Scratch::new(name);
        std::fs::create_dir_all(home.join("bin")).unwrap();
        Self(home)
    }

    /// As [`Home::new`], with Claude Code by its settings and two agents by their programs,
    /// which read the same folder.
    fn with_agents(name: &str) -> Self {
        let home = Self::new(name);
        std::fs::create_dir_all(home.0.join(".claude")).unwrap();
        for program in ["codex", "gemini"] {
            std::fs::write(home.0.join("bin").join(format!("{program}{}", std::env::consts::EXE_SUFFIX)), "").unwrap();
        }
        home
    }

    /// `skill WORD` here, Claude Code's settings in the folder `claude` when given: whether it
    /// succeeded, its output and its error.
    fn skill(&self, word: &str, claude: Option<&str>) -> (bool, String, String) {
        let mut command = terminal();
        command.args(["skill", word]).env("HOME", &*self.0).env("PATH", self.0.join("bin")).env_remove("CLAUDE_CONFIG_DIR");
        if let Some(folder) = claude {
            command.env("CLAUDE_CONFIG_DIR", self.0.join(folder));
        }
        let out = output(&mut command);
        (out.status.success(), text(&out.stdout), text(&out.stderr))
    }

    fn read(&self, skills: &str) -> Option<String> {
        std::fs::read_to_string(file_in(&self.0.join(skills))).ok()
    }
}

const EARLIER: &str = "---\nname: subline-terminal\n---\n";
const ANOTHER: &str = "---\nname: another\n---\n";

#[test]
fn with_no_agent_there_is_nowhere_to_install_the_skill_and_nothing_to_update() {
    let home = Home::new("cli-skill-none");
    let (done, _, why) = home.skill("install", None);
    assert!(!done && why.contains("no agent found"), "{why}");
    let (done, updated, why) = home.skill("update", None);
    assert!(done && updated.is_empty() && why.contains("no agent has the skill"), "nothing to update is no failure: {why}");
}

#[test]
fn the_skill_is_installed_for_the_agents_found() {
    let home = Home::with_agents("cli-skill-agents");
    let (done, wrote, why) = home.skill("install", None);
    assert!(done && wrote.lines().count() == 2, "{wrote}{why}");
    assert_eq!((home.read(".claude/skills").as_deref(), home.read(".agents/skills").as_deref()), (Some(SKILL), Some(SKILL)));
    assert_eq!(home.skill("update", None), (true, String::new(), String::new()), "they are this version's");
}

#[test]
fn freehand_reads_its_own_skill_folder_at_home() {
    let home = Home::new("cli-skill-freehand");
    std::fs::create_dir_all(home.0.join(".freehand")).unwrap();
    assert!(home.skill("install", None).0);
    assert_eq!(home.read(".freehand/skills").as_deref(), Some(SKILL));
    assert_eq!(home.read(".agents/skills"), None);
    put(&home.0.join(".freehand/skills"), EARLIER);
    assert!(home.skill("update", None).0);
    assert_eq!(home.read(".freehand/skills").as_deref(), Some(SKILL));
}

#[test]
fn an_update_replaces_the_earlier_copies_where_they_are_and_nothing_else() {
    let home = Home::with_agents("cli-skill-update");
    for (skills, text) in [(".agents/skills", EARLIER), (".gemini/skills", EARLIER), (".claude/skills", ANOTHER)] {
        put(&home.0.join(skills), text);
    }
    let (done, wrote, _) = home.skill("update", None);
    assert!(done && wrote.lines().count() == 2, "{wrote}");
    assert_eq!((home.read(".agents/skills").as_deref(), home.read(".gemini/skills").as_deref()), (Some(SKILL), Some(SKILL)));
    assert_eq!(home.read(".claude/skills").as_deref(), Some(ANOTHER), "not a copy of it");
}

/// The copies kept of an edited skill in the folder of skills `skills`, by name.
fn kept(skills: &Path) -> Vec<(String, String)> {
    let files = std::fs::read_dir(skills.join("subline-terminal")).unwrap().map(|e| e.unwrap());
    let mut kept: Vec<_> = files
        .map(|e| (e.file_name().into_string().unwrap(), std::fs::read_to_string(e.path()).unwrap()))
        .filter(|(name, _)| name.starts_with("SKILL.md."))
        .collect();
    kept.sort();
    kept
}

#[test]
fn an_update_keeps_what_the_user_edited_and_only_that() {
    let home = Home::with_agents("cli-skill-edited");
    let skills = home.0.join(".claude/skills");
    let first = format!("{SKILL}\nMine.\n");
    let second = format!("{SKILL}\nMine again.\n");
    assert!(home.skill("install", None).0);
    put(&skills, &first);
    let (done, _, told) = home.skill("update", None);
    assert!(done && told.contains("SKILL.md.before-subline-terminal"), "{told}");
    put(&skills, &second);
    let (_, _, told) = home.skill("update", None);
    assert!(told.contains("SKILL.md.before-subline-terminal-2"), "{told}");
    let names = ["SKILL.md.before-subline-terminal", "SKILL.md.before-subline-terminal-2"].map(str::to_owned);
    let copies: Vec<_> = names.into_iter().zip([first, second]).collect();
    assert_eq!(kept(&skills), copies);
    // One as an earlier version installed it is nobody's work.
    put(&skills, EARLIER);
    std::fs::write(skills.join("subline-terminal/.installed"), EARLIER).unwrap();
    let (done, wrote, told) = home.skill("update", None);
    assert!(done && wrote.lines().count() == 1 && told.is_empty(), "{told}");
    assert_eq!(home.read(".claude/skills").as_deref(), Some(SKILL));
    assert_eq!(kept(&skills), copies);
}

#[cfg(unix)]
#[test]
fn neither_an_update_nor_an_install_writes_through_a_link() {
    use std::os::unix::fs::symlink;
    let home = Home::with_agents("cli-skill-link");
    let kept = home.0.join("dotfiles");
    put(&kept, EARLIER);
    let skills = home.0.join(".claude/skills");
    let own = skills.join("subline-terminal");
    let links: [(&Path, PathBuf); 3] = [(&own, kept.join("subline-terminal")), (&file_in(&skills), file_in(&kept)), (&skills, kept.clone())];
    for (link, to) in links {
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(&to, link).unwrap();
        let (done, wrote, told) = home.skill("update", None);
        assert!(done && wrote.is_empty() && told.contains("is a link to"), "{wrote}{told}");
        if link != skills {
            assert!(install_into(&skills).unwrap_err().contains("is a link"));
        }
        assert_eq!(std::fs::read_to_string(file_in(&kept)).unwrap(), EARLIER);
        assert!(link.is_symlink());
        std::fs::remove_dir_all(home.0.join(".claude")).unwrap();
    }
}

#[test]
fn a_check_shows_what_an_update_would_change_and_writes_nothing() {
    let home = Home::with_agents("cli-skill-check");
    put(&home.0.join(".claude/skills"), SKILL);
    assert!(home.skill("check", None).0);
    let changed = SKILL.replacen("\n# ", "\nMy own line.\n# ", 1);
    put(&home.0.join(".agents/skills"), &changed);
    let (same, shown, _) = home.skill("check", None);
    assert!(!same && shown.contains("as in this version") && shown.contains("- My own line."), "{shown}");
    assert_eq!(home.read(".agents/skills"), Some(changed));
}

#[test]
fn an_agent_the_skill_cannot_be_installed_for_does_not_keep_the_others_from_it() {
    let home = Home::with_agents("cli-skill-one-not");
    put(&home.0.join(".agents/skills"), EARLIER);
    put(&home.0.join(".claude/skills"), ANOTHER);
    let (done, _, why) = home.skill("install", None);
    assert!(!done && why.contains("is not this skill"), "{why}");
    assert_eq!(home.read(".agents/skills").as_deref(), Some(SKILL));
}

#[test]
fn the_skill_is_installed_where_claude_codes_settings_are_said_to_be() {
    let home = Home::with_agents("cli-skill-moved");
    std::fs::create_dir_all(home.0.join("moved")).unwrap();
    let (_, wrote, _) = home.skill("install", Some("moved"));
    assert!(wrote.contains("moved"), "{wrote}");
    assert_eq!(home.read("moved/skills").as_deref(), Some(SKILL));
}
