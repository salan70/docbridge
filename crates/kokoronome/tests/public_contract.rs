//! The public contract, one item per line in `public_contract.txt`: commands,
//! options, diagnostic codes, and JSON fields. `xtask merge-class` sends a change that
//! removes a line from either file to the owner; a new line stays with the agent.

mod common;

use common::Project;
use kokoronome::output::DiagnosticCode;
use serde_json::Value;
use std::{collections::BTreeSet, fs, process::Command};

const CONTRACT: &str = include_str!("public_contract.txt");
const DOCUMENT: &str = include_str!("../../../docs/specs/contracts.md");
const GUIDE: &str = include_str!("../guides/commands.md");
const COMMANDS: [&str; 7] = [
    "validate", "links", "unlinked", "review", "init", "deinit", "docs",
];

/// The lines of the contract that start with `kind`, without it.
fn contract(kind: &str) -> BTreeSet<String> {
    CONTRACT
        .lines()
        .filter_map(|line| line.strip_prefix(kind)?.strip_prefix(' '))
        .map(str::to_owned)
        .collect()
}

fn git(project: &Project, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(&**project)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgSign=false", "-c", "core.hooksPath=none"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

/// A repository whose results use every JSON field. It has a linked section
/// with a parent, unlinked content of each kind, a broken link, and a staged
/// change to the linked code.
fn repository() -> Project {
    let project = Project::new();
    project.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]}}"#,
    );
    project.write("src/a.rs", "fn a() {}\n");
    project.write("src/unlinked.rs", "fn b() {}\n");
    project.write(
        "docs/a.md",
        "Preamble\n\n# Top\n\n<!-- @code src/a.rs -->\n\n## Linked\n\n## Unlinked\n\n### Child\n",
    );
    project.write("docs/broken.md", "<!-- @code src/none.rs -->\n\n# Broken\n");
    git(&project, &["init", "--quiet"]);
    git(&project, &["add", "--all"]);
    git(&project, &["commit", "--quiet", "--message", "base"]);
    project.write("src/a.rs", "fn changed() {}\n");
    git(&project, &["add", "--all"]);
    project
}

/// Adds a line for each field below `value`. A child node has the fields of its
/// parent, and a field that names a kind lists each value.
fn fields(value: &Value, path: &str, found: &mut BTreeSet<String>) {
    let kind = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(items) => {
            found.insert(format!("{path} array"));
            let nested = path.strip_suffix(".children");
            for item in items {
                fields(item, nested.unwrap_or(&format!("{path}[]")), found);
            }
            return;
        }
        Value::Object(members) => {
            for (name, member) in members {
                fields(member, &format!("{path}.{name}"), found);
            }
            return;
        }
    };
    found.insert(match value.as_str() {
        Some(name) if path.ends_with(".kind") => format!("{path} = {name}"),
        _ => format!("{path} {kind}"),
    });
}

#[test]
fn json_fields_match_the_contract() {
    let project = repository();
    let mut found = BTreeSet::new();
    for args in [
        &["validate"][..],
        &["validate", "--unknown"],
        &["links", "--include-content"],
        &["links", "docs/a.md#none"],
        &["unlinked"],
        &["unlinked", "docs/a.md#none"],
        &["review", "--staged", "--include-content"],
        &["review", "--base", "none"],
    ] {
        let (_, value) = project.json(&[args, &["--json"]].concat());
        fields(&value, args[0], &mut found);
    }
    assert_eq!(found, contract("json"));
    for field in found.iter().filter(|field| field.starts_with("links")) {
        let path = field.split(' ').next().unwrap();
        let name = path.trim_end_matches("[]").rsplit('.').next().unwrap();
        assert!(
            DOCUMENT.contains(&format!("{name}: ")) || DOCUMENT.contains(&format!("{name}?: ")),
            "docs/specs/contracts.md lacks {name}"
        );
    }
}

