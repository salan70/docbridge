pub use crate::snapshot::ReviewSource;
use crate::{
    output::{DiagnosticCode, Graph, QueryDiagnostic},
    project::Project,
    query,
};
use serde_json::json;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

pub const HELP: &str = "Kokoronome\n\nCommands:\n  validate  Validate configuration and Markdown links\n  links     Retrieve direct file/section links\n  review    Show unchanged sections linked to changed code\n  unlinked  List uncovered code and Markdown regions\n  init      Initialize project assets\n  deinit    Remove project assets safely\n  docs      Read embedded guides\n  help      Show this help or a command's help\n\nRead commands: --json --root <directory>\nlinks: [selectors ...] --stdin --include-content --sections --ignore-unmanaged\nreview: (--staged | --base <revision>) [--include-content]\nunlinked: [selectors ...] --stdin --ignore-unmanaged\n--version prints the installed version.\n";

/// A parsed command line. Each command carries only the options it accepts.
#[derive(Debug, Clone)]
pub enum Invocation {
    Validate(ReadOptions),
    Links {
        read: ReadOptions,
        selection: Selection,
        include_content: bool,
        sections: bool,
    },
    Unlinked {
        read: ReadOptions,
        selection: Selection,
    },
    Review {
        read: ReadOptions,
        source: ReviewSource,
        include_content: bool,
    },
    /// `init`, `deinit`, and `docs` parse their own arguments when they run.
    Init {
        root: PathBuf,
        args: Vec<String>,
    },
    Deinit {
        root: PathBuf,
        args: Vec<String>,
    },
    Docs {
        args: Vec<String>,
    },
    Help,
    Version,
}

/// Options that every read command accepts.
#[derive(Debug, Clone)]
pub struct ReadOptions {
    pub root: PathBuf,
    pub json: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Selection {
    pub selectors: Vec<String>,
    pub stdin: bool,
    pub ignore_unmanaged: bool,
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
                    DiagnosticCode::Usage,
                    "",
                    None,
                    response.stderr.trim_end(),
                )];
                response.stdout = if args.first().is_some_and(|s| s == "validate") {
                    validation_json(&diagnostics, 0, 0, false)
                } else if args.first().is_some_and(|s| s == "review") {
                    serialize(&crate::review::Report::failed(diagnostics))
                } else {
                    serialize(&failed_graph(diagnostics))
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
        let Some((command, rest)) = args.split_first() else {
            return Ok(Self::Help);
        };
        let root = cwd.to_path_buf();
        let parsed = match command.as_str() {
            "--help" | "-h" => parse_read(rest, cwd, None, |_, _| Ok(false))?.map(|_| Self::Help),
            "--version" | "-V" => {
                parse_read(rest, cwd, None, |_, _| Ok(false))?.map(|_| Self::Version)
            }
            "validate" => parse_read(rest, cwd, None, |_, _| Ok(false))?.map(Self::Validate),
            "links" => {
                let mut selection = Selection::default();
                let mut include_content = false;
                let mut sections = false;
                parse_read(rest, cwd, Some(&mut selection), |arg, _| {
                    match arg {
                        "--include-content" => include_content = true,
                        "--sections" => sections = true,
                        _ => return Ok(false),
                    }
                    Ok(true)
                })?
                .map(|read| Self::Links {
                    read,
                    selection,
                    include_content,
                    sections,
                })
            }
            "unlinked" => {
                let mut selection = Selection::default();
                parse_read(rest, cwd, Some(&mut selection), |_, _| Ok(false))?
                    .map(|read| Self::Unlinked { read, selection })
            }
            "review" => parse_review(rest, cwd)?,
            "init" => Some(Self::Init {
                root,
                args: rest.to_vec(),
            }),
            "deinit" => Some(Self::Deinit {
                root,
                args: rest.to_vec(),
            }),
            "docs" => Some(Self::Docs {
                args: rest.to_vec(),
            }),
            other => return Err(failure(3, format!("unknown command: {other}"))),
        };
        Ok(parsed.unwrap_or(Self::Help))
    }

    pub fn reads_stdin(&self) -> bool {
        match self {
            Self::Links { selection, .. } | Self::Unlinked { selection, .. } => selection.stdin,
            Self::Validate(_)
            | Self::Review { .. }
            | Self::Init { .. }
            | Self::Deinit { .. }
            | Self::Docs { .. }
            | Self::Help
            | Self::Version => false,
        }
    }
}

