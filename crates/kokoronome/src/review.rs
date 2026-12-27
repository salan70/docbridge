use crate::{
    config::{self, Config},
    output::{DiagnosticCode, Node, QueryDiagnostic},
    project::{decode_text, managed_kinds, Project},
    snapshot::{blobs, snapshots, ReviewSource, Snapshot},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
    path::Path,
};

#[derive(Serialize)]
struct Candidate {
    id: String,
    path: String,
    line: usize,
    end_line: usize,
    changed_code: BTreeSet<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Report {
    candidates: Vec<Candidate>,
    pub(crate) diagnostics: Vec<QueryDiagnostic>,
    pub(crate) complete: bool,
}

impl Report {
    pub(crate) fn failed(diagnostics: Vec<QueryDiagnostic>) -> Self {
        Self {
            candidates: Vec::new(),
            diagnostics,
            complete: false,
        }
    }

    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        for item in &self.candidates {
            writeln!(out, "{} (lines {}-{})", item.id, item.line, item.end_line).unwrap();
            for path in &item.changed_code {
                writeln!(out, "  -> {path}").unwrap();
            }
            if let Some(content) = &item.content {
                out.push_str(content);
                if !content.ends_with('\n') {
                    out.push('\n');
                }
            }
        }
        out
    }
}

pub(crate) fn run(root: &Path, source: &ReviewSource, content: bool) -> Report {
    compare(root, source, content).unwrap_or_else(|error| Report::failed(vec![error]))
}

fn configuration(root: &Path, snapshot: &Snapshot) -> Result<Config, String> {
    let path = "kokoronome.config.json";
    let id = snapshot
        .files
        .get(path)
        .ok_or("snapshot requires a regular kokoronome.config.json")?;
    let mut data = blobs(root, &BTreeSet::from([id.clone()]))?;
    let bytes = data.remove(id).ok_or("missing configuration blob")?;
    Config::parse(&decode_text(path, bytes)?)
}

fn compare(root: &Path, source: &ReviewSource, content: bool) -> Result<Report, QueryDiagnostic> {
    let review_error =
        |message: String| QueryDiagnostic::new(DiagnosticCode::Review, "", None, message);
    let (before, after) = snapshots(root, source).map_err(review_error)?;
    let config = configuration(root, &after).map_err(|message| {
        QueryDiagnostic::new(
            DiagnosticCode::Configuration,
            "kokoronome.config.json",
            None,
            message,
        )
    })?;
    let (project, previous) = load_projects(root, config, &before, &after).map_err(review_error)?;
    let mut groups = BTreeMap::<&str, BTreeSet<String>>::new();
    for edge in &project.edges {
        if before.files.get(&edge.target) != after.files.get(&edge.target) {
            groups
                .entry(&edge.source)
                .or_default()
                .insert(edge.target.clone());
        }
    }
    let mut candidates = Vec::new();
    for (id, changed_code) in groups {
        let node = &project.nodes[id];
        let text = section_text(&project, node);
        if before.files.get(&node.path) != after.files.get(&node.path)
            && !unchanged(&previous, &project, node, text)
        {
            continue;
        }
        candidates.push(Candidate {
            id: id.to_owned(),
            path: node.path.clone(),
            line: node.line,
            end_line: node.line + text.lines().count() - 1,
            changed_code,
            content: content.then(|| text.to_owned()),
        });
    }
    Ok(Report {
        candidates,
        diagnostics: project.diagnostics,
        complete: project.complete,
    })
}

fn unchanged(previous: &Project, current: &Project, node: &Node, text: &str) -> bool {
    if previous
        .nodes
        .get(&node.id)
        .is_some_and(|old| section_text(previous, old) == text)
    {
        return true;
    }
    let parent_titles = node.parents.iter().map(|id| &current.nodes[id].title);
    let unique_match = |project: &Project| {
        project
            .nodes
            .values()
            .filter(|other| {
                other.path == node.path
                    && other.title == node.title
                    && other
                        .parents
                        .iter()
                        .map(|id| &project.nodes[id].title)
                        .eq(parent_titles.clone())
                    && section_text(project, other) == text
            })
            .take(2)
            .count()
            == 1
    };
    unique_match(previous) && unique_match(current)
}

fn section_text<'a>(project: &'a Project, node: &Node) -> &'a str {
    let file = &project.files[&node.path];
    let boundary = file
        .document
        .as_ref()
        .and_then(|doc| doc.sections.iter().find(|s| s.source.start == node.end))
        .and_then(|next| next.annotations.first())
        .map_or(node.end, |a| crate::query::line_start(&file.text, a.line));
    &file.text[node.start..boundary]
}

fn load_projects(
    root: &Path,
    config: Config,
    before: &Snapshot,
    after: &Snapshot,
) -> Result<(Project, Project), String> {
    let mut current = Project::new(root.to_owned(), config.clone());
    let mut previous = Project::new(root.to_owned(), config);
    let mut managed = Vec::new();
    let mut ids = BTreeSet::new();
    for raw in &after.invalid {
        let path = String::from_utf8_lossy(raw);
        if current.relevant(&path) {
            current.diagnostics.push(QueryDiagnostic::new(
                DiagnosticCode::InvalidPath,
                &path,
                None,
                "non-UTF-8 Git path",
            ));
        }
    }
    for path in &after.symlinks {
        if current.relevant(path) {
            current.diagnostics.push(QueryDiagnostic::new(
                DiagnosticCode::UnsafePath,
                path,
                None,
                "symlink in Git snapshot",
            ));
        }
    }
    for (path, id) in &after.files {
        let (code, docs) = managed_kinds(&current.config, path);
        if code || docs {
            let old = before.files.get(path).filter(|old| docs && *old != id);
            managed.push((path, id, docs, old));
            ids.insert(id.clone());
            ids.extend(old.cloned());
        }
    }
    let data = blobs(root, &ids)?;
    for (path, id, docs, old) in managed {
        let read = |id: &str| {
            config::validate_path(path, false)?;
            let bytes = data
                .get(id)
                .ok_or_else(|| format!("missing or unsafe Git blob: {path}"))?;
            decode_text(path, bytes.clone())
        };
        current.add_file(path.clone(), docs, read(id));
        if let Some(old) = old {
            previous.add_file(
                path.clone(),
                true,
                read(old).map_err(|e| format!("baseline: {e}")),
            );
        }
    }
    previous.build_nodes();
    current.diagnostics.append(&mut previous.diagnostics);
    Ok((current.finish(), previous))
}
