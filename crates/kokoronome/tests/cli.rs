mod common;

use common::Project;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

/// Runs the binary with `input` piped to standard input and parses its
/// standard output as JSON, like [`Project::json`].
fn stdin_json(p: &Project, args: &[&str], input: &str) -> (Output, Value) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
        .current_dir(&**p)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    let value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| {
        panic!(
            "stdout {:?}, stderr {:?}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    (output, value)
}

/// A project with the configuration most tests share.
fn project() -> Project {
    let p = Project::new();
    p.write("kokoronome.config.json", r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]},"exclude":{"code":["**/*.test.rs"]}}"#);
    p
}

#[test]
fn absolute_selectors_allow_hashes_in_the_project_root() {
    let p = project();
    p.write("C#/docs/a.md", "# Hello\n");
    fs::copy(
        p.join("kokoronome.config.json"),
        p.join("C#/kokoronome.config.json"),
    )
    .unwrap();
    let file = p.join("C#/docs/a.md");
    for suffix in ["", "#hello"] {
        let selector = format!("{}{suffix}", file.display());
        let (out, graph) = p.json(&["links", "--root", "C#", &selector, "--json"]);
        assert!(out.status.success(), "{graph}");
        assert_eq!(graph["nodes"][0]["id"], "docs/a.md#hello");
    }
}

#[test]
fn absolute_file_selectors_reject_a_trailing_separator() {
    let p = project();
    p.write("docs/a.md", "# Hello\n");
    let selector = format!("{}/", p.join("docs/a.md").display());
    assert!(!p.run(&["links", &selector]).status.success());
}

#[test]
fn absolute_query_paths_match_relative_paths() {
    let p = project();
    p.write("docs/a.md", "# Hello\n");
    let absolute = fs::canonicalize(p.join("docs/a.md"))
        .unwrap()
        .to_string_lossy()
        .into_owned();
    for command in ["links", "unlinked"] {
        for suffix in ["", "#hello"] {
            let relative = format!("docs/a.md{suffix}");
            let absolute = format!("{absolute}{suffix}");
            let (a, av) = p.json(&[command, &relative, "--json"]);
            let (b, bv) = p.json(&[command, &absolute, "--json"]);
            assert_eq!(a.status.code(), b.status.code());
            assert_eq!(av, bv);
        }
        let missing_relative =
            p.json(&[command, "docs/a.md#missing", "--ignore-unmanaged", "--json"]);
        let missing_absolute = p.json(&[
            command,
            &format!("{absolute}#missing"),
            "--ignore-unmanaged",
            "--json",
        ]);
        assert_eq!(
            missing_relative.0.status.code(),
            missing_absolute.0.status.code()
        );
        assert_eq!(missing_relative.1, missing_absolute.1);
        let unmanaged = p.join("other.txt").to_string_lossy().into_owned();
        assert!(p
            .run(&[command, &unmanaged, "--ignore-unmanaged"])
            .status
            .success());
        let output = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
            .current_dir(p.parent().unwrap())
            .args([command, "--root", p.to_str().unwrap(), &absolute, "--json"])
            .output()
            .unwrap();
        let expected = p.json(&[command, "docs/a.md", "--json"]);
        assert_eq!(output.status.code(), expected.0.status.code());
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
            expected.1
        );
    }
    let directory = p.join("docs").to_string_lossy().into_owned();
    for args in [vec!["links"], vec!["links", "--sections"], vec!["unlinked"]] {
        let mut relative = args.clone();
        relative.extend(["docs", "--json"]);
        let mut absolute_args = args.clone();
        absolute_args.extend([directory.as_str(), "--json"]);
        assert_eq!(p.json(&relative).1, p.json(&absolute_args).1);
        let mut stdin_args = args;
        stdin_args.extend(["--stdin", "--json"]);
        assert_eq!(
            p.json(&relative).1,
            stdin_json(&p, &stdin_args, &directory).1
        );
    }
    for bad in [
        format!("{directory}/../docs/a.md"),
        format!("{}-sibling/a.md", p.display()),
    ] {
        assert!(!p
            .run(&["links", &bad, "--ignore-unmanaged"])
            .status
            .success());
    }
}

#[cfg(unix)]
#[test]
fn absolute_backslash_does_not_select_a_different_file() {
    let p = project();
    p.write("docs/a.md", "# Hello\n");
    let path = p.join(r"docs\a.md");
    for command in ["links", "unlinked"] {
        assert!(!p
            .run(&[command, path.to_str().unwrap(), "--ignore-unmanaged"])
            .status
            .success());
    }
}

#[cfg(unix)]
#[test]
fn absolute_unmanaged_symlink_is_rejected() {
    let p = project();
    std::os::unix::fs::symlink("/", p.join("escape")).unwrap();
    let path = p.join("escape/tmp").to_string_lossy().into_owned();
    for command in ["links", "unlinked"] {
        assert!(!p
            .run(&[command, &path, "--ignore-unmanaged"])
            .status
            .success());
    }
}

