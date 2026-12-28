use crate::{
    config::{self, PathPattern},
    output::{
        ContentBlock, ContentReference, DiagnosticCode, Diagnostics, Edge, Graph, Node, NodeKind,
        QueryDiagnostic, Region,
    },
    project::{classify, slug, with_prefix, Project, Unmanaged},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

/// Whether `relative` resolves to a directory under `root`. Links, missing
/// components, and misspelled names are not directories; see [`paths::resolve`].
fn directory(root: &Path, relative: &str) -> bool {
    crate::paths::resolve(root, relative)
        .ok()
        .and_then(|path| fs::symlink_metadata(path).ok())
        .is_some_and(|metadata| metadata.is_dir())
}

fn normalize_selector(root: &Path, input: &str) -> Result<String, String> {
    let path = Path::new(input);
    if !path.is_absolute() {
        return Ok(input.to_owned());
    }
    if input.split(['/', '\\']).any(|part| part == "..") {
        return Err(format!("invalid selector path: {input:?}"));
    }
    let relative = if let Ok(relative) = path.strip_prefix(root) {
        relative
    } else {
        // Stop at the first spelling of the canonical root so symlinks below
        // it remain visible to the managed path checks.
        let base = path
            .ancestors()
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .find(|ancestor| fs::canonicalize(ancestor).is_ok_and(|resolved| resolved == root))
            .ok_or_else(|| format!("selector outside project root: {input}"))?;
        path.strip_prefix(base)
            .map_err(|_| format!("selector outside project root: {input}"))?
    };
    let selector = relative
        .to_str()
        .ok_or_else(|| format!("invalid selector path: {input:?}"))?;
    let (relative, fragment) = selector.split_at(selector.find('#').unwrap_or(selector.len()));
    let relative = if relative.is_empty() {
        ".".to_owned()
    } else {
        relative.replace(std::path::MAIN_SEPARATOR, "/")
    };
    if relative == "." || relative.contains('*') {
        PathPattern::try_from(relative.clone())?;
    } else {
        config::validate_path(&relative)?;
    }
    if relative != "." {
        let prefix = relative
            .split('/')
            .take_while(|part| !part.contains('*'))
            .collect::<Vec<_>>()
            .join("/");
        if !prefix.is_empty() {
            crate::paths::resolve(root, &prefix)?;
        }
        if input.ends_with(std::path::is_separator) && !directory(root, &relative) {
            return Err(format!("invalid selector path: {input:?}"));
        }
    }
    Ok(format!("{relative}{fragment}"))
}

/// The selectors of one query. An empty list selects the whole project.
pub struct Request {
    pub selectors: Vec<String>,
    /// Skip a selector that names a path outside the managed set.
    pub ignore_unmanaged: bool,
}

/// What a [`Request`] resolves to: the managed files it selected as whole files,
/// and the IDs of the sections it names. Headingless Markdown has no node to
/// stand for its file, so `unlinked` keeps a selected file's preamble through
/// `files`, which section selectors (`file#section`) never fill.
#[derive(Default)]
struct Selection<'a> {
    files: BTreeSet<&'a str>,
    sections: BTreeSet<String>,
}

impl Selection<'_> {
    fn contains(&self, node: &Node) -> bool {
        self.files.contains(node.path.as_str()) || self.sections.contains(&node.id)
    }

    fn has_section_of(&self, path: &str) -> bool {
        let prefix = format!("{path}#");
        let mut following = self.sections.range(prefix.clone()..);
        following.next().is_some_and(|id| id.starts_with(&prefix))
    }
}

