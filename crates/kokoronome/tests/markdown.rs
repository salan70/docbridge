use kokoronome::{
    markdown::{html_block_annotations, parse},
    model::DiagnosticKind,
};

#[test]
fn a_multiline_comment_ends_with_the_line_that_closes_it() {
    let doc = parse("<!-- start\n# Hidden\n--> <!-- next\n# Visible\n");
    assert_eq!(doc.sections.len(), 1);
    assert_eq!(doc.sections[0].title, "Visible");
}

#[test]
fn accepts_surrounding_annotation_whitespace_and_preserves_raw_target() {
    let doc = parse("  <!-- @code ./日本語 file.rs --> \t\n# A");
    assert_eq!(doc.sections[0].annotations.len(), 1);
    assert_eq!(doc.sections[0].annotations[0].target, "./日本語 file.rs");
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn only_matching_long_enough_fence_without_trailing_text_closes() {
    let doc = parse("````\n```\n# hidden\n~~~~\n# hidden\n```` text\n# hidden\n`````\n# visible\n");
    assert_eq!(doc.sections.len(), 1);
    assert_eq!(doc.sections[0].title, "visible");
}

#[test]
fn inline_and_multiline_comments_cannot_define_annotations() {
    let doc = parse("<!--\n# hidden\n<!-- @code fake -->\n<!-- ordinary --> <!-- @code fake -->\n<!--\n@code fake\n-->\n# visible\n");
    assert_eq!(doc.sections.len(), 1);
    assert!(doc.sections[0].annotations.is_empty());
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn retains_actual_ancestors_and_nested_source_ranges() {
    let source = "intro\n# Root\nbody\n### Child\nchild\n## Peer\n# Root\n";
    let doc = parse(source);
    assert_eq!(doc.sections.len(), 4);
    assert_eq!(doc.sections[0].title, "Root");
    assert_eq!(doc.sections[1].ancestors, vec![0]);
    assert_eq!(doc.sections[2].ancestors, vec![0]);
    assert!(doc.sections[3].ancestors.is_empty());
    assert_eq!(doc.sections[1].line, 4);
    assert_eq!(
        &source[doc.sections[0].source.clone()],
        "# Root\nbody\n### Child\nchild\n## Peer\n"
    );
    assert_eq!(
        &source[doc.sections[1].source.clone()],
        "### Child\nchild\n"
    );
}

#[test]
fn attaches_multiple_annotations_across_blank_lines_without_deduplicating() {
    let doc = parse("<!-- @code a.rs -->\n\n<!-- @code a.rs -->\n<!-- @code b.rs -->\n# A\n<!-- @code a.rs -->\n## B");
    assert_eq!(
        doc.sections[0]
            .annotations
            .iter()
            .map(|a| a.target.as_str())
            .collect::<Vec<_>>(),
        vec!["a.rs", "a.rs", "b.rs"]
    );
    assert_eq!(doc.sections[0].annotations[1].line, 3);
    assert_eq!(doc.sections[1].annotations[0].target, "a.rs");
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn reports_interruption_and_end_of_input_for_each_annotation() {
    let doc = parse(
        "<!-- @code a -->\ntext\n# A\n<!-- @code b -->\n<!-- ordinary -->\n<!-- @code c -->\n",
    );
    assert_eq!(
        doc.diagnostics.iter().map(|d| d.kind).collect::<Vec<_>>(),
        vec![
            DiagnosticKind::InterruptedAnnotation,
            DiagnosticKind::InterruptedAnnotation,
            DiagnosticKind::DanglingAnnotation
        ]
    );
    assert_eq!(doc.diagnostics[2].annotation.line, 6);
    assert!(doc.sections[0].annotations.is_empty());
}

#[test]
fn suppresses_fences_and_other_comments_including_nested_examples() {
    let doc = parse("```md\n# Fake\n<!-- @code fake -->\n````\n~~~\n# Fake\n~~~\n<!-- outer\n<!-- @code fake -->\n# Real\n<!-- ordinary --> # Hidden\n# Last\n");
    assert_eq!(
        doc.sections
            .iter()
            .map(|s| s.title.as_str())
            .collect::<Vec<_>>(),
        vec!["Real", "Last"]
    );
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn preserves_all_atx_levels_and_empty_nodes_but_excludes_setext() {
    let doc = parse("Setext\n===\n# A ###\n## B\n### C\n#### D\n##### E\n###### F\n#\n####### nope\n#nope\n    # indented\n");
    assert_eq!(
        doc.sections.iter().map(|s| s.level).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6, 1]
    );
    assert_eq!(doc.sections[0].title, "A");
    assert_eq!(doc.sections[5].ancestors, vec![0, 1, 2, 3, 4]);
    assert_eq!(doc.sections[6].title, "");
}

#[test]
fn keeps_unicode_crlf_and_unclosed_fence_ranges_in_source_bytes() {
    let source = "# 日本語\r\ntext\r\n~~~\r\n# hidden";
    let doc = parse(source);
    assert_eq!(doc.sections.len(), 1);
    assert_eq!(doc.sections[0].title, "日本語");
    assert_eq!(&source[doc.sections[0].source.clone()], source);
}

#[test]
fn type1_html_blocks_hide_annotations_and_headings() {
    let doc = parse("<PRE class=\"x\">\n<!-- @code src/a.rs -->\n# Fake\n</pre>\n<!-- @code src/b.rs -->\n# Real\n");
    assert_eq!(doc.sections.len(), 1);
    assert_eq!(doc.sections[0].title, "Real");
    assert_eq!(doc.sections[0].annotations.len(), 1);
    assert_eq!(doc.sections[0].annotations[0].target, "src/b.rs");
    assert!(doc.diagnostics.is_empty());
}

#[test]
fn html_block_start_interrupts_pending_annotation() {
    let doc = parse("<!-- @code src/a.rs -->\n<script>\n</script>\n# A\n");
    assert!(doc.sections[0].annotations.is_empty());
    assert_eq!(doc.diagnostics.len(), 1);
    assert_eq!(
        doc.diagnostics[0].kind,
        DiagnosticKind::InterruptedAnnotation
    );
}

#[test]
fn html_block_classifier_handles_edge_cases_without_panicking() {
    let a = "<!-- @code src/example.rs -->";
    let lines = |source: &str| -> Vec<(usize, bool)> {
        html_block_annotations(source)
            .into_iter()
            .map(|h| (h.line, h.terminated))
            .collect()
    };
    let cases: Vec<(String, Vec<(usize, bool)>)> = vec![
        (String::new(), vec![]),
        ("<pre".into(), vec![]),
        (format!("<pre\n>\n{a}\n</pre>\n"), vec![(3, true)]),
        (
            format!("<pre title=\"\n{a}\n\">\nexample\n</pre>\n"),
            vec![(2, true)],
        ),
        (
            format!("Use <letter in prose\n<pre>\n{a}\n</pre>\n"),
            vec![(3, true)],
        ),
        (
            format!("<pre>\nUse <letter ' in prose\n</pre>\n{a}\n"),
            vec![],
        ),
        (
            format!("<pre>\r\n{a}\r\n</pre>\r\n{a}\r\n"),
            vec![(2, true)],
        ),
        (format!("<pre>\n{a}"), vec![(2, false)]),
        (format!("    <pre>\n{a}\n</pre>\n"), vec![]),
        (
            format!("   <TextArea>\n  {a}\n</TEXTAREA>\n"),
            vec![(2, true)],
        ),
        (format!("<preview>\n{a}\n</pre>\n"), vec![]),
        (format!("<code>\n{a}\n</code>\n"), vec![]),
        (format!("<pre>x</pre>\n{a}\n"), vec![]),
        (format!("```\n<pre>\n```\n{a}\n"), vec![]),
        (format!("<style>\n```\n{a}\n</style>\n"), vec![(3, true)]),
        (format!("<!--\n<pre>\n-->\n{a}\n"), vec![]),
        ("<\n<p\n</pre>\n".into(), vec![]),
    ];
    for (source, expected) in cases {
        assert_eq!(lines(&source), expected, "{source:?}");
    }
}

#[test]
fn a_target_that_holds_a_comment_marker_is_not_an_annotation() {
    for target in ["a.rs <!--", "a.rs --> b.rs"] {
        let doc = parse(&format!("<!-- @code {target} -->\n# A\n"));
        assert!(doc.sections[0].annotations.is_empty(), "{target}");
        assert!(doc.diagnostics.is_empty(), "{target}");
    }
}

#[test]
fn only_three_markers_without_a_backtick_after_them_open_a_fence() {
    for (line, sections) in [
        ("``", 1),
        ("```", 0),
        ("```rust", 0),
        ("``` a`b", 1),
        ("~~", 1),
        ("~~~ a`b", 0),
    ] {
        let doc = parse(&format!("{line}\n# A\n"));
        assert_eq!(doc.sections.len(), sections, "{line}");
    }
}

#[test]
fn a_line_that_opens_no_multiline_comment_hides_nothing() {
    for line in [
        "    <!-- indented code",
        "text <!---->",
        "text <!-- a --> b",
        "text <!-- a --> <!-- b -->",
    ] {
        let doc = parse(&format!("{line}\n# A\n"));
        assert_eq!(doc.sections.len(), 1, "{line}");
    }
}

/// Every document of at most five of these lines.
const LINES: [&str; 10] = [
    "",
    "# A",
    "# B <!-- c",
    "Write `<!--` first.",
    "<!-- @code a.rs -->",
    "<!--",
    "-->",
    "```",
    "<pre>",
    "</pre>",
];

/// What a document should contain, by line number: each heading with its
/// annotations, the annotations without a heading, and those in a `<pre>` block.
type Expected = (Vec<(usize, Vec<usize>)>, Vec<usize>, Vec<(usize, bool)>);

/// The rules of the Linking guide for `LINES`. A block hides its lines through
/// the one that closes it, and only a line that starts with `<!--` opens a comment.
fn model(lines: &[&str]) -> Expected {
    let (mut headings, mut unattached, mut in_pre) = (vec![], vec![], vec![]);
    let mut pending = vec![];
    let mut open = None;
    for (index, line) in lines.iter().enumerate() {
        let number = index + 1;
        if let Some((block, start)) = open {
            let closed = match block {
                "<!--" => line.contains("-->"),
                "```" => *line == "```",
                _ => *line == "</pre>",
            };
            if block == "<pre>" && line.contains("@code") {
                in_pre.push((number, lines[start..].contains(&"</pre>")));
            }
            if closed {
                open = None;
            }
        } else if line.starts_with('#') {
            headings.push((number, std::mem::take(&mut pending)));
        } else if line.contains("@code") {
            pending.push(number);
        } else if !line.is_empty() {
            unattached.append(&mut pending);
            open = ["<!--", "```", "<pre>"]
                .into_iter()
                .find(|block| line == block)
                .map(|block| (block, number));
        }
    }
    unattached.append(&mut pending);
    (headings, unattached, in_pre)
}

#[test]
fn every_short_document_agrees_with_the_model() {
    let mut documents: Vec<Vec<&str>> = vec![vec![]];
    let mut start = 0;
    for _ in 0..5 {
        let end = documents.len();
        for index in start..end {
            for line in LINES {
                let mut document = documents[index].clone();
                document.push(line);
                documents.push(document);
            }
        }
        start = end;
    }
    for lines in documents {
        let source = lines.join("\n");
        let document = parse(&source);
        let headings = document
            .sections
            .iter()
            .map(|s| (s.line, s.annotations.iter().map(|a| a.line).collect()))
            .collect();
        let unattached = document
            .diagnostics
            .iter()
            .map(|d| d.annotation.line)
            .collect();
        let in_pre = html_block_annotations(&source)
            .into_iter()
            .map(|a| (a.line, a.terminated))
            .collect();
        assert_eq!(
            (headings, unattached, in_pre),
            model(&lines),
            "document:\n{source}"
        );
    }
}
