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
    assert!(alone(&["help", "skill"]).unwrap().contains("skill install DIR"));
    assert!(alone(&["skill", "install"]).unwrap_err().starts_with("usage: subline-terminal skill ..."));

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
