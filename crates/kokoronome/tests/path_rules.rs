//! Checks the path rules against simple models, for every short input.
//! `deinit` relies on these rules to decide which files it may change.
use kokoronome::config::{validate_path, PathPattern};
use std::path::{Component, Path};

/// Every string of at most `max` tokens.
fn strings(tokens: &[&str], max: usize) -> Vec<String> {
    let mut all = vec![String::new()];
    let mut longest = all.clone();
    for _ in 0..max {
        longest = longest
            .iter()
            .flat_map(|prefix| tokens.iter().map(move |token| format!("{prefix}{token}")))
            .collect();
        all.extend_from_slice(&longest);
    }
    all
}

const PATH_TOKENS: [&str; 11] = ["a", "C", ".", ".git", "/", "\\", ":", "*", "?", "#", "\n"];

#[test]
fn accepted_paths_stay_inside_the_root() {
    let mut accepted = 0;
    for path in strings(&PATH_TOKENS, 5) {
        if validate_path(&path).is_err() {
            continue;
        }
        accepted += 1;
        let components: Vec<_> = Path::new(&path).components().collect();
        assert!(
            components
                .iter()
                .all(|c| matches!(c, Component::Normal(name) if *name != ".git")),
            "{path:?}"
        );
        assert_eq!(components.len(), path.split('/').count(), "{path:?}");
    }
    assert!(accepted > 0);
}

fn is_accepted(path: &str, discovery: bool) -> bool {
    if discovery {
        PathPattern::try_from(path.to_owned()).is_ok()
    } else {
        validate_path(path).is_ok()
    }
}

fn is_managed_path(path: &str, discovery: bool) -> bool {
    let bytes = path.as_bytes();
    let drive = bytes.len() > 1 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':';
    let segment = |s: &str| {
        let wildcards = if discovery {
            !s.contains('?') && (s == "**" || !s.contains("**"))
        } else {
            !s.contains('*')
        };
        !["", ".", "..", ".git"].contains(&s) && wildcards
    };
    let forbidden = path.contains(['\\', '#', '\n']) || (cfg!(windows) && path.contains(':'));
    (discovery && path == ".") || !(drive || forbidden) && path.split('/').all(segment)
}

#[test]
fn path_validation_agrees_with_the_model() {
    for path in strings(&PATH_TOKENS, 5) {
        for discovery in [false, true] {
            assert_eq!(
                is_accepted(&path, discovery),
                is_managed_path(&path, discovery),
                "{path:?}, discovery: {discovery}"
            );
        }
    }
}

fn segment_matches(pattern: &[u8], name: &[u8]) -> bool {
    match pattern.split_first() {
        None => name.is_empty(),
        Some((b'*', rest)) => (0..=name.len()).any(|i| segment_matches(rest, &name[i..])),
        Some((byte, rest)) => name.first() == Some(byte) && segment_matches(rest, &name[1..]),
    }
}

fn path_matches(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|i| path_matches(rest, &path[i..])),
        Some((segment, rest)) => path.split_first().is_some_and(|(name, below)| {
            segment_matches(segment.as_bytes(), name.as_bytes()) && path_matches(rest, below)
        }),
    }
}

#[test]
fn glob_matching_agrees_with_the_model() {
    let valid = |tokens: &[&str], discovery| {
        let mut all = strings(tokens, 6);
        all.retain(|s| is_accepted(s, discovery));
        all
    };
    let paths = valid(&["a", "b", "/"], false);
    for pattern in valid(&["a", "b", "/", "*"], true) {
        let segments: Vec<_> = pattern.split('/').collect();
        let parsed = PathPattern::try_from(pattern.clone()).unwrap();
        for path in &paths {
            let names: Vec<_> = path.split('/').collect();
            assert_eq!(
                parsed.matches(path),
                path_matches(&segments, &names),
                "pattern {pattern:?}, path {path:?}"
            );
        }
    }
}
