pub use crate::snapshot::ReviewSource;
use crate::{
    output::{Graph, QueryDiagnostic},
    project::Project,
    query,
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const HELP: &str = "Kokoronome\n\nCommands:\n  validate  Validate configuration and Markdown links\n  links     Retrieve direct file/section links\n  review    Show unchanged sections linked to changed code\n  unlinked  List uncovered code and Markdown regions\n  init      Initialize project assets\n  deinit    Remove project assets safely\n  docs      Read embedded guides\n  help      Show this help or a command's help\n\nRead commands: --json --root <directory>\nlinks: [selectors ...] --stdin --include-content --sections --ignore-unmanaged\nreview: (--staged | --base <revision>) [--include-content]\nunlinked: [selectors ...] --stdin --ignore-unmanaged\n--version prints the installed version.\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Validate,
    Links,
    Unlinked,
    Review,
    Init,
    Deinit,
    Docs,
    Help,
    Version,
}

#[derive(Debug, Clone)]
pub struct Invocation {
    pub command: Command,
    pub root: PathBuf,
    pub json: bool,
    pub include_content: bool,
    pub ignore_unmanaged: bool,
    pub stdin: bool,
    pub sections: bool,
    pub review_source: Option<ReviewSource>,
    pub selectors: Vec<String>,
    /// Additional command owners parse these arguments in their own public handler.
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub stdout: String,
    pub stderr: String,
    pub exit_code: i32,
}

impl Invocation {
    pub fn parse(args: &[String], cwd: &Path) -> Result<Self, Response> {
        Self::parse_inner(args, cwd).map_err(|mut response| {
            if args.iter().any(|arg| arg == "--json") {
                let diagnostics = vec![QueryDiagnostic::new(
                    "usage",
                    "",
                    None,
                    response.stderr.trim_end(),
                )];
                response.stdout = if args.first().is_some_and(|s| s == "validate") {
                    validation_json(&diagnostics, 0, 0, false)
                } else if args.first().is_some_and(|s| s == "review") {
                    serialize(&crate::review::Report::failed(diagnostics))
                } else {
                    serialize(&Graph {
                        nodes: Vec::new(),
                        edges: Vec::new(),
                        diagnostics,
                        complete: false,
                        contents: None,
                    })
                };
            }
            response
        })
    }

