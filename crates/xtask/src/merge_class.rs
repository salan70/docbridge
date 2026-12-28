//! Decides whether an agent may merge a change or the owner must approve it.
//! It judges only what Git records; the reviewer judges the rest. See
//! docs/contributing/merging.md.
use crate::Runner;
use std::{collections::BTreeSet, path::Path};

/// Paths that need the owner. An entry that ends in `/` covers a directory.
const OWNER: [(&str, &[&str]); 5] = [
    (
        "defines a check or an agent rule",
        &[
            ".agents/",
            ".cargo/",
            ".claude/",
            ".codex/",
            ".envrc",
            ".gitattributes",
            ".githooks/",
            ".github/",
            ".gitignore",
            ".oxfmtrc.json",
            ".rumdl.toml",
            "AGENTS.md",
            "CLAUDE.md",
            "crates/xtask/",
            "docs/contributing/README.md",
            "docs/contributing/merging.md",
            "flake.lock",
            "flake.nix",
            "justfile",
            "kokoronome.config.json",
            "rust-toolchain.toml",
            "tool/",
        ],
    ),
    (
        "decides which user files change",
        &[
            "crates/kokoronome/src/cli_lifecycle.rs",
            "crates/kokoronome/src/config.rs",
            "crates/kokoronome/src/lifecycle.rs",
            "crates/kokoronome/src/main.rs",
            "crates/kokoronome/src/markdown.rs",
            "crates/kokoronome/src/paths.rs",
        ],
    ),
    (
        "sets dependencies, lints, or the version",
        &["Cargo.lock", "Cargo.toml", "crates/kokoronome/Cargo.toml"],
    ),
    ("defines the release", &["docs/contributing/releasing.md"]),
    (
        "sets the security policy or the license",
        &["LICENSE", "SECURITY_MODEL.md"],
    ),
];

/// Every other path that an agent may change, as a prefix and a suffix. A path
/// in neither list needs the owner, such as a tool configuration in a source directory.
const AGENT: [(&str, &str); 8] = [
    ("CHANGELOG", ".md"),
    ("README", ".md"),
    ("crates/kokoronome/guides/", ".md"),
    ("crates/kokoronome/src/", ".rs"),
    ("crates/kokoronome/tests/", ".rs"),
    ("crates/kokoronome/tests/public_contract", ".txt"),
    ("docs/contributing/architecture", ".md"),
    ("docs/specs/", ".md"),
];

/// Files that hold the public contract. A new line extends it; a removed or
/// changed line can break a user.
const CONTRACT: [&str; 2] = [
    "crates/kokoronome/tests/public_contract.rs",
    "crates/kokoronome/tests/public_contract.txt",
];

const SUPPRESSIONS: [&str; 11] = [
    "#[allow(",
    "#![allow(",
    "#[expect(",
    "#![expect(",
    "#[ignore",
    "cfg_attr(",
    "rustfmt::skip",
    "rumdl-disable",
    "markdownlint-disable",
    "oxfmt-ignore",
    "prettier-ignore",
];

/// Returns `agent`, or `owner` followed by one reason per line.
pub fn classify(
    root: &Path,
    base: &str,
    head: &str,
    runner: &mut impl Runner,
) -> Result<String, String> {
    let mut git = |args: &[&str]| {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let reply = runner.run(Path::new("git"), &args, root)?;
        if reply.code == 0 {
            Ok(reply.out)
        } else {
            Err(format!("git {} failed: {}", args[0], reply.err.trim()))
        }
    };
    let mut commit = |name: &str| {
        let name = format!("{name}^{{commit}}");
        git(&["rev-parse", "--verify", "--end-of-options", &name]).map(|id| id.trim().to_owned())
    };
    let (base, head) = (commit(base)?, commit(head)?);
    if git(&["merge-base", &base, &head])?.trim() != base {
        return Err("the head does not contain the base; merge the base into it first".into());
    }

    let mut reasons = BTreeSet::new();
    let raw = git(&["diff", "--raw", "--no-renames", "-z", &base, &head])?;
    let mut fields = raw.split_terminator('\0');
    while let (Some(entry), Some(path)) = (fields.next(), fields.next()) {
        reasons.extend(path_reason(path).map(|reason| format!("{path}: {reason}")));
        let modes = entry.trim_start_matches(':').split(' ').take(2);
        if modes
            .into_iter()
            .any(|mode| !["000000", "100644"].contains(&mode))
        {
            reasons.insert(format!("{path}: is not an ordinary file"));
        }
        if entry.ends_with('D') && path.contains("/tests/") {
            reasons.insert(format!("{path}: deletes a test file"));
        }
    }
    if raw.is_empty() {
        return Err("the head changes nothing".into());
    }

    let patch = git(&[
        "diff",
        "--no-renames",
        "--no-ext-diff",
        "--no-textconv",
        "--no-color",
        "--text",
        "-U0",
        &base,
        &head,
        "--",
        "*.rs",
        "*.md",
    ])?;
    let mut tests = 0;
    for line in patch.lines() {
        if let Some(added) = line.strip_prefix('+') {
            tests += i32::from(added.trim() == "#[test]");
            if SUPPRESSIONS.iter().any(|text| added.contains(text)) {
                reasons.insert(format!("adds a suppression: {}", added.trim()));
            }
        } else if let Some(removed) = line.strip_prefix('-') {
            tests -= i32::from(removed.trim() == "#[test]");
            if removed.contains("#![deny(") || removed.contains("#![forbid(") {
                reasons.insert(format!("removes a lint: {}", removed.trim()));
            }
        }
    }
    if tests < 0 {
        reasons.insert(format!("removes {} more tests than it adds", -tests));
    }

    let counts = ["diff", "--no-renames", "--numstat", &base, &head, "--"];
    for line in git(&[&counts[..], &CONTRACT].concat())?.lines() {
        let mut fields = line.split('\t').skip(1);
        if let (Some(removed), Some(path)) = (fields.next(), fields.next()) {
            if removed != "0" {
                reasons.insert(format!(
                    "{path}: removes {removed} lines of the public contract"
                ));
            }
        }
    }

    let range = format!("{base}..{head}");
    let messages = git(&["log", "-z", "--format=%B", &range])?;
    for message in messages.split('\0') {
        let subject = message.lines().next().unwrap_or_default();
        let kind = subject.split_once(": ").map_or("", |(kind, _)| kind);
        if kind.ends_with('!') || message.contains("BREAKING CHANGE") {
            reasons.insert(format!("breaking change: {subject}"));
        }
    }

    if reasons.is_empty() {
        return Ok("agent".into());
    }
    let reasons = reasons.into_iter().collect::<Vec<_>>();
    Ok(format!("owner\n{}", reasons.join("\n")))
}

