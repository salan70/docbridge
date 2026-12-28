mod common;

use common::Project;
use serde_json::json;
use std::process::{Command, Output};

const DOC: &str = "docs/limits.md";
const LINKS: &str = "<!-- @code src/upload.rs -->\n<!-- @code src/storage.rs -->\n";
const BODY: &str = "# Quotas\nTen uploads.\n# Timeouts\nOne minute.\n";

fn run_git(p: &Project, args: &[&str]) -> Output {
    Command::new("git")
        .current_dir(&**p)
        .args([
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.org",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .output()
        .unwrap()
}

fn git(p: &Project, args: &[&str]) {
    let output = run_git(p, args);
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn repo() -> Project {
    let p = Project::new();
    git(&p, &["init", "-q"]);
    p.write(
        "kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]}}"#,
    );
    p.write(DOC, &format!("{LINKS}{BODY}"));
    p.write("src/upload.rs", "old\n");
    p.write("src/storage.rs", "old\n");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "base"]);
    p
}

#[test]
fn staged_review_uses_only_index_and_groups_changed_code_by_section() {
    let p = repo();
    p.write("src/upload.rs", "new\n");
    p.write("src/storage.rs", "new\n");
    p.write(
        DOC,
        &format!("intro\n{LINKS}{}", BODY.replace("One", "Two")),
    );
    git(&p, &["add", "."]);
    p.write(DOC, "unstaged\n");
    p.write("kokoronome.config.json", "invalid");
    p.write("src/upload.rs", "old\n");
    let (out, v) = p.json(&["review", "--staged", "--json", "--include-content"]);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(
        v,
        json!({
            "complete": true, "diagnostics": [],
            "candidates": [{
                "id": "docs/limits.md#quotas", "path": DOC, "line": 4, "end_line": 5,
                "changed_code": ["src/storage.rs", "src/upload.rs"],
                "content": "# Quotas\nTen uploads.\n"
            }]
        })
    );
    let out = p.run(&["review", "--staged"]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("docs/limits.md#quotas") && text.contains("src/upload.rs"));
    assert!(!text.contains("Ten uploads"));
}

#[test]
fn branch_review_ignores_index_and_staged_deletion_of_section_text_counts_as_edit() {
    let p = repo();
    p.write("src/upload.rs", "new\n");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "code"]);
    p.write("src/storage.rs", "new\n");
    p.write(
        DOC,
        &format!("{LINKS}{}", BODY.replace("Ten uploads.\n", "")),
    );
    git(&p, &["add", "."]);
    let (out, v) = p.json(&["review", "--base", "HEAD^", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(v["candidates"][0]["changed_code"], json!(["src/upload.rs"]));
    assert!(v["candidates"][0].get("content").is_none());
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(v["candidates"], json!([]));
}

#[test]
fn empty_and_unrelated_changes_succeed_but_broken_links_are_incomplete() {
    let p = repo();
    let args = ["review", "--staged", "--json"];
    for name in [None, Some("README.md"), Some("src/unrelated.rs")] {
        if let Some(name) = name {
            p.write(name, "unrelated");
            git(&p, &["add", "."]);
        }
        let (out, v) = p.json(&args);
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(v["candidates"], json!([]));
    }
    git(&p, &["rm", "src/storage.rs"]);
    let (out, v) = p.json(&args);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    assert_eq!(v["diagnostics"][0]["code"], "link");
}

#[test]
fn review_limits_git_paths_to_a_nested_project_and_uses_its_config() {
    let p = repo();
    p.write(
        "sub/kokoronome.config.json",
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]}}"#,
    );
    p.write("sub/docs/limits.md", &format!("{LINKS}{BODY}"));
    p.write("sub/src/upload.rs", "before");
    p.write("sub/src/storage.rs", "before");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "nested"]);
    p.write("sub/src/storage.rs", "after");
    git(&p, &["add", "."]);
    let (out, v) = p.json(&["review", "--root", "sub", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(
        v["candidates"][0]["changed_code"],
        json!(["src/storage.rs"])
    );
}

#[cfg(unix)]
#[test]
fn review_rejects_a_staged_symlink_even_if_the_worktree_has_a_regular_file() {
    let p = repo();
    std::os::unix::fs::symlink("somewhere", p.join("src/alias")).unwrap();
    git(&p, &["add", "."]);
    std::fs::remove_file(p.join("src/alias")).unwrap();
    p.write("src/alias", "unstaged");
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{v}");
    assert_eq!(v["complete"], false);
    assert_eq!(v["diagnostics"][0]["path"], "src/alias");
}

#[test]
fn renumbered_parents_match_only_unambiguous_children() {
    let p = repo();
    let original = format!("# API\n## Limits\n{LINKS}### Quotas\nTen uploads.\n");
    p.write(DOC, &original);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "nested headings"]);
    p.write("src/upload.rs", "new\n");
    for (prefix, expected) in [
        ("# API\nOther limits.\n", 1),
        ("# API\n## Limits\n### Quotas\nTen uploads.\n", 0),
    ] {
        p.write(DOC, &format!("{prefix}{original}"));
        git(&p, &["add", "."]);
        let (out, v) = p.json(&["review", "--staged", "--json"]);
        assert!(out.status.success(), "{v}");
        assert_eq!(v["candidates"].as_array().unwrap().len(), expected, "{v}");
        if expected == 1 {
            assert_eq!(
                v["candidates"][0]["id"],
                "docs/limits.md#api-2/limits/quotas"
            );
        }
    }
}

