use dawsha_files::{
    preview_file, MarkdownBlock, MarkdownStyle, PreviewKind, PreviewState, IMAGE_PREVIEW_MAX_BYTES,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(0);

fn folder() -> PathBuf {
    let index = NEXT_FOLDER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("dawsha-preview-{}-{index}", std::process::id()));
    fs::create_dir_all(&path).expect("create isolated fixture folder");
    path
}

#[test]
fn recognizes_electron_preview_kinds_and_safe_states() {
    assert_eq!(
        PreviewKind::for_path("docs/Plan.MD"),
        Some(PreviewKind::Markdown)
    );
    assert_eq!(PreviewKind::for_path("x.HTML"), Some(PreviewKind::Html));
    assert_eq!(PreviewKind::for_path("x.svg"), Some(PreviewKind::Image));
    assert_eq!(PreviewKind::for_path("x.puml"), Some(PreviewKind::PlantUml));
    assert_eq!(PreviewKind::for_path("x.mmd"), Some(PreviewKind::Mermaid));
    assert_eq!(PreviewKind::for_path("x.ts"), None);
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
fn reads_bounded_image_bytes_and_renders_mermaid_flowchart_and_sequence() {
    let root = folder();
    fs::write(root.join("photo.png"), [137, 80, 78, 71]).expect("write image");
    let image = preview_file(root.to_str().unwrap_or_default(), "photo.png").expect("read image");
    assert!(
        matches!(image, PreviewState::Image { mime, data } if mime == "image/png" && data == [137, 80, 78, 71])
    );
    fs::write(root.join("flow.mmd"), "flowchart TD\nA[Start] --> B[Done]")
        .expect("write flowchart");
    fs::write(
        root.join("sequence.mmd"),
        "sequenceDiagram\nAlice->>Bob: Hi",
    )
    .expect("write sequence");
    for path in ["flow.mmd", "sequence.mmd"] {
        assert!(matches!(
            preview_file(root.to_str().unwrap_or_default(), path),
            Ok(PreviewState::DiagramSvg { .. })
        ));
    }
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

#[test]
fn accepts_windows_relative_paths_and_rejects_non_utf8_markdown() {
    let root = folder();
    fs::create_dir_all(root.join("docs")).expect("create nested folder");
    fs::write(root.join("docs/plan.md"), "# Ready").expect("write nested document");
    let windows_path = if cfg!(windows) {
        "docs\\plan.md"
    } else {
        "docs/plan.md"
    };
    assert!(matches!(
        preview_file(root.to_str().unwrap_or_default(), windows_path),
        Ok(PreviewState::Markdown { .. })
    ));
    fs::write(root.join("broken.md"), [0xff, 0xfe]).expect("write binary markdown");
    assert!(preview_file(root.to_str().unwrap_or_default(), "broken.md").is_err());
}
