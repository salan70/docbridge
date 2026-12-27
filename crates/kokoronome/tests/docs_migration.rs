mod common;

use common::Project;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn fixture_copy(name: &str) -> Project {
    let project = Project::new();
    copy_tree(&crate_dir().join("tests/fixtures").join(name), &project);
    project
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn legacy_project_is_rejected_by_validate() {
    let dir = fixture_copy("legacy-project");
    let out = dir.run(&["validate"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("kokoronome.config.json") && stderr.contains("unknown field"),
        "{stderr}"
    );
}

#[test]
fn legacy_symbol_paths_are_rejected_even_with_a_new_configuration() {
    let dir = fixture_copy("legacy-project");
    let config = crate_dir().join("tests/fixtures/legacy-project-migrated/kokoronome.config.json");
    dir.write(
        "kokoronome.config.json",
        &fs::read_to_string(config).unwrap(),
    );
    let out = dir.run(&["validate"]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = text(&out.stderr);
    assert!(
        stderr.contains("src/auth/session.ts#SessionStore"),
        "{stderr}"
    );
    assert!(stderr.contains("invalid managed path"), "{stderr}");
}

#[test]
fn migrated_project_validates_and_accepts_init() {
    let dir = fixture_copy("legacy-project-migrated");
    let out = dir.run(&["validate"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let init = dir.run(&["init", "--yes"]);
    assert_eq!(init.status.code(), Some(0), "{}", text(&init.stderr));
    assert!(dir.join(".agents/skills/kokoronome/SKILL.md").is_file());
    let again = dir.run(&["validate"]);
    assert_eq!(again.status.code(), Some(0), "{}", text(&again.stderr));
}

#[test]
fn docs_work_offline_from_an_empty_scrubbed_environment() {
    let dir = Project::new();
    let docs = |args: &[&str]| -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kokoronome"));
        command.env_clear().current_dir(&*dir).args(args);
        // Windows cannot start a process without SystemRoot.
        #[cfg(windows)]
        if let Some(root) = std::env::var_os("SystemRoot") {
            command.env("SystemRoot", root);
        }
        command.output().unwrap()
    };
    let assert_ok = |args: &[&str]| -> String {
        let out = docs(args);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{args:?}: {}",
            text(&out.stderr)
        );
        let stdout = text(&out.stdout);
        assert!(!stdout.trim().is_empty(), "{args:?}");
        stdout
    };
    assert_ok(&["docs"]);
    let list = assert_ok(&["docs", "list"]);
    let names: Vec<_> = list
        .lines()
        .filter_map(|l| l.split(':').next())
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .collect();
    assert!(names.len() >= 6, "{list}");
    for name in names {
        assert_ok(&["docs", "show", name]);
    }
}

#[test]
fn migrated_project_preserves_every_legacy_relationship() {
    let dir = fixture_copy("legacy-project-migrated");
    let (out, graph) = dir.json(&["links", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(graph["complete"], true);
    let mut edges: Vec<(String, String)> = graph["edges"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            (
                e["source"].as_str().unwrap().to_owned(),
                e["target"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    edges.sort();
    // Each edge maps to its source in tests/fixtures/legacy-project.
    let mut expected: Vec<(&str, &str)> = vec![
        // docs/auth.md: `@code src/auth/login.ts#login`
        ("docs/auth.md#login-spec", "src/auth/login.ts"),
        // docs/auth.md: `@code src/auth/session.ts#SessionStore`
        ("docs/auth.md#session-store", "src/auth/session.ts"),
        // src/auth/session.ts: in-code `@doc docs/auth.md#session-lookup` on `find`
        ("docs/auth.md#session-lookup", "src/auth/session.ts"),
        // docs/auth.md: `@code src/auth/session.ts#SessionStore.evict`
        ("docs/auth.md#session-eviction", "src/auth/session.ts"),
        // docbridge.links.json: `src/auth/login.ts#logout` <-> `docs/auth.md#logout-spec`
        ("docs/auth.md#logout-spec", "src/auth/login.ts"),
    ];
    expected.sort();
    let expected: Vec<(String, String)> = expected
        .into_iter()
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
    assert_eq!(edges, expected);
}