/// Parses the shared options, and the selection when the command has one.
/// `option` consumes a command's own flags and returns whether it knew the flag.
/// Returns `None` when the arguments ask for help.
fn parse_read(
    args: &[String],
    cwd: &Path,
    mut selection: Option<&mut Selection>,
    mut option: impl FnMut(&str, &mut std::slice::Iter<'_, String>) -> Result<bool, Response>,
) -> Result<Option<ReadOptions>, Response> {
    let mut read = ReadOptions {
        root: cwd.to_path_buf(),
        json: false,
    };
    let mut args = args.iter();
    let mut positional = false;
    while let Some(arg) = args.next() {
        if !positional && arg.starts_with('-') {
            match (arg.as_str(), selection.as_deref_mut()) {
                ("--help" | "-h", _) => return Ok(None),
                ("--json", _) => read.json = true,
                ("--root", _) => {
                    let root = args
                        .next()
                        .filter(|s| !s.starts_with('-'))
                        .ok_or_else(|| failure(3, "--root requires a directory"))?;
                    read.root = cwd.join(root);
                }
                ("--", _) => positional = true,
                ("--stdin", Some(selection)) => selection.stdin = true,
                ("--ignore-unmanaged", Some(selection)) => selection.ignore_unmanaged = true,
                (flag, _) => {
                    if !option(flag, &mut args)? {
                        return Err(failure(3, format!("unknown argument: {flag}")));
                    }
                }
            }
            continue;
        }
        let Some(selection) = selection.as_deref_mut() else {
            return Err(failure(3, format!("unexpected argument: {arg}")));
        };
        selection.selectors.push(arg.clone());
    }
    Ok(Some(read))
}

fn parse_review(args: &[String], cwd: &Path) -> Result<Option<Invocation>, Response> {
    let mut source = None;
    let mut include_content = false;
    let read = parse_read(args, cwd, None, |arg, rest| {
        match arg {
            "--include-content" => include_content = true,
            "--staged" | "--base" if source.is_some() => {
                return Err(failure(3, "choose exactly one of --staged or --base"));
            }
            "--staged" => source = Some(ReviewSource::Staged),
            "--base" => {
                let rev = rest
                    .next()
                    .filter(|s| !s.is_empty() && !s.starts_with('-'))
                    .ok_or_else(|| failure(3, "--base requires a revision"))?;
                source = Some(ReviewSource::Base(rev.clone()));
            }
            _ => return Ok(false),
        }
        Ok(true)
    })?;
    let Some(read) = read else {
        return Ok(None);
    };
    let source =
        source.ok_or_else(|| failure(3, "review requires --staged or --base <revision>"))?;
    Ok(Some(Invocation::Review {
        read,
        source,
        include_content,
    }))
}

/// Keep lifecycle/docs wiring here; read-query implementation is independent.
pub fn dispatch_with_confirmation(
    invocation: Invocation,
    stdin: &str,
    mut confirm: impl FnMut(&str) -> bool,
) -> Response {
    match invocation {
        Invocation::Help => success(HELP.into()),
        Invocation::Version => success(format!("kokoronome {}\n", env!("CARGO_PKG_VERSION"))),
        Invocation::Docs { args } => embedded_docs(&args),
        Invocation::Init { root, args } => {
            crate::cli_lifecycle::initialize(root, &args, &mut confirm)
        }
        Invocation::Deinit { root, args } => {
            crate::cli_lifecycle::deinitialize(&root, &args, &mut confirm)
        }
        Invocation::Validate(read) => validate(&read),
        Invocation::Review {
            read,
            source,
            include_content,
        } => {
            let report = crate::review::run(&read.root, &source, include_content);
            Response {
                stdout: if read.json {
                    serialize(&report)
                } else {
                    report.text()
                },
                stderr: diagnostic_text(&report.diagnostics),
                exit_code: i32::from(!report.complete),
            }
        }
        Invocation::Links {
            read,
            selection,
            include_content,
            sections,
        } => {
            let ignore_unmanaged = selection.ignore_unmanaged;
            let find = if sections {
                query::sections
            } else {
                query::links
            };
            run_query(
                &read,
                selection,
                stdin,
                include_content,
                2,
                |project, selectors| find(project, selectors, include_content, ignore_unmanaged),
            )
        }
        Invocation::Unlinked { read, selection } => {
            let ignore_unmanaged = selection.ignore_unmanaged;
            run_query(&read, selection, stdin, false, 1, |project, selectors| {
                query::unlinked(project, selectors, ignore_unmanaged)
            })
        }
    }
}

fn validate(read: &ReadOptions) -> Response {
    let project = match load(read, |diagnostics| {
        validation_json(&diagnostics, 0, 0, false)
    }) {
        Ok(project) => project,
        Err(response) => return response,
    };
    let (files, links) = (project.files.len(), project.edges.len());
    Response {
        stdout: if read.json {
            validation_json(&project.diagnostics, files, links, project.complete)
        } else {
            format!(
                "{files} files, {links} links, {} errors\n",
                project.diagnostics.len()
            )
        },
        stderr: diagnostic_text(&project.diagnostics),
        exit_code: i32::from(!project.complete),
    }
}

/// Runs a graph query over the selection. `partial_exit` is the exit code of an
/// incomplete graph that still has nodes.
fn run_query(
    read: &ReadOptions,
    selection: Selection,
    stdin: &str,
    include_content: bool,
    partial_exit: i32,
    find: impl FnOnce(&Project, &[String]) -> Graph,
) -> Response {
    let project = match load(read, |diagnostics| serialize(&failed_graph(diagnostics))) {
        Ok(project) => project,
        Err(response) => return response,
    };
    let mut selectors = selection.selectors;
    if selection.stdin {
        selectors.extend(
            stdin
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(str::to_string),
        );
    }
    let mut seen = BTreeSet::new();
    selectors.retain(|s| seen.insert(s.clone()));
    // Empty stdin is an explicit empty selection, unlike a bare whole-project request.
    let graph = if selection.stdin && selectors.is_empty() {
        Graph {
            nodes: Vec::new(),
            edges: Vec::new(),
            diagnostics: project.diagnostics.clone(),
            complete: project.complete,
            contents: include_content.then(Vec::new),
        }
    } else {
        find(&project, &selectors)
    };
    Response {
        stdout: if read.json {
            serialize(&graph)
        } else {
            graph.text(include_content)
        },
        stderr: diagnostic_text(&graph.diagnostics),
        exit_code: if graph.complete {
            0
        } else if graph.nodes.is_empty() {
            1
        } else {
            partial_exit
        },
    }
}

/// Loads the project, or returns the configuration error in the command's own JSON shape.
fn load(
    read: &ReadOptions,
    json: impl FnOnce(Vec<QueryDiagnostic>) -> String,
) -> Result<Project, Response> {
    Project::load(&read.root).map_err(|message| {
        let diagnostics = vec![QueryDiagnostic::new(
            DiagnosticCode::Configuration,
            "kokoronome.config.json",
            None,
            message,
        )];
        Response {
            stderr: diagnostic_text(&diagnostics),
            stdout: if read.json {
                json(diagnostics)
            } else {
                String::new()
            },
            exit_code: 1,
        }
    })
}

fn failed_graph(diagnostics: Vec<QueryDiagnostic>) -> Graph {
    Graph {
        nodes: Vec::new(),
        edges: Vec::new(),
        diagnostics,
        complete: false,
        contents: None,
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
    success(stdout)
}

pub(crate) fn success(stdout: String) -> Response {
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
