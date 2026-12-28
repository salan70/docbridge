use kokoronome::lifecycle::*;
use serde_json::{json, Value};
use std::{fs, path::Path};
use tempfile::TempDir;
// These tests call the library, so a bare temporary directory is enough.
fn root() -> TempDir {
    tempfile::tempdir().unwrap()
}
fn init(root: &Path, options: &InitOptions) -> Outcome {
    kokoronome::lifecycle::init(root, options, &mut |_| false)
}
fn initialized() -> TempDir {
    let temp = root();
    fs::write(temp.path().join("guide.md"), "# Guide\n").unwrap();
    let result = init(
        temp.path(),
        &InitOptions {
            yes: true,
            claude: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    temp
}
#[test]
fn malformed_annotations_are_preserved() {
    let temp = initialized();
    let p = temp.path();
    let source = "<!-- @code ../escape.rs -->\n# Invalid\n<!-- @code src/a.rs -->\n# Valid\n```md\n<!-- @code example.rs -->\n```\n<!-- ordinary\n<!-- @code nested.rs -->\n-->\n";
    fs::write(p.join("guide.md"), source).unwrap();
    let plan = plan_deinit(p).unwrap();
    assert_eq!(fs::read_to_string(p.join("guide.md")).unwrap(), source);
    assert_eq!(apply_deinit(&plan).code, 0);
    let after = fs::read_to_string(p.join("guide.md")).unwrap();
    assert!(after.contains("../escape.rs"));
    assert!(!after.contains("src/a.rs"));
    assert!(after.contains("example.rs"));
    assert!(after.contains("nested.rs"));
}
#[test]
fn retain_modified_and_unmanaged_skill_files() {
    let temp = initialized();
    let p = temp.path();
    let skill = p.join(".agents/skills/kokoronome/SKILL.md");
    fs::write(&skill, "my edits").unwrap();
    fs::write(p.join(".agents/skills/kokoronome/extra.txt"), "extra").unwrap();
    let plan = plan_deinit(p).unwrap();
    assert!(plan.to_string().contains("modified"));
    assert_eq!(apply_deinit(&plan).code, 0);
    assert_eq!(fs::read_to_string(skill).unwrap(), "my edits");
    assert!(p.join(".agents/skills/kokoronome/extra.txt").exists());
    assert!(!p.join(".claude/skills/kokoronome/SKILL.md").exists());
}
#[test]
fn unmanaged_skill_blocks_force_and_inspection_never_writes() {
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join(".agents/skills/kokoronome")).unwrap();
    fs::write(p.join(".agents/skills/kokoronome/SKILL.md"), "mine").unwrap();
    assert_eq!(
        init(
            p,
            &InitOptions {
                yes: true,
                force: true,
                ..Default::default()
            }
        )
        .code,
        1
    );
    assert!(!p.join("kokoronome.config.json").exists());
    let temp = root();
    let p = temp.path();
    assert_eq!(init(p, &InitOptions::default()).code, 0);
    assert!(!p.join("kokoronome.config.json").exists());
}
#[test]
fn stale_plan_cannot_partially_remove() {
    let temp = initialized();
    let p = temp.path();
    let plan = plan_deinit(p).unwrap();
    fs::write(p.join(".claude/skills/kokoronome/SKILL.md"), "new edit").unwrap();
    let result = apply_deinit(&plan);
    assert_eq!(result.code, 1);
    assert!(result.stderr.contains("stale"));
    assert!(p.join("kokoronome.config.json").exists());
    assert!(p.join(".agents/skills/kokoronome/SKILL.md").exists());
}
#[test]
fn force_changes_only_owned_skill_and_preserves_extras() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join(".agents/skills/kokoronome/SKILL.md"), "edited").unwrap();
    fs::write(p.join(".agents/skills/kokoronome/extra"), "mine").unwrap();
    let before = fs::read(p.join("kokoronome.config.json")).unwrap();
    assert_eq!(
        init(
            p,
            &InitOptions {
                yes: true,
                force: true,
                ..Default::default()
            }
        )
        .code,
        0
    );
    assert_ne!(
        fs::read_to_string(p.join(".agents/skills/kokoronome/SKILL.md")).unwrap(),
        "edited"
    );
    assert_eq!(
        fs::read_to_string(p.join(".agents/skills/kokoronome/extra")).unwrap(),
        "mine"
    );
    assert_eq!(fs::read(p.join("kokoronome.config.json")).unwrap(), before);
}
#[test]
fn ownership_escape_is_rejected_before_any_removal() {
    let temp = initialized();
    let p = temp.path();
    fs::write(
        p.join(".agents/skills/kokoronome/.kokoronome-owned.json"),
        format!("{{\"../outside\":\"{}\"}}", "0".repeat(64)),
    )
    .unwrap();
    assert!(plan_deinit(p).is_err());
    assert!(p.join("kokoronome.config.json").exists());
}
#[test]
fn references_are_reported_and_never_rewritten() {
    let temp = initialized();
    let p = temp.path();
    fs::create_dir_all(p.join(".github/workflows")).unwrap();
    fs::write(
        p.join(".github/workflows/check.yml"),
        "run: kokoronome validate\n",
    )
    .unwrap();
    fs::write(p.join("flake.nix"), "kokoronome").unwrap();
    let plan = plan_deinit(p).unwrap();
    assert_eq!(plan.references.len(), 2);
    assert!(plan.to_string().contains("nix profile"));
    assert_eq!(apply_deinit(&plan).code, 0);
    assert_eq!(
        fs::read_to_string(p.join("flake.nix")).unwrap(),
        "kokoronome"
    );
}
#[cfg(unix)]
#[test]
fn symlink_ancestor_blocks_writes_and_removal() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    symlink(outside, p.join(".agents")).unwrap();
    assert_eq!(
        init(
            p,
            &InitOptions {
                yes: true,
                ..Default::default()
            }
        )
        .code,
        1
    );
    assert!(!p.join("kokoronome.config.json").exists());
    assert!(plan_deinit(p).is_err());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}