/// Resolve selectors into a [`Selection`], appending one diagnostic per
/// rejected selector. `links --sections` (`sections_only`) rejects section
/// selectors; `links` and `unlinked` resolve them. File selectors —
/// paths and globs — share one interpretation so new selector features apply
/// to all three. Under `ignore_unmanaged`, a selector naming a path outside
/// the managed set is skipped without a diagnostic; a managed path keeps its
/// rejection.
fn resolve_selectors<'a>(
    project: &'a Project,
    request: &Request,
    sections_only: bool,
    diagnostics: &mut Diagnostics,
) -> Selection<'a> {
    let Request {
        selectors,
        ignore_unmanaged,
    } = request;
    let mut selection = Selection::default();
    let mut section_ids: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if selectors.is_empty() {
        selection
            .files
            .extend(project.files.keys().map(String::as_str));
    }
    for input in selectors.iter().collect::<BTreeSet<_>>() {
        let normalized = match normalize_selector(&project.root, input) {
            Ok(path) => path,
            Err(error) => {
                diagnostics.push(QueryDiagnostic::new(
                    DiagnosticCode::Selector,
                    input,
                    None,
                    error,
                ));
                continue;
            }
        };
        let selector = normalized.as_str();
        let (path, section) = selector
            .split_once('#')
            .map_or((selector, None), |(p, s)| (p, Some(s)));
        if sections_only && section.is_some() {
            diagnostics.push(QueryDiagnostic::new(
                DiagnosticCode::Selector,
                path,
                None,
                format!("--sections accepts file selectors, not section selectors: {selector}"),
            ));
            continue;
        }
        // `dir/` spells the directory `dir` when that directory exists.
        let path = match path.strip_suffix('/') {
            Some(stripped) if directory(&project.root, stripped) => stripped,
            _ => path,
        };
        // Only an absolute selector may name the root itself.
        let pattern = if path.contains('*') || (path == "." && Path::new(input).is_absolute()) {
            PathPattern::try_from(path.to_owned()).map(Some)
        } else {
            config::validate_path(path).map(|()| None)
        };
        let pattern = match pattern {
            Ok(pattern) => pattern,
            Err(e) => {
                diagnostics.push(QueryDiagnostic::new(
                    DiagnosticCode::Selector,
                    path,
                    None,
                    e,
                ));
                continue;
            }
        };
        if let Some(fragment) = section {
            if path.contains('*') {
                diagnostics.push(QueryDiagnostic::new(
                    DiagnosticCode::Selector,
                    path,
                    None,
                    format!("section does not exist: {selector}"),
                ));
                continue;
            }
            let ids = section_ids.entry(path.to_owned()).or_insert_with(|| {
                let nodes = project.nodes_in(path).into_iter();
                nodes.map(|n| n.id).collect()
            });
            if ids.contains(selector) {
                selection.sections.insert(selector.to_owned());
            } else if !*ignore_unmanaged || project.manages(path) {
                if project.manages(path) || directory(&project.root, path) {
                    let mut diagnostic = QueryDiagnostic::new(
                        DiagnosticCode::Selector,
                        path,
                        None,
                        format!("section does not exist: {selector}"),
                    );
                    diagnostic.candidates = section_candidates(project, path, fragment);
                    diagnostics.push(diagnostic);
                } else {
                    diagnostics.push(QueryDiagnostic::new(
                        DiagnosticCode::Selector,
                        path,
                        None,
                        unmanaged_message(project, path),
                    ));
                }
            }
            continue;
        }
        let files: Vec<&str> = if let Some(pattern) = &pattern {
            let files = project.files.keys().map(String::as_str);
            files.filter(|file| pattern.matches(file)).collect()
        } else if let Some((file, _)) = project.files.get_key_value(path) {
            vec![file]
        } else if directory(&project.root, path) {
            with_prefix(&project.files, format!("{path}/"))
                .map(|(file, _)| file.as_str())
                .collect()
        } else {
            if !*ignore_unmanaged || project.manages(path) {
                diagnostics.push(QueryDiagnostic::new(
                    DiagnosticCode::Selector,
                    path,
                    None,
                    unmanaged_message(project, path),
                ));
            }
            continue;
        };
        selection.files.extend(files);
    }
    selection
}

/// The remedy an unmanaged-path diagnostic points to: the file to edit, and
/// the guide documenting its keys.
const MANAGE_GUIDANCE: &str =
    "edit kokoronome.config.json — see kokoronome docs show configuration";

/// The rejection for a selector path discovery did not read. A path the
/// configuration manages keeps the bare wording; an unmanaged path adds the
/// failed checks and the remedy.
fn unmanaged_message(project: &Project, path: &str) -> String {
    let Err(reasons) = classify(&project.config, path) else {
        return format!("file is not a discovered managed file: {path}");
    };
    let reasons = reasons
        .iter()
        .map(Unmanaged::describe)
        .collect::<Vec<_>>()
        .join("; ");
    format!("file is not a discovered managed file: {path} ({reasons}); {MANAGE_GUIDANCE}")
}

pub fn links(mut project: Project, request: &Request, include_content: bool) -> Graph {
    let mut diagnostics = std::mem::take(&mut project.diagnostics);
    let selection = resolve_selectors(&project, request, false, &mut diagnostics);
    // Without a selector, no node stands out as selected.
    let explicit = !request.selectors.is_empty();
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    let codes = selection.files.iter().copied();
    let mut codes: BTreeSet<_> = codes
        .filter(|file| project.files[*file].document.is_none())
        .collect();
    let selected_codes = codes.clone();
    for (path, file) in &project.files {
        if file.document.is_none() {
            continue;
        }
        let links = project.links.get(path).map_or(&[][..], Vec::as_slice);
        let whole = selection.files.contains(path.as_str());
        let linked = || {
            let mut targets = links.iter().map(|l| l.target.as_str());
            targets.any(|target| selected_codes.contains(target))
        };
        if !whole && !selection.has_section_of(path) && !linked() {
            continue;
        }
        let mut links = links.iter().peekable();
        for (index, mut node) in project.nodes_in(path).into_iter().enumerate() {
            node.selected = whole || selection.sections.contains(&node.id);
            let mut keep = node.selected;
            while let Some(link) = links.next_if(|l| l.section == index) {
                if node.selected || selected_codes.contains(link.target.as_str()) {
                    keep = true;
                    codes.insert(&link.target);
                    edges.push(Edge {
                        source: node.id.clone(),
                        target: link.target.clone(),
                    });
                }
            }
            node.selected &= explicit;
            if keep {
                nodes.push(node);
            }
        }
    }
    for path in codes {
        let selected = explicit && selected_codes.contains(path);
        let found = project.nodes_in(path).into_iter();
        nodes.extend(found.map(|node| Node { selected, ..node }));
    }
    edges.sort();
    graph(&project, nodes, edges, diagnostics, include_content)
}