#[cfg(unix)]
fn codes(value: &Value) -> Vec<String> {
    value["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn validates_required_exact_configuration_and_usage_exit_codes() {
    let p = project();
    assert_eq!(p.run(&["validate"]).status.code(), Some(0));
    assert_eq!(p.run(&["validate", "--audit"]).status.code(), Some(3));
    assert_eq!(p.run(&["validate", "--root"]).status.code(), Some(3));
    assert_eq!(p.run(&["validate", "extra"]).status.code(), Some(3));
    assert_eq!(p.run(&["links", "--audit"]).status.code(), Some(3));
    for command in ["check", "related", "context", "graph", "lsp"] {
        assert_eq!(p.run(&[command]).status.code(), Some(3));
    }
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":[],"extensions":[]},"docs":[]},"extra":true}"#,
    );
    let (o, v) = p.json(&["validate", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(!v["diagnostics"].as_array().unwrap().is_empty());
    assert!(v["summary"].is_object());
    fs::remove_file(p.join("kokoronome.config.json")).unwrap();
    assert_eq!(p.run(&["validate"]).status.code(), Some(1));
}

#[test]
fn a_comment_marker_in_the_text_does_not_hide_a_broken_link() {
    let p = project();
    p.write(
        "docs/comments.md",
        "# Comments\nWrite `<!--` first.\n<!-- @code src/missing.ts -->\n## Upload\n",
    );
    let (o, v) = p.json(&["validate", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "link");
    assert_eq!(v["diagnostics"][0]["path"], "docs/comments.md");
    assert_eq!(v["diagnostics"][0]["line"], 3);
}

#[test]
fn links_have_hierarchical_unicode_collision_ids_and_direct_edges() {
    let p = project();
    p.write("src/a.rs", "a\n");
    p.write("src/b.rs", "b\n");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# 日本_語\n<!-- @code src/b.rs -->\n### Child\n### Child\n### Child-2\n# !!!\n## Leaf\n");
    let (o, v) = p.json(&["links", "--json"]);
    assert!(o.status.success());
    let ids: Vec<_> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["id"].as_str())
        .collect();
    for id in [
        "docs/a.md#日本_語",
        "docs/a.md#日本_語/child",
        "docs/a.md#日本_語/child-2",
        "docs/a.md#日本_語/child-2-2",
        "docs/a.md#section/leaf",
    ] {
        assert!(ids.contains(&id), "{ids:?}");
    }
    let (_, v) = p.json(&["links", "src/a.rs", "--json"]);
    assert_eq!(v["edges"].as_array().unwrap().len(), 1);
    assert_eq!(v["nodes"].as_array().unwrap().len(), 2);
    assert!(v["edges"][0]["source"]
        .as_str()
        .unwrap()
        .starts_with("docs/"));
}

#[test]
fn partial_links_keep_valid_json_and_empty_globs_succeed() {
    let p = project();
    p.write("src/a.rs", "ok");
    p.write(
        "docs/a.md",
        "<!-- @code src/a.rs -->\n# A\n<!-- @code ../escape.rs -->\n## Bad\n",
    );
    let (o, v) = p.json(&["links", "src/a.rs", "missing.rs", "--json"]);
    assert_eq!(o.status.code(), Some(2));
    assert_eq!(v["complete"], false);
    assert!(!o.stderr.is_empty());
    assert_eq!(p.run(&["links", "missing.rs"]).status.code(), Some(1));
    let clean = project();
    let (o, v) = clean.json(&["links", "none/**/*.rs", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["nodes"], json!([]));
}

#[test]
fn content_is_merged_without_losing_section_references_or_crlf() {
    let p = project();
    p.write("src/a.rs", "entire\r\nfile\r\n");
    let md = "# Parent\r\nbody\r\n## Child\r\nchild body\r\n";
    p.write("docs/a.md", md);
    let (o, v) = p.json(&[
        "links",
        "docs/a.md#parent",
        "docs/a.md#parent/child",
        "--include-content",
        "--json",
    ]);
    assert!(o.status.success());
    assert_eq!(v["contents"].as_array().unwrap().len(), 1);
    assert_eq!(v["contents"][0]["text"], md);
    for n in v["nodes"].as_array().unwrap() {
        assert!(n["content"]["block"].is_string());
        assert!(n["content"]["start_line"].is_number());
    }
    let o = p.run(&["links", "docs/a.md", "--include-content"]);
    let s = String::from_utf8(o.stdout).unwrap();
    assert!(s.contains("Links\n"));
    assert!(s.contains("Contents\n"));
    assert!(s.contains(md));
    assert!(s.contains("already present"));
}

#[test]
fn help_does_not_wait_for_stdin() {
    let p = project();
    for command in ["links", "unlinked"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
            .current_dir(&*p)
            .args([command, "--stdin", "--help"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        // Standard input stays open, as it does on a terminal.
        let stdin = child.stdin.take();
        let deadline = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        let exited = child.try_wait().unwrap().is_some();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(exited, "{command} --stdin --help waited for input");
        assert_eq!(output.status.code(), Some(0), "{command}");
        assert_eq!(output.stdout, p.run(&["--help"]).stdout, "{command}");
    }
}

#[test]
fn stdin_deduplicates_and_root_is_explicit() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    let mut child = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
        .current_dir(&*p)
        .args(["links", "--stdin", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"src/a.rs\n\nsrc/a.rs\n")
        .unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success());
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["nodes"].as_array().unwrap().len(), 2);
    fs::create_dir_all(p.join("nested")).unwrap();
    let o = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
        .current_dir(p.join("nested"))
        .arg("validate")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(1));
    let o = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
        .current_dir(p.join("nested"))
        .args(["validate", "--root"])
        .arg(&*p)
        .output()
        .unwrap();
    assert!(o.status.success());
}

#[test]
fn unlinked_respects_parent_coverage_and_preserves_uncovered_regions() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/free.rs", "free");
    p.write("docs/a.md", "Preamble\n# Parent\nparent body\n<!-- @code src/a.rs -->\n## Child\ncovered\n# Free\n## Nested\ntext\n");
    let (o, v) = p.json(&["unlinked", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["complete"], true);
    let s = v.to_string();
    assert!(s.contains("#parent"));
    assert!(s.contains("#free/nested"));
    assert!(!s.contains("#parent/child"));
    assert!(s.contains("preamble"));
    assert!(s.contains("src/free.rs"));
    p.write(
        "docs/a.md",
        "<!-- @code src/a.rs -->\n# Parent\n## Child\ntext\n",
    );
    let (_, v) = p.json(&["unlinked", "--json"]);
    assert!(!v.to_string().contains("docs/a.md#"));
}

#[test]
fn discovery_honors_case_exclusion_git_and_rejects_binary() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/no.test.rs", "excluded");
    p.write("src/UP.RS", "uppercase");
    p.write("src/.git/internal.rs", "git");
    let (_, v) = p.json(&["unlinked", "--json"]);
    let s = v.to_string();
    assert!(s.contains("src/a.rs"));
    assert!(!s.contains("no.test"));
    assert!(!s.contains("UP.RS"));
    assert!(!s.contains("internal"));
    fs::write(p.join("src/b.rs"), b"a\0b").unwrap();
    let (o, v) = p.json(&["unlinked", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    fs::write(p.join("src/b.rs"), [255]).unwrap();
    assert_eq!(p.run(&["validate"]).status.code(), Some(1));
}

#[test]
fn invalid_targets_and_duplicate_links_fail_validation() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/no.test.rs", "excluded");
    for target in [
        "/tmp/a.rs",
        "../a.rs",
        "src\\a.rs",
        "src/a.rs#symbol",
        "src/A.rs",
        "src/no.test.rs",
        ".",
    ] {
        p.write("docs/a.md", &format!("<!-- @code {target} -->\n# A\n"));
        assert_eq!(p.run(&["validate"]).status.code(), Some(1), "{target}");
    }
    p.write(
        "docs/a.md",
        "<!-- @code src/a.rs -->\n<!-- @code src/a.rs -->\n# A\n",
    );
    let (o, v) = p.json(&["validate", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["summary"]["errors"], 1);
}

#[cfg(unix)]
#[test]
fn symlink_files_and_ancestors_are_never_followed() {
    use std::os::unix::fs::symlink;
    let p = project();
    let outside = project();
    outside.write("secret.rs", "secret");
    fs::create_dir_all(p.join("src")).unwrap();
    symlink(&*outside, p.join("src/linked")).unwrap();
    let (o, v) = p.json(&["unlinked", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    assert!(!v.to_string().contains("secret.rs"));
}

#[test]
fn uncovered_parent_ranges_exclude_linked_child_subtrees() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "# Parent\nbody\n<!-- @code src/a.rs -->\n## Linked\ncovered\n### Covered\ncovered too\n## Free\nfree\n");
    let (_, v) = p.json(&["unlinked", "--json"]);
    let parent = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == "docs/a.md#parent")
        .unwrap();
    assert_eq!(
        parent["regions"],
        json!([{"start_line":1,"end_line":2},{"start_line":8,"end_line":9}])
    );
    assert_eq!(parent["children"][0]["id"], "docs/a.md#parent/free");
}

#[test]
fn json_usage_errors_and_invalid_selectors_stay_structured() {
    let p = project();
    let (o, v) = p.json(&["validate", "--json", "--audit"]);
    assert_eq!(o.status.code(), Some(3));
    assert!(v["summary"].is_object());
    let (o, v) = p.json(&["links", "--json", "--audit"]);
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(v["complete"], false);
    let (o, v) = p.json(&["review", "--json", "--audit"]);
    assert_eq!(o.status.code(), Some(3));
    assert_eq!(v["candidates"], json!([]));
    assert_eq!(v["complete"], false);
    for selector in [".", "./src/a.rs", "a?b", "a[b]"] {
        let (o, v) = p.json(&["links", selector, "--json"]);
        assert_eq!(o.status.code(), Some(1), "{selector}");
        assert_eq!(v["complete"], false);
    }
}

#[test]
fn required_nested_config_fields_and_unsupported_globs_are_rejected() {
    let p = project();
    for config in [
        r#"{}"#,
        r#"{"include":{"code":{"paths":[],"extensions":[]},"docs":[],"extra":[]}}"#,
        r#"{"include":{"code":{"paths":[],"extensions":[]},"docs":[]},"exclude":{"docs":[]}}"#,
        r#"{"include":{"code":{"paths":["src/**x"],"extensions":[".rs"]},"docs":[]}}"#,
        r#"{"include":{"code":{"paths":["../src"],"extensions":[".rs"]},"docs":[]}}"#,
        r#"{"include":{"code":{"paths":[],"extensions":["rs"]},"docs":[]}}"#,
        r#"{"include":{"code":{"paths":[],"extensions":["."]},"docs":[]}}"#,
        r#"{"include":{"code":{"paths":[],"extensions":[".r/s"]},"docs":[]}}"#,
    ] {
        p.write("kokoronome.config.json", config);
        assert_eq!(p.run(&["validate"]).status.code(), Some(1), "{config}");
    }
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":[],"extensions":[".c"]},"docs":[]}}"#,
    );
    p.write("src/a.rs", "bad\0");
    p.write("docs/a.md", "<!-- @code missing.rs -->\n# A\n");
    assert!(p.run(&["validate"]).status.success());
}

#[test]
fn stdin_empty_selection_and_deterministic_content_are_not_whole_project() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    let a = p.run(&["links", "--include-content", "--json"]);
    let b = p.run(&["links", "--include-content", "--json"]);
    assert_eq!(a.stdout, b.stdout);
    let (o, v) = p.json(&["links", "--stdin", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["nodes"], json!([]));
}

#[cfg(unix)]
#[test]
fn excluded_symlinks_and_git_metadata_do_not_make_scans_incomplete() {
    use std::os::unix::fs::symlink;
    let p = project();
    fs::create_dir_all(p.join("src/.git")).unwrap();
    symlink("/nonexistent", p.join("src/excluded.test.rs")).unwrap();
    symlink("/nonexistent", p.join("src/.git/secret.rs")).unwrap();
    assert!(p.run(&["validate"]).status.success());
}

#[cfg(unix)]
#[test]
fn unreadable_managed_files_are_incomplete_and_safety_api_is_shared() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let p = project();
    p.write("src/a.rs", "a");
    let root = fs::canonicalize(&*p).unwrap();
    assert_eq!(
        kokoronome::project::read_text(&root, "src/a.rs").unwrap(),
        "a"
    );
    fs::set_permissions(p.join("src/a.rs"), fs::Permissions::from_mode(0o0)).unwrap();
    let (o, v) = p.json(&["links", "--json"]);
    fs::set_permissions(p.join("src/a.rs"), fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    symlink(p.join("src"), p.join("alias")).unwrap();
    assert!(kokoronome::project::read_text(&root, "alias/a.rs").is_err());
    assert!(kokoronome::project::read_text(&root, "../outside").is_err());
    assert!(kokoronome::project::read_text(&root, "src/A.rs").is_err());
}

#[test]
fn dot_discovery_supports_hidden_files_but_never_git() {
    let p = project();
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["."],"extensions":[".rs"]},"docs":["."]}}"#,
    );
    p.write(".hidden/a.rs", "a");
    p.write(".hidden/a.md", "<!-- @code .hidden/a.rs -->\n# A\n");
    p.write(".git/a.rs", "hidden");
    let (o, v) = p.json(&["links", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["edges"].as_array().unwrap().len(), 1);
    assert!(!v.to_string().contains(".git"));
}

