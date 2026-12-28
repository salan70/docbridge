use crate::{
    config::{self, Config},
    markdown,
    model::{Document, Section},
    output::{DiagnosticCode, Diagnostics, Node, NodeKind, QueryDiagnostic},
    paths,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    ops::Bound,
    path::{Path, PathBuf},
};

/// What a scan keeps of a file. The text itself is dropped, because most
/// commands never print it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub length: usize,
    pub end_line: usize,
    pub document: Option<Document>,
    /// Whether a document has content before its first heading.
    pub preamble: bool,
}

impl SourceFile {
    fn new(kind: Managed, text: &str) -> Self {
        let document = match kind {
            Managed::Code => None,
            Managed::Docs => Some(markdown::parse(text)),
        };
        let preamble = document.as_ref().is_some_and(|document| {
            let end = document.sections.first().map(|s| s.source.start);
            markdown::meaningful(&text[..end.unwrap_or(text.len())])
        });
        Self {
            length: text.len(),
            end_line: end_line(text),
            document,
            preamble,
        }
    }
}

/// A valid link from a section to a code file.
#[derive(Debug)]
pub struct Link {
    /// Index into `Document.sections`.
    pub section: usize,
    pub target: String,
}

#[derive(Debug)]
pub struct Project {
    pub root: PathBuf,
    pub config: Config,
    pub files: BTreeMap<String, SourceFile>,
    /// The valid links of each document that has any, in source order.
    pub links: BTreeMap<String, Vec<Link>>,
    pub diagnostics: Diagnostics,
}

/// Read managed text under the canonical `root`. Links are rejected, and each
/// existing component must match its directory entry exactly.
pub fn read_text(root: &Path, relative: &str) -> Result<String, String> {
    decode_text(relative, &paths::read(root, relative)?).map(str::to_owned)
}

pub(crate) fn decode_text<'a>(relative: &str, bytes: &'a [u8]) -> Result<&'a str, String> {
    let text = std::str::from_utf8(bytes).map_err(|e| format!("{relative}: {e}"))?;
    if count(bytes, 0) > 0 {
        return Err(format!("NUL-containing binary file: {relative}"));
    }
    Ok(text)
}

/// The number of the last line of `text`, which is 1 for an empty text.
fn end_line(text: &str) -> usize {
    let bytes = text.as_bytes();
    1 + count(&bytes[..bytes.len().saturating_sub(1)], b'\n')
}

/// How often `byte` occurs. A `u8` cannot overflow within one chunk, and lets the
/// compiler compare many bytes at once.
fn count(bytes: &[u8], byte: u8) -> usize {
    bytes
        .chunks(255)
        .map(|chunk| usize::from(chunk.iter().map(|b| u8::from(*b == byte)).sum::<u8>()))
        .sum()
}

/// The entries whose key starts with `prefix`, in key order.
pub(crate) fn with_prefix<T>(
    map: &BTreeMap<String, T>,
    prefix: String,
) -> impl Iterator<Item = (&String, &T)> {
    map.range::<str, _>((Bound::Included(prefix.as_str()), Bound::Unbounded))
        .take_while(move |(key, _)| key.starts_with(&prefix))
}

pub(crate) fn slug(title: &str) -> String {
    let mut result = String::new();
    let mut separator = false;
    for c in title.chars().flat_map(char::to_lowercase) {
        if c.is_alphanumeric() || c == '_' {
            if separator && !result.is_empty() {
                result.push('-');
            }
            result.push(c);
            separator = false;
        } else {
            separator = true;
        }
    }
    if result.is_empty() {
        "section".into()
    } else {
        result
    }
}

/// How the configuration manages a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Managed {
    Code,
    Docs,
}

/// A configuration check that keeps `relative` out of the managed set.
#[derive(Debug)]
pub(crate) enum Unmanaged {
    OutsideCodePaths,
    ExtensionNotListed(String),
    NoExtension,
    Excluded(String),
    OutsideDocs,
}

impl Unmanaged {
    /// The reason phrased for a diagnostic message, naming the configuration
    /// key — and the pattern for an exclusion — that rejected the path.
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::OutsideCodePaths => "outside every include.code.paths entry".into(),
            Self::ExtensionNotListed(extension) => {
                format!("extension {extension} is not in include.code.extensions")
            }
            Self::NoExtension => "file has no extension".into(),
            Self::Excluded(pattern) => {
                format!("matched by exclude.code pattern {pattern:?}")
            }
            Self::OutsideDocs => "outside every include.docs entry".into(),
        }
    }
}

/// The file name's last dotted suffix — the part `include.code.extensions`
/// matches against — when the name has one.
fn extension(relative: &str) -> Option<String> {
    let name = relative.rsplit('/').next().unwrap_or(relative);
    match name.rsplit_once('.') {
        Some((_, suffix)) if !suffix.is_empty() => Some(format!(".{suffix}")),
        _ => None,
    }
}

