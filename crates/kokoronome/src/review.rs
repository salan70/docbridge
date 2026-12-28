use crate::{
    config::{self, Config},
    model::Section,
    output::{DiagnosticCode, Diagnostics, QueryDiagnostic},
    project::{classify, decode_text, Managed, Project},
    snapshot::{snapshots, Blobs, ReviewSource, Snapshot},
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
    #[serde(flatten)]
    pub(crate) diagnostics: Diagnostics,
}

impl Report {
    pub(crate) fn failed(diagnostic: QueryDiagnostic) -> Self {
        Self {
            candidates: Vec::new(),
            diagnostics: diagnostic.into(),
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
    compare(root, source, content).unwrap_or_else(Report::failed)
}

fn configuration(blobs: &mut Blobs, snapshot: &Snapshot) -> Result<Config, String> {
    let path = "kokoronome.config.json";
    let id = snapshot
        .files
        .get(path)
        .ok_or("snapshot requires a regular kokoronome.config.json")?;
    let mut buffer = Vec::new();
    blobs.request(&[id])?;
    blobs.read(id, &mut buffer)?;
    Config::parse(decode_text(path, &buffer)?)
}

fn compare(root: &Path, source: &ReviewSource, content: bool) -> Result<Report, QueryDiagnostic> {
    let review_error =
        |message: String| QueryDiagnostic::new(DiagnosticCode::Review, "", None, message);
    let (before, after) = snapshots(root, source).map_err(review_error)?;
    let mut blobs = Blobs::open(root).map_err(review_error)?;
    let config = configuration(&mut blobs, &after).map_err(|message| {
        QueryDiagnostic::new(
            DiagnosticCode::Configuration,
            "kokoronome.config.json",
            None,
            message,
        )
    })?;
    let (current, previous) =
        load_projects(root, config, blobs, &before, &after).map_err(review_error)?;
    let project = &current.project;
    let mut candidates = Vec::new();
    for (path, links) in &project.links {
        let mut groups = BTreeMap::<usize, BTreeSet<String>>::new();
        for link in links {
            if before.files.get(&link.target) != after.files.get(&link.target) {
                let changed = groups.entry(link.section).or_default();
                changed.insert(link.target.clone());
            }
        }
        if groups.is_empty() {
            continue;
        }
        let nodes = project.nodes_in(path);
        let old_nodes = previous.project.nodes_in(path);
        let edited = before.files.get(path) != after.files.get(path);
        for (section, changed_code) in groups {
            let node = &nodes[section];
            let text = section_text(&current, path, section);
            if edited {
                let old = old_nodes.iter().position(|old| old.id == node.id);
                let same = old.is_some_and(|old| section_text(&previous, path, old) == text);
                if !same && !moved(&previous, &current, path, section) {
                    continue;
                }
            }
            candidates.push(Candidate {
                id: node.id.clone(),
                path: path.clone(),
                line: node.line,
                end_line: node.line + text.lines().count() - 1,
                changed_code,
                content: content.then(|| text.to_owned()),
            });
        }
    }
    candidates.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    Ok(Report {
        candidates,
        diagnostics: current.project.diagnostics,
    })
}

/// Whether exactly one section on each side has the titles and the text of
/// `section`, which then only got another ID.
fn moved(previous: &Side, current: &Side, path: &str, section: usize) -> bool {
    let titles = |side: &Side, section: usize| -> Vec<String> {
        let sections = side.sections(path);
        let Section {
            ancestors, title, ..
        } = &sections[section];
        let ancestors = ancestors.iter().map(|&i| &sections[i].title);
        ancestors.chain([title]).cloned().collect()
    };
    let wanted = titles(current, section);
    let text = section_text(current, path, section);
    let unique_match = |side: &Side| {
        (0..side.sections(path).len())
            .filter(|&other| {
                section_text(side, path, other) == text && titles(side, other) == wanted
            })
            .take(2)
            .count()
            == 1
    };
    unique_match(previous) && unique_match(current)
}

/// One snapshot, with the text of its documents.
struct Side {
    project: Project,
    documents: BTreeMap<String, String>,
}

impl Side {
    fn add(&mut self, path: &str, kind: Managed, text: Result<&str, String>) {
        if let (Managed::Docs, Ok(text)) = (kind, &text) {
            self.documents.insert(path.to_owned(), (*text).to_owned());
        }
        self.project.add_file(path, kind, text);
    }

    fn sections(&self, path: &str) -> &[Section] {
        let file = self.project.files.get(path);
        file.and_then(|f| f.document.as_ref())
            .map_or(&[], |d| &d.sections)
    }
}

fn line_start(text: &str, line: usize) -> usize {
    if line <= 1 {
        return 0;
    }
    text.match_indices('\n')
        .nth(line - 2)
        .map_or(text.len(), |(i, _)| i + 1)
}

fn section_text<'a>(side: &'a Side, path: &str, section: usize) -> &'a str {
    let text = &side.documents[path];
    let sections = side.sections(path);
    let source = &sections[section].source;
    let boundary = sections[section..]
        .iter()
        .find(|s| s.source.start == source.end)
        .and_then(|next| next.annotations.first())
        .map_or(source.end, |a| line_start(text, a.line));
    &text[source.start..boundary]
}

fn load_projects(
    root: &Path,
    config: Config,
    mut blobs: Blobs,
    before: &Snapshot,
    after: &Snapshot,
) -> Result<(Side, Side), String> {
    let side = |config| Side {
        project: Project::new(root.to_owned(), config),
        documents: BTreeMap::new(),
    };
    let mut current = side(config.clone());
    let mut previous = side(config);
    let mut managed = Vec::new();
    for raw in &after.invalid {
        let path = String::from_utf8_lossy(raw);
        if current.project.relevant(&path) {
            current.project.diagnostics.push(QueryDiagnostic::new(
                DiagnosticCode::InvalidPath,
                &path,
                None,
                "non-UTF-8 Git path",
            ));
        }
    }
    for path in &after.symlinks {
        if current.project.relevant(path) {
            current.project.diagnostics.push(QueryDiagnostic::new(
                DiagnosticCode::UnsafePath,
                path,
                None,
                "symlink in Git snapshot",
            ));
        }
    }
    for (path, id) in &after.files {
        if let Ok(kind) = classify(&current.project.config, path) {
            let old = before
                .files
                .get(path)
                .filter(|old| kind == Managed::Docs && *old != id);
            managed.push((path, id, kind, old));
        }
    }
    let mut buffer = Vec::new();
    // Each file asks for at most two blobs.
    for managed in managed.chunks(Blobs::BATCH / 2) {
        let ids = managed.iter().flat_map(|(_, id, _, old)| {
            let old = old.map(String::as_str);
            [Some(id.as_str()), old].into_iter().flatten()
        });
        blobs.request(&ids.collect::<Vec<_>>())?;
        for &(path, id, kind, old) in managed {
            let mut add = |side: &mut Side, id: &str, prefix: &str| -> Result<(), String> {
                blobs.read(id, &mut buffer)?;
                let text = config::validate_path(path).and_then(|()| decode_text(path, &buffer));
                side.add(path, kind, text.map_err(|e| format!("{prefix}{e}")));
                Ok(())
            };
            add(&mut current, id, "")?;
            if let Some(old) = old {
                add(&mut previous, old, "baseline: ")?;
            }
        }
    }
    blobs.close()?;
    current
        .project
        .diagnostics
        .extend(std::mem::take(&mut previous.project.diagnostics));
    current.project.resolve();
    Ok((current, previous))
}
