use crate::model::{Annotation, Diagnostic, DiagnosticKind, Document, Section};

/// Parse syntax only; targets and section identities remain uninterpreted.
pub fn parse(source: &str) -> Document {
    scan(source).0
}

/// An annotation-looking line inside a CommonMark type-1 HTML block
/// (`<pre>`, `<script>`, `<style>`, `<textarea>`). Such lines are ordinary
/// content, never annotations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HtmlBlockAnnotation {
    /// 1-based line number.
    pub line: usize,
    /// False when the block runs to the end of the document without an end tag.
    pub terminated: bool,
}

/// Annotation-looking lines that [`parse`] treats as HTML block content.
pub fn html_block_annotations(source: &str) -> Vec<HtmlBlockAnnotation> {
    scan(source).1
}

/// Shared line classification for [`parse`] and [`html_block_annotations`].
fn scan(source: &str) -> (Document, Vec<HtmlBlockAnnotation>) {
    let mut document = Document::default();
    let mut html_annotations = Vec::new();
    // Start index into `html_annotations` of the open HTML block, if any.
    let mut html_block: Option<usize> = None;
    let mut pending = Vec::new();
    let mut ancestors: Vec<usize> = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    let mut comment = false;
    let mut offset = 0;
    let mut last_line = 1;

    for (index, raw) in source.split_inclusive('\n').enumerate() {
        let line = raw.trim_end_matches(['\n', '\r']);
        let trimmed = line.trim_start_matches(' ');
        let indentation = line.len() - trimmed.len();
        let line_number = index + 1;
        last_line = line_number;

        if let Some((marker, length)) = fence {
            if indentation <= 3 && closes_fence(trimmed, marker, length) {
                fence = None;
            }
        } else if let Some(start) = html_block {
            if annotation(line.trim_start_matches([' ', '\t'])).is_some() {
                html_annotations.push(HtmlBlockAnnotation {
                    line: line_number,
                    terminated: false,
                });
            }
            if closes_html_block(line) {
                html_annotations[start..]
                    .iter_mut()
                    .for_each(|a| a.terminated = true);
                html_block = None;
            }
        } else if comment {
            if let Some(end) = line.find("-->") {
                comment = false;
                update_comment_state(&line[end + 3..], &mut comment);
            }
        } else if let Some(opening) = (indentation <= 3).then(|| opening_fence(trimmed)).flatten() {
            interrupt(
                &mut document,
                &mut pending,
                DiagnosticKind::InterruptedAnnotation,
            );
            fence = Some(opening);
        } else if indentation <= 3 && opens_html_block(trimmed) {
            interrupt(
                &mut document,
                &mut pending,
                DiagnosticKind::InterruptedAnnotation,
            );
            if !closes_html_block(line) {
                html_block = Some(html_annotations.len());
            }
        } else if let Some(target) = (indentation <= 3).then(|| annotation(trimmed)).flatten() {
            pending.push(Annotation {
                target: target.to_owned(),
                line: line_number,
            });
        } else if let Some((level, title)) = (indentation <= 3).then(|| heading(trimmed)).flatten()
        {
            while let Some(&parent) = ancestors.last() {
                if document.sections[parent].level < level {
                    break;
                }
                document.sections[parent].source.end = offset;
                document.sections[parent].end_line = line_number - 1;
                ancestors.pop();
            }
            let section = Section {
                title: title.to_owned(),
                level,
                ancestors: ancestors.clone(),
                line: line_number,
                end_line: line_number,
                source: offset..source.len(),
                annotations: std::mem::take(&mut pending),
            };
            ancestors.push(document.sections.len());
            document.sections.push(section);
            update_comment_state(line, &mut comment);
        } else if !line.trim().is_empty() {
            interrupt(
                &mut document,
                &mut pending,
                DiagnosticKind::InterruptedAnnotation,
            );
            update_comment_state(line, &mut comment);
        }
        offset += raw.len();
    }
    for section in ancestors {
        document.sections[section].end_line = last_line;
    }
    interrupt(
        &mut document,
        &mut pending,
        DiagnosticKind::DanglingAnnotation,
    );
    (document, html_annotations)
}

