use std::{path::Path, process::Command};
mod commit_message;
mod content_check;
mod merge_class;
mod release;
mod skill_check;

struct Reply {
    code: i32,
    out: String,
    err: String,
}
trait Runner {
    fn run(&mut self, program: &Path, args: &[String], cwd: &Path) -> Result<Reply, String>;
}
struct System;
impl Runner for System {
    fn run(&mut self, program: &Path, args: &[String], cwd: &Path) -> Result<Reply, String> {
        let o = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .output()
            .map_err(|e| format!("{}: {e}", program.display()))?;
        Ok(Reply {
            code: o.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&o.stdout).into(),
            err: String::from_utf8_lossy(&o.stderr).into(),
        })
    }
}
fn execute(
    args: &[String],
    root: &Path,
    runner: &mut impl Runner,
) -> Result<String, (i32, String)> {
    match args.first().map(String::as_str) {
        Some("release") if args.len() == 3 => {
            release::prepare(root, &args[1], &args[2], runner).map_err(|e| (1, e))
        }
        Some("skill-check") if args.len() == 2 => {
            skill_check::check(root, &root.join(&args[1]), runner).map_err(|e| (1, e))
        }
        Some("commit-message") if args.len() == 2 => commit_message::check_file(root, &args[1])
            .map(|()| String::new())
            .map_err(|e| (1, e)),
        Some("content-check") if args.len() == 1 => content_check::check(root, runner)
            .map(|()| String::new())
            .map_err(|e| (1, e)),
        Some("merge-class") if args.len() == 3 => {
            merge_class::classify(root, &args[1], &args[2], runner).map_err(|e| (1, e))
        }
        _ => Err((
            2,
            "usage: xtask release X.Y.Z YYYY-MM-DD | xtask skill-check KOKORONOME_BINARY | \
             xtask commit-message FILE | xtask content-check | xtask merge-class BASE HEAD"
                .into(),
        )),
    }
}
fn main() {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let result = std::env::current_dir()
        .map_err(|e| (1, e.to_string()))
        .and_then(|root| execute(&args, &root, &mut System));
    match result {
        Ok(s) if s.is_empty() => {}
        Ok(s) => println!("{s}"),
        Err((code, message)) => {
            eprintln!("{message}");
            std::process::exit(code);
        }
    }
}
fn read(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    #[test]
    fn signaled_child_is_not_an_expected_exit_one() {
        let reply = System
            .run(
                Path::new("/bin/sh"),
                &["-c".into(), "kill -TERM $$".into()],
                Path::new("/"),
            )
            .unwrap();
        assert_eq!(reply.code, -1);
    }
}