    fn parse_inner(args: &[String], cwd: &Path) -> Result<Self, Response> {
        // `help` aliases `--help`; `help <command>` aliases `<command> --help`.
        if args.first().is_some_and(|arg| arg == "help") {
            if let Some(flag) = args.get(1).filter(|arg| arg.starts_with('-')) {
                return Err(failure(3, format!("unknown command: {flag}")));
            }
            if let Some(extra) = args.get(2) {
                return Err(if extra.starts_with('-') {
                    failure(3, format!("unknown argument: {extra}"))
                } else {
                    failure(3, format!("unexpected argument: {extra}"))
                });
            }
            let mut rewritten = Vec::with_capacity(args.len());
            if let Some(command) = args.get(1) {
                rewritten.push(command.clone());
            }
            rewritten.push("--help".to_string());
            rewritten.extend(args.iter().skip(2).cloned());
            return Self::parse_inner(&rewritten, cwd);
        }
        let command = match args.first().map(String::as_str) {
            None | Some("--help" | "-h") => Command::Help,
            Some("--version" | "-V") => Command::Version,
            Some("validate") => Command::Validate,
            Some("links") => Command::Links,
            Some("unlinked") => Command::Unlinked,
            Some("review") => Command::Review,
            Some("init") => Command::Init,
            Some("deinit") => Command::Deinit,
            Some("docs") => Command::Docs,
            Some(other) => return Err(failure(3, format!("unknown command: {other}"))),
        };
        let mut invocation = Self {
            command,
            root: cwd.to_path_buf(),
            json: false,
            include_content: false,
            ignore_unmanaged: false,
            stdin: false,
            sections: false,
            review_source: None,
            selectors: Vec::new(),
            extra_args: Vec::new(),
        };
        if matches!(
            invocation.command,
            Command::Init | Command::Deinit | Command::Docs
        ) {
            invocation.extra_args = args[1..].to_vec();
            return Ok(invocation);
        }
        let mut args = args.iter().skip(1);
        let mut positional = false;
        while let Some(arg) = args.next() {
            if !positional {
                match arg.as_str() {
                    "--help" | "-h" => {
                        invocation.command = Command::Help;
                        return Ok(invocation);
                    }
                    "--json" => {
                        invocation.json = true;
                        continue;
                    }
                    "--root" => {
                        let root = args
                            .next()
                            .filter(|s| !s.starts_with('-'))
                            .ok_or_else(|| failure(3, "--root requires a directory"))?;
                        invocation.root = cwd.join(root);
                        continue;
                    }
                    "--stdin"
                        if matches!(invocation.command, Command::Links | Command::Unlinked) =>
                    {
                        invocation.stdin = true;
                        continue;
                    }
                    "--staged" | "--base" if invocation.command == Command::Review => {
                        if invocation.review_source.is_some() {
                            return Err(failure(3, "choose exactly one of --staged or --base"));
                        }
                        invocation.review_source = Some(if arg == "--staged" {
                            ReviewSource::Staged
                        } else {
                            let rev = args
                                .next()
                                .filter(|s| !s.is_empty() && !s.starts_with('-'))
                                .ok_or_else(|| failure(3, "--base requires a revision"))?;
                            ReviewSource::Base(rev.clone())
                        });
                        continue;
                    }
                    "--include-content"
                        if matches!(invocation.command, Command::Links | Command::Review) =>
                    {
                        invocation.include_content = true;
                        continue;
                    }
                    "--ignore-unmanaged"
                        if matches!(invocation.command, Command::Links | Command::Unlinked) =>
                    {
                        invocation.ignore_unmanaged = true;
                        continue;
                    }
                    "--sections" if invocation.command == Command::Links => {
                        invocation.sections = true;
                        continue;
                    }
                    "--" => {
                        positional = true;
                        continue;
                    }
                    value if value.starts_with('-') => {
                        return Err(failure(3, format!("unknown argument: {value}")))
                    }
                    _ => {}
                }
            }
            if !matches!(invocation.command, Command::Links | Command::Unlinked) {
                return Err(failure(3, format!("unexpected argument: {arg}")));
            }
            invocation.selectors.push(arg.clone());
        }
        if invocation.command == Command::Review && invocation.review_source.is_none() {
            return Err(failure(3, "review requires --staged or --base <revision>"));
        }
        Ok(invocation)
    }
}