#[test]
fn invalid_annotations_do_not_cover_unlinked_regions_and_empty_documents_are_not_regions() {
    let p = project();
    p.write("docs/blank.md", " \n<!-- ordinary comment -->\n");
    p.write("docs/plain.md", "Headingless body\n");
    p.write(
        "docs/broken.md",
        "<!-- @code missing.rs -->\n# Parent\n## Child\n",
    );
    let (o, v) = p.json(&["unlinked", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    let s = v["nodes"].to_string();
    assert!(s.contains("docs/plain.md#@preamble"));
    assert!(!s.contains("blank.md"));
    assert!(s.contains("docs/broken.md#parent/child"));
}

#[test]
fn all_six_commands_are_visible_in_help() {
    let p = project();
    let help = String::from_utf8(p.run(&["--help"]).stdout).unwrap();
    for command in ["validate", "links", "unlinked", "init", "deinit", "docs"] {
        assert!(help.contains(command));
    }
}

#[test]
fn version_prints_the_package_version_and_help_mirrors_the_help_flag() {
    let p = Project::new();
    let expected = format!("kokoronome {}\n", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V"] {
        let output = p.run(&[flag]);
        assert_eq!(output.status.code(), Some(0), "{flag}");
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            expected,
            "{flag}"
        );
        assert!(output.stderr.is_empty(), "{flag}");
    }
    let flagged = p.run(&["--help"]);
    let bare = p.run(&["help"]);
    assert_eq!(bare.status.code(), Some(0));
    assert_eq!(bare.stdout, flagged.stdout);
    assert_eq!(bare.stderr, flagged.stderr);
    for command in ["validate", "links", "unlinked", "init", "deinit", "docs"] {
        let via_flag = p.run(&[command, "--help"]);
        let via_help = p.run(&["help", command]);
        assert_eq!(via_help.status.code(), via_flag.status.code(), "{command}");
        assert_eq!(via_help.stdout, via_flag.stdout, "{command}");
        assert_eq!(via_help.stderr, via_flag.stderr, "{command}");
    }
    for args in [vec!["help", "unknown"], vec!["unknown"]] {
        let output = p.run(&args);
        assert_eq!(output.status.code(), Some(3), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            "unknown command: unknown\n",
            "{args:?}"
        );
    }
}

#[test]
fn version_flag_is_only_valid_as_the_first_argument() {
    let p = Project::new();
    for (args, stderr) in [
        (
            vec!["validate", "--version"],
            "unknown argument: --version\n",
        ),
        (vec!["links", "-V"], "unknown argument: -V\n"),
        (
            vec!["unlinked", "--version"],
            "unknown argument: --version\n",
        ),
        (vec!["help", "--version"], "unknown command: --version\n"),
        (vec!["help", "-V"], "unknown command: -V\n"),
    ] {
        let output = p.run(&args);
        assert_eq!(output.status.code(), Some(3), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            stderr,
            "{args:?}"
        );
    }
    for args in [
        vec!["init", "--version"],
        vec!["deinit", "-V"],
        vec!["docs", "--version"],
    ] {
        let output = p.run(&args);
        assert_eq!(output.status.code(), Some(3), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn help_accepts_at_most_one_command_operand() {
    let p = Project::new();
    for (args, stderr) in [
        (
            vec!["help", "links", "validate"],
            "unexpected argument: validate\n",
        ),
        (vec!["help", "validate", "x"], "unexpected argument: x\n"),
        (
            vec!["help", "docs", "validate"],
            "unexpected argument: validate\n",
        ),
        (
            vec!["help", "validate", "--bogus"],
            "unknown argument: --bogus\n",
        ),
    ] {
        let output = p.run(&args);
        assert_eq!(output.status.code(), Some(3), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            stderr,
            "{args:?}"
        );
    }
}

#[test]
fn embedded_docs_work_without_project_configuration_or_guide_files() {
    let p = Project::new();
    let overview = p.run(&["docs"]);
    assert_eq!(overview.status.code(), Some(0));
    assert!(overview.stderr.is_empty());
    let list = p.run(&["docs", "list"]);
    assert_eq!(list.status.code(), Some(0));
    let names: Vec<_> = String::from_utf8(list.stdout)
        .unwrap()
        .lines()
        .map(|line| line.split_once(':').unwrap().0.to_owned())
        .collect();
    assert_eq!(names.len(), 6);
    for name in names {
        let guide = p.run(&["docs", "show", &name]);
        assert_eq!(guide.status.code(), Some(0), "{name}");
        assert!(guide.stderr.is_empty());
        assert!(guide.stdout.starts_with(b"# "), "{name}");
    }
}

#[test]
fn embedded_docs_reject_unknown_guides_and_invalid_arguments() {
    let p = project();
    for args in [
        vec!["docs", "show", "unknown"],
        vec!["docs", "show"],
        vec!["docs", "list", "extra"],
        vec!["docs", "--root", "."],
    ] {
        let result = p.run(&args);
        assert_eq!(result.status.code(), Some(3), "{args:?}");
        assert!(result.stdout.is_empty());
        assert!(!result.stderr.is_empty());
    }
}

#[test]
fn lifecycle_inspection_never_writes_and_init_yes_respects_root() {
    let p = project();
    let selected = p.join("selected");
    fs::create_dir_all(selected.join("src")).unwrap();
    fs::write(selected.join("src/example.rs"), "fn example() {}\n").unwrap();
    for args in [
        vec!["init", "--root", "selected"],
        vec!["init", "--root", "selected", "--dry-run", "--yes"],
    ] {
        let result = p.run(&args);
        assert_eq!(result.status.code(), Some(0));
        assert!(!selected.join("kokoronome.config.json").exists());
        assert!(!selected.join(".agents").exists());
    }
    let result = p.run(&["init", "--root", "selected", "--yes", "--claude"]);
    assert_eq!(result.status.code(), Some(0));
    assert!(selected.join("kokoronome.config.json").is_file());
    assert!(selected
        .join(".agents/skills/kokoronome/SKILL.md")
        .is_file());
    assert!(selected
        .join(".claude/skills/kokoronome/SKILL.md")
        .is_file());
    assert!(!p.join(".agents").exists());
}

#[cfg(unix)]
#[test]
fn init_candidate_keeps_symlinked_docs_assets_out_of_scope() {
    use std::os::unix::fs::symlink;
    let p = Project::new();
    let outside = Project::new();
    outside.write("img.png", "png");
    p.write("docs/a.md", "# A\n");
    symlink(outside.join("img.png"), p.join("docs/img.png")).unwrap();
    assert_eq!(p.run(&["init", "--yes"]).status.code(), Some(0));
    assert_eq!(p.run(&["validate"]).status.code(), Some(0));
}

#[test]
fn deinit_requires_confirmation_and_rejects_unapproved_flags() {
    let p = project();
    p.write("src/a.rs", "fn a() {}\n");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\nBody\n");
    assert_eq!(p.run(&["init", "--yes"]).status.code(), Some(0));
    let plan = p.run(&["deinit", "--dry-run"]);
    assert_eq!(plan.status.code(), Some(0));
    assert!(String::from_utf8(plan.stdout)
        .unwrap()
        .contains("Removal root:"));
    assert_eq!(p.run(&["deinit"]).status.code(), Some(1));
    for args in [vec!["deinit", "--yes"], vec!["deinit", "--root", "."]] {
        assert_eq!(p.run(&args).status.code(), Some(3));
    }
    assert!(p.join("kokoronome.config.json").exists());
    assert!(fs::read_to_string(p.join("docs/a.md"))
        .unwrap()
        .contains("@code"));
}

#[test]
fn deinit_applies_only_after_the_exact_plan_is_confirmed() {
    let p = project();
    p.write("src/a.rs", "fn a() {}\n");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\nBody\n");
    let invocation = kokoronome::cli::Invocation::parse(&["deinit".into()], &p).unwrap();
    let mut confirmed = false;
    let result = kokoronome::cli::dispatch_with_confirmation(invocation, "", |plan| {
        assert!(p.join("kokoronome.config.json").exists());
        assert!(plan.contains("docs/a.md"));
        assert!(plan.contains("kokoronome.config.json"));
        confirmed = true;
        true
    });
    assert!(confirmed);
    assert_eq!(result.exit_code, 0, "{}", result.stderr);
    assert!(!p.join("kokoronome.config.json").exists());
    assert_eq!(
        fs::read_to_string(p.join("docs/a.md")).unwrap(),
        "# A\nBody\n"
    );
}

// APFS rejects invalid UTF-8 filenames before discovery can observe them.
#[cfg(target_os = "linux")]
#[test]
fn unmanaged_non_utf8_names_do_not_poison_managed_discovery() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let p = project();
    p.write("src/a.rs", "a");
    fs::write(p.join(OsString::from_vec(vec![255])), "unmanaged").unwrap();
    assert!(p.run(&["validate"]).status.success());
}

#[cfg(unix)]
#[test]
fn configuration_symlinks_are_rejected_without_reading_the_target() {
    use std::os::unix::fs::symlink;
    let p = Project::new();
    let outside = project();
    symlink(
        outside.join("kokoronome.config.json"),
        p.join("kokoronome.config.json"),
    )
    .unwrap();
    assert_eq!(p.run(&["validate"]).status.code(), Some(1));
}

// On a case-folding file system the misspelled name would still open; the
// configuration must match its directory entry exactly, like every managed path.
#[test]
fn configuration_name_must_match_its_directory_entry_exactly() {
    let p = project();
    fs::rename(
        p.join("kokoronome.config.json"),
        p.join("Kokoronome.config.json"),
    )
    .unwrap();
    assert_eq!(p.run(&["validate"]).status.code(), Some(1));
}

#[test]
fn unmatched_section_selectors_list_pasteable_candidate_ids() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write(
        "docs/stage.md",
        "# 舞台とカメラ\n## 舞台がアプリの画面をすべて描く\nbody\n# 別の章\n## 舞台がアプリの画面をすべて描く\ndup\n",
    );
    p.write("docs/other.md", "# Elsewhere\n");

    let o = p.run(&["links", "docs/stage.md#舞台がアプリの画面をすべて描く"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("section does not exist: docs/stage.md#舞台がアプリの画面をすべて描く"),
        "{stderr}"
    );
    for id in [
        "docs/stage.md#別の章/舞台がアプリの画面をすべて描く",
        "docs/stage.md#舞台とカメラ/舞台がアプリの画面をすべて描く",
    ] {
        assert!(stderr.contains(id), "{stderr}");
    }
    assert!(!stderr.contains("docs/other.md"), "{stderr}");

    let (_, v) = p.json(&[
        "links",
        "docs/stage.md#舞台がアプリの画面をすべて描く",
        "--json",
    ]);
    let candidates: Vec<_> = v["diagnostics"][0]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        candidates[..2],
        [
            "docs/stage.md#別の章/舞台がアプリの画面をすべて描く",
            "docs/stage.md#舞台とカメラ/舞台がアプリの画面をすべて描く"
        ],
        "{candidates:?}"
    );

    // Without a last-segment match the closest IDs are listed, bounded at ten.
    let mut big = String::new();
    for i in 1..=12 {
        use std::fmt::Write;
        writeln!(big, "# Section {i}").unwrap();
    }
    p.write("docs/big.md", &big);
    let (o, v) = p.json(&["links", "docs/big.md#sectoin-10", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    let candidates: Vec<_> = v["diagnostics"][0]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(candidates[0], "docs/big.md#section-10", "{candidates:?}");
    assert!(candidates.len() <= 10, "{candidates:?}");
}

#[test]
fn sections_flag_lists_section_ids_of_selected_files() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write(
        "docs/stage.md",
        "<!-- @code src/a.rs -->\n# 舞台とカメラ\n## 舞台がアプリの画面をすべて描く\nbody\n",
    );
    p.write("docs/other.md", "# Elsewhere\n## Deep\n");

    // A file selector lists only that file's section IDs, without edges.
    let o = p.run(&["links", "--sections", "docs/stage.md"]);
    assert!(o.status.success());
    let stdout = String::from_utf8(o.stdout).unwrap();
    assert!(stdout.contains("docs/stage.md#舞台とカメラ"), "{stdout}");
    assert!(
        stdout.contains("docs/stage.md#舞台とカメラ/舞台がアプリの画面をすべて描く"),
        "{stdout}"
    );
    assert!(!stdout.contains("docs/other.md"), "{stdout}");
    assert!(!stdout.contains("->"), "{stdout}");

    // No selector lists every file's sections; globs select by file path.
    let o = p.run(&["links", "--sections"]);
    assert!(o.status.success());
    let stdout = String::from_utf8(o.stdout).unwrap();
    assert!(stdout.contains("docs/stage.md#舞台とカメラ"), "{stdout}");
    assert!(stdout.contains("docs/other.md#elsewhere/deep"), "{stdout}");
    let (o, v) = p.json(&["links", "--sections", "docs/*.md", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["edges"], json!([]));
    let ids: Vec<_> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|n| n["id"].as_str())
        .collect();
    for id in [
        "docs/stage.md#舞台とカメラ",
        "docs/stage.md#舞台とカメラ/舞台がアプリの画面をすべて描く",
        "docs/other.md#elsewhere",
        "docs/other.md#elsewhere/deep",
    ] {
        assert!(ids.contains(&id), "{ids:?}");
    }
    let (o, v) = p.json(&[
        "links",
        "--sections",
        "docs/stage.md",
        "--include-content",
        "--json",
    ]);
    assert!(o.status.success());
    assert!(!v["contents"].as_array().unwrap().is_empty());

    // Unmanaged files and section selectors are diagnostics, not listings.
    let o = p.run(&["links", "--sections", "docs/missing.md"]);
    assert_eq!(o.status.code(), Some(1));
    let (o, v) = p.json(&[
        "links",
        "--sections",
        "docs/stage.md#舞台とカメラ",
        "--json",
    ]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains("selector"), "{stderr}");
    assert_eq!(v["diagnostics"][0]["path"], "docs/stage.md");

    // The flag belongs to links only.
    assert_eq!(p.run(&["validate", "--sections"]).status.code(), Some(3));
    assert_eq!(p.run(&["unlinked", "--sections"]).status.code(), Some(3));
}

#[test]
fn section_selector_on_unmanaged_file_reports_the_unmanaged_file() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "# A\n");

    // A section selector naming an unmanaged file reports the file problem,
    // not a missing section.
    let o = p.run(&["links", "tool/x.py#a"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("file is not a discovered managed file: tool/x.py"),
        "{stderr}"
    );
    assert!(stderr.contains("kokoronome.config.json"), "{stderr}");
    assert!(!stderr.contains("section does not exist"), "{stderr}");
}

#[test]
fn unmanaged_selector_diagnostic_names_the_reasons_and_the_fix() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "# A\n");
    p.write("tool/w/capture.py", "unmanaged\n");
    p.write("src/a.py", "unmanaged\n");
    p.write("src/a.test.rs", "excluded\n");
    p.write("notes/a.md", "# Notes\n");

    // Outside every code path with an unlisted extension: both reasons apply.
    let o = p.run(&["links", "tool/w/capture.py"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("file is not a discovered managed file: tool/w/capture.py"),
        "{stderr}"
    );
    assert!(
        stderr.contains("outside every include.code.paths entry"),
        "{stderr}"
    );
    assert!(
        stderr.contains("extension .py is not in include.code.extensions"),
        "{stderr}"
    );
    assert!(stderr.contains("kokoronome.config.json"), "{stderr}");

    // Inside a code path only the extension reason applies.
    let o = p.run(&["links", "src/a.py"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("extension .py is not in include.code.extensions"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("outside every include.code.paths entry"),
        "{stderr}"
    );

    // An exclude.code match names the matching pattern.
    let o = p.run(&["links", "src/a.test.rs"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains(r#"matched by exclude.code pattern "**/*.test.rs""#),
        "{stderr}"
    );
    assert!(
        !stderr.contains("outside every include.code.paths entry"),
        "{stderr}"
    );

    // A .md path reports only the docs-side reason.
    let o = p.run(&["links", "notes/a.md"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("outside every include.docs entry"),
        "{stderr}"
    );
    assert!(!stderr.contains("include.code"), "{stderr}");

    // JSON keeps the selector code; the reasons live in the message.
    let (o, v) = p.json(&["links", "tool/w/capture.py", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "selector");
    let message = v["diagnostics"][0]["message"].as_str().unwrap();
    assert!(
        message.contains("outside every include.code.paths entry"),
        "{message}"
    );
    assert!(message.contains("extension .py"), "{message}");
    assert!(message.contains("kokoronome.config.json"), "{message}");
}

#[test]
fn unmanaged_selector_diagnostic_handles_code_markdown_and_extensionless_names() {
    let p = project();
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".md"]},"docs":["docs"]}}"#,
    );

    // A configured code file keeps the bare diagnostic even when it also ends
    // in .md and is missing from disk.
    let o = p.run(&["links", "src/missing.md"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains("file is not a discovered managed file: src/missing.md"),
        "{stderr}"
    );
    assert!(
        !stderr.contains("outside every include.docs entry"),
        "{stderr}"
    );
    assert!(!stderr.contains("kokoronome.config.json —"), "{stderr}");

    // A name without a suffix cannot be fixed by adding a suffixless entry to
    // include.code.extensions, so the diagnostic says that directly.
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]},"exclude":{"code":["**/*.test.rs"]}}"#,
    );
    p.write("src/Makefile", "all:\n");
    let o = p.run(&["links", "src/Makefile"]);
    assert_eq!(o.status.code(), Some(1));
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains("file has no extension"), "{stderr}");
    assert!(!stderr.contains("extension Makefile"), "{stderr}");
}

