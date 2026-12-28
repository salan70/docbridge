//! Properties that hold for every project, checked on random ones.
//!
//! The seed is fixed, so a pull request fails only for its own change. To look
//! further, set `PROPTEST_RNG_SEED` to another number and `PROPTEST_CASES` to a
//! larger one.
mod common;

use common::Project;
use kokoronome::{
    lifecycle::{apply_deinit, init, plan_deinit, InitOptions},
    markdown::parse,
};
use proptest::{
    prelude::*,
    sample::select,
    test_runner::{Config, RngSeed},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::Command,
};

const CONFIG: &str = "kokoronome.config.json";
const DOCS: [&str; 2] = ["docs/a.md", "docs/deep/b.md"];
const CODE: [&str; 3] = ["src/a.rs", "src/b.rs", "src/deep/c.rs"];

type Files = BTreeMap<String, String>;

fn config(cases: u32) -> Config {
    let mut config = Config {
        failure_persistence: None,
        ..Config::default()
    };
    if config.rng_seed == RngSeed::Random {
        config.rng_seed = RngSeed::Fixed(0);
    }
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = cases;
    }
    config
}

fn document() -> impl Strategy<Value = String> {
    let line = prop_oneof![
        3 => select(vec![
            "<!-- @code src/a.rs -->",
            "<!-- @code src/b.rs -->",
            "<!-- @code src/deep/c.rs -->",
            "<!-- @code src/missing.rs -->",
            "<!-- @code ../outside.rs -->",
        ]),
        3 => select(vec!["# A", "# B", "## A", "## 日本語", "### !"]),
        2 => select(vec!["", "text", "`<!--`", "<!--", "-->", "```", "<pre>", "</pre>"]),
    ];
    let end = select(vec!["\n", "\n", "\r\n"]);
    (prop::collection::vec(line, 0..12), end, any::<bool>()).prop_map(|(lines, end, last)| {
        let text = lines.join(end);
        if last && !text.is_empty() {
            text + end
        } else {
            text
        }
    })
}

/// Both documents, and some of the code files.
fn project() -> impl Strategy<Value = Files> {
    let code = prop::option::weighted(0.8, select(vec!["", "one\n", "two\nlines"]));
    ([document(), document()], [code.clone(), code.clone(), code]).prop_map(|(docs, code)| {
        let docs = DOCS.into_iter().zip(docs.map(Some));
        let code = CODE
            .into_iter()
            .zip(code.map(|text| text.map(String::from)));
        docs.chain(code)
            .filter_map(|(path, text)| Some((path.to_owned(), text?)))
            .collect()
    })
}

fn write(p: &Project, files: &Files) {
    p.write(
        CONFIG,
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]}}"#,
    );
    for (path, text) in files {
        p.write(path, text);
    }
}

/// Every file below `dir`, by path relative to `root`.
fn read(root: &Path, dir: &Path, files: &mut Files) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read(root, &path, files);
        } else {
            let name = path.strip_prefix(root).unwrap().to_str().unwrap();
            files.insert(name.replace('\\', "/"), fs::read_to_string(&path).unwrap());
        }
    }
}

/// `text` without the lines that the parser reads as annotations of a path in
/// the project.
fn without_annotations(text: &str) -> String {
    let document = parse(text);
    let attached = document.sections.iter().flat_map(|s| &s.annotations);
    let removed: BTreeSet<_> = attached
        .chain(document.diagnostics.iter().map(|d| &d.annotation))
        .filter(|annotation| annotation.target.starts_with("src/"))
        .map(|annotation| annotation.line)
        .collect();
    let lines = text.split_inclusive('\n').zip(1..);
    lines
        .filter(|(_, number)| !removed.contains(number))
        .map(|(line, _)| line)
        .collect()
}

fn list<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().unwrap()
}

/// The (section, code file) pairs of `links --json`.
fn edges(graph: &Value) -> BTreeSet<(String, String)> {
    let text = |value: &Value| value.as_str().unwrap().to_owned();
    list(graph, "edges")
        .iter()
        .map(|edge| (text(&edge["source"]), text(&edge["target"])))
        .collect()
}

fn git(p: &Project, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(&**p)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.org"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}: {output:?}");
}