const HTML_BLOCK_TAGS: [&str; 4] = ["pre", "script", "style", "textarea"];

/// CommonMark type-1 start: `<tag` followed by whitespace, `>` or end of line.
fn opens_html_block(line: &str) -> bool {
    let Some(rest) = line.strip_prefix('<') else {
        return false;
    };
    HTML_BLOCK_TAGS.iter().any(|tag| {
        rest.get(..tag.len())
            .is_some_and(|name| name.eq_ignore_ascii_case(tag))
            && rest[tag.len()..]
                .chars()
                .next()
                .is_none_or(|c| c == '>' || c.is_ascii_whitespace())
    })
}

/// CommonMark type-1 end: the line contains any of the matching end tags.
fn closes_html_block(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    HTML_BLOCK_TAGS
        .iter()
        .any(|tag| lower.contains(&format!("</{tag}>")))
}

fn interrupt(document: &mut Document, pending: &mut Vec<Annotation>, kind: DiagnosticKind) {
    document.diagnostics.extend(
        pending
            .drain(..)
            .map(|annotation| Diagnostic { kind, annotation }),
    );
}

fn annotation(line: &str) -> Option<&str> {
    let line = line.trim_end_matches([' ', '\t']);
    let content = line.strip_prefix("<!--")?.strip_suffix("-->")?.trim();
    let target = content.strip_prefix("@code")?;
    if !target.starts_with(char::is_whitespace) {
        return None;
    }
    let target = target.trim();
    if target.is_empty() || target.contains("<!--") || target.contains("-->") {
        return None;
    }
    Some(target)
}

fn heading(line: &str) -> Option<(u8, &str)> {
    let count = line.bytes().take_while(|&byte| byte == b'#').count();
    if !(1..=6).contains(&count) {
        return None;
    }
    let rest = &line[count..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    let title = rest.trim_matches([' ', '\t']);
    let without_hashes = title.trim_end_matches('#');
    let title = if without_hashes.is_empty() || without_hashes.ends_with([' ', '\t']) {
        without_hashes.trim_end_matches([' ', '\t'])
    } else {
        title
    };
    Some((count as u8, title))
}

fn opening_fence(line: &str) -> Option<(u8, usize)> {
    let marker = *line.as_bytes().first()?;
    if marker != b'`' && marker != b'~' {
        return None;
    }
    let count = line.bytes().take_while(|&byte| byte == marker).count();
    if count < 3 || (marker == b'`' && line[count..].contains('`')) {
        return None;
    }
    Some((marker, count))
}

fn closes_fence(line: &str, marker: u8, length: usize) -> bool {
    let count = line.bytes().take_while(|&byte| byte == marker).count();
    count >= length && line[count..].trim_matches([' ', '\t']).is_empty()
}

fn update_comment_state(mut line: &str, comment: &mut bool) {
    while let Some(start) = line.find("<!--") {
        line = &line[start + 4..];
        if let Some(end) = line.find("-->") {
            line = &line[end + 3..];
        } else {
            *comment = true;
            break;
        }
    }
}

/// Whether `text` has content besides blank lines and comments.
pub(crate) fn meaningful(text: &str) -> bool {
    let mut comment = false;
    for line in text.lines() {
        if !comment
            && (line.starts_with("    ") || line.starts_with('\t'))
            && !line.trim().is_empty()
        {
            return true;
        }
        let mut rest = line;
        loop {
            if comment {
                if let Some(end) = rest.find("-->") {
                    rest = &rest[end + 3..];
                    comment = false;
                } else {
                    break;
                }
            } else if let Some(start) = rest.find("<!--") {
                if !rest[..start].trim().is_empty() {
                    return true;
                }
                rest = &rest[start + 4..];
                comment = true;
            } else {
                if !rest.trim().is_empty() {
                    return true;
                }
                break;
            }
        }
    }
    false
}