#[test]
fn sibling_insertions_can_renumber_an_unchanged_section() {
    let p = repo();
    p.write("src/upload.rs", "changed");
    p.write(DOC, &format!("# Quotas\nOther limits.\n{LINKS}{BODY}"));
    git(&p, &["add", "."]);
    let (_, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(v["candidates"][0]["id"], "docs/limits.md#quotas-2");
}

#[test]
fn sections_with_equal_titles_and_text_are_matched_by_id() {
    let p = repo();
    let pair = format!("{LINKS}# Limit\nTen.\n{LINKS}# Limit\nTen.\n");
    p.write(DOC, &format!("# Top\nintro\n{pair}"));
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "equal sections"]);
    p.write(DOC, &format!("# Top\nedited\n{pair}"));
    p.write("src/upload.rs", "changed");
    git(&p, &["add", "."]);
    let (_, v) = p.json(&["review", "--staged", "--json"]);
    let candidates = v["candidates"].as_array().unwrap();
    let ids: Vec<_> = candidates.iter().map(|c| &c["id"]).collect();
    assert_eq!(ids, ["docs/limits.md#limit", "docs/limits.md#limit-2"]);
}

#[test]
fn text_output_ends_each_content_with_one_newline() {
    let p = repo();
    p.write(DOC, &format!("{LINKS}# Quotas\nTen.\n{LINKS}# End\nOne."));
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "no final newline"]);
    p.write("src/upload.rs", "changed");
    git(&p, &["add", "."]);
    let out = p.run(&["review", "--staged", "--include-content"]);
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        "docs/limits.md#end (lines 7-8)\n  -> src/upload.rs\n# End\nOne.\n\
         docs/limits.md#quotas (lines 3-4)\n  -> src/upload.rs\n# Quotas\nTen.\n"
    );
}

#[test]
fn the_old_content_of_code_is_not_read() {
    let p = repo();
    p.write("src/upload.rs", "binary\0");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "unreadable code"]);
    p.write("src/upload.rs", "text");
    git(&p, &["add", "."]);
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{v}");
    assert_eq!(v["candidates"][0]["changed_code"], json!(["src/upload.rs"]));
}

#[test]
fn editing_the_next_sections_annotations_keeps_the_previous_section() {
    let p = repo();
    p.write("src/upload.rs", "changed");
    p.write(
        DOC,
        &format!(
            "{LINKS}{}",
            BODY.replace("# Timeouts", "<!-- @code src/storage.rs -->\n# Timeouts")
        ),
    );
    git(&p, &["add", "."]);
    let (_, v) = p.json(&["review", "--staged", "--json", "--include-content"]);
    assert_eq!(v["candidates"][0]["content"], "# Quotas\nTen uploads.\n");
    assert_eq!(v["candidates"][0]["end_line"], 4);
}