/// The section IDs of the selected files, without traversing any link edges.
pub fn sections(mut project: Project, request: &Request, include_content: bool) -> Graph {
    let mut diagnostics = std::mem::take(&mut project.diagnostics);
    let selection = resolve_selectors(&project, request, true, &mut diagnostics);
    let mut nodes = Vec::new();
    for path in &selection.files {
        let found = project.nodes_in(path).into_iter();
        let sections = found.filter(|n| n.kind == NodeKind::Section);
        nodes.extend(sections.map(|node| Node {
            selected: true,
            ..node
        }));
    }
    graph(&project, nodes, Vec::new(), diagnostics, include_content)
}

fn graph(
    project: &Project,
    mut nodes: Vec<Node>,
    edges: Vec<Edge>,
    mut diagnostics: Diagnostics,
    include_content: bool,
) -> Graph {
    sort_nodes(&mut nodes);
    let contents = include_content.then(|| content_blocks(project, &mut nodes, &mut diagnostics));
    diagnostics.dedup();
    Graph {
        nodes,
        edges,
        diagnostics,
        contents,
    }
}

/// Callers add whole files, so the sort finds runs that are in order already.
fn sort_nodes(nodes: &mut [Node]) {
    nodes.sort_by(|a, b| (&a.path, a.line, &a.id).cmp(&(&b.path, b.line, &b.id)));
}

/// The longest candidate list a failed section selector reports.
const MAX_CANDIDATES: usize = 10;

