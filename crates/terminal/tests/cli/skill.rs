//! `skill`: the skill printed and installed.

use subline_terminal_testkit::output;

use crate::helpers::terminal;

/// `subline-terminal ARGS` with no daemon to talk to: its output, or its error when it failed.
fn alone(args: &[&str]) -> Result<String, String> {
    let out = output(terminal().args(args));
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
    if out.status.success() { Ok(text(out.stdout)) } else { Err(text(out.stderr)) }
}

#[test]
fn the_skill_is_printed_and_installed_into_a_folder_of_skills() {
    let skill = include_str!("../../../../skills/subline-terminal/SKILL.md");
    assert_eq!(alone(&["skill"]).as_deref(), Ok(skill));
    assert_eq!(alone(&["skill", "members"]).as_deref(), Ok(include_str!("../../../../skills/subline-terminal/members.md")));
    assert_eq!(alone(&["skill", "tools"]).as_deref(), Ok(include_str!("../../../../skills/subline-terminal/tools.md")));
    assert!(alone(&["help", "skill"]).unwrap().contains("skill install [DIR]"));
    assert!(alone(&["skill", "instal"]).unwrap_err().starts_with("usage: subline-terminal skill ..."));

    let dir = subline_terminal_testkit::Scratch::new("cli-skill");
    let skills = dir.join("agent").join("skills");
    let file = skills.join("subline-terminal").join("SKILL.md");
    let install = || alone(&["skill", "install", skills.to_str().unwrap()]);
    assert_eq!(install(), Ok(format!("{}\n", file.display())), "the folders are made");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), skill);

    std::fs::write(&file, "---\nname: subline-terminal\ndescription: an earlier one\n---\n").unwrap();
    assert_eq!(install(), Ok(format!("{}\n", file.display())), "its own earlier copy is replaced");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), skill);

    let other = "---\nname: something-else\ndescription: not this skill\n---\n";
    std::fs::write(&file, other).unwrap();
    assert!(install().unwrap_err().contains("is not this skill"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), other, "another skill is left as it is");

    std::fs::remove_file(&file).unwrap();
    assert!(install().is_ok(), "an empty folder of its name is its own");
    std::fs::remove_file(&file).unwrap();
    std::fs::write(file.with_file_name("notes.txt"), "kept").unwrap();
    assert!(install().unwrap_err().contains("holds something that is not this skill"));
    assert!(!file.exists());

    std::fs::remove_dir_all(skills.join("subline-terminal")).unwrap();
    std::fs::write(skills.join("subline-terminal"), "a file").unwrap();
    assert!(install().is_err(), "a file of its name is not written over");
    assert_eq!(std::fs::read_to_string(skills.join("subline-terminal")).unwrap(), "a file");
}

#[test]
fn the_skill_is_installed_for_the_agents_found_and_updated_where_it_is() {
    let skill = include_str!("../../../../skills/subline-terminal/SKILL.md");
    let home = subline_terminal_testkit::Scratch::new("cli-skill-agents");
    let called = |args: &[&str], claude: Option<&str>| {
        let mut command = terminal();
        command.args(args).env("HOME", &*home).env("PATH", home.join("bin")).env_remove("CLAUDE_CONFIG_DIR");
        if let Some(folder) = claude {
            command.env("CLAUDE_CONFIG_DIR", home.join(folder));
        }
        let out = output(&mut command);
        let text = |b: Vec<u8>| String::from_utf8_lossy(&b).into_owned();
        (out.status.success(), text(out.stdout), text(out.stderr))
    };
    let copy = |skills: &str| home.join(skills).join("subline-terminal").join("SKILL.md");
    let read = |skills: &str| std::fs::read_to_string(copy(skills)).ok();

    let (done, _, why) = called(&["skill", "install"], None);
    assert!(!done && why.contains("no agent found"), "{why}");
    let (done, updated, why) = called(&["skill", "update"], None);
    assert!(done && updated.is_empty() && why.contains("no agent has the skill"), "nothing to update is no failure: {why}");

    // One by its settings, two by their programs, which read the same folder.
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::create_dir_all(home.join("bin")).unwrap();
    for program in ["codex", "gemini"] {
        std::fs::write(home.join("bin").join(format!("{program}{}", std::env::consts::EXE_SUFFIX)), "").unwrap();
    }
    let (done, wrote, why) = called(&["skill", "install"], None);
    assert!(done && wrote.lines().count() == 2, "{wrote}{why}");
    assert_eq!((read(".claude/skills").as_deref(), read(".agents/skills").as_deref()), (Some(skill), Some(skill)));
    assert_eq!(called(&["skill", "update"], None), (true, String::new(), String::new()), "they are this version's");

    let earlier = "---\nname: subline-terminal\n---\n";
    std::fs::write(copy(".agents/skills"), earlier).unwrap();
    std::fs::write(copy(".claude/skills"), "---\nname: another\n---\n").unwrap();
    std::fs::create_dir_all(copy(".gemini/skills").parent().unwrap()).unwrap();
    std::fs::write(copy(".gemini/skills"), earlier).unwrap();
    let (done, wrote, _) = called(&["skill", "update"], None);
    assert!(done && wrote.lines().count() == 2, "{wrote}");
    assert_eq!((read(".agents/skills").as_deref(), read(".gemini/skills").as_deref()), (Some(skill), Some(skill)));
    assert_eq!(read(".claude/skills").as_deref(), Some("---\nname: another\n---\n"), "not a copy of it");

    // One that cannot be written does not keep the others from it.
    std::fs::write(copy(".agents/skills"), earlier).unwrap();
    let (done, _, why) = called(&["skill", "install"], None);
    assert!(!done && why.contains("is not this skill"), "{why}");
    assert_eq!(read(".agents/skills").as_deref(), Some(skill));

    std::fs::create_dir_all(home.join("moved")).unwrap();
    let (_, wrote, _) = called(&["skill", "install"], Some("moved"));
    assert!(wrote.contains("moved"), "{wrote}");
    assert_eq!(read("moved/skills").as_deref(), Some(skill), "where Claude Code's settings are said to be");
}