/// A project whose skills root is a link to another in-project directory:
/// `.agents/skills -> ../.claude/skills`, the layout projects use to share one
/// skills tree between agents.
#[cfg(unix)]
fn shared_skills_root() -> TempDir {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join(".claude/skills")).unwrap();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink("../.claude/skills", p.join(".agents/skills")).unwrap();
    fs::write(p.join("guide.md"), "# Guide\n").unwrap();
    temp
}
#[cfg(unix)]
#[test]
fn shared_skills_root_installs_one_skill_across_init_force_and_deinit() {
    let temp = shared_skills_root();
    let p = temp.path();
    let real = p.join(".claude/skills/kokoronome");
    let is_link =
        |path: &std::path::Path| fs::symlink_metadata(path).unwrap().file_type().is_symlink();
    // The default target resolves through the link to the shared directory.
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(real.join("SKILL.md").is_file());
    assert!(real.join(".kokoronome-owned.json").is_file());
    assert!(is_link(&p.join(".agents/skills")));
    assert!(!is_link(&real));
    assert_eq!(
        fs::canonicalize(p.join(".agents/skills/kokoronome")).unwrap(),
        fs::canonicalize(&real).unwrap()
    );
    // --force --claude replaces the same single install instead of writing twice.
    fs::write(real.join("SKILL.md"), "edited").unwrap();
    let forced = init(
        p,
        &InitOptions {
            yes: true,
            force: true,
            claude: true,
            ..Default::default()
        },
    );
    assert_eq!(forced.code, 0, "{}", forced.stderr);
    assert_eq!(forced.stdout.matches("Install managed skill").count(), 1);
    assert_ne!(fs::read_to_string(real.join("SKILL.md")).unwrap(), "edited");
    // deinit removes the managed files but keeps the link and the skills root.
    let plan = plan_deinit(p).unwrap();
    assert_eq!(apply_deinit(&plan).code, 0);
    assert!(!real.exists());
    assert!(is_link(&p.join(".agents/skills")));
    assert!(p.join(".claude/skills").is_dir());
}
#[cfg(unix)]
#[test]
fn skills_root_link_outside_project_is_rejected_with_named_component() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::create_dir_all(outside.join("skills")).unwrap();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink(outside.join("skills"), p.join(".agents/skills")).unwrap();
    for args in [
        vec!["init".to_string(), "--yes".to_string()],
        vec![
            "init".to_string(),
            "--yes".to_string(),
            "--claude".to_string(),
        ],
        vec!["deinit".to_string(), "--dry-run".to_string()],
    ] {
        let invocation = kokoronome::cli::Invocation::parse(&args, p).unwrap();
        let response = kokoronome::cli::dispatch_with_confirmation(invocation, "", |_| true);
        assert_eq!(response.exit_code, 1, "{args:?}");
        assert!(
            response.stderr.contains(".agents/skills"),
            "{args:?}: {}",
            response.stderr
        );
        assert!(
            response.stderr.contains("kokoronome docs show"),
            "{args:?}: {}",
            response.stderr
        );
        assert!(
            response.stderr.ends_with('\n'),
            "{args:?}: {:?}",
            response.stderr
        );
    }
    assert!(!p.join("kokoronome.config.json").exists());
    assert_eq!(fs::read_dir(outside.join("skills")).unwrap().count(), 0);
}
#[cfg(unix)]
#[test]
fn dangling_in_project_skills_link_resolves_to_the_real_directory() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink("../.claude/skills", p.join(".agents/skills")).unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(p.join(".claude/skills/kokoronome/SKILL.md").is_file());
    assert!(p.join(".agents/skills/kokoronome/SKILL.md").is_file());
}
#[cfg(unix)]
#[test]
fn skill_directory_and_its_contents_stay_link_free() {
    use std::os::unix::fs::symlink;
    // The Skill directory itself may not be a link, even into the project.
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join(".agents/skills")).unwrap();
    fs::create_dir_all(p.join("real-skill")).unwrap();
    symlink("../../real-skill", p.join(".agents/skills/kokoronome")).unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 1);
    assert!(
        result.stderr.contains(".agents/skills/kokoronome"),
        "{}",
        result.stderr
    );
    assert!(
        result.stderr.contains("kokoronome docs show"),
        "{}",
        result.stderr
    );
    // Neither may a file inside the Skill directory be a link.
    let temp = shared_skills_root();
    let p = temp.path();
    let outside_temp = root();
    fs::write(outside_temp.path().join("extra.md"), "extra").unwrap();
    fs::create_dir_all(p.join(".claude/skills/kokoronome")).unwrap();
    symlink(
        outside_temp.path().join("extra.md"),
        p.join(".claude/skills/kokoronome/extra.md"),
    )
    .unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 1);
    assert!(
        result.stderr.contains(".claude/skills/kokoronome/extra.md"),
        "{}",
        result.stderr
    );
    assert!(
        result.stderr.contains("kokoronome docs show"),
        "{}",
        result.stderr
    );
}
#[cfg(unix)]
#[test]
fn dangling_skills_link_resolving_outside_is_rejected() {
    use std::os::unix::fs::symlink;
    // `.agents/skills` spells a target that stays inside lexically, but the
    // filesystem resolves `ext` before `..`, landing outside the project.
    let temp = root();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::create_dir_all(outside.join("deep")).unwrap();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink(outside.join("deep"), p.join("ext")).unwrap();
    symlink("../ext/../.claude/skills", p.join(".agents/skills")).unwrap();
    for args in [
        vec!["init".to_string(), "--yes".to_string()],
        vec![
            "init".to_string(),
            "--yes".to_string(),
            "--claude".to_string(),
        ],
        vec!["deinit".to_string()],
    ] {
        let invocation = kokoronome::cli::Invocation::parse(&args, p).unwrap();
        let response = kokoronome::cli::dispatch_with_confirmation(invocation, "", |_| true);
        assert_eq!(response.exit_code, 1, "{args:?}");
        assert!(
            response.stderr.contains(".agents/skills"),
            "{args:?}: {}",
            response.stderr
        );
        assert!(
            response.stderr.ends_with('\n'),
            "{args:?}: {:?}",
            response.stderr
        );
    }
    assert!(!p.join("kokoronome.config.json").exists());
    assert!(!p.join(".claude").exists());
    assert_eq!(fs::read_dir(outside.join("deep")).unwrap().count(), 0);
}
#[cfg(unix)]
#[test]
fn dangling_skills_link_through_another_link_installs_where_the_link_leads() {
    use std::os::unix::fs::symlink;
    // `x` resolves before `..`, so the real target is `a/.claude/skills`, not
    // `.claude/skills` as lexical normalization would claim.
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join("a/b")).unwrap();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink("a/b", p.join("x")).unwrap();
    symlink("../x/../.claude/skills", p.join(".agents/skills")).unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    let real = p.join("a/.claude/skills/kokoronome");
    assert!(real.join("SKILL.md").is_file());
    assert!(!p.join(".claude").exists());
    assert_eq!(
        fs::canonicalize(p.join(".agents/skills/kokoronome")).unwrap(),
        fs::canonicalize(&real).unwrap()
    );
}
#[cfg(unix)]
#[test]
fn reversed_shared_skills_root_installs_one_skill() {
    use std::os::unix::fs::symlink;
    // `.claude/skills -> ../.agents/skills`, the mirror of `shared_skills_root`.
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join(".agents/skills")).unwrap();
    fs::create_dir_all(p.join(".claude")).unwrap();
    symlink("../.agents/skills", p.join(".claude/skills")).unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            claude: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert_eq!(result.stdout.matches("Install managed skill").count(), 1);
    let real = p.join(".agents/skills/kokoronome");
    assert!(real.join("SKILL.md").is_file());
    assert_eq!(
        fs::canonicalize(p.join(".claude/skills/kokoronome")).unwrap(),
        fs::canonicalize(&real).unwrap()
    );
    // The default target alone names the same single Skill.
    let again = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(again.code, 0, "{}", again.stderr);
    let plan = plan_deinit(p).unwrap();
    assert_eq!(apply_deinit(&plan).code, 0);
    assert!(!real.exists());
    assert!(p
        .join(".claude/skills")
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());
    assert!(p.join(".agents/skills").is_dir());
}
#[cfg(unix)]
#[test]
fn deinit_refuses_and_deletes_nothing_when_a_skills_ancestor_leaves_the_project() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::create_dir_all(outside.join("skills/kokoronome")).unwrap();
    fs::write(outside.join("skills/kokoronome/SKILL.md"), "outside").unwrap();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink(outside.join("skills"), p.join(".agents/skills")).unwrap();
    let invocation = kokoronome::cli::Invocation::parse(&["deinit".to_string()], p).unwrap();
    let mut asked = false;
    let response = kokoronome::cli::dispatch_with_confirmation(invocation, "", |_| {
        asked = true;
        true
    });
    assert!(!asked, "deinit must refuse before offering a plan");
    assert_eq!(response.exit_code, 1);
    assert!(
        response.stderr.contains(".agents/skills"),
        "{}",
        response.stderr
    );
    assert!(response.stderr.ends_with('\n'), "{:?}", response.stderr);
    assert_eq!(
        fs::read_to_string(outside.join("skills/kokoronome/SKILL.md")).unwrap(),
        "outside"
    );
}
#[cfg(unix)]
#[test]
fn deinit_refuses_a_link_inside_the_skill_like_init_does() {
    use std::os::unix::fs::symlink;
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::write(outside.join("reference.md"), "outside").unwrap();
    for (temp, dir) in [
        // The plain layout: a link inside `.agents/skills/kokoronome` itself.
        (initialized(), ".agents/skills/kokoronome"),
        // The shared layout: the link sits inside the resolved Skill
        // directory `.claude/skills/kokoronome`.
        {
            let temp = shared_skills_root();
            assert_eq!(
                init(
                    temp.path(),
                    &InitOptions {
                        yes: true,
                        ..Default::default()
                    }
                )
                .code,
                0
            );
            (temp, ".claude/skills/kokoronome")
        },
    ] {
        let p = temp.path();
        symlink(
            outside.join("reference.md"),
            p.join(dir).join("reference.md"),
        )
        .unwrap();
        let invocation = kokoronome::cli::Invocation::parse(&["deinit".to_string()], p).unwrap();
        let mut asked = false;
        let response = kokoronome::cli::dispatch_with_confirmation(invocation, "", |_| {
            asked = true;
            true
        });
        assert!(!asked, "{dir}: deinit must refuse before offering a plan");
        assert_eq!(response.exit_code, 1, "{dir}");
        assert!(
            response.stderr.contains(&format!("{dir}/reference.md")),
            "{dir}: {}",
            response.stderr
        );
        assert!(
            response.stderr.contains("kokoronome docs show"),
            "{dir}: {}",
            response.stderr
        );
        assert!(
            response.stderr.ends_with('\n'),
            "{dir}: {:?}",
            response.stderr
        );
        assert!(p.join(format!("{dir}/SKILL.md")).exists(), "{dir}");
        assert!(p.join("kokoronome.config.json").exists(), "{dir}");
    }
}
/// Whether the filesystem under `dir` folds case, as macOS APFS and Windows
/// volumes do; a case-sensitive filesystem cannot satisfy a misspelled path.
#[cfg(unix)]
fn folds_case(dir: &std::path::Path) -> bool {
    let probe = dir.join("KoKoRoNoMe-case-probe");
    fs::write(&probe, b"probe").unwrap();
    let folded = dir.join("kokoronome-CASE-PROBE").exists();
    let _ = fs::remove_file(probe);
    folded
}
#[cfg(unix)]
#[test]
fn misspelled_skills_ancestor_link_is_rejected_on_case_folding_volumes() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    if !folds_case(p) {
        // Only a case-folding volume resolves `.agents/skills` to the
        // differently cased entry `.agents/Skills`.
        return;
    }
    fs::create_dir_all(p.join(".claude/skills")).unwrap();
    fs::create_dir_all(p.join(".agents")).unwrap();
    symlink("../.claude/skills", p.join(".agents/Skills")).unwrap();
    for args in [
        vec!["init".to_string(), "--yes".to_string()],
        vec![
            "init".to_string(),
            "--yes".to_string(),
            "--claude".to_string(),
        ],
        vec!["deinit".to_string()],
    ] {
        let invocation = kokoronome::cli::Invocation::parse(&args, p).unwrap();
        let response = kokoronome::cli::dispatch_with_confirmation(invocation, "", |_| true);
        assert_eq!(response.exit_code, 1, "{args:?}");
        assert!(
            response.stderr.contains(".agents/skills"),
            "{args:?}: {}",
            response.stderr
        );
        assert!(
            response.stderr.contains("kokoronome docs show"),
            "{args:?}: {}",
            response.stderr
        );
        assert!(
            response.stderr.ends_with('\n'),
            "{args:?}: {:?}",
            response.stderr
        );
    }
    assert!(!p.join("kokoronome.config.json").exists());
    assert_eq!(fs::read_dir(p.join(".claude/skills")).unwrap().count(), 0);
}
#[cfg(unix)]
#[test]
fn out_of_scope_symlinks_are_not_followed() {
    use std::os::unix::fs::symlink;
    let temp = initialized();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::write(
        outside.join("secret.md"),
        "<!-- @code secret.rs -->\n# Secret\n",
    )
    .unwrap();
    symlink(outside, p.join("excluded")).unwrap();
    let plan = plan_deinit(p).unwrap();
    assert_eq!(apply_deinit(&plan).code, 0);
    assert!(fs::read_to_string(outside.join("secret.md"))
        .unwrap()
        .contains("@code"));
}
#[cfg(unix)]
#[test]
fn deinit_rerun_finishes_after_partial_failure() {
    use std::os::unix::fs::PermissionsExt;
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join("guide.md"), "<!-- @code src/a.rs -->\n# Guide\n").unwrap();
    let dir = p.join(".agents/skills/kokoronome");
    let plan = plan_deinit(p).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = apply_deinit(&plan);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(failed.code, 1);
    assert!(
        failed.stderr.contains("Changed: guide.md\n"),
        "{}",
        failed.stderr
    );
    assert!(
        failed
            .stderr
            .contains("Not changed: .agents/skills/kokoronome/SKILL.md, "),
        "{}",
        failed.stderr
    );
    assert!(p.join("kokoronome.config.json").exists());
    assert!(!p.read_dir().unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with(".kokoronome-")));
    let rerun = deinit(p);
    assert_eq!(rerun.code, 0, "{}", rerun.stderr);
    assert_eq!(fs::read_to_string(p.join("guide.md")).unwrap(), "# Guide\n");
    assert!(!p.join("kokoronome.config.json").exists());
    assert!(!p.join(".agents/skills/kokoronome").exists());
    assert!(!p.join(".claude/skills/kokoronome").exists());
}
#[cfg(unix)]
#[test]
fn deinit_rerun_removes_skill_directories_after_late_failure() {
    use std::os::unix::fs::PermissionsExt;
    let temp = initialized();
    let p = temp.path();
    let plan = plan_deinit(p).unwrap();
    // Only the configuration, removed last, lives directly in the root.
    fs::set_permissions(p, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = apply_deinit(&plan);
    fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(failed.code, 1);
    assert!(
        failed
            .stderr
            .contains("Not changed: kokoronome.config.json\n"),
        "{}",
        failed.stderr
    );
    assert!(!p
        .join(".agents/skills/kokoronome/.kokoronome-owned.json")
        .exists());
    let rerun = deinit(p);
    assert_eq!(rerun.code, 0, "{}", rerun.stderr);
    assert!(!p.join("kokoronome.config.json").exists());
    assert!(!p.join(".agents/skills/kokoronome").exists());
    assert!(!p.join(".claude/skills/kokoronome").exists());
}
#[cfg(unix)]
#[test]
fn init_rerun_finishes_after_partial_failure() {
    use std::os::unix::fs::PermissionsExt;
    let temp = root();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome");
    fs::create_dir_all(&dir).unwrap();
    let options = InitOptions {
        yes: true,
        ..Default::default()
    };
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = init(p, &options);
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(failed.code, 1);
    assert!(
        failed.stderr.contains("Changed: kokoronome.config.json\n"),
        "{}",
        failed.stderr
    );
    assert!(failed.stderr.contains("Not changed: "), "{}", failed.stderr);
    let rerun = init(p, &options);
    assert_eq!(rerun.code, 0, "{}", rerun.stderr);
    assert!(dir.join("SKILL.md").is_file());
    assert!(dir.join(".kokoronome-owned.json").is_file());
    assert_eq!(deinit(p).code, 0);
    assert!(!dir.exists());
}
#[test]
fn init_rerun_removes_leftover_temporary_file_from_interrupted_write() {
    let temp = root();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome");
    fs::create_dir_all(&dir).unwrap();
    // The first run stopped after creating the ownership record's temporary
    // file and before renaming it.
    let leftover = ".kokoronome-tmp-4242-1761700000000000000-0";
    fs::write(dir.join(leftover), "{\"SKILL.md\":").unwrap();
    let rerun = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(rerun.code, 0, "{}", rerun.stderr);
    assert!(
        rerun
            .stdout
            .contains(&format!(".agents/skills/kokoronome/{leftover}")),
        "{}",
        rerun.stdout
    );
    assert!(!dir.join(leftover).exists());
    assert!(dir.join("SKILL.md").is_file());
    assert!(dir.join(".kokoronome-owned.json").is_file());
}
#[test]
fn deinit_removes_leftover_temporary_files() {
    let temp = initialized();
    let p = temp.path();
    let agents = p.join(".agents/skills/kokoronome");
    let claude = p.join(".claude/skills/kokoronome");
    fs::write(agents.join(".kokoronome-tmp-1-2-3"), "partial").unwrap();
    // An interrupted init left only a temporary file in this directory.
    fs::remove_file(claude.join("SKILL.md")).unwrap();
    fs::remove_file(claude.join(".kokoronome-owned.json")).unwrap();
    fs::write(claude.join(".kokoronome-tmp-4-5-6"), "partial").unwrap();
    let plan = plan_deinit(p).unwrap();
    assert!(
        plan.to_string()
            .contains("Remove: .agents/skills/kokoronome/.kokoronome-tmp-1-2-3\n"),
        "{plan}"
    );
    let result = apply_deinit(&plan);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(!agents.exists());
    assert!(!claude.exists());
}
#[test]
fn temporary_file_lookalikes_remain_user_content() {
    let names = [
        ".kokoronome-tmp-notes",
        ".kokoronome-tmp-1-2",
        ".kokoronome-tmp-1-2-3.md",
    ];
    let temp = initialized();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome");
    for name in names {
        fs::write(dir.join(name), "mine").unwrap();
    }
    assert_eq!(deinit(p).code, 0);
    let again = init(
        p,
        &InitOptions {
            yes: true,
            force: true,
            ..Default::default()
        },
    );
    assert_eq!(again.code, 1, "{}", again.stdout);
    assert!(
        again.stderr.contains("unmanaged skill conflict")
            && again.stderr.contains("move or delete"),
        "{}",
        again.stderr
    );
    for name in names {
        assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), "mine");
    }
}
#[test]
fn temporary_name_directory_remains_user_content() {
    let temp = initialized();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome/.kokoronome-tmp-7-8-9");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("notes.md"), "mine").unwrap();
    assert_eq!(deinit(p).code, 0);
    assert_eq!(fs::read_to_string(dir.join("notes.md")).unwrap(), "mine");
}
#[test]
fn recorded_file_with_temporary_name_follows_its_ownership_hash() {
    let name = ".kokoronome-tmp-1-2-3";
    let remove = format!("Remove: .agents/skills/kokoronome/{name}\n");
    let unedited_temp = initialized();
    let unedited = unedited_temp.path();
    add_owned(&unedited.join(".agents/skills/kokoronome"), name, "owned");
    let plan = plan_deinit(unedited).unwrap();
    assert_eq!(plan.to_string().matches(&remove).count(), 1, "{plan}");
    assert_eq!(apply_deinit(&plan).code, 0);
    assert!(!unedited.join(".agents/skills/kokoronome").exists());

    let edited_temp = initialized();
    let edited = edited_temp.path();
    let file = edited.join(".agents/skills/kokoronome").join(name);
    add_owned(&edited.join(".agents/skills/kokoronome"), name, "owned");
    fs::write(&file, "my edits").unwrap();
    let reinit = init(
        edited,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(reinit.code, 0, "{}", reinit.stderr);
    assert_eq!(fs::read_to_string(&file).unwrap(), "my edits");
    let plan = plan_deinit(edited).unwrap();
    assert!(!plan.to_string().contains(&remove), "{plan}");
    assert_eq!(apply_deinit(&plan).code, 0);
    assert_eq!(fs::read_to_string(&file).unwrap(), "my edits");
}
/// Write `content` to `name` under the skill directory `dir` and record it as owned.
fn add_owned(dir: &std::path::Path, name: &str, content: &str) {
    use sha2::{Digest, Sha256};
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    let marker = dir.join(".kokoronome-owned.json");
    let mut record: serde_json::Map<String, serde_json::Value> =
        serde_json::from_slice(&fs::read(&marker).unwrap()).unwrap();
    record.insert(name.into(), format!("{:x}", Sha256::digest(content)).into());
    fs::write(&marker, serde_json::to_vec(&record).unwrap()).unwrap();
}
#[cfg(unix)]
#[test]
fn deinit_rerun_removes_nested_owned_directories_after_late_failure() {
    use std::os::unix::fs::PermissionsExt;
    let temp = initialized();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome");
    add_owned(&dir, "support/helper.md", "helper");
    let plan = plan_deinit(p).unwrap();
    // Only the configuration, removed last, lives directly in the root.
    fs::set_permissions(p, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = apply_deinit(&plan);
    fs::set_permissions(p, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(failed.code, 1);
    assert!(
        failed
            .stderr
            .contains("Not changed: kokoronome.config.json\n"),
        "{}",
        failed.stderr
    );
    let rerun = deinit(p);
    assert_eq!(rerun.code, 0, "{}", rerun.stderr);
    assert!(!dir.exists());
    let again = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(again.code, 0, "{}", again.stderr);
}
#[test]
fn deinit_removes_owned_directories_whose_files_are_already_gone() {
    let temp = initialized();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome");
    add_owned(&dir, "support/deep/helper.md", "helper");
    // A run stopped after removing the file and before its directories.
    fs::remove_file(dir.join("support/deep/helper.md")).unwrap();
    let result = deinit(p);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(!dir.exists());
}
#[cfg(unix)]
#[test]
fn failed_directory_removal_is_reported_and_rerun_finishes() {
    use std::os::unix::fs::PermissionsExt;
    let temp = initialized();
    let p = temp.path();
    let skills = p.join(".claude/skills");
    let plan = plan_deinit(p).unwrap();
    // The skill directory's files can be removed, but not the directory.
    fs::set_permissions(&skills, fs::Permissions::from_mode(0o500)).unwrap();
    let failed = apply_deinit(&plan);
    fs::set_permissions(&skills, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(failed.code, 1, "{}", failed.stdout);
    assert!(
        failed
            .stderr
            .contains("Not changed: .claude/skills/kokoronome, kokoronome.config.json\n"),
        "{}",
        failed.stderr
    );
    let rerun = deinit(p);
    assert_eq!(rerun.code, 0, "{}", rerun.stderr);
    assert!(!p.join(".claude/skills/kokoronome").exists());
    assert!(!p.join("kokoronome.config.json").exists());
}
#[test]
fn dry_run_and_existing_config() {
    let temp = root();
    let p = temp.path();
    assert_eq!(
        init(
            p,
            &InitOptions {
                dry_run: true,
                ..Default::default()
            }
        )
        .code,
        0
    );
    assert!(!p.join("kokoronome.config.json").exists());
    fs::write(p.join("kokoronome.config.json"), "user config").unwrap();
    assert_eq!(
        init(
            p,
            &InitOptions {
                yes: true,
                force: true,
                ..Default::default()
            }
        )
        .code,
        0
    );
    assert_eq!(
        fs::read_to_string(p.join("kokoronome.config.json")).unwrap(),
        "user config"
    );
}
/// The candidate configuration `init` prints during inspection.
fn proposal(p: &std::path::Path) -> Value {
    let outcome = init(
        p,
        &InitOptions {
            dry_run: true,
            ..Default::default()
        },
    );
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let body = outcome
        .stdout
        .split_once("Candidate configuration:\n")
        .unwrap()
        .1;
    serde_json::Deserializer::from_str(body)
        .into_iter::<Value>()
        .next()
        .unwrap()
        .unwrap()
}
#[test]
fn init_proposes_docs_directory_and_scanned_extension() {
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join("src")).unwrap();
    fs::write(p.join("src/a.ts"), "a\n").unwrap();
    fs::create_dir_all(p.join("docs")).unwrap();
    fs::write(p.join("docs/a.md"), "# A\n").unwrap();
    assert_eq!(
        proposal(p),
        json!({"include":{"code":{"paths":["src"],"extensions":[".ts"]},"docs":["docs"]}})
    );
}
#[test]
fn init_proposal_excludes_asset_lock_and_generated_files() {
    let temp = root();
    let p = temp.path();
    for dir in [
        "lib/nested",
        "assets",
        "ios/Runner",
        "ios/Runner.xcodeproj",
        "ios/Runner.xcworkspace",
        "infra",
        "site",
        "docs/guide",
    ] {
        fs::create_dir_all(p.join(dir)).unwrap();
    }
    fs::write(p.join("lib/a.dart"), "void a() {}\n").unwrap();
    fs::write(p.join("lib/nested/b.dart"), "void b() {}\n").unwrap();
    fs::write(p.join("assets/logo.png"), [0x89, b'P', b'N', b'G', 0]).unwrap();
    fs::write(p.join("assets/font.ttf"), [0, 1, 0, 0]).unwrap();
    fs::write(p.join("assets/palette.example"), "red\n").unwrap();
    fs::write(p.join("pubspec.lock"), "lock\n").unwrap();
    fs::write(p.join("Package.resolved"), "{}\n").unwrap();
    fs::write(p.join("ios/Runner/AppDelegate.swift"), "class A {}\n").unwrap();
    fs::write(
        p.join("ios/Runner.xcodeproj/project.pbxproj"),
        "// !$*UTF8*$!\n",
    )
    .unwrap();
    fs::write(
        p.join("ios/Runner.xcworkspace/contents.xcworkspacedata"),
        "<Workspace/>\n",
    )
    .unwrap();
    fs::write(p.join("infra/main.tf"), "terraform {}\n").unwrap();
    fs::write(p.join("site/logo.svg"), "<svg/>\n").unwrap();
    fs::write(p.join("README.md"), "# R\n").unwrap();
    fs::write(p.join("docs/guide/a.md"), "# A\n").unwrap();
    fs::write(p.join("docs/b.md"), "# B\n").unwrap();
    assert_eq!(
        proposal(p),
        json!({"include":{"code":{"paths":["infra","ios","lib"],"extensions":[".dart",".swift",".tf"]},"docs":["README.md","docs"]}})
    );
}
#[test]
fn init_proposes_c_source_and_header_extensions() {
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join("src")).unwrap();
    fs::write(p.join("src/main.c"), "int main(void) {}\n").unwrap();
    fs::create_dir_all(p.join("include")).unwrap();
    fs::write(p.join("include/util.h"), "int util(void);\n").unwrap();
    assert_eq!(
        proposal(p),
        json!({"include":{"code":{"paths":["include","src"],"extensions":[".c",".h"]},"docs":[]}})
    );
}
/// `init` reports extensions it skipped so they can be added to
/// `include.code.extensions` by hand.
#[test]
fn init_reports_skipped_extensions_and_empty_code_proposal() {
    let temp = root();
    let p = temp.path();
    fs::write(p.join("a.xyz"), "a\n").unwrap();
    fs::write(p.join("b.xyz"), "b\n").unwrap();
    fs::write(p.join("c.uvw"), "c\n").unwrap();
    let outcome = init(
        p,
        &InitOptions {
            dry_run: true,
            ..Default::default()
        },
    );
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    for expected in [
        "No code files proposed",
        ".xyz (2 files)",
        ".uvw (1 file)",
        "include.code.extensions",
    ] {
        assert!(
            outcome.stdout.contains(expected),
            "{expected}: {}",
            outcome.stdout
        );
    }
    assert_eq!(
        proposal(p)["include"]["code"],
        json!({"paths": [], "extensions": []})
    );
}
/// The skipped-extension note names at most five extensions no matter how
/// many were skipped.
#[test]
fn init_skipped_extensions_note_stays_short() {
    let temp = root();
    let p = temp.path();
    for ext in ["x1", "x2", "x3", "x4", "x5", "x6", "x7"] {
        fs::write(p.join(format!("f.{ext}")), "x\n").unwrap();
    }
    let outcome = init(
        p,
        &InitOptions {
            dry_run: true,
            ..Default::default()
        },
    );
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let note = outcome
        .stdout
        .lines()
        .find(|line| line.contains("Skipped extensions"))
        .expect("skipped-extensions note");
    assert!(note.contains(".x1 (1 file)"), "{note}");
    assert!(note.contains(".x5 (1 file)"), "{note}");
    assert!(!note.contains(".x6"), "{note}");
    assert!(note.contains("and 2 more"), "{note}");
}
/// A directory covering an entry the walk skipped cannot stand in for it:
/// narrower clean directories and literal files take its place so the
/// candidate still passes validation.
#[cfg(unix)]
#[test]
fn init_proposal_falls_back_around_skipped_entries() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join("docs/guide")).unwrap();
    fs::write(p.join("docs/guide/a.md"), "# A\n").unwrap();
    fs::write(p.join("docs/b.md"), "# B\n").unwrap();
    fs::create_dir_all(p.join("src/deep")).unwrap();
    fs::write(p.join("src/deep/a.rs"), "fn a() {}\n").unwrap();
    fs::write(p.join("main.rs"), "fn main() {}\n").unwrap();
    symlink("/nonexistent", p.join("docs/img.png")).unwrap();
    symlink("/nonexistent", p.join("src/link")).unwrap();
    assert_eq!(
        proposal(p),
        json!({"include":{"code":{"paths":["main.rs","src/deep"],"extensions":[".rs"]},"docs":["docs/b.md","docs/guide"]}})
    );
}
#[test]
fn init_drops_code_paths_covered_by_dot() {
    let temp = root();
    let p = temp.path();
    fs::write(p.join("main.rs"), "fn main() {}\n").unwrap();
    fs::create_dir_all(p.join("src")).unwrap();
    fs::write(p.join("src/a.rs"), "fn a() {}\n").unwrap();
    assert_eq!(proposal(p)["include"]["code"]["paths"], json!(["."]));
}
fn deinit(p: &std::path::Path) -> Outcome {
    let plan = plan_deinit(p).unwrap();
    apply_deinit(&plan)
}
#[cfg(unix)]
fn write_config(p: &std::path::Path, docs: &str) {
    fs::write(
        p.join("kokoronome.config.json"),
        format!("{{\"include\":{{\"code\":{{\"paths\":[\"src\"],\"extensions\":[\".rs\"]}},\"docs\":{docs}}}}}"),
    )
    .unwrap();
}
#[test]
fn init_deinit_init_round_trip_succeeds() {
    let temp = initialized();
    let p = temp.path();
    let result = deinit(p);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(!p.join(".agents/skills/kokoronome").exists());
    assert!(!p.join(".claude/skills/kokoronome").exists());
    let again = init(
        p,
        &InitOptions {
            yes: true,
            claude: true,
            ..Default::default()
        },
    );
    assert_eq!(again.code, 0, "{}", again.stderr);
    assert!(p.join(".agents/skills/kokoronome/SKILL.md").exists());
}
#[test]
fn empty_plain_skill_directory_is_treated_as_absent() {
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join(".agents/skills/kokoronome")).unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(p.join(".agents/skills/kokoronome/SKILL.md").exists());
}
#[test]
fn deinit_keeps_skill_directory_with_user_files() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join(".agents/skills/kokoronome/notes.txt"), "mine").unwrap();
    assert_eq!(deinit(p).code, 0);
    assert_eq!(
        fs::read_to_string(p.join(".agents/skills/kokoronome/notes.txt")).unwrap(),
        "mine"
    );
    assert!(!p.join(".claude/skills/kokoronome").exists());
}
#[cfg(unix)]
#[test]
fn rewrite_replaces_atomically_preserving_permissions_and_new_files_use_defaults() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let temp = initialized();
    let p = temp.path();
    let mode = |path: std::path::PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    fs::write(p.join("reference"), "x").unwrap();
    let default_mode = mode(p.join("reference"));
    assert_eq!(mode(p.join("kokoronome.config.json")), default_mode);
    assert_eq!(
        mode(p.join(".agents/skills/kokoronome/SKILL.md")),
        default_mode
    );
    fs::write(p.join("guide.md"), "<!-- @code src/a.rs -->\n# Guide\n").unwrap();
    fs::set_permissions(p.join("guide.md"), fs::Permissions::from_mode(0o755)).unwrap();
    // A hard link keeps the original inode, so an in-place write would show through it.
    fs::hard_link(p.join("guide.md"), p.join("guide.link")).unwrap();
    assert_eq!(deinit(p).code, 0);
    assert_eq!(fs::read_to_string(p.join("guide.md")).unwrap(), "# Guide\n");
    assert_eq!(mode(p.join("guide.md")), 0o755);
    assert_eq!(
        fs::read_to_string(p.join("guide.link")).unwrap(),
        "<!-- @code src/a.rs -->\n# Guide\n"
    );
    assert_ne!(
        fs::metadata(p.join("guide.md")).unwrap().ino(),
        fs::metadata(p.join("guide.link")).unwrap().ino()
    );
}
#[cfg(unix)]
#[test]
fn init_discovery_skips_and_reports_symlinks() {
    use std::os::unix::fs::symlink;
    let temp = root();
    let p = temp.path();
    fs::create_dir_all(p.join("node_modules/.bin")).unwrap();
    fs::write(p.join("node_modules/tool.js"), "x").unwrap();
    symlink("../tool.js", p.join("node_modules/.bin/tool")).unwrap();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(result.stdout.contains("node_modules/.bin/tool"));
    assert!(p.join("kokoronome.config.json").exists());
}
#[cfg(unix)]
#[test]
fn advisory_scan_skips_and_reports_symlinks() {
    use std::os::unix::fs::symlink;
    let temp = initialized();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::write(outside.join("run.sh"), "kokoronome validate").unwrap();
    fs::create_dir_all(p.join("scripts")).unwrap();
    symlink(outside.join("run.sh"), p.join("scripts/run.sh")).unwrap();
    let plan = plan_deinit(p).unwrap();
    assert!(plan.to_string().contains("scripts/run.sh"));
    assert!(plan.references.is_empty());
    assert_eq!(apply_deinit(&plan).code, 0);
}
#[cfg(unix)]
#[test]
fn symlinked_managed_doc_makes_cleanup_incomplete() {
    use std::os::unix::fs::symlink;
    let temp = initialized();
    let p = temp.path();
    let outside_temp = root();
    let outside = outside_temp.path();
    fs::write(
        outside.join("linked.md"),
        "<!-- @code src/a.rs -->\n# Linked\n",
    )
    .unwrap();
    fs::create_dir_all(p.join("docs")).unwrap();
    symlink(outside.join("linked.md"), p.join("docs/linked.md")).unwrap();
    write_config(p, "[\"docs\"]");
    let plan = plan_deinit(p).unwrap();
    assert!(plan.to_string().contains("docs/linked.md"));
    let result = apply_deinit(&plan);
    assert_eq!(result.code, 1);
    assert!(result.stderr.contains("docs/linked.md"));
    assert!(fs::read_to_string(outside.join("linked.md"))
        .unwrap()
        .contains("@code"));
}
#[test]
fn unparsable_config_still_plans_removal_but_reports_incomplete() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join("guide.md"), "<!-- @code src/a.rs -->\n# Guide\n").unwrap();
    fs::write(p.join("kokoronome.config.json"), "{ edited").unwrap();
    let plan = plan_deinit(p).unwrap();
    let shown = plan.to_string();
    assert!(shown.contains("Remove: kokoronome.config.json"));
    assert!(shown.contains("Remove: .agents/skills/kokoronome/SKILL.md"));
    assert!(shown.contains("manual"));
    let result = apply_deinit(&plan);
    assert_eq!(result.code, 1);
    assert!(result.stderr.contains("kokoronome.config.json"));
    assert!(!p.join("kokoronome.config.json").exists());
    assert!(!p.join(".agents/skills/kokoronome/SKILL.md").exists());
    assert!(fs::read_to_string(p.join("guide.md"))
        .unwrap()
        .contains("@code"));
}
#[test]
fn code_examples_and_lookalikes_are_preserved_but_canonical_annotations_removed() {
    let temp = initialized();
    let p = temp.path();
    let source = concat!(
        "<PRE class=\"example\">\n",
        "<!-- @code src/in_pre.rs -->\n",
        "</PRE>\n",
        "<code>\n",
        "<!-- @code src/in_code.rs -->\n",
        "</code>\n",
        "\n",
        "    <!-- @code src/indented.rs -->\n",
        "\n",
        "~~~html\n",
        "<!-- @code src/fenced.rs -->\n",
        "~~~\n",
        "<!-- ordinary\n",
        "<!-- @code src/comment.rs -->\n",
        "-->\n",
        "<!-- @codex src/lookalike.rs -->\n",
        "<!-- @code src/trailing.rs --> text\n",
        "<!-- @code src/valid.rs -->\n",
        "# Valid\n",
        "Paragraph\n",
        "<!-- @code src/interrupted.rs -->\n",
        "Interrupting text\n",
        "<!-- @code src/dangling.rs -->\n",
    );
    fs::write(p.join("guide.md"), source).unwrap();
    assert_eq!(deinit(p).code, 0);
    let after = fs::read_to_string(p.join("guide.md")).unwrap();
    for kept in [
        "in_pre",
        "indented",
        "fenced",
        "comment",
        "lookalike",
        "trailing",
    ] {
        assert!(
            after.contains(&format!("src/{kept}.rs")),
            "{kept} removed:\n{after}"
        );
    }
    // `<code>` is inline HTML, not a CommonMark type-1 block, so its line is an annotation.
    for removed in ["in_code", "valid", "interrupted", "dangling"] {
        assert!(
            !after.contains(&format!("src/{removed}.rs")),
            "{removed} kept:\n{after}"
        );
    }
}
#[test]
fn agent_instruction_references_are_reported() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join("AGENTS.md"), "Run kokoronome check.\n").unwrap();
    fs::write(p.join("CLAUDE.md"), "Use Kokoronome.\n").unwrap();
    fs::write(
        p.join(".claude/settings.json"),
        "{\"hooks\":\"kokoronome validate\"}",
    )
    .unwrap();
    let plan = plan_deinit(p).unwrap();
    for name in ["AGENTS.md", "CLAUDE.md", ".claude/settings.json"] {
        assert!(
            plan.references.iter().any(|r| r == name),
            "{name}: {:?}",
            plan.references
        );
    }
}
fn deinit_guide(source: &str) -> (Outcome, String, String) {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join("guide.md"), source).unwrap();
    let plan = plan_deinit(p).unwrap().to_string();
    let result = deinit(p);
    let after = fs::read_to_string(p.join("guide.md")).unwrap();
    (result, after, plan)
}
#[test]
fn html_block_regressions_preserve_examples_without_panicking() {
    for (source, line) in [
        ("<pre\n>\n<!-- @code src/example.rs -->\n</pre>\n", 3),
        (
            "<pre title=\"\n<!-- @code src/example.rs -->\n\">\nexample\n</pre>\n",
            2,
        ),
        (
            "Use <letter in prose\n<pre>\n<!-- @code src/example.rs -->\n</pre>\n",
            3,
        ),
    ] {
        let (result, after, plan) = deinit_guide(source);
        assert_eq!(result.code, 0, "{source:?}: {}", result.stderr);
        assert!(result.stdout.contains("Removal complete."));
        assert_eq!(after, source);
        let example = format!("guide.md:{line} (inside HTML block example)");
        assert!(plan.contains(&example), "{plan}");
    }
}
#[test]
fn closing_tag_ends_html_block_even_after_stray_quote() {
    let source = "<pre>\nUse <letter ' in prose\n</pre>\n<!-- @code src/real.rs -->\n# Real\n";
    let (result, after, plan) = deinit_guide(source);
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(result.stdout.contains("Removal complete."));
    assert_eq!(after, "<pre>\nUse <letter ' in prose\n</pre>\n# Real\n");
    assert!(!plan.contains("example"), "{plan}");
}
#[test]
fn unterminated_html_block_annotation_makes_removal_incomplete() {
    let source = "<!-- @code src/real.rs -->\n# Real\n<pre>\n<!-- @code src/example.rs -->\n";
    let (result, after, plan) = deinit_guide(source);
    assert_eq!(result.code, 1);
    assert!(!result.stdout.contains("Removal complete."));
    assert!(result.stderr.contains("guide.md:4"), "{}", result.stderr);
    assert_eq!(after, "# Real\n<pre>\n<!-- @code src/example.rs -->\n");
    assert!(
        plan.contains("guide.md:4 (inside an unterminated HTML block, review manually)"),
        "{plan}"
    );
    assert!(!plan.contains("example)"), "{plan}");
}
#[test]
fn unterminated_html_block_without_annotations_is_complete() {
    let (result, after, _) = deinit_guide("<!-- @code src/a.rs -->\n# A\n<pre>\ntext\n");
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert_eq!(after, "# A\n<pre>\ntext\n");
}
fn snapshot(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    fn visit(base: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            if path.is_dir() {
                out.push((format!("{name}/"), Vec::new()));
                visit(base, &path, out);
            } else {
                out.push((name, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    visit(dir, dir, &mut out);
    out
}
#[test]
fn hook_and_script_references_are_reported_and_never_rewritten() {
    let temp = initialized();
    let p = temp.path();
    fs::create_dir_all(p.join(".githooks")).unwrap();
    fs::create_dir_all(p.join("scripts")).unwrap();
    let hook = "#!/bin/sh\nkokoronome validate\n";
    let script = "#!/bin/sh\nkokoronome validate --json\n";
    fs::write(p.join(".githooks/pre-commit"), hook).unwrap();
    fs::write(p.join("scripts/check.sh"), script).unwrap();
    let plan = plan_deinit(p).unwrap();
    let text = plan.to_string();
    for name in [".githooks/pre-commit", "scripts/check.sh"] {
        assert!(plan.references.iter().any(|r| r == name), "{name}");
        assert!(text.contains(&format!("Manual reference cleanup: {name}")));
    }
    assert_eq!(apply_deinit(&plan).code, 0);
    assert_eq!(
        fs::read_to_string(p.join(".githooks/pre-commit")).unwrap(),
        hook
    );
    assert_eq!(
        fs::read_to_string(p.join("scripts/check.sh")).unwrap(),
        script
    );
}
#[test]
fn skill_locations_default_agents_and_optional_claude() {
    let temp = root();
    let p = temp.path();
    let result = init(
        p,
        &InitOptions {
            yes: true,
            ..Default::default()
        },
    );
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert!(p.join(".agents/skills/kokoronome/SKILL.md").is_file());
    assert!(!p.join(".claude/skills/kokoronome").exists());
    let q_temp = initialized();
    let q = q_temp.path();
    let agents = fs::read(q.join(".agents/skills/kokoronome/SKILL.md")).unwrap();
    let claude = fs::read(q.join(".claude/skills/kokoronome/SKILL.md")).unwrap();
    assert_eq!(agents, claude);
}
#[test]
fn init_writes_the_confirmed_plan_or_nothing() {
    let run = |during: &dyn Fn(&Path)| {
        let temp = root();
        let p = temp.path();
        fs::create_dir(p.join("src")).unwrap();
        fs::write(p.join("src/a.rs"), "fn a() {}\n").unwrap();
        let invocation = kokoronome::cli::Invocation::parse(&["init".into()], p).unwrap();
        let mut shown = String::new();
        let result = kokoronome::cli::dispatch_with_confirmation(invocation, "", |plan| {
            shown = plan.into();
            during(p);
            true
        });
        (temp, shown, result)
    };

    let (temp, shown, result) = run(&|p| {
        fs::create_dir(p.join("other")).unwrap();
        fs::write(p.join("other/b.py"), "pass\n").unwrap();
    });
    assert_eq!(result.exit_code, 0, "{}", result.stderr);
    let written = fs::read_to_string(temp.path().join("kokoronome.config.json")).unwrap();
    assert!(
        shown.contains(&written),
        "shown:\n{shown}\nwritten:\n{written}"
    );

    let (temp, _, result) = run(&|p| fs::write(p.join("kokoronome.config.json"), "{}").unwrap());
    assert_eq!(result.exit_code, 1);
    assert!(result.stderr.contains("plan is stale"), "{}", result.stderr);
    assert_eq!(
        fs::read_to_string(temp.path().join("kokoronome.config.json")).unwrap(),
        "{}"
    );
    assert!(!temp.path().join(".agents").exists());
}
#[test]
fn declined_confirmation_leaves_project_byte_identical() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join("guide.md"), "<!-- @code src/a.rs -->\n# Guide\n").unwrap();
    fs::create_dir_all(p.join(".githooks")).unwrap();
    fs::write(p.join(".githooks/pre-commit"), "kokoronome validate\n").unwrap();
    let before = snapshot(p);
    let invocation = kokoronome::cli::Invocation::parse(&["deinit".into()], p).unwrap();
    let mut asked = false;
    let result = kokoronome::cli::dispatch_with_confirmation(invocation, "", |plan| {
        asked = true;
        assert!(plan.contains("guide.md"));
        false
    });
    assert!(asked);
    assert_ne!(result.exit_code, 0, "{}", result.stdout);
    assert_eq!(snapshot(p), before);
}
#[test]
fn embedded_skill_names_current_commands_only() {
    let temp = initialized();
    let p = temp.path();
    let text = fs::read_to_string(p.join(".agents/skills/kokoronome/SKILL.md")).unwrap();
    for word in ["validate", "links", "unlinked", "docs"] {
        assert!(text.contains(&format!("kokoronome {word}")), "{word}");
    }
    let lower = text.to_lowercase();
    for old in ["check", "related", "context", "graph", "lsp"] {
        assert!(
            !lower
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w == old),
            "{old}"
        );
    }
}
#[test]
fn deinit_leaves_a_document_with_a_nul_byte_unchanged() {
    let source = "<!-- @code src/a.rs -->\n# A\n\0";
    let (result, after, _) = deinit_guide(source);
    assert_eq!(result.code, 1);
    assert!(result.stderr.contains("guide.md"), "{}", result.stderr);
    assert_eq!(after, source);
}
#[test]
fn deinit_rewrites_only_markdown_that_the_configuration_includes() {
    let temp = initialized();
    let p = temp.path();
    let source = "<!-- @code src/a.rs -->\n# A\n";
    fs::create_dir(p.join("docs")).unwrap();
    fs::write(
        p.join("kokoronome.config.json"),
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["docs"]}}"#,
    )
    .unwrap();
    // `deinit` reads AGENTS.md too, but only to find references to the CLI.
    let kept = ["docs/notes.txt", "AGENTS.md", "other.md"];
    for name in kept.into_iter().chain(["docs/a.md"]) {
        fs::write(p.join(name), source).unwrap();
    }
    assert_eq!(deinit(p).code, 0);
    for name in kept {
        assert_eq!(fs::read_to_string(p.join(name)).unwrap(), source, "{name}");
    }
    assert_eq!(fs::read_to_string(p.join("docs/a.md")).unwrap(), "# A\n");
}
#[cfg(unix)]
#[test]
fn an_unreadable_document_makes_removal_incomplete_but_an_unreadable_script_does_not() {
    use std::os::unix::fs::PermissionsExt;
    for (name, code) in [("guide.md", 1), ("scripts/check.sh", 0)] {
        let temp = initialized();
        let p = temp.path();
        fs::create_dir(p.join("scripts")).unwrap();
        fs::write(p.join(name), "text\n").unwrap();
        fs::set_permissions(p.join(name), fs::Permissions::from_mode(0o000)).unwrap();
        let plan = plan_deinit(p).unwrap().to_string();
        assert!(plan.contains(name), "{plan}");
        let result = deinit(p);
        assert_eq!(result.code, code, "{name}: {}", result.stderr);
        assert_eq!(result.stderr.contains(name), code == 1, "{name}");
    }
}
#[test]
fn an_invalid_ownership_record_authorizes_nothing() {
    let digest = "a".repeat(64);
    for (name, digest) in [
        ("SKILL.md", "a".repeat(63)),
        ("SKILL.md", "g".repeat(64)),
        (".kokoronome-owned.json", digest),
    ] {
        let temp = initialized();
        let p = temp.path();
        let marker = p.join(".agents/skills/kokoronome/.kokoronome-owned.json");
        fs::write(marker, json!({ name: digest }).to_string()).unwrap();
        let before = snapshot(p);
        let error = plan_deinit(p).unwrap_err();
        assert!(error.contains(name), "{error}");
        let forced = init(
            p,
            &InitOptions {
                yes: true,
                force: true,
                ..Default::default()
            },
        );
        assert_eq!(forced.code, 1, "{}", forced.stdout);
        assert_eq!(snapshot(p), before, "{name}: {digest}");
    }
}
#[cfg(unix)]
#[test]
fn deinit_refuses_a_skill_directory_that_it_cannot_inspect() {
    use std::os::unix::fs::PermissionsExt;
    let temp = initialized();
    let p = temp.path();
    for dir in [
        ".agents/skills/kokoronome",
        ".agents/skills",
        ".agents",
        ".claude/skills/kokoronome",
    ] {
        fs::set_permissions(p.join(dir), fs::Permissions::from_mode(0o000)).unwrap();
        let plan = plan_deinit(p);
        fs::set_permissions(p.join(dir), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(plan.unwrap_err().contains(dir), "{dir}");
    }
}
#[cfg(unix)]
#[test]
fn deinit_keeps_what_it_cannot_inspect_inside_a_skill_directory() {
    use std::os::unix::fs::PermissionsExt;
    let temp = initialized();
    let p = temp.path();
    let private = p.join(".agents/skills/kokoronome/private");
    fs::create_dir(&private).unwrap();
    fs::write(private.join("notes.md"), "mine").unwrap();
    fs::set_permissions(&private, fs::Permissions::from_mode(0o000)).unwrap();
    let plan = plan_deinit(p).unwrap();
    let result = apply_deinit(&plan);
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
    let kept = "Preserve/manual review: .agents/skills/kokoronome/private (";
    assert!(plan.to_string().contains(kept), "{plan}");
    assert_eq!(result.code, 0, "{}", result.stderr);
    assert_eq!(
        fs::read_to_string(private.join("notes.md")).unwrap(),
        "mine"
    );
}
#[test]
fn the_removal_plan_lists_each_user_file_in_a_skill_directory() {
    let temp = initialized();
    let p = temp.path();
    let dir = ".agents/skills/kokoronome";
    fs::write(p.join(dir).join("notes.txt"), "mine").unwrap();
    let plan = plan_deinit(p).unwrap();
    assert_eq!(plan.preserved, [format!("{dir}/notes.txt")]);
    let removal = format!("Remove directory if empty: {dir}\n");
    assert!(!plan.to_string().contains(&removal), "{plan}");
}
#[test]
fn an_edited_skill_file_is_not_rewritten_as_documentation() {
    let temp = initialized();
    let p = temp.path();
    fs::write(
        p.join("kokoronome.config.json"),
        r#"{"include":{"code":{"paths":["src"],"extensions":[".rs"]},"docs":["**/*.md"]}}"#,
    )
    .unwrap();
    let skill = p.join(".agents/skills/kokoronome/SKILL.md");
    let source = "<!-- @code src/a.rs -->\n# Mine\n";
    fs::write(&skill, source).unwrap();
    assert_eq!(deinit(p).code, 0);
    assert_eq!(fs::read_to_string(&skill).unwrap(), source);
}
#[test]
fn only_tool_files_that_name_the_cli_are_references() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join("guide.md"), "Run kokoronome.\n").unwrap();
    fs::write(p.join("justfile"), "test:\n\tcargo test --workspace\n").unwrap();
    fs::write(p.join("Makefile"), "check:\n\tkokoronome validate\n").unwrap();
    assert_eq!(plan_deinit(p).unwrap().references, ["Makefile"]);
}
#[test]
fn init_lists_five_skipped_extensions_without_a_remainder() {
    let temp = root();
    let p = temp.path();
    for ext in ["x1", "x2", "x3", "x4", "x5"] {
        fs::write(p.join(format!("f.{ext}")), "x\n").unwrap();
    }
    let options = InitOptions {
        dry_run: true,
        ..Default::default()
    };
    let shown = init(p, &options).stdout;
    assert!(shown.contains(".x5 (1 file). Add"), "{shown}");
}
#[test]
fn deinit_accepts_an_empty_skill_directory_that_is_already_gone() {
    let temp = root();
    let p = temp.path();
    let dir = p.join(".agents/skills/kokoronome");
    fs::create_dir_all(&dir).unwrap();
    let plan = plan_deinit(p).unwrap();
    assert!(plan.to_string().contains("Remove directory if empty"));
    fs::remove_dir(&dir).unwrap();
    let result = apply_deinit(&plan);
    assert_eq!(result.code, 0, "{}", result.stderr);
}
#[test]
fn init_never_proposes_hidden_files_or_its_own_skill() {
    let temp = initialized();
    let p = temp.path();
    fs::write(p.join(".hidden.rs"), "fn a() {}\n").unwrap();
    fs::remove_file(p.join("kokoronome.config.json")).unwrap();
    assert_eq!(
        proposal(p),
        json!({"include":{"code":{"paths":[],"extensions":[]},"docs":["guide.md"]}})
    );
}