#[test]
fn section_candidates_match_slugged_fragment_segments() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/rig.md", "# Camera Rig\n# Zed\n## Camera Rig\nbody\n");

    // The fragment's segments are slugged like headings: `Camera Rig`
    // boundary-matches `zed/camera-rig` ahead of the edit-distance order.
    let (o, v) = p.json(&["links", "docs/rig.md#Camera Rig", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    let candidates: Vec<_> = v["diagnostics"][0]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        candidates[0], "docs/rig.md#zed/camera-rig",
        "{candidates:?}"
    );
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(stderr.contains("docs/rig.md#zed/camera-rig"), "{stderr}");
}

#[test]
fn empty_fragment_lists_the_shortest_section_ids_first() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/order.md", "# A Long Parent\n## X\n# Intro\n");

    // `docs/order.md#` ranks by full section-ID length: `intro` precedes
    // `a-long-parent/x` even though its last segment is longer.
    let (o, v) = p.json(&["links", "docs/order.md#", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    let candidates: Vec<_> = v["diagnostics"][0]["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        candidates,
        [
            "docs/order.md#intro",
            "docs/order.md#a-long-parent",
            "docs/order.md#a-long-parent/x"
        ],
        "{candidates:?}"
    );
}

#[test]
fn sections_glob_matches_the_files_links_selects() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write(
        "docs/stage.md",
        "<!-- @code src/a.rs -->\n# 舞台とカメラ\n## 舞台がアプリの画面をすべて描く\nbody\n",
    );
    p.write("docs/other.md", "# Elsewhere\n");
    p.write("docs/nested/deep.md", "# Deep\n");

    // `--sections` shares links' selector interpretation: a single-segment
    // glob covers the same files, so it lists the section IDs links selects.
    let section_ids = |v: &Value| -> Vec<String> {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|n| n["kind"] == "section")
            .map(|n| n["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let (o, links_v) = p.json(&["links", "docs/*.md", "--json"]);
    assert!(o.status.success());
    let (o, sections_v) = p.json(&["links", "--sections", "docs/*.md", "--json"]);
    assert!(o.status.success());
    assert_eq!(section_ids(&sections_v), section_ids(&links_v));
    assert!(section_ids(&sections_v)
        .iter()
        .all(|id| !id.starts_with("docs/nested/")));
}

#[test]
fn selected_sections_retrieve_neighbors_without_traversing_through_shared_code() {
    let p = project();
    p.write("src/internal space.rs", "full file\n");
    p.write("src/b.rs", "b\n");
    p.write("docs/a.md", "<!-- @code src/internal space.rs -->\n# A\n");
    p.write(
        "docs/b.md",
        "<!-- @code src/internal space.rs -->\n<!-- @code src/b.rs -->\n# B\n",
    );
    let (o, v) = p.json(&["links", "docs/a.md#a", "--include-content", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["edges"].as_array().unwrap().len(), 1);
    assert_eq!(v["nodes"].as_array().unwrap().len(), 2);
    assert!(!v["nodes"].to_string().contains("docs/b.md"));
    let (o, v) = p.json(&["links", "src/internal space.rs", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["edges"].as_array().unwrap().len(), 2);
    assert_eq!(v["nodes"].as_array().unwrap().len(), 3);
}

#[test]
fn ignore_unmanaged_skips_unmanaged_paths_but_keeps_managed_errors() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    p.write("tool/review.py", "unmanaged\n");
    p.write("src/no.test.rs", "excluded\n");
    let args = ["links", "--stdin", "--ignore-unmanaged", "--json"];
    // A mixed selection keeps the managed part and finishes complete.
    let (o, v) = stdin_json(&p, &args, "src/a.rs\ntool/review.py\njustfile\n");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(v["complete"], true);
    assert_eq!(v["diagnostics"], json!([]));
    assert!(v["nodes"].to_string().contains("src/a.rs"));
    assert!(!v.to_string().contains("tool/review.py"));
    // When every input is unmanaged, the graph is empty and still complete.
    let (o, v) = stdin_json(&p, &args, "tool/review.py\n");
    assert!(o.status.success());
    assert_eq!(v["complete"], true);
    assert_eq!(v["nodes"], json!([]));
    // Positional selectors behave the same; excluded paths are unmanaged.
    let (o, v) = p.json(&[
        "links",
        "src/no.test.rs",
        "README.md",
        "--ignore-unmanaged",
        "--json",
    ]);
    assert!(o.status.success());
    assert_eq!(v["complete"], true);
    assert_eq!(v["nodes"], json!([]));
    // Errors inside the managed set are still reported.
    for selector in [
        "src/missing.rs",
        "docs/missing.md",
        "docs/a.md#nope",
        "../escape.rs",
    ] {
        let (o, v) = p.json(&["links", selector, "--ignore-unmanaged", "--json"]);
        assert_eq!(o.status.code(), Some(1), "{selector}");
        assert_eq!(v["complete"], false, "{selector}");
        assert!(!o.stderr.is_empty(), "{selector}");
    }
    // Without the flag an unmanaged selector stays a diagnostic, and the flag
    // belongs to `links` alone.
    let (o, v) = p.json(&["links", "tool/review.py", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    assert_eq!(
        p.run(&["validate", "--ignore-unmanaged"]).status.code(),
        Some(3)
    );
}

#[test]
fn ignore_unmanaged_drops_section_selectors_on_unmanaged_files() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    p.write("tool/x.py", "unmanaged\n");
    // A section selector on an unmanaged file is dropped like the file itself.
    let (o, v) = p.json(&["links", "tool/x.py#a", "--ignore-unmanaged", "--json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(v["complete"], true);
    assert_eq!(v["diagnostics"], json!([]));
    assert_eq!(v["nodes"], json!([]));
    // A missing section on a managed file still reports its candidate IDs.
    let (o, v) = p.json(&["links", "docs/a.md#nope", "--ignore-unmanaged", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "selector");
    assert_eq!(v["diagnostics"][0]["candidates"], json!(["docs/a.md#a"]));
}

#[test]
fn ignore_unmanaged_drops_unmanaged_directory_selectors() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    p.write("tool/review.py", "unmanaged\n");
    // Directories holding only unmanaged files select nothing, and a missing
    // unmanaged directory is dropped rather than diagnosed.
    for selector in ["tool", "tool/", "tool/**", "scratch"] {
        let (o, v) = p.json(&["links", selector, "--ignore-unmanaged", "--json"]);
        assert!(
            o.status.success(),
            "{selector}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
        assert_eq!(v["complete"], true, "{selector}");
        assert_eq!(v["diagnostics"], json!([]), "{selector}");
        assert_eq!(v["nodes"], json!([]), "{selector}");
    }
    // `links --sections` drops unmanaged file selectors the same way.
    let (o, v) = p.json(&[
        "links",
        "--sections",
        "tool/review.py",
        "--ignore-unmanaged",
        "--json",
    ]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(v["nodes"], json!([]));
    assert_eq!(v["diagnostics"], json!([]));
}

#[test]
fn ignore_unmanaged_accepts_non_ascii_paths_from_stdin() {
    let p = project();
    p.write("src/café.rs", "café\n");
    p.write("tool/設計.py", "unmanaged\n");
    // `git -c core.quotePath=false diff --name-only` prints non-ASCII paths
    // literally, which is what `--stdin` reads: one UTF-8 selector per line.
    let (o, v) = stdin_json(
        &p,
        &["links", "--stdin", "--ignore-unmanaged", "--json"],
        "src/café.rs\ntool/設計.py\n",
    );
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(v["complete"], true);
    assert_eq!(v["diagnostics"], json!([]));
    assert!(v["nodes"].to_string().contains("src/café.rs"));
    assert!(!v.to_string().contains("tool/設計.py"));
}

#[cfg(unix)]
#[test]
fn ignore_unmanaged_still_reports_unsafe_and_unreadable_managed_files() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let diagnostic = |v: &Value, code: &str, path: &str| {
        v["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == code && d["path"] == path)
    };
    // Unsafe managed path: its own fixture, no unreadable file present.
    let p = project();
    p.write("src/a.rs", "a");
    symlink("a.rs", p.join("src/link.rs")).unwrap();
    let (o, v) = p.json(&["links", "src/link.rs", "--ignore-unmanaged", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    assert!(diagnostic(&v, "unsafe-path", "src/link.rs"), "{v}");
    // Unreadable managed file: a fresh fixture with no symlink.
    let p = project();
    p.write("src/a.rs", "a");
    fs::set_permissions(p.join("src/a.rs"), fs::Permissions::from_mode(0o0)).unwrap();
    let (o, v) = p.json(&["links", "src/a.rs", "--ignore-unmanaged", "--json"]);
    fs::set_permissions(p.join("src/a.rs"), fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    assert!(diagnostic(&v, "read-file", "src/a.rs"), "{v}");
}

#[test]
fn ignore_unmanaged_keeps_project_diagnostics_when_every_input_is_unmanaged() {
    let p = project();
    p.write("tool/review.py", "unmanaged\n");
    p.write("docs/bad.md", "<!-- @code src/missing.rs -->\n# Bad\n");
    let (o, v) = stdin_json(
        &p,
        &["links", "--stdin", "--ignore-unmanaged", "--json"],
        "tool/review.py\n",
    );
    assert_ne!(o.status.code(), Some(0));
    assert_eq!(v["complete"], false);
    assert_eq!(v["nodes"], json!([]));
    let diagnostics = v["diagnostics"].as_array().unwrap();
    assert!(
        diagnostics.iter().any(|d| d["path"] == "docs/bad.md"),
        "{v}"
    );
    assert!(!v.to_string().contains("tool/review.py"));
}

#[test]
fn headingless_indented_code_examples_are_meaningful_unlinked_content() {
    let p = project();
    p.write("docs/example.md", "    <!-- example -->\n");
    let (o, v) = p.json(&["unlinked", "--json"]);
    assert!(o.status.success());
    assert!(v["nodes"].to_string().contains("docs/example.md#@preamble"));
}

#[test]
fn annotations_inside_html_blocks_are_not_links() {
    let p = project();
    p.write("src/a.rs", "fn a() {}\n");
    p.write(
        "docs/a.md",
        "<pre>\n<!-- @code src/missing.rs -->\n</pre>\n<!-- @code src/a.rs -->\n# A\n",
    );
    assert_eq!(p.run(&["validate"]).status.code(), Some(0));
    let (o, v) = p.json(&["links", "--json"]);
    assert!(o.status.success());
    assert!(!v.to_string().contains("missing.rs"));
    assert_eq!(v["edges"].as_array().unwrap().len(), 1);
}

#[test]
fn deinit_with_unterminated_html_block_annotation_exits_incomplete() {
    let p = project();
    p.write("src/a.rs", "fn a() {}\n");
    p.write(
        "docs/a.md",
        "<!-- @code src/a.rs -->\n# A\n<pre>\n<!-- @code src/a.rs -->\n",
    );
    let invocation = kokoronome::cli::Invocation::parse(&["deinit".into()], &p).unwrap();
    let result = kokoronome::cli::dispatch_with_confirmation(invocation, "", |plan| {
        assert!(plan.contains("docs/a.md:4 (inside an unterminated HTML block, review manually)"));
        true
    });
    assert_eq!(result.exit_code, 1);
    assert!(!result.stdout.contains("Removal complete."));
    assert!(result.stderr.contains("docs/a.md:4"), "{}", result.stderr);
    assert!(!p.join("kokoronome.config.json").exists());
    assert_eq!(
        fs::read_to_string(p.join("docs/a.md")).unwrap(),
        "# A\n<pre>\n<!-- @code src/a.rs -->\n"
    );
}

#[cfg(unix)]
#[test]
fn symlink_cycle_in_managed_path_terminates_and_is_reported() {
    let project = Project::new();
    project.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]}}"#,
    );
    project.write("src/a.rs", "a\n");
    project.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    // A directory symlink pointing to an ancestor inside a managed path.
    std::os::unix::fs::symlink("..", project.join("docs/loop")).unwrap();
    std::os::unix::fs::symlink("../src", project.join("src/self")).unwrap();

    let (output, value) = project.json(&["validate", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(value["summary"]["complete"], false);
    assert!(codes(&value).contains(&"unsafe-path".to_owned()));

    let (output, value) = project.json(&["unlinked", "--json"]);
    assert_ne!(output.status.code(), Some(0));
    assert_eq!(value["complete"], false);
    assert!(codes(&value).contains(&"unsafe-path".to_owned()));
}

#[test]
fn include_docs_has_no_implicit_exclude() {
    let project = Project::new();
    project.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]},"exclude":{"code":["**/internal/**","docs/**"]}}"#,
    );
    project.write("src/a.rs", "a\n");
    project.write(
        "docs/internal/guide.md",
        "<!-- @code src/a.rs -->\n# Guide\n",
    );

    let (output, value) = project.json(&["links", "docs/internal/guide.md", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{value}");
    assert_eq!(value["complete"], true);
    let nodes = value["nodes"].as_array().unwrap();
    assert!(nodes.iter().any(|n| n["path"] == "docs/internal/guide.md"));
    assert!(nodes.iter().any(|n| n["path"] == "src/a.rs"));
}

#[test]
fn directory_selectors_match_their_recursive_glob() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/nested/deep/b.rs", "b");
    p.write("docs/a.md", "<!-- @code src/nested/deep/b.rs -->\n# A\n");
    for selector in ["src", "src/", "docs", "src/nested", "src/nested/"] {
        let directory = selector.trim_end_matches('/');
        let (o, v) = p.json(&["links", selector, "--json"]);
        let (_, g) = p.json(&["links", &format!("{directory}/**"), "--json"]);
        assert!(o.status.success(), "{selector}");
        assert_eq!(v["nodes"], g["nodes"], "{selector}");
        assert_eq!(v["edges"], g["edges"], "{selector}");
    }
    p.write("vendor/lib/x.rs", "x");
    let (o, v) = p.json(&["links", "vendor", "--json"]);
    let (_, g) = p.json(&["links", "vendor/**", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["nodes"], json!([]));
    assert_eq!(v["nodes"], g["nodes"]);
    for selector in ["src/a.rs/", "none/"] {
        let (o, v) = p.json(&["links", selector, "--json"]);
        assert_eq!(o.status.code(), Some(1), "{selector}");
        assert_eq!(v["complete"], false);
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_kokoronome"))
        .current_dir(&*p)
        .args(["links", "--stdin", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"src/nested/\n")
        .unwrap();
    let o = child.wait_with_output().unwrap();
    assert!(o.status.success());
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    let (_, g) = p.json(&["links", "src/nested/**", "--json"]);
    assert_eq!(v["nodes"], g["nodes"]);
}

#[test]
fn sections_directory_selector_lists_the_recursive_glob_sections() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "# A\n## Child\n");
    p.write("docs/nested/deep.md", "# Deep\n## Inner\n");
    p.write("other/x.md", "# Other\n");
    for selector in ["docs", "docs/"] {
        let (o, v) = p.json(&["links", "--sections", selector, "--json"]);
        let (_, g) = p.json(&["links", "--sections", "docs/**", "--json"]);
        assert!(o.status.success(), "{selector}");
        let ids: Vec<_> = v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_owned())
            .collect();
        assert!(
            ids.contains(&"docs/nested/deep.md#deep/inner".to_owned()),
            "{ids:?}"
        );
        assert!(v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["kind"] == "section"));
        assert_eq!(v["nodes"], g["nodes"], "{selector}");
        assert_eq!(v["edges"], json!([]), "{selector}");
    }
}

#[test]
fn directory_section_selector_reports_a_missing_section() {
    let p = project();
    p.write("docs/a.md", "# A\n");
    let (o, v) = p.json(&["links", "docs/#sec", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    // `dir/#sec` keeps the trailing slash in the reported selector and names
    // the directory as the path; there are no candidates to offer.
    assert_eq!(
        v["diagnostics"],
        json!([{
            "code": "selector",
            "message": "section does not exist: docs/#sec",
            "path": "docs"
        }])
    );
}

// Directory names are taken literally, so a name with glob-reserved characters
// works as a selector even though the equivalent `dir/**` glob is rejected.
#[test]
fn directory_selectors_take_bracketed_names_literally() {
    let p = project();
    p.write("src/[slug]/a.rs", "a");
    for selector in ["src/[slug]", "src/[slug]/"] {
        let (o, v) = p.json(&["links", selector, "--json"]);
        assert!(o.status.success(), "{selector}: {v}");
        let nodes = v["nodes"].as_array().unwrap();
        assert!(
            nodes.iter().any(|n| n["path"] == "src/[slug]/a.rs"),
            "{selector}: {v}"
        );
    }
    let (o, v) = p.json(&["links", "src/[slug]/**", "--json"]);
    assert_eq!(o.status.code(), Some(1), "{v}");
}

#[cfg(unix)]
#[test]
fn symlinked_directory_selectors_keep_their_rejection() {
    use std::os::unix::fs::symlink;
    let p = project();
    p.write("src/a.rs", "a");
    symlink(p.join("src"), p.join("alias")).unwrap();
    for selector in ["alias", "alias/"] {
        let (o, v) = p.json(&["links", selector, "--json"]);
        assert_eq!(o.status.code(), Some(1), "{selector}");
        assert_eq!(v["complete"], false);
    }
}

#[test]
fn links_text_marks_every_selected_code_file_with_its_incoming_sections() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/b.rs", "b");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    // Selected code files come first in path order, each with its incoming
    // sections or an explicit no-link marker; neighbors keep the `->` form.
    let o = p.run(&["links", "src/a.rs", "src/b.rs"]);
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        "src/a.rs\n  <- docs/a.md#a\nsrc/b.rs\n  (no incoming links)\ndocs/a.md#a # A\n  -> src/a.rs\n"
    );
}

#[test]
fn links_without_selectors_keeps_the_whole_project_layout() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    let o = p.run(&["links"]);
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        "docs/a.md#a # A\n  -> src/a.rs\nsrc/a.rs\n"
    );
}

#[test]
fn links_single_file_selection_keeps_the_code_first_layout() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/free.rs", "free");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    let o = p.run(&["links", "src/a.rs"]);
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        "src/a.rs\n  <- docs/a.md#a\ndocs/a.md#a # A\n  -> src/a.rs\n"
    );
    // A selected file with no incoming link says so, not a bare path.
    let o = p.run(&["links", "src/free.rs"]);
    assert!(o.status.success());
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        "src/free.rs\n  (no incoming links)\n"
    );
}

#[test]
fn links_directory_and_glob_selections_mark_the_matched_files() {
    let p = project();
    p.write("src/dir/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/dir/a.rs -->\n# A\n");
    for selector in ["src/dir", "src/dir/", "src/**/*.rs"] {
        let o = p.run(&["links", selector]);
        assert!(o.status.success(), "{selector}");
        assert_eq!(
            String::from_utf8(o.stdout).unwrap(),
            "src/dir/a.rs\n  <- docs/a.md#a\ndocs/a.md#a # A\n  -> src/dir/a.rs\n",
            "{selector}"
        );
    }
}

#[test]
fn links_and_unlinked_json_nodes_have_no_selected_key() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("docs/a.md", "<!-- @code src/a.rs -->\n# A\n");
    for args in [
        vec!["links", "src/a.rs", "--json"],
        vec!["links", "--json"],
        vec!["unlinked", "--json"],
    ] {
        let (o, v) = p.json(&args);
        assert!(o.status.success(), "{args:?}");
        for node in v["nodes"].as_array().unwrap() {
            assert!(node.get("selected").is_none(), "{args:?}: {node}");
        }
    }
}