/// Section IDs of `path` that best match `fragment`: every ID whose section
/// path ends with the fragment at a segment boundary, then the closest by edit
/// distance to the fragment, in deterministic order. Fragment segments are
/// slugged like heading titles, so `#Camera Rig` matches `…/camera-rig`.
fn section_candidates(project: &Project, path: &str, fragment: &str) -> Vec<String> {
    let prefix = format!("{path}#");
    let normalized = fragment
        .split('/')
        .map(|segment| {
            if segment.is_empty() {
                String::new()
            } else {
                slug(segment)
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    let suffix = format!("/{normalized}");
    let mut candidates = Vec::new();
    let mut rest = Vec::new();
    let mut nodes = project.nodes_in(path);
    nodes.sort_unstable_by(|a, b| a.id.cmp(&b.id));
    for Node { id, .. } in &nodes {
        let Some(relative) = id.strip_prefix(&prefix) else {
            continue;
        };
        if relative.ends_with(&suffix) {
            candidates.push(id.clone());
        } else {
            rest.push(relative);
        }
    }
    if fragment.is_empty() {
        // Nothing to match: list the shortest full section IDs first.
        rest.sort_by_cached_key(|relative| (relative.chars().count(), *relative));
    } else {
        rest.sort_by_cached_key(|relative| {
            (
                edit_distance(&normalized, relative).min(edit_distance(
                    &normalized,
                    relative.rsplit('/').next().unwrap_or(relative),
                )),
                *relative,
            )
        });
    }
    candidates.extend(
        rest.into_iter()
            .map(|relative| format!("{prefix}{relative}")),
    );
    candidates.truncate(MAX_CANDIDATES);
    candidates
}

fn edit_distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        current[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            current[j + 1] = (previous[j] + usize::from(ca != *cb))
                .min(previous[j + 1] + 1)
                .min(current[j] + 1);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[b.len()]
}

/// The text of `nodes`, which are sorted by path and line, with each source range
/// once. Also points each node at its block.
fn content_blocks(
    project: &Project,
    nodes: &mut [Node],
    diagnostics: &mut Diagnostics,
) -> Vec<ContentBlock> {
    let wanted = nodes.iter().map(|n| n.path.as_str()).collect();
    let (mut texts, changed) = project.texts(&wanted);
    for diagnostic in changed {
        diagnostics.push(diagnostic);
    }
    let mut blocks = Vec::new();
    for nodes in nodes.chunk_by_mut(|a, b| a.path == b.path) {
        let path = nodes[0].path.clone();
        let Some(mut source) = texts.remove(&path) else {
            continue;
        };
        // Sections either nest or are apart, so a node that starts inside the
        // open block also ends there.
        let first = blocks.len();
        for node in nodes {
            let open = blocks[first..]
                .last()
                .filter(|b: &&ContentBlock| node.line <= b.end_line);
            let id = match open {
                Some(block) => block.id.clone(),
                None => {
                    let id = format!("{path}:{}-{}", node.line, node.end_line);
                    blocks.push(ContentBlock {
                        id: id.clone(),
                        path: path.clone(),
                        start_line: node.line,
                        end_line: node.end_line,
                        text: if node.end - node.start == source.len() {
                            std::mem::take(&mut source)
                        } else {
                            source[node.start..node.end].to_owned()
                        },
                    });
                    id
                }
            };
            node.content = Some(ContentReference {
                block: id,
                start_line: node.line,
                end_line: node.end_line,
            });
        }
    }
    blocks
}

pub fn unlinked(mut project: Project, request: &Request) -> Graph {
    let mut diagnostics = std::mem::take(&mut project.diagnostics);
    let selection = resolve_selectors(&project, request, false, &mut diagnostics);
    let links = project.links.values().flatten();
    let linked_code: BTreeSet<_> = links.map(|l| l.target.as_str()).collect();
    let mut nodes = Vec::new();
    for (path, file) in &project.files {
        let Some(document) = &file.document else {
            if !linked_code.contains(path.as_str()) {
                nodes.extend(project.nodes_in(path));
            }
            continue;
        };
        let sections = project.nodes_in(path);
        let mut is_linked = vec![false; sections.len()];
        for link in project.links.get(path).into_iter().flatten() {
            is_linked[link.section] = true;
        }
        let mut regions: Vec<Option<Node>> = Vec::with_capacity(sections.len());
        for (index, mut node) in sections.into_iter().enumerate() {
            let ancestors = &document.sections[index].ancestors;
            if is_linked[index] || ancestors.iter().any(|&a| is_linked[a]) {
                regions.push(None);
                continue;
            }
            let mut cursor = node.line;
            // A valid link covers the entire descendant subtree, not its ancestors.
            let after = document.sections.iter().zip(&is_linked).skip(index + 1);
            for (covered, _) in after
                .take_while(|(s, _)| s.source.end <= node.end)
                .filter(|(_, linked)| **linked)
            {
                // Annotation lines attached to a linked child belong to that child.
                let cut = covered.annotations.first().map_or(covered.line, |a| a.line);
                if cut > cursor {
                    node.regions.push(Region {
                        start_line: cursor,
                        end_line: cut - 1,
                    });
                }
                cursor = cursor.max(covered.end_line + 1);
            }
            if cursor <= node.end_line {
                node.regions.push(Region {
                    start_line: cursor,
                    end_line: node.end_line,
                });
            }
            regions.push(Some(node));
        }
        // Build bottom-up so each unlinked topmost section carries its hierarchy.
        while let Some(region) = regions.pop() {
            let Some(mut node) = region else {
                continue;
            };
            node.children.reverse();
            let parent = document.sections[regions.len()].ancestors.last();
            if let Some(parent) = parent.and_then(|&p| regions[p].as_mut()) {
                parent.children.push(node);
            } else {
                nodes.push(node);
            }
        }
        if file.preamble {
            let first = document.sections.first();
            let end_line = first.map_or(file.end_line, |s| s.line - 1);
            nodes.push(Node {
                id: format!("{path}#@preamble"),
                kind: NodeKind::Preamble,
                path: path.clone(),
                title: Some("Document preamble".into()),
                level: None,
                parents: Vec::new(),
                line: 1,
                end_line,
                content: None,
                children: Vec::new(),
                regions: vec![Region {
                    start_line: 1,
                    end_line,
                }],
                selected: false,
                start: 0,
                end: first.map_or(file.length, |s| s.source.start),
            });
        }
    }
    let mut nodes = keep_selected(nodes, &selection);
    sort_nodes(&mut nodes);
    diagnostics.dedup();
    Graph {
        nodes,
        edges: Vec::new(),
        diagnostics,
        contents: None,
    }
}

/// The unlinked items inside `selection`. An item whose file was selected as
/// a whole file, or whose ID was selected directly, keeps its whole subtree;
/// any other item is replaced by the children that survive, so a selected
/// subtree stands alone. A preamble survives only through `selection.files`,
/// never through one of its file's sections.
fn keep_selected(nodes: Vec<Node>, selection: &Selection<'_>) -> Vec<Node> {
    let mut kept = Vec::new();
    for node in nodes {
        if selection.contains(&node) {
            kept.push(node);
        } else {
            kept.extend(keep_selected(node.children, selection));
        }
    }
    kept
}