#[test]
fn diagnostic_codes_match_the_contract_and_its_document() {
    let codes: BTreeSet<_> = DiagnosticCode::ALL
        .iter()
        .map(|code| code.as_str().to_owned())
        .collect();
    assert_eq!(codes, contract("diagnostic"));
    let documented: BTreeSet<_> = DOCUMENT
        .split("\n## ")
        .find_map(|section| section.strip_prefix("Diagnostics"))
        .unwrap()
        .lines()
        .filter_map(|line| Some(line.strip_prefix("| `")?.split_once('`')?.0.to_owned()))
        .collect();
    assert_eq!(codes, documented, "docs/specs/contracts.md");
}

#[test]
fn options_match_the_contract_and_are_accepted() {
    let help = String::from_utf8(Project::new().run(&["--help"]).stdout).unwrap();
    let mut found = BTreeSet::new();
    for command in COMMANDS {
        found.insert(command.to_owned());
        for option in binary_options(command, &help) {
            found.insert(format!("{command} {option}"));
            let mut args = vec![command, &option];
            args.extend(match option.as_str() {
                "--root" => Some("."),
                "--base" => Some("HEAD"),
                _ => None,
            });
            if command == "review" && !["--staged", "--base"].contains(&option.as_str()) {
                args.push("--staged");
            }
            let output = repository().run(&args);
            assert_ne!(output.status.code(), Some(3), "{args:?}: {output:?}");
        }
    }
    for args in [
        "docs list",
        "docs show commands",
        "help",
        "help links",
        "--help",
        "--version",
    ] {
        found.insert(args.to_owned());
        let output = Project::new().run(&args.split(' ').collect::<Vec<_>>());
        assert_eq!(output.status.code(), Some(0), "{args}: {output:?}");
    }
    assert_eq!(found, contract("command"));
}

/// The long options in `text`.
fn options(text: &str) -> BTreeSet<String> {
    text.split(|c: char| !(c.is_ascii_lowercase() || c == '-'))
        .filter(|word| word.starts_with("--") && word.len() > 2)
        .map(str::to_owned)
        .collect()
}

/// The options of a command. `init`, `deinit`, and `docs` print their own usage
/// for `--help`; the read commands print the global help.
fn binary_options(command: &str, global_help: &str) -> BTreeSet<String> {
    let output = Project::new().run(&[command, "--help"]);
    assert_eq!(output.status.code(), Some(0), "{command}");
    let usage = String::from_utf8(output.stdout).unwrap();
    if usage.starts_with("Usage:") {
        return options(&usage);
    }
    let line = |prefix: &str| {
        global_help
            .lines()
            .find(|line| line.starts_with(prefix))
            .unwrap_or_else(|| panic!("global help lacks {prefix}"))
    };
    let mut found = options(line("Read commands:"));
    if command != "validate" {
        found.extend(options(line(&format!("{command}:"))));
    }
    found
}

#[test]
fn help_and_command_guide_agree() {
    let help = String::from_utf8(Project::new().run(&["--help"]).stdout).unwrap();
    for command in COMMANDS {
        assert!(
            help.lines()
                .any(|line| line.trim_start().starts_with(command)),
            "help lacks {command}"
        );
        let row = GUIDE
            .lines()
            .find(|line| line.starts_with(&format!("| `{command}`")))
            .unwrap_or_else(|| panic!("guide lacks {command}"));
        assert_eq!(options(row), binary_options(command, &help), "{command}");
    }
}

#[test]
fn documented_exit_codes_hold() {
    let project = repository();
    let code = |args: &[&str]| project.run(args).status.code();
    // Errors exit 1.
    assert_eq!(code(&["validate"]), Some(1));
    // Partial links results exit 2.
    assert_eq!(code(&["links", "docs/a.md", "missing.md"]), Some(2));
    // Invalid arguments and unknown guides exit 3.
    assert_eq!(code(&["unknown"]), Some(3));
    assert_eq!(code(&["docs", "show", "unknown"]), Some(3));
    for command in COMMANDS {
        assert_eq!(code(&[command, "--unknown"]), Some(3), "{command}");
    }
    // Success exits 0.
    fs::remove_file(project.join("docs/broken.md")).unwrap();
    assert_eq!(code(&["validate"]), Some(0));
}
