#[test]
fn invalid_usage_exits_two() {
    for args in [
        vec![],
        vec!["unknown"],
        vec!["release"],
        vec!["commit-message"],
        vec!["release", "0.18.0"],
        vec!["release", "0.18.0", "2026-10-29", "extra"],
    ] {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
    }
}

#[test]
fn commit_message_reads_the_file_and_exits_one_on_a_violation() {
    let file = std::env::temp_dir().join(format!("xtask-commit-message-{}", std::process::id()));
    for (message, code) in [
        ("✨ feat: add it\n", 0),
        ("add it\n", 1),
        ("\n; template\n✨ feat: add it\n", 0),
        ("; only a comment\n", 1),
        ("# invalid subject\n✨ feat: add it\n", 1),
    ] {
        std::fs::write(&file, message).unwrap();
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_xtask"))
            .arg("commit-message")
            .env("GIT_CONFIG_COUNT", "1")
            .env("GIT_CONFIG_KEY_0", "core.commentChar")
            .env("GIT_CONFIG_VALUE_0", ";")
            .arg(&file)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{message:?}: {out:?}");
        assert!(out.stdout.is_empty(), "{out:?}");
        assert_eq!(out.stderr.is_empty(), code == 0, "{out:?}");
    }
    std::fs::remove_file(&file).unwrap();
}
