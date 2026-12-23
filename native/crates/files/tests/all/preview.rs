use dawsha_files::{
    preview_file, MarkdownBlock, MarkdownStyle, PreviewKind, PreviewState, IMAGE_PREVIEW_MAX_BYTES,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

fn folder() -> PathBuf {
    let index = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "dawsha-preview-{}-{index}",
        crate::support::unique()
    ));
    fs::create_dir_all(&path).expect("create isolated fixture folder");
    path
}

#[test]
fn previews_markdown_arabic_and_keeps_html_and_diagrams_inert() {
    let root = folder();
    fs::write(
        root.join("readme.md"),
        "# عنوان\n\nA **bold** and *italic* `code` [link](https://example.test).\n\n- عنصر\n\n> اقتباس عربي\n\n```rust\nlet value = 1;\n```\n\n| أ | ب |\n| - | - |\n| ١ | ٢ |\n\n```mermaid\nflowchart TD\nA-->B\n```",
    )
    .expect("write fixture");
    fs::write(root.join("empty.md"), "").expect("write empty fixture");
    fs::write(root.join("page.html"), "<script>alert(1)</script>").expect("write fixture");
    fs::write(root.join("flow.mmd"), "flowchart TD\nA-->B").expect("write fixture");
    let md = preview_file(root.to_str().unwrap_or_default(), "readme.md").expect("read markdown");
    let PreviewState::Markdown { blocks } = md else {
        panic!("markdown state expected")
    };
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MarkdownBlock::Heading { level: 1, .. })));
    assert!(blocks.iter().any(|block| matches!(block, MarkdownBlock::Paragraph { spans } if spans.iter().any(|span| span.text == "bold" && span.style == MarkdownStyle::Strong) && spans.iter().any(|span| span.text == "italic" && span.style == MarkdownStyle::Emphasis) && spans.iter().any(|span| span.text == "code" && span.style == MarkdownStyle::Code) && spans.iter().any(|span| span.link.as_deref() == Some("https://example.test")))));
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MarkdownBlock::ListItem { .. })));
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MarkdownBlock::BlockQuote { .. })));
    assert!(blocks.iter().any(|block| matches!(block, MarkdownBlock::CodeBlock { language: Some(language), text } if language == "rust" && text.contains("let value"))));
    assert!(
        blocks
            .iter()
            .filter(|block| matches!(block, MarkdownBlock::TableRow { .. }))
            .count()
            >= 2
    );
    assert!(blocks
        .iter()
        .any(|block| matches!(block, MarkdownBlock::DiagramSvg { .. })));
    assert!(
        matches!(preview_file(root.to_str().unwrap_or_default(), "empty.md"), Ok(PreviewState::Markdown { blocks }) if blocks.is_empty())
    );
    let html = preview_file(root.to_str().unwrap_or_default(), "page.html").expect("read html");
    assert!(matches!(html, PreviewState::Source { .. }));
    let diagram =
        preview_file(root.to_str().unwrap_or_default(), "flow.mmd").expect("read diagram");
    assert!(
        matches!(diagram, PreviewState::DiagramSvg { kind: PreviewKind::Mermaid, svg } if String::from_utf8_lossy(&svg).contains("<svg"))
    );
}

#[test]
fn refuses_outside_paths_missing_files_and_oversized_images() {
    let root = folder();
    assert!(preview_file(root.to_str().unwrap_or_default(), "../outside.png").is_err());
    assert!(preview_file(root.to_str().unwrap_or_default(), "missing.md").is_err());
    fs::write(
        root.join("large.png"),
        vec![0; IMAGE_PREVIEW_MAX_BYTES as usize + 1],
    )
    .expect("write fixture");
    assert!(matches!(
        preview_file(root.to_str().unwrap_or_default(), "large.png"),
        Ok(PreviewState::TooLarge { .. })
    ));
}