/// How the configuration manages `relative` as a file, or every reason it does
/// not: docs need a `.md` suffix under `include.docs`; code needs an include
/// scope, a configured extension, and no exclusion. An unmanaged `.md` path
/// reports only the docs-side reason. Discovery walks broadly with `relevant`
/// and keeps only managed files.
pub(crate) fn classify(config: &Config, relative: &str) -> Result<Managed, Vec<Unmanaged>> {
    let markdown = relative.ends_with(".md");
    if markdown && config.include.docs.iter().any(|p| p.covers(relative)) {
        return Ok(Managed::Docs);
    }
    let code = &config.include.code;
    let mut reasons = Vec::new();
    if !code.paths.iter().any(|p| p.covers(relative)) {
        reasons.push(Unmanaged::OutsideCodePaths);
    }
    if !code.extensions.iter().any(|e| relative.ends_with(e)) {
        reasons.push(match extension(relative) {
            Some(extension) => Unmanaged::ExtensionNotListed(extension),
            None => Unmanaged::NoExtension,
        });
    }
    if let Some(pattern) = config.exclude.code.iter().find(|p| p.covers(relative)) {
        reasons.push(Unmanaged::Excluded(pattern.as_str().to_owned()));
    }
    if reasons.is_empty() {
        Ok(Managed::Code)
    } else if markdown {
        Err(vec![Unmanaged::OutsideDocs])
    } else {
        Err(reasons)
    }
}

impl Project {
    pub fn load(root: &Path) -> Result<Self, String> {
        let root = fs::canonicalize(root).map_err(|e| format!("project root: {e}"))?;
        let metadata = fs::symlink_metadata(&root).map_err(|e| format!("project root: {e}"))?;
        if !metadata.is_dir() {
            return Err("project root is not a directory".into());
        }
        let config = Config::load(&root)?;
        let mut project = Self::new(root, config).discover();
        project.resolve();
        Ok(project)
    }

    pub(crate) fn new(root: PathBuf, config: Config) -> Self {
        Self {
            root,
            config,
            files: BTreeMap::new(),
            links: BTreeMap::new(),
            diagnostics: Diagnostics::default(),
        }
    }

    fn error(
        &mut self,
        code: DiagnosticCode,
        path: &str,
        line: Option<usize>,
        message: impl Into<String>,
    ) {
        self.diagnostics
            .push(QueryDiagnostic::new(code, path, line, message));
    }

    /// Whether the configured include/exclude patterns manage `relative` as a
    /// file. The file may still be missing, unreadable, or unsafe on disk.
    pub(crate) fn manages(&self, relative: &str) -> bool {
        classify(&self.config, relative).is_ok()
    }

    pub(crate) fn relevant(&self, path: &str) -> bool {
        let code_excluded = self.config.exclude.code.iter().any(|p| p.covers(path));
        (!code_excluded
            && self
                .config
                .include
                .code
                .paths
                .iter()
                .any(|p| p.may_contain(path)))
            || self.config.include.docs.iter().any(|p| p.may_contain(path))
    }

    /// Fill an empty project with the managed files on disk.
    fn discover(self) -> Self {
        let mut found = Self::new(self.root.clone(), self.config.clone());
        let mut buffer = Vec::new();
        let skipped = paths::scan(&self.root, &|p| self.relevant(p), &mut |entry| {
            if let Ok(kind) = classify(&self.config, entry.relative) {
                let text = entry
                    .read(&mut buffer)
                    .and_then(|bytes| decode_text(entry.relative, bytes));
                found.add_file(entry.relative, kind, text);
            }
        });
        match skipped {
            Ok(skipped) => {
                for skipped in skipped {
                    found.error(skipped.code, &skipped.path, None, skipped.reason);
                }
            }
            Err(e) => found.error(DiagnosticCode::ReadDirectory, "", None, e),
        }
        found
    }

    pub(crate) fn add_file(&mut self, path: &str, kind: Managed, text: Result<&str, String>) {
        match text {
            Ok(text) => {
                self.files
                    .insert(path.to_owned(), SourceFile::new(kind, text));
            }
            Err(e) => self.error(DiagnosticCode::ReadFile, path, None, e),
        }
    }

    /// Read the managed files `wanted` again, for their text. A file that no
    /// longer matches the scan is left out and returned with the problem,
    /// because the ranges of its nodes may not fit.
    pub(crate) fn texts(
        &self,
        wanted: &BTreeSet<&str>,
    ) -> (BTreeMap<String, String>, Vec<QueryDiagnostic>) {
        let relevant = |path: &str| {
            wanted.contains(path)
                || wanted
                    .range::<str, _>((
                        Bound::Excluded(format!("{path}/").as_str()),
                        Bound::Unbounded,
                    ))
                    .next()
                    .is_some_and(|next| paths::under(next, path))
        };
        let mut texts = BTreeMap::new();
        let mut buffer = Vec::new();
        // Any failure leaves a file without text, which is reported below.
        let _ = paths::scan(&self.root, &relevant, &mut |entry| {
            let kind = classify(&self.config, entry.relative);
            let bytes = entry.read(&mut buffer);
            let (Ok(kind), Ok(bytes)) = (kind, bytes) else {
                return;
            };
            if let Ok(text) = decode_text(entry.relative, bytes) {
                if self.files.get(entry.relative) == Some(&SourceFile::new(kind, text)) {
                    texts.insert(entry.relative.to_owned(), text.to_owned());
                }
            }
        });
        let changed = wanted
            .iter()
            .filter(|path| !texts.contains_key(**path))
            .map(|path| {
                let message = format!("file changed while it was read: {path}");
                QueryDiagnostic::new(DiagnosticCode::ReadFile, path, None, message)
            })
            .collect();
        (texts, changed)
    }