#[test]
fn unlinked_scopes_results_to_directory_file_and_glob_selectors() {
    let p = project();
    p.write("src/dir/free.rs", "free");
    p.write("src/other.rs", "o");
    p.write("docs/dir/a.md", "# A\n");
    p.write("docs/b.md", "# B\n");
    let ids = |v: &Value| -> Vec<String> {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_owned())
            .collect()
    };
    for selector in ["src/dir", "src/dir/", "src/dir/*.rs"] {
        let (o, v) = p.json(&["unlinked", selector, "--json"]);
        assert!(o.status.success(), "{selector}: {v}");
        assert_eq!(ids(&v), ["src/dir/free.rs"], "{selector}");
    }
    let (o, v) = p.json(&["unlinked", "docs/dir", "--json"]);
    assert!(o.status.success());
    assert_eq!(ids(&v), ["docs/dir/a.md#a"]);
    let (o, v) = p.json(&["unlinked", "src/dir/free.rs", "--json"]);
    assert!(o.status.success());
    assert_eq!(ids(&v), ["src/dir/free.rs"]);
    // Text output prints only items under the selector.
    let o = p.run(&["unlinked", "src/dir"]);
    assert_eq!(String::from_utf8(o.stdout).unwrap(), "src/dir/free.rs\n");
}