/// Keep lifecycle/docs wiring here; read-query implementation is independent.
pub fn dispatch_with_confirmation(
    mut invocation: Invocation,
    stdin: &str,
    mut confirm: impl FnMut(&str) -> bool,
) -> Response {
    match invocation.command {
        Command::Help => {
            return Response {
                stdout: HELP.into(),
                stderr: String::new(),
                exit_code: 0,
            }
        }
        Command::Version => {
            return Response {
                stdout: format!("kokoronome {}\n", env!("CARGO_PKG_VERSION")),
                stderr: String::new(),
                exit_code: 0,
            }
        }
        Command::Docs => return embedded_docs(&invocation.extra_args),
        Command::Review => {
            let Some(source) = &invocation.review_source else {
                return failure(3, "review requires --staged or --base <revision>");
            };
            let report = crate::review::run(&invocation.root, source, invocation.include_content);
            return Response {
                stdout: if invocation.json {
                    serialize(&report)
                } else {
                    report.text()
                },
                stderr: diagnostic_text(&report.diagnostics),
                exit_code: i32::from(!report.complete),
            };
        }
        Command::Init | Command::Deinit => {
            return crate::cli_lifecycle::dispatch(invocation, &mut confirm)
        }
        _ => {}
    }
    let project = match Project::load(&invocation.root) {
        Ok(project) => project,
        Err(message) => {
            let diagnostics = vec![QueryDiagnostic::new(
                "configuration",
                "kokoronome.config.json",
                None,
                message,
            )];
            let stdout = if invocation.json {
                if invocation.command == Command::Validate {
                    validation_json(&diagnostics, 0, 0, false)
                } else {
                    serialize(&Graph {
                        nodes: Vec::new(),
                        edges: Vec::new(),
                        diagnostics: diagnostics.clone(),
                        complete: false,
                        contents: None,
                    })
                }
            } else {
                String::new()
            };
            return Response {
                stdout,
                stderr: diagnostic_text(&diagnostics),
                exit_code: 1,
            };
        }
    };
    if invocation.stdin {
        invocation.selectors.extend(
            stdin
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(str::to_string),
        );
    }
    let mut seen = BTreeSet::new();
    invocation.selectors.retain(|s| seen.insert(s.clone()));
    if invocation.command == Command::Validate {
        return Response {
            stdout: if invocation.json {
                validation_json(
                    &project.diagnostics,
                    project.files.len(),
                    project.edges.len(),
                    project.complete,
                )
            } else {
                format!(
                    "{} files, {} links, {} errors\n",
                    project.files.len(),
                    project.edges.len(),
                    project.diagnostics.len()
                )
            },
            stderr: diagnostic_text(&project.diagnostics),
            exit_code: i32::from(!project.complete),
        };
    }
    // Empty stdin is an explicit empty selection, unlike a bare whole-project request.
    let graph = if invocation.stdin && invocation.selectors.is_empty() {
        Graph {
            nodes: Vec::new(),
            edges: Vec::new(),
            diagnostics: project.diagnostics.clone(),
            complete: project.complete,
            contents: invocation.include_content.then(Vec::new),
        }
    } else if invocation.command == Command::Unlinked {
        query::unlinked(&project, &invocation.selectors, invocation.ignore_unmanaged)
    } else if invocation.sections {
        query::sections(
            &project,
            &invocation.selectors,
            invocation.include_content,
            invocation.ignore_unmanaged,
        )
    } else {
        query::links(
            &project,
            &invocation.selectors,
            invocation.include_content,
            invocation.ignore_unmanaged,
        )
    };
    let exit_code = if graph.complete {
        0
    } else if invocation.command == Command::Links && !graph.nodes.is_empty() {
        2
    } else {
        1
    };
    Response {
        stdout: if invocation.json {
            serialize(&graph)
        } else {
            graph.text(invocation.include_content)
        },
        stderr: diagnostic_text(&graph.diagnostics),
        exit_code,
    }
}

fn embedded_docs(args: &[String]) -> Response {
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let stdout = match args.as_slice() {
        [] => crate::docs::overview(),
        ["list"] => crate::docs::list(),
        ["show", name] => match crate::docs::show(name) {
            Some(content) => content.to_owned(),
            None => return failure(3, format!("unknown guide: {name}")),
        },
        ["--help" | "-h"] => "Usage: kokoronome docs [list | show <name>]\n".into(),
        _ => return failure(3, "Usage: kokoronome docs [list | show <name>]"),
    };
    Response {
        stdout,
        stderr: String::new(),
        exit_code: 0,
    }
}

fn validation_json(
    diagnostics: &[QueryDiagnostic],
    files: usize,
    links: usize,
    complete: bool,
) -> String {
    serialize(
        &json!({"diagnostics":diagnostics,"summary":{"files":files,"links":links,"errors":diagnostics.len(),"complete":complete}}),
    )
}

fn serialize(value: &impl serde::Serialize) -> String {
    format!(
        "{}\n",
        serde_json::to_string_pretty(value).expect("serializable output")
    )
}

fn diagnostic_text(diagnostics: &[QueryDiagnostic]) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for d in diagnostics {
        writeln!(
            out,
            "{}{}: {}: {}",
            d.path,
            d.line.map_or(String::new(), |l| format!(":{l}")),
            d.code,
            d.message
        )
        .expect("write to String");
        for candidate in &d.candidates {
            writeln!(out, "  {candidate}").expect("write to String");
        }
    }
    out
}

fn failure(exit_code: i32, message: impl Into<String>) -> Response {
    Response {
        stdout: String::new(),
        stderr: format!("{}\n", message.into()),
        exit_code,
    }
}