fn path_reason(path: &str) -> Option<&'static str> {
    let covers = |rule: &&str| path == *rule || rule.ends_with('/') && path.starts_with(*rule);
    if let Some((reason, _)) = OWNER.iter().find(|(_, rules)| rules.iter().any(covers)) {
        return Some(reason);
    }
    let agent_rule = |name: &str| {
        name.starts_with('.') || ["AGENTS.md", "AGENTS.override.md", "CLAUDE.md"].contains(&name)
    };
    if path.split('/').any(agent_rule) {
        return Some("defines a check or an agent rule");
    }
    let known = AGENT.iter().any(|(prefix, suffix)| {
        let middle = path
            .strip_prefix(prefix)
            .and_then(|p| p.strip_suffix(suffix));
        middle.is_some_and(|middle| prefix.ends_with('/') || middle.is_empty())
    });
    // Git output that is not UTF-8 arrives with replacement characters.
    (!known || path.contains('\u{fffd}')).then_some("has no merge rule")
}

#[cfg(test)]
mod tests {
    use crate::{Runner, System};
    use std::{fs, path::Path};

    const QUERY: &str = "crates/kokoronome/src/query.rs";
    const TESTS: &str = "crates/kokoronome/tests/cli.rs";

    struct Repo(tempfile::TempDir);
    impl Repo {
        /// A repository whose branch `base` holds one source file and one test file.
        fn new() -> Self {
            let repo = Self(tempfile::tempdir().unwrap());
            repo.git(&["init", "--quiet"]);
            repo.write(QUERY, "#![deny(warnings)]\nfn a() {}\n");
            repo.write(TESTS, "#[test]\nfn a() {}\n");
            repo.commit("✨ feat: Start");
            repo.git(&["branch", "base"]);
            repo
        }
        fn root(&self) -> &Path {
            self.0.path()
        }
        fn write(&self, name: &str, content: &str) {
            let path = self.root().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        fn commit(&self, message: &str) {
            self.git(&["add", "--all"]);
            self.git(&["commit", "--quiet", "--allow-empty", "-m", message]);
        }
        fn git(&self, args: &[&str]) {
            let identity = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
            let options = ["-c", "commit.gpgSign=false", "-c", "core.hooksPath=none"];
            let args = identity.iter().chain(&options).chain(args);
            let args = args.map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
            let reply = System.run(Path::new("git"), &args, self.root()).unwrap();
            assert_eq!(reply.code, 0, "{}", reply.err);
        }
        fn classify(&self) -> Result<String, String> {
            super::classify(self.root(), "base", "HEAD", &mut System)
        }
    }

    /// The class after one commit that writes `content` to `name`.
    fn class_of(name: &str, content: &str) -> String {
        let repo = Repo::new();
        repo.write(name, content);
        repo.commit("🐛 fix: Change it");
        repo.classify().unwrap()
    }

    #[test]
    fn compatible_product_changes_belong_to_the_agent() {
        for name in [
            QUERY,
            "CHANGELOG.md",
            "docs/specs/contracts.md",
            "crates/kokoronome/guides/commands.md",
            "crates/kokoronome/tests/new.rs",
        ] {
            assert_eq!(
                class_of(name, "#![deny(warnings)]\nfn b() {}\n"),
                "agent",
                "{name}"
            );
        }
    }