proptest! {
    #![proptest_config(config(100))]

    #[test]
    fn init_and_deinit_remove_exactly_the_annotations(mut files in project(), claude: bool) {
        let p = Project::new();
        write(&p, &files);
        let options = InitOptions { yes: true, claude, ..Default::default() };
        prop_assert_eq!(init(&p, &options, &mut |_| false).code, 0);
        let removal = apply_deinit(&plan_deinit(&p).unwrap());

        let mut after = Files::new();
        read(&p, &p, &mut after);
        for path in DOCS {
            files.insert(path.to_owned(), without_annotations(&files[path]));
        }
        prop_assert_eq!(after, files, "{}", removal.stdout);
    }

    #[test]
    fn every_parsed_annotation_is_a_link_or_a_diagnostic(files in project()) {
        let p = Project::new();
        write(&p, &files);
        let (_, all) = p.json(&["links", "--json", "--include-content"]);

        let annotations: usize = DOCS
            .iter()
            .map(|path| {
                let document = parse(&files[*path]);
                let attached = document.sections.iter().map(|s| s.annotations.len());
                attached.sum::<usize>() + document.diagnostics.len()
            })
            .sum();
        prop_assert_eq!(list(&all, "edges").len() + list(&all, "diagnostics").len(), annotations);

        for node in list(&all, "nodes") {
            let block = list(&all, "contents")
                .iter()
                .find(|block| block["id"] == node["content"]["block"])
                .unwrap();
            let lines = |value: &Value, key: &str| usize::try_from(value[key].as_u64().unwrap()).unwrap();
            let (first, last) = (lines(node, "line"), lines(node, "end_line"));
            let offset = lines(block, "start_line");
            let source: Vec<_> = files[node["path"].as_str().unwrap()].split_inclusive('\n').collect();
            let shown: Vec<_> = block["text"].as_str().unwrap().split_inclusive('\n').collect();
            // An empty file has no line, but its node still names line 1.
            if !source.is_empty() {
                prop_assert_eq!(&source[first - 1..last], &shown[first - offset..=last - offset]);
            }
        }

        let (_, one) = p.json(&["links", "--json", "--ignore-unmanaged", CODE[0]]);
        let mut expected = edges(&all);
        expected.retain(|(_, target)| target == CODE[0]);
        prop_assert_eq!(edges(&one), expected);
    }
}

proptest! {
    // Each case runs Git many times.
    #![proptest_config(config(10))]

    #[test]
    fn a_staged_review_equals_the_review_of_its_commit(
        mut before in project(),
        targets in [select(&CODE[..]), select(&CODE[..])],
        mut after in project(),
        keep: [bool; 2],
    ) {
        // Without this, few documents would link to changed code.
        for (path, target) in DOCS.into_iter().zip(targets) {
            let text = format!("# Linked\n<!-- @code {target} -->\n{}", before[path]);
            before.insert(path.to_owned(), text);
        }
        for (path, _) in DOCS.iter().zip(keep).filter(|(_, keep)| *keep) {
            after.insert((*path).to_owned(), before[*path].clone());
        }
        let p = Project::new();
        git(&p, &["init", "-q"]);
        write(&p, &before);
        git(&p, &["add", "."]);
        git(&p, &["commit", "-qm", "before"]);
        for path in before.keys() {
            fs::remove_file(p.join(path)).unwrap();
        }
        write(&p, &after);
        git(&p, &["add", "-A"]);
        let (_, staged) = p.json(&["review", "--staged", "--json"]);
        let (_, graph) = p.json(&["links", "--json"]);
        git(&p, &["commit", "-qm", "after", "--allow-empty"]);
        let (_, committed) = p.json(&["review", "--base", "HEAD^", "--json"]);
        prop_assert_eq!(&staged, &committed);

        // In an unchanged document, every link to changed code is reported.
        for path in DOCS.iter().filter(|path| before[**path] == after[**path]) {
            let section = format!("{path}#");
            let mut expected = edges(&graph);
            expected.retain(|(source, target)| {
                source.starts_with(&section) && before.get(target) != after.get(target)
            });
            let reported: BTreeSet<_> = list(&staged, "candidates")
                .iter()
                .filter(|candidate| candidate["path"] == **path)
                .flat_map(|candidate| {
                    let id = candidate["id"].as_str().unwrap();
                    list(candidate, "changed_code")
                        .iter()
                        .map(move |code| (id.to_owned(), code.as_str().unwrap().to_owned()))
                })
                .collect();
            prop_assert_eq!(reported, expected);
        }
    }
}