    /// The nodes of one managed file: the file itself for code, or the sections
    /// of a document in source order, one for each of `Document.sections`.
    pub(crate) fn nodes_in(&self, path: &str) -> Vec<Node> {
        let Some(file) = self.files.get(path) else {
            return Vec::new();
        };
        let Some(document) = &file.document else {
            return vec![Node {
                id: path.to_owned(),
                kind: NodeKind::Code,
                path: path.to_owned(),
                title: None,
                level: None,
                parents: Vec::new(),
                line: 1,
                end_line: file.end_line,
                content: None,
                children: Vec::new(),
                regions: Vec::new(),
                selected: false,
                start: 0,
                end: file.length,
            }];
        };
        let mut nodes: Vec<Node> = Vec::with_capacity(document.sections.len());
        let mut used = BTreeSet::new();
        for section in &document.sections {
            let parent = section.ancestors.last();
            let base = slug(&section.title);
            let mut name = base.clone();
            let mut suffix = 2;
            while used.contains(&(parent, name.clone())) {
                name = format!("{base}-{suffix}");
                suffix += 1;
            }
            let id = match parent {
                Some(&parent) => format!("{}/{name}", nodes[parent].id),
                None => format!("{path}#{name}"),
            };
            used.insert((parent, name));
            nodes.push(Node {
                id,
                kind: NodeKind::Section,
                path: path.to_owned(),
                title: Some(section.title.clone()),
                level: Some(section.level),
                parents: section
                    .ancestors
                    .iter()
                    .map(|&i| nodes[i].id.clone())
                    .collect(),
                line: section.line,
                end_line: section.end_line,
                content: None,
                children: Vec::new(),
                regions: Vec::new(),
                selected: false,
                start: section.source.start,
                end: section.source.end,
            });
        }
        nodes
    }

    /// Check every annotation, and keep the valid links.
    pub(crate) fn resolve(&mut self) {
        let mut diagnostics = Diagnostics::default();
        for (path, file) in &self.files {
            let Some(document) = &file.document else {
                continue;
            };
            for d in &document.diagnostics {
                diagnostics.push(QueryDiagnostic::new(
                    DiagnosticCode::Annotation,
                    path,
                    Some(d.annotation.line),
                    format!("{:?}: {}", d.kind, d.annotation.target),
                ));
            }
            let mut links = Vec::new();
            for (section, Section { annotations, .. }) in document.sections.iter().enumerate() {
                let mut seen = BTreeSet::new();
                for annotation in annotations {
                    let target = &annotation.target;
                    let error = if let Err(e) = config::validate_path(target) {
                        e
                    } else if !seen.insert(target) {
                        format!("duplicate link: {target}")
                    } else if self.files.get(target).is_none_or(|f| f.document.is_some()) {
                        format!("target is not a discovered code file: {target}")
                    } else {
                        links.push(Link {
                            section,
                            target: target.clone(),
                        });
                        continue;
                    };
                    diagnostics.push(QueryDiagnostic::new(
                        DiagnosticCode::Link,
                        path,
                        Some(annotation.line),
                        error,
                    ));
                }
            }
            if !links.is_empty() {
                self.links.insert(path.clone(), links);
            }
        }
        self.diagnostics.extend(diagnostics);
    }
}

// The file must change while a command runs, which the CLI tests cannot arrange.
#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn a_file_that_changed_since_the_scan_has_no_text() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        let mut create = tempfile::Builder::new();
        let file = create.suffix(".rs").tempfile_in(&root).unwrap();
        let mut writer = file.as_file();
        writer.write_all(b"one\n").unwrap();
        let path = file.path().file_name().unwrap().to_str().unwrap();
        let config = r#"{"include":{"code":{"paths":["."],"extensions":[".rs"]},"docs":[]}}"#;
        let project = Project::new(root, Config::parse(config).unwrap()).discover();
        let wanted = BTreeSet::from([path]);

        let (texts, changed) = project.texts(&wanted);
        assert_eq!(texts[path], "one\n");
        assert!(changed.is_empty());

        writer.write_all(b"two\n").unwrap();
        let (texts, changed) = project.texts(&wanted);
        assert!(texts.is_empty());
        assert_eq!(changed.len(), 1);
        assert_eq!(changed[0].code, DiagnosticCode::ReadFile);
        assert_eq!(changed[0].path, path);
    }
}
