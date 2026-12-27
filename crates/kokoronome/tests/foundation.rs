use kokoronome::config::{validate_path, PathPattern};

fn pattern(pattern: &str) -> Result<PathPattern, String> {
    PathPattern::try_from(pattern.to_owned())
}

#[test]
fn globs_are_segment_local_recursive_and_case_sensitive() {
    for (spelled, path, expected) in [
        ("src/*.rs", "src/a.rs", true),
        ("src/*.rs", "src/nested/a.rs", false),
        ("**/*.rs", "a.rs", true),
        ("**/*.rs", "a/b/c.rs", true),
        ("a/**/b/*.rs", "a/b/c.rs", true),
        ("a/**/b/*.rs", "a/x/y/b/c.rs", true),
        ("src/*.rs", "src/a.RS", false),
        ("packages/*/src", "packages/a/src", true),
        ("src/a*b*c.rs", "src/axbyc.rs", true),
    ] {
        let matched = pattern(spelled).unwrap().matches(path);
        assert_eq!(matched, expected, "{spelled}: {path}");
    }
}

#[test]
fn paths_reject_escape_and_legacy_symbols_but_allow_spaces_and_discovery_dot() {
    for path in [
        "",
        "/tmp/a",
        "../a",
        "a/../b",
        "a//b",
        "a/./b",
        "a\\b",
        "a#b",
        "C:/file",
        "src/.git/a",
        "a\0b",
    ] {
        assert!(validate_path(path).is_err(), "{path:?}");
    }
    assert!(validate_path("src/internal space.rs").is_ok());
    assert!(pattern(".").is_ok());
    assert!(validate_path(".").is_err());
    for path in ["src/[ab]", "src/a?", "src/{a,b}", "src/a**b"] {
        assert!(pattern(path).is_err());
    }
}
