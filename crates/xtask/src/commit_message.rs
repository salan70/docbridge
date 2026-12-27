use std::{fs::File, path::Path, process::Command};

/// Each commit type with its gitmoji, without the emoji variation selector.
const TYPES: [(&str, &str); 11] = [
    ("feat", "✨"),
    ("fix", "🐛"),
    ("docs", "📝"),
    ("style", "💄"),
    ("refactor", "♻"),
    ("perf", "⚡"),
    ("test", "✅"),
    ("build", "📦"),
    ("ci", "👷"),
    ("chore", "🔧"),
    ("revert", "⏪"),
];
/// Subjects that Git writes itself.
const GENERATED: [&str; 6] = [
    "Merge ", "Revert ", "Reapply ", "fixup! ", "squash! ", "amend! ",
];

pub fn check_file(root: &Path, path: &str) -> Result<(), String> {
    let file = File::open(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
    let output = Command::new("git")
        .current_dir(root)
        .args(["stripspace", "--strip-comments"])
        .stdin(file)
        .output()
        .map_err(|e| format!("git stripspace: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    check(std::str::from_utf8(&output.stdout).map_err(|e| e.to_string())?)
}

fn check(message: &str) -> Result<(), String> {
    let subject = message
        .lines()
        .next()
        .ok_or("the commit message has no subject")?;
    if GENERATED.iter().any(|prefix| subject.starts_with(prefix)) {
        return Ok(());
    }
    check_subject(subject)
        .map_err(|problem| format!("{problem}\n  subject: {subject}\n  rule: docs/contributing/README.md#git-and-pull-requests"))
}

fn check_subject(subject: &str) -> Result<(), String> {
    let (gitmoji, kind, summary) = subject
        .split_once(' ')
        .and_then(|(gitmoji, rest)| {
            let (kind, summary) = rest.split_once(':')?;
            Some((gitmoji, kind, summary))
        })
        .ok_or("write the subject as `<gitmoji> <type>(<optional-scope>): <summary>`")?;
    let kind = kind.strip_suffix('!').unwrap_or(kind);
    let (name, scope) = match kind.split_once('(') {
        Some((name, scope)) => (name, scope.strip_suffix(')')),
        None => (kind, Some("none")),
    };
    if scope.map_or(true, |scope| scope.trim().is_empty()) {
        return Err("write the scope as `(<scope>)`, or leave it out".into());
    }
    let expected = TYPES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, gitmoji)| *gitmoji)
        .ok_or_else(|| {
            let known = TYPES.map(|(known, _)| known).join(", ");
            format!("unknown type `{name}`; use one of {known}")
        })?;
    if gitmoji.trim_end_matches('\u{fe0f}') != expected {
        return Err(format!("a `{name}` subject starts with {expected}"));
    }
    match summary.strip_prefix(' ') {
        Some(text) if !text.trim().is_empty() && !text.starts_with(' ') => {
            if text.trim_end().ends_with('.') {
                return Err("remove the trailing period from the summary".into());
            }
            Ok(())
        }
        _ => Err("write a summary after the colon and one space".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::check;

    #[test]
    fn documented_subjects_pass() {
        for subject in [
            "✨ feat: add a command",
            "🐛 fix(links): keep the order",
            "♻️ refactor: split the module",
            "♻ refactor: split the module",
            "⚡️ perf!: drop the cache",
            "🔧 chore(pstack)!: move the pin\n\nBody text.",
            "Merge branch 'main' into feat/x",
            "Revert \"✨ feat: add a command\"",
            "Reapply \"✨ feat: add a command\"",
            "fixup! ✨ feat: add a command",
        ] {
            assert_eq!(check(subject), Ok(()), "{subject}");
        }
    }

    #[test]
    fn violations_name_the_problem() {
        for (subject, problem) in [
            ("", "no subject"),
            ("add a command", "`<gitmoji> <type>"),
            ("feat: add a command", "`<gitmoji> <type>"),
            ("✨ feat add a command", "`<gitmoji> <type>"),
            ("✨ feature: add a command", "unknown type `feature`"),
            ("🐛 feat: add a command", "starts with ✨"),
            ("✨ feat(): add a command", "scope"),
            ("✨ feat(links: add a command", "scope"),
            ("✨ feat:add a command", "one space"),
            ("✨ feat:  add a command", "one space"),
            ("✨ feat: ", "one space"),
            ("✨ feat: add a command.", "trailing period"),
        ] {
            let error = check(subject).expect_err(subject);
            assert!(error.contains(problem), "{subject:?}: {error}");
        }
    }
}
