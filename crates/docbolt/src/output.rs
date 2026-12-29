use serde::{ser::SerializeStruct, Serialize, Serializer};
use std::{
    cmp::Ordering,
    collections::BTreeMap,
    fmt::{self, Write},
};

/// Declares each code with its public name once.
macro_rules! diagnostic_codes {
    ($($code:ident = $name:literal,)*) => {
        /// The diagnostic codes of the public contract.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum DiagnosticCode {
            $($code,)*
        }

        impl DiagnosticCode {
            pub const ALL: &[Self] = &[$(Self::$code,)*];

            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$code => $name,)*
                }
            }
        }
    };
}

diagnostic_codes! {
    Annotation = "annotation",
    Configuration = "configuration",
    InvalidPath = "invalid-path",
    Link = "link",
    ReadDirectory = "read-directory",
    ReadFile = "read-file",
    ReadMetadata = "read-metadata",
    Review = "review",
    Selector = "selector",
    UnsafePath = "unsafe-path",
    Usage = "usage",
}

impl fmt::Display for DiagnosticCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Serialize for DiagnosticCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct QueryDiagnostic {
    pub code: DiagnosticCode,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub message: String,
    /// Pasteable section IDs offered when a section selector matches nothing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
}

impl QueryDiagnostic {
    pub fn new(
        code: DiagnosticCode,
        path: &str,
        line: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            path: path.into(),
            line,
            message: message.into(),
            candidates: Vec::new(),
        }
    }
}

/// The output order: by path, line, code, and message.
impl Ord for QueryDiagnostic {
    fn cmp(&self, other: &Self) -> Ordering {
        fn key(d: &QueryDiagnostic) -> (&str, Option<usize>, &str, &str, &[String]) {
            (&d.path, d.line, d.code.as_str(), &d.message, &d.candidates)
        }
        key(self).cmp(&key(other))
    }
}

impl PartialOrd for QueryDiagnostic {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// The problems behind a result, in output order. Serializes as
/// the fields `diagnostics` and `complete`, so the two cannot disagree.
#[derive(Debug, Clone, Default)]
pub struct Diagnostics(Vec<QueryDiagnostic>);

impl Diagnostics {
    pub(crate) fn push(&mut self, diagnostic: QueryDiagnostic) {
        let at = self.0.partition_point(|other| *other <= diagnostic);
        self.0.insert(at, diagnostic);
    }

    pub(crate) fn extend(&mut self, other: Self) {
        self.0.extend(other.0);
        self.0.sort();
    }

    /// Removes repeats, such as those of two selectors that name one path.
    pub(crate) fn dedup(&mut self) {
        self.0.dedup();
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &QueryDiagnostic> {
        self.0.iter()
    }

    pub(crate) fn count(&self) -> usize {
        self.0.len()
    }

    /// Whether the result misses nothing, which is when no problem was found.
    pub(crate) fn complete(&self) -> bool {
        self.0.is_empty()
    }
}

impl From<QueryDiagnostic> for Diagnostics {
    fn from(diagnostic: QueryDiagnostic) -> Self {
        Self(vec![diagnostic])
    }
}

impl Serialize for Diagnostics {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_struct("Diagnostics", 2)?;
        fields.serialize_field("diagnostics", &self.0)?;
        fields.serialize_field("complete", &self.complete())?;
        fields.end()
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum NodeKind {
    Section,
    Code,
    Preamble,
}

#[derive(Debug, Clone, Serialize)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    pub parents: Vec<String>,
    pub line: usize,
    pub end_line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentReference>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
    /// Non-overlapping uncovered ranges; present on unlinked Markdown regions.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub regions: Vec<Region>,
    /// Whether a selector named this node; text output only, never JSON.
    #[serde(skip)]
    pub selected: bool,
    #[serde(skip)]
    pub start: usize,
    #[serde(skip)]
    pub end: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Region {
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContentReference {
    pub block: String,
    pub start_line: usize,
    pub end_line: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub source: String,
    pub target: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContentBlock {
    pub id: String,
    pub path: String,
    pub start_line: usize,
    pub end_line: usize,
    pub text: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Graph {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(flatten)]
    pub diagnostics: Diagnostics,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contents: Option<Vec<ContentBlock>>,
}

impl Graph {
    /// Frees each content block once it is written, so that the text of the
    /// files is not held twice.
    pub fn text(self, content: bool) -> String {
        fn nested(node: &Node, indent: usize, out: &mut String) {
            out.extend(std::iter::repeat_n("  ", indent));
            out.push_str(&node.id);
            if let (Some(level), Some(title)) = (node.level, &node.title) {
                out.push(' ');
                out.extend(std::iter::repeat_n('#', level.into()));
                out.push(' ');
                out.push_str(title);
            }
            out.push('\n');
            for child in &node.children {
                nested(child, indent + 1, out);
            }
        }
        let mut outgoing: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        let mut incoming: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for Edge { source, target } in &self.edges {
            outgoing.entry(source).or_default().push(target);
            incoming.entry(target).or_default().push(source);
        }
        let mut out = String::new();
        if content {
            out.push_str("Links\n");
        }
        // Selected nodes first, then non-code nodes, then code nodes.
        let mut nodes: Vec<_> = self.nodes.iter().collect();
        nodes.sort_by_key(|n| {
            (
                if n.selected {
                    0
                } else if n.kind != NodeKind::Code {
                    1
                } else {
                    2
                },
                &n.path,
                n.line,
                &n.id,
            )
        });
        for node in nodes {
            nested(node, node.parents.len(), &mut out);
            for target in outgoing.get(node.id.as_str()).into_iter().flatten() {
                writeln!(out, "  -> {target}").unwrap();
            }
            if node.selected && node.kind == NodeKind::Code {
                match incoming.get(node.id.as_str()) {
                    Some(sources) => {
                        for source in sources {
                            writeln!(out, "  <- {source}").unwrap();
                        }
                    }
                    None => out.push_str("  (no incoming links)\n"),
                }
            }
        }
        if let Some(blocks) = self.contents {
            let mut referring: BTreeMap<&str, Vec<&Node>> = BTreeMap::new();
            for node in &self.nodes {
                if let Some(content) = &node.content {
                    referring.entry(&content.block).or_default().push(node);
                }
            }
            out.push_str("\nContents\n");
            for block in blocks {
                writeln!(
                    out,
                    "{}:{}-{}",
                    block.path, block.start_line, block.end_line
                )
                .unwrap();
                out.push_str(&block.text);
                if !block.text.ends_with('\n') {
                    out.push('\n');
                }
                let mut refs = referring.remove(block.id.as_str()).unwrap_or_default();
                refs.sort_by_key(|n| (n.start, std::cmp::Reverse(n.end)));
                for node in refs.iter().skip(1) {
                    writeln!(
                        out,
                        "{}: content already present above (lines {}-{})",
                        node.id, node.line, node.end_line
                    )
                    .unwrap();
                }
            }
        }
        out
    }
}