#[test]
fn links_shows_a_selected_section_without_links() {
    let p = project();
    p.write("docs/a.md", "# A\n\n## B\n\n# C\n");
    let output = p.run(&["links", "docs/a.md#a/b"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"  docs/a.md#a/b ## B\n");
}

#[test]
fn unlinked_section_selector_prints_only_that_subtree() {
    let p = project();
    p.write("docs/a.md", "# A\n## B\nb body\n## C\nc body\n# D\nd\n");
    let (o, v) = p.json(&["unlinked", "docs/a.md#a/b", "--json"]);
    assert!(o.status.success());
    let ids: Vec<_> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids, ["docs/a.md#a/b"]);
    let o = p.run(&["unlinked", "docs/a.md#a/b"]);
    assert_eq!(
        String::from_utf8(o.stdout).unwrap(),
        "  docs/a.md#a/b ## B\n"
    );
    // When the parent section is linked, the subtree is covered.
    p.write("src/x.rs", "x");
    p.write("docs/a.md", "<!-- @code src/x.rs -->\n# A\n## B\nb body\n");
    let (o, v) = p.json(&["unlinked", "docs/a.md#a/b", "--json"]);
    assert!(o.status.success());
    assert_eq!(v["nodes"], json!([]));
}

#[test]
fn unlinked_stdin_scopes_the_listing_and_empty_stdin_empties_it() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("src/b.rs", "b");
    let (o, v) = stdin_json(
        &p,
        &["unlinked", "--stdin", "--json"],
        "src/a.rs\n\nsrc/b.rs\n",
    );
    assert!(o.status.success());
    let ids: Vec<_> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids, ["src/a.rs", "src/b.rs"]);
    // Empty stdin is an explicit empty selection, not a whole-project request.
    let (o, v) = stdin_json(&p, &["unlinked", "--stdin", "--json"], "");
    assert!(o.status.success());
    assert_eq!(v["nodes"], json!([]));
    // /dev/null stdin does not block either.
    let o = p.run(&["unlinked", "--stdin"]);
    assert!(o.status.success());
    assert!(o.stdout.is_empty());
}

