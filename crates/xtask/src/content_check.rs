//! Rejects credentials and unresolved merge conflicts in the Git index, which
//! holds what the next commit records. The `pre-commit` Git hook and
//! `just verify` run it.
use crate::Runner;
use std::path::Path;

/// What each pattern finds, as a POSIX extended regular expression. No pattern
/// matches its own source text.
const PATTERNS: [(&str, &str); 9] = [
    ("private key", "-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----"),
    (
        "GitHub token",
        "gh[pousr]_[0-9A-Za-z]{20,}|github_pat_[0-9A-Za-z_]{20,}",
    ),
    ("crates.io token", "(^|[^0-9A-Za-z])cio[0-9A-Za-z]{32}"),
    ("npm token", "npm_[0-9A-Za-z]{36}"),
    ("Anthropic API key", "sk-ant-[0-9A-Za-z_-]{20,}"),
    ("Slack token", "xox[baprs]-[0-9A-Za-z-]{10,}"),
    ("Google API key", "AIza[0-9A-Za-z_-]{35}"),
    ("AWS access key", "AKIA[0-9A-Z]{16}"),
    ("conflict marker", "^(<{7}|[|]{7}|>{7})( |$)"),
];
const KEY_SUFFIXES: [&str; 6] = [".pem", ".key", ".p8", ".p12", ".jks", ".keystore"];

pub fn check(root: &Path, runner: &mut impl Runner) -> Result<(), String> {
    let mut problems = Vec::new();
    let files = git(root, runner, &["ls-files", "-z"], &[0])?;
    for path in files.split('\0').filter(|path| holds_credentials(path)) {
        problems.push(format!("{path}: file name reserved for credentials"));
    }
    for (kind, pattern) in PATTERNS {
        // Exit code 1 means no match. The matched text stays out of the report.
        let args = ["grep", "--cached", "-nIzE", "--no-color", "-e", pattern];
        for line in git(root, runner, &args, &[0, 1])?.lines() {
            let mut fields = line.split('\0');
            if let (Some(path), Some(number)) = (fields.next(), fields.next()) {
                problems.push(format!("{path}:{number}: {kind}"));
            }
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{}\nRemove these from the index. Revoke a real credential, even if it was never pushed.",
        problems.join("\n")
    ))
}

fn holds_credentials(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    match name {
        ".env" | "credentials.json" | "id_rsa" | "id_ed25519" | "id_ecdsa" => true,
        ".env.example" | ".env.sample" => false,
        _ => name.starts_with(".env.") || KEY_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)),
    }
}

fn git(
    root: &Path,
    runner: &mut impl Runner,
    args: &[&str],
    expected: &[i32],
) -> Result<String, String> {
    let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
    let reply = runner.run(Path::new("git"), &args, root)?;
    if expected.contains(&reply.code) {
        Ok(reply.out)
    } else {
        Err(format!("git {} failed: {}", args[0], reply.err.trim()))
    }
}

#[cfg(test)]
mod tests {
    use crate::{Runner, System};
    use std::{fs, path::Path};

    /// Stages `content` as `name` in an empty repository, then checks it.
    fn staged(name: &str, content: &[u8]) -> Result<(), String> {
        let project = tempfile::tempdir().unwrap();
        let root = project.path();
        git(root, &["init", "--quiet"]);
        fs::write(root.join(name), content).unwrap();
        git(root, &["add", "--force", "--", name]);
        // The index counts, not the working tree.
        fs::write(root.join(name), "clean\n").unwrap();
        super::check(root, &mut System)
    }

    fn git(root: &Path, args: &[&str]) {
        let args = args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        let reply = System.run(Path::new("git"), &args, root).unwrap();
        assert_eq!(reply.code, 0, "{}", reply.err);
    }

    #[test]
    fn credentials_are_reported_without_their_value() {
        // Split so that this file does not match its own patterns.
        let body = "a1B2".repeat(12);
        for (kind, prefix) in [
            (
                "private key",
                "-----BEGIN OPENSSH ".to_owned() + "PRIVATE KEY-----",
            ),
            ("private key", "-----BEGIN ".to_owned() + "PRIVATE KEY-----"),
            ("GitHub token", "ghp".to_owned() + "_"),
            ("GitHub token", "github".to_owned() + "_pat_"),
            ("crates.io token", "ci".to_owned() + "o"),
            ("npm token", "np".to_owned() + "m_"),
            ("Anthropic API key", "sk-".to_owned() + "ant-"),
            ("Slack token", "xox".to_owned() + "b-"),
            ("Google API key", "AI".to_owned() + "za"),
        ] {
            let error = staged(
                "notes.md",
                format!("first\nkey = {prefix}{body}\n").as_bytes(),
            )
            .expect_err(&prefix);
            assert!(error.contains(&format!("notes.md:2: {kind}")), "{error}");
            assert!(!error.contains(&body), "{error}");
        }
        let aws = "AK".to_owned() + "IA" + &"A1".repeat(8);
        assert!(staged("x", aws.as_bytes()).unwrap_err().contains("AWS"));
    }

    #[test]
    fn credential_file_names_are_reported() {
        for name in [".env", ".env.local", "server.pem", "a.key", "id_ed25519"] {
            let error = staged(name, b"x\n").expect_err(name);
            assert!(error.contains(&format!("{name}: ")), "{error}");
        }
    }

    #[test]
    fn conflict_markers_are_reported() {
        for marker in ["<", "|", ">"] {
            let content = format!("a\n{} main\n", marker.repeat(7));
            let error = staged("notes.md", content.as_bytes()).expect_err(marker);
            assert!(error.contains("notes.md:2: conflict marker"), "{error}");
        }
    }

    #[test]
    fn ordinary_content_passes() {
        for (name, content) in [
            (
                "notes.md",
                "Title\n=======\n\nSet `GITHUB_TOKEN`; tokens start with `ghp_`.\n",
            ),
            (
                "notes.md",
                "`<<<<<<< main` marks a conflict; specification\n",
            ),
            (".env.example", "TOKEN=\n"),
            (".envrc", "use flake\n"),
            ("monkey.md", "the public BEGIN PRIVATE KEY header\n"),
        ] {
            assert_eq!(staged(name, content.as_bytes()), Ok(()), "{name}");
        }
    }

    #[test]
    fn a_failing_git_command_is_an_error() {
        let outside = tempfile::tempdir().unwrap();
        assert!(super::check(outside.path(), &mut System).is_err());
    }
}