#[test]
fn ignores_non_utf8_paths_outside_managed_directories() {
    use std::{io::Write, process::Stdio};
    let p = repo();
    let oid = Command::new("git")
        .current_dir(&*p)
        .args(["rev-parse", "HEAD:src/upload.rs"])
        .output()
        .unwrap();
    let mut child = Command::new("git")
        .current_dir(&*p)
        .args(["update-index", "-z", "--index-info"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    write!(
        input,
        "100644 {}\t",
        String::from_utf8(oid.stdout).unwrap().trim()
    )
    .unwrap();
    input.write_all(b"other-\xff\0").unwrap();
    drop(input);
    assert!(child.wait().unwrap().success());
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{v}");
}

#[test]
fn intent_to_add_does_not_satisfy_a_staged_link() {
    let p = repo();
    p.write("src/planned.rs", "not staged");
    git(&p, &["add", "-N", "src/planned.rs"]);
    p.write(
        DOC,
        &format!("<!-- @code src/planned.rs -->\n{LINKS}{BODY}"),
    );
    git(&p, &["add", DOC]);
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{v}");
    assert_eq!(v["diagnostics"][0]["code"], "link");
}

#[test]
fn unreadable_baseline_preserves_other_results_and_target_diagnostics() {
    let p = repo();
    p.write("docs/repaired.md", "binary\0");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "unreadable baseline"]);
    p.write(
        "docs/repaired.md",
        "<!-- @code src/missing.rs -->\n# Repaired\n",
    );
    p.write("src/upload.rs", "changed");
    git(&p, &["add", "."]);
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["candidates"][0]["id"], "docs/limits.md#quotas");
    let diagnostics = v["diagnostics"].as_array().unwrap();
    assert!(diagnostics.iter().any(|d| d["code"] == "link"));
    assert!(diagnostics
        .iter()
        .any(|d| d["path"] == "docs/repaired.md" && d["code"] == "read-file"));
}

#[test]
fn invalid_staged_configuration_keeps_its_diagnostic() {
    let p = repo();
    p.write("kokoronome.config.json", "invalid");
    git(&p, &["add", "."]);
    let (out, v) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["diagnostics"][0]["code"], "configuration");
    assert_eq!(v["diagnostics"][0]["path"], "kokoronome.config.json");
}

#[test]
fn review_requires_exactly_one_comparison_and_reports_missing_revisions() {
    let p = repo();
    for args in [
        vec!["review"],
        vec!["review", "--staged", "--base", "HEAD"],
        vec!["review", "--base", "--help"],
        vec!["review", "--staged", "--staged"],
    ] {
        assert_eq!(p.run(&args).status.code(), Some(3));
    }
    let (out, v) = p.json(&["review", "--base", "no-such-branch", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(v["complete"], false);
    assert!(!v["diagnostics"].as_array().unwrap().is_empty());
}

#[test]
fn submodules_are_ignored() {
    let p = repo();
    let entry = format!("160000,{},vendor", "a".repeat(40));
    git(&p, &["update-index", "--add", "--cacheinfo", &entry]);
    let (output, value) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{value}");
    git(&p, &["commit", "-qm", "submodule"]);
    let (output, value) = p.json(&["review", "--base", "HEAD", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{value}");
}

#[test]
fn an_unmerged_entry_is_an_error() {
    let p = repo();
    git(&p, &["branch", "other"]);
    p.write("src/upload.rs", "ours\n");
    git(&p, &["commit", "-qam", "ours"]);
    git(&p, &["checkout", "-q", "other"]);
    p.write("src/upload.rs", "theirs\n");
    git(&p, &["commit", "-qam", "theirs"]);
    // Git exits 1 for a conflict and 128 for a merge that it could not start.
    assert_eq!(run_git(&p, &["merge", "-q", "-"]).status.code(), Some(1));
    let (output, value) = p.json(&["review", "--staged", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(value["diagnostics"][0]["message"], "unmerged index entries");
}

#[test]
fn a_damaged_blob_reports_the_error_that_git_printed() {
    let p = repo();
    // Random-looking text, so that half of the object still has a valid start.
    let mut state = 1u32;
    let text: String = (0..200_000)
        .map(|_| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            char::from(b'a' + (state >> 24) as u8 % 26)
        })
        .collect();
    p.write("src/upload.rs", &text);
    git(&p, &["add", "."]);
    let id = run_git(&p, &["rev-parse", ":src/upload.rs"]).stdout;
    let id = String::from_utf8(id).unwrap();
    let object = p.join(format!(".git/objects/{}/{}", &id[..2], id[2..].trim()));
    let bytes = std::fs::read(&object).unwrap();
    // Git makes objects read-only, and Windows does not delete such a file.
    std::fs::rename(&object, p.join("object")).unwrap();
    std::fs::write(&object, &bytes[..bytes.len() / 2]).unwrap();
    let output = p.run(&["review", "--staged"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("git cat-file failed: "), "{stderr}");
    assert!(stderr.contains(id.trim()), "{stderr}");
}