#[test]
fn unlinked_selector_errors_exit_1_and_ignore_unmanaged_skips() {
    let p = project();
    p.write("src/a.rs", "a");
    p.write("tool/x.py", "unmanaged\n");
    let (o, v) = p.json(&["unlinked", "tool/x.py", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "selector");
    assert!(v["diagnostics"][0]["message"]
        .as_str()
        .unwrap()
        .contains("file is not a discovered managed file: tool/x.py"));
    // Usable results alongside an error still exit 1, never the links-only 2.
    let (o, v) = p.json(&["unlinked", "src/a.rs", "tool/x.py", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(v["nodes"].to_string().contains("src/a.rs"));
    let (o, v) = p.json(&["unlinked", "tool/x.py", "--ignore-unmanaged", "--json"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(v["nodes"], json!([]));
    // A missing section on a managed file keeps its candidate IDs.
    p.write("docs/a.md", "# A\n");
    let (o, v) = p.json(&["unlinked", "docs/a.md#nope", "--json"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "selector");
    assert_eq!(v["diagnostics"][0]["candidates"], json!(["docs/a.md#a"]));
}

#[test]
fn unlinked_file_selection_includes_the_preamble_but_a_section_does_not() {
    let p = project();
    p.write("docs/plain.md", "Headingless body\n");
    p.write("docs/mixed.md", "Preamble\n# Sec\nbody\n");
    let ids = |v: &Value| -> Vec<String> {
        v["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let (o, v) = p.json(&["unlinked", "docs/plain.md", "--json"]);
    assert!(o.status.success());
    assert_eq!(ids(&v), ["docs/plain.md#@preamble"]);
    let (o, v) = p.json(&["unlinked", "docs/mixed.md", "--json"]);
    assert!(o.status.success());
    assert_eq!(ids(&v), ["docs/mixed.md#@preamble", "docs/mixed.md#sec"]);
    let (o, v) = p.json(&["unlinked", "docs/mixed.md#sec", "--json"]);
    assert!(o.status.success());
    assert_eq!(ids(&v), ["docs/mixed.md#sec"]);
}

#[test]
fn unlinked_rejects_links_only_flags() {
    let p = project();
    for args in [
        vec!["unlinked", "--sections"],
        vec!["unlinked", "--include-content"],
    ] {
        let o = p.run(&args);
        assert_eq!(o.status.code(), Some(3), "{args:?}");
        assert!(o.stdout.is_empty(), "{args:?}");
        assert!(!o.stderr.is_empty(), "{args:?}");
    }
}

#[cfg(unix)]
#[test]
fn discovery_prunes_unmanaged_subtrees_before_io() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let p = Project::new();
    p.write("packages/a/src/a.rs", "a");
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["packages/*/src"],"extensions":[".rs"]},"docs":[]}}"#,
    );
    let unmanaged = p.join("packages/a/unmanaged");
    fs::create_dir_all(&unmanaged).unwrap();
    symlink("/nonexistent", unmanaged.join("link")).unwrap();
    fs::set_permissions(&unmanaged, fs::Permissions::from_mode(0o0)).unwrap();
    let (o, v) = p.json(&["unlinked", "--json"]);
    fs::set_permissions(&unmanaged, fs::Permissions::from_mode(0o700)).unwrap();
    assert!(o.status.success(), "{v}");
    assert!(v.to_string().contains("packages/a/src/a.rs"));
}

#[test]
fn diagnostics_are_ordered_by_path_line_code_and_message() {
    let p = project();
    let broken = "<!-- @code src/none.rs -->\n# A\n";
    p.write("docs/b.md", broken);
    p.write(
        "docs/a.md",
        &format!("{broken}{}<!-- @code src/late.rs -->\n", "\n".repeat(8)),
    );
    let (o, v) = p.json(&[
        "links",
        "--json",
        "docs/b.md#z",
        "docs/a.md#z",
        "docs/a.md#y",
    ]);
    let found: Vec<_> = v["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| json!([d["path"], d["line"], d["code"], d["message"]]))
        .collect();
    let missing = "target is not a discovered code file: src/none.rs";
    assert_eq!(
        found,
        [
            json!([
                "docs/a.md",
                null,
                "selector",
                "section does not exist: docs/a.md#y"
            ]),
            json!([
                "docs/a.md",
                null,
                "selector",
                "section does not exist: docs/a.md#z"
            ]),
            json!(["docs/a.md", 1, "link", missing]),
            json!([
                "docs/a.md",
                11,
                "annotation",
                "DanglingAnnotation: src/late.rs"
            ]),
            json!([
                "docs/b.md",
                null,
                "selector",
                "section does not exist: docs/b.md#z"
            ]),
            json!(["docs/b.md", 1, "link", missing]),
        ]
    );
    let stderr = String::from_utf8(o.stderr).unwrap();
    assert!(
        stderr.contains(&format!("\ndocs/a.md:1: link: {missing}\n")),
        "{stderr}"
    );
    // The three problems in the files, without those of the selectors.
    let (_, v) = p.json(&["validate", "--json"]);
    assert_eq!(v["summary"]["errors"], 3);
}

#[test]
fn unlinked_text_indents_each_level_of_children() {
    let p = project();
    p.write("docs/a.md", "# A\n## B\n### C\n");
    let output = p.run(&["unlinked"]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "docs/a.md#a # A\n  docs/a.md#a/b ## B\n    docs/a.md#a/b/c ### C\n"
    );
}

#[test]
fn init_force_replaces_an_edited_skill() {
    let p = Project::new();
    let skill = ".agents/skills/kokoronome/SKILL.md";
    assert!(p.run(&["init", "--yes"]).status.success());
    let installed = fs::read_to_string(p.join(skill)).unwrap();
    p.write(skill, "edited");
    assert!(p.run(&["init", "--yes"]).status.success());
    assert_eq!(fs::read_to_string(p.join(skill)).unwrap(), "edited");
    assert!(p.run(&["init", "--yes", "--force"]).status.success());
    assert_eq!(fs::read_to_string(p.join(skill)).unwrap(), installed);
}

#[test]
fn lines_of_nodes_cover_exactly_their_source() {
    let p = project();
    p.write("docs/a.md", "# A\n\n## B\ntext\n# C");
    p.write("src/a.rs", "one\ntwo\n");
    p.write("src/empty.rs", "");
    let (_, v) = p.json(&["links", "--json"]);
    let lines: Vec<_> = v["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| json!([n["id"], n["line"], n["end_line"]]))
        .collect();
    assert_eq!(
        lines,
        [
            json!(["docs/a.md#a", 1, 4]),
            json!(["docs/a.md#a/b", 3, 4]),
            json!(["docs/a.md#c", 5, 5]),
            json!(["src/a.rs", 1, 2]),
            json!(["src/empty.rs", 1, 1]),
        ]
    );
}

#[test]
fn content_text_ends_each_block_with_one_newline() {
    let p = project();
    p.write("src/a.rs", "ends\n");
    p.write("src/b.rs", "does not");
    let output = p.run(&["links", "--include-content"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let (_, contents) = text.split_once("\nContents\n").unwrap();
    assert_eq!(contents, "src/a.rs:1-1\nends\nsrc/b.rs:1-1\ndoes not\n");
}

// APFS rejects invalid UTF-8 filenames before discovery can observe them.
#[cfg(target_os = "linux")]
#[test]
fn two_names_that_print_alike_are_two_errors() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let p = project();
    fs::create_dir(p.join("docs")).unwrap();
    for name in [b"\xfe.md", b"\xff.md"] {
        fs::write(p.join("docs").join(OsStr::from_bytes(name)), "").unwrap();
    }
    let (_, v) = p.json(&["validate", "--json"]);
    assert_eq!(v["summary"]["errors"], 2);
    assert_eq!(v["diagnostics"].as_array().unwrap().len(), 2);
}

#[test]
fn repeated_headings_are_numbered_in_order() {
    let p = project();
    p.write("docs/a.md", "# A\n# A\n# A\n# A\n");
    let output = p.run(&["links", "--sections"]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "docs/a.md#a # A\ndocs/a.md#a-2 # A\ndocs/a.md#a-3 # A\ndocs/a.md#a-4 # A\n"
    );
}

#[test]
fn content_of_adjacent_sections_stays_in_separate_blocks() {
    let p = project();
    p.write("docs/a.md", "# A\n# B\n## C\n");
    let (_, v) = p.json(&["links", "--sections", "--include-content", "--json"]);
    let blocks: Vec<_> = v["contents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| json!([b["id"], b["text"]]))
        .collect();
    assert_eq!(
        blocks,
        [
            json!(["docs/a.md:1-1", "# A\n"]),
            json!(["docs/a.md:2-3", "# B\n## C\n"]),
        ]
    );
}

#[test]
fn an_unlinked_preamble_ends_before_the_first_heading() {
    let p = project();
    p.write("docs/a.md", "one\ntwo\n# A\n");
    let (_, v) = p.json(&["unlinked", "--json"]);
    let preamble = &v["nodes"][0];
    assert_eq!(preamble["id"], "docs/a.md#@preamble");
    assert_eq!(preamble["end_line"], 2);
    assert_eq!(
        preamble["regions"],
        json!([{"start_line": 1, "end_line": 2}])
    );
}

#[test]
fn two_spellings_of_a_broken_selector_are_one_error() {
    let p = project();
    let absolute = fs::canonicalize(&*p).unwrap().join("none.rs");
    let args = ["links", "--json", "none.rs", absolute.to_str().unwrap()];
    let (_, v) = p.json(&args);
    assert_eq!(v["diagnostics"].as_array().unwrap().len(), 1, "{v}");
}
