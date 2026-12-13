//! The two recovery guides must stay complete and run the same commands.

use std::{fs, path::Path};

const SYSTEMS: [&str; 2] = ["Windows", "Linux"];
/// The leading newline keeps `rage -d` from also counting as `age -d`.
const REQUIRED_COMMANDS: [&str; 5] = [
    "\nage -d ",
    "\nrage -d ",
    "\nunzip ",
    "\nsqlite3 ",
    ".recover",
];

#[derive(Debug, Default, PartialEq)]
struct Section {
    title: String,
    steps: usize,
    blocks: Vec<String>,
}

/// The level-two sections of a guide, with their fenced command blocks.
fn sections(guide: &str) -> Vec<Section> {
    let mut found = vec![Section::default()];
    let mut block: Option<String> = None;
    for line in guide.lines() {
        let section = found.last_mut().expect("never empty");
        if line.starts_with("```") {
            match block.take() {
                Some(commands) => section.blocks.push(commands),
                None => block = Some(String::new()),
            }
        } else if let Some(commands) = block.as_mut() {
            commands.push_str(line);
            commands.push('\n');
        } else if let Some(title) = line.strip_prefix("## ") {
            found.push(Section {
                title: title.to_owned(),
                ..Section::default()
            });
        } else if line.starts_with("### ") {
            section.steps += 1;
        }
    }
    found
}

fn defects(italian: &str, english: &str) -> Vec<String> {
    let mut found = Vec::new();
    let guides = [("it", sections(italian)), ("en", sections(english))];
    for (name, guide) in &guides {
        for system in SYSTEMS {
            let Some(section) = guide.iter().find(|section| section.title == system) else {
                found.push(format!("{name}: no {system} section"));
                continue;
            };
            let commands = format!("\n{}", section.blocks.concat());
            for required in REQUIRED_COMMANDS {
                if !commands.contains(required) {
                    found.push(format!("{name}: {system}: no {required:?} command"));
                }
            }
        }
    }
    let shape = |guide: &[Section]| {
        guide
            .iter()
            .map(|section| (section.steps, section.blocks.clone()))
            .collect::<Vec<_>>()
    };
    if shape(&guides[0].1) != shape(&guides[1].1) {
        found.push("the two guides differ in steps or commands".to_owned());
    }
    found
}

fn guide(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/recovery")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn both_guides_cover_both_systems_with_identical_commands() {
    let found = defects(&guide("recovery.it.md"), &guide("recovery.en.md"));
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn a_missing_section_or_a_divergent_command_fails() {
    let commands = "```sh\nage -d x\nrage -d x\nunzip x\nsqlite3 x .recover\n```\n";
    let whole = format!("## Windows\n{commands}## Linux\n{commands}");
    assert_eq!(defects(&whole, &whole), Vec::<String>::new());

    let no_linux = format!("## Windows\n{commands}");
    assert!(defects(&no_linux, &no_linux).contains(&"en: no Linux section".to_owned()));

    let divergent = whole.replacen("unzip x", "unzip y", 1);
    assert_eq!(
        defects(&whole, &divergent),
        ["the two guides differ in steps or commands"]
    );
}
