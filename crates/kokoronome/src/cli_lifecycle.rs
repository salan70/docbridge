use crate::{
    cli::{success, Response},
    lifecycle::{self, InitOptions, Outcome},
};
use std::path::{Path, PathBuf};

const INIT_USAGE: &str =
    "Usage: kokoronome init [--root <directory>] [--dry-run] [--yes] [--force] [--claude]\n";
const DEINIT_USAGE: &str = "Usage: kokoronome deinit [--dry-run]\n";

pub(crate) fn deinitialize(
    root: &Path,
    args: &[String],
    confirm: &mut dyn FnMut(&str) -> bool,
) -> Response {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let dry_run = match args.as_slice() {
        [] => false,
        ["--dry-run"] => true,
        ["--help" | "-h"] => return success(DEINIT_USAGE.into()),
        _ => return failure(DEINIT_USAGE),
    };
    let plan = match lifecycle::plan_deinit(root) {
        Ok(plan) => plan,
        Err(error) => return result_error(error),
    };
    let rendered = plan.to_string();
    if dry_run {
        return success(rendered);
    }
    if !confirm(&rendered) {
        return Response {
            stdout: rendered,
            stderr: "Interactive confirmation is required; no changes made.\n".into(),
            exit_code: 1,
        };
    }
    response(lifecycle::apply_deinit(&plan))
}

pub(crate) fn initialize(
    mut root: PathBuf,
    args: &[String],
    confirm: &mut dyn FnMut(&str) -> bool,
) -> Response {
    let mut options = InitOptions::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dry-run" => options.dry_run = true,
            "--yes" => options.yes = true,
            "--force" => options.force = true,
            "--claude" => options.claude = true,
            "--help" | "-h" => return success(INIT_USAGE.into()),
            "--root" => {
                let Some(directory) = args.next().filter(|arg| !arg.starts_with('-')) else {
                    return failure(INIT_USAGE);
                };
                root = root.join(directory);
            }
            _ => return failure(INIT_USAGE),
        }
    }
    let inspected = lifecycle::init(&root, &options);
    if inspected.code != 0 || options.dry_run || options.yes || !confirm(&inspected.stdout) {
        return response(inspected);
    }
    options.yes = true;
    response(lifecycle::init(&root, &options))
}

fn response(outcome: Outcome) -> Response {
    let mut stderr = outcome.stderr;
    if !stderr.is_empty() && !stderr.ends_with('\n') {
        stderr.push('\n');
    }
    Response {
        stdout: outcome.stdout,
        stderr,
        exit_code: outcome.code,
    }
}

fn failure(usage: &str) -> Response {
    Response {
        stdout: String::new(),
        stderr: usage.into(),
        exit_code: 3,
    }
}

fn result_error(error: String) -> Response {
    Response {
        stdout: String::new(),
        stderr: format!("{error}\n"),
        exit_code: 1,
    }
}