    #[test]
    fn protected_and_unknown_paths_need_the_owner() {
        for name in [
            ".github/workflows/ci.yml",
            "AGENTS.md",
            "Cargo.toml",
            "SECURITY_MODEL.md",
            "crates/kokoronome/build.rs",
            "crates/kokoronome/src/CLAUDE.md",
            "crates/kokoronome/src/main.rs",
            "crates/kokoronome/src/rustfmt.toml",
            "docs/specs/.oxfmtrc.json",
            "docs/specs/AGENTS.md",
            "docs/specs/.claude/skills/x/SKILL.md",
            "docs/specs/AGENTS.override.md",
            "crates/kokoronome/src/lifecycle.rs",
            "crates/kokoronome/src/markdown.rs",
            "crates/xtask/src/merge_class.rs",
            "new-file",
        ] {
            let class = class_of(name, "x\n");
            assert!(class.starts_with(&format!("owner\n{name}: ")), "{class}");
        }
    }

    #[test]
    fn moving_a_protected_file_away_needs_the_owner() {
        let repo = Repo::new();
        repo.write("crates/kokoronome/src/paths.rs", "fn safe() {}\n");
        repo.commit("✨ feat: Add paths");
        repo.git(&["branch", "--force", "base"]);
        repo.git(&[
            "mv",
            "crates/kokoronome/src/paths.rs",
            "crates/kokoronome/src/other.rs",
        ]);
        repo.commit("♻️ refactor: Move it");
        assert!(repo.classify().unwrap().contains("src/paths.rs: "));
    }

    #[test]
    fn weaker_checks_need_the_owner() {
        for (name, content, reason) in [
            (TESTS, "fn a() {}\n", "removes 1 more tests"),
            (
                TESTS,
                "#[test]\n#[ignore]\nfn a() {}\n",
                "adds a suppression",
            ),
            (
                QUERY,
                "#![deny(warnings)]\n#[expect(dead_code)]\nfn a() {}\n",
                "adds a suppression",
            ),
            (QUERY, "fn a() {}\n", "removes a lint"),
            (
                QUERY,
                "#![deny(warnings)]\n#[rustfmt::skip]\nfn a() {}\n",
                "adds a suppression",
            ),
            (
                "README.md",
                "<!-- rumdl-disable -->\n",
                "adds a suppression",
            ),
            (
                "README.md",
                "<!-- prettier-ignore -->\n",
                "adds a suppression",
            ),
        ] {
            let class = class_of(name, content);
            assert!(
                class.starts_with("owner\n") && class.contains(reason),
                "{class}"
            );
        }
        let repo = Repo::new();
        fs::remove_file(repo.root().join(TESTS)).unwrap();
        repo.commit("🔥 chore: Remove it");
        assert!(repo.classify().unwrap().contains("deletes a test file"));
    }

    #[test]
    fn the_public_contract_only_grows_without_the_owner() {
        for name in super::CONTRACT {
            let repo = Repo::new();
            repo.write(name, "a\nb\n");
            repo.commit("✨ feat: Add a contract");
            repo.git(&["branch", "--force", "base"]);
            repo.write(name, "a\nnew\nb\n");
            repo.commit("✨ feat: Extend it");
            assert_eq!(repo.classify().unwrap(), "agent", "{name}");
            repo.write(name, "a\nnew\nchanged\n");
            repo.commit("🐛 fix: Change it");
            let expected = format!("owner\n{name}: removes 1 lines of the public contract");
            assert_eq!(repo.classify().unwrap(), expected);
        }
    }

    #[test]
    fn a_breaking_commit_needs_the_owner() {
        for message in [
            "💥 feat(cli)!: Drop it",
            "✨ feat: Add it\n\nBREAKING CHANGE: gone",
        ] {
            let repo = Repo::new();
            repo.write(QUERY, "#![deny(warnings)]\n");
            repo.commit(message);
            repo.commit("🐛 fix: Hide it behind a later commit");
            let class = repo.classify().unwrap();
            assert!(class.starts_with("owner\nbreaking change: "), "{class}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_symlink_needs_the_owner() {
        let repo = Repo::new();
        std::os::unix::fs::symlink("cli.rs", repo.root().join("crates/kokoronome/tests/l"))
            .unwrap();
        repo.commit("✨ feat: Link");
        assert!(repo.classify().unwrap().contains("is not an ordinary file"));
    }

    #[test]
    fn a_state_that_cannot_be_judged_is_an_error() {
        let repo = Repo::new();
        assert!(repo.classify().is_err(), "empty change");
        assert!(super::classify(repo.root(), "none", "HEAD", &mut System).is_err());
        repo.git(&["switch", "--quiet", "base"]);
        repo.write(QUERY, "fn moved() {}\n");
        repo.commit("🐛 fix: Move the base");
        repo.git(&["switch", "--quiet", "-"]);
        repo.write(TESTS, "#[test]\nfn b() {}\n");
        repo.commit("🐛 fix: Change it");
        assert!(repo.classify().is_err(), "stale head");
    }
}
