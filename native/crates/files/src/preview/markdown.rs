//! Markdown parsing into safe native preview blocks.

use super::PreviewKind;
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

/// Formatting applied to an inline Markdown span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownStyle {
    /// Normal prose.
    Plain,
    /// Emphasized prose.
    Emphasis,
    /// Strong prose.
    Strong,
    /// Inline code.
    Code,
}

/// A styled section of Markdown text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownSpan {
    /// Text shown for this span.
    pub text: String,
    /// Inline style for this span.
    pub style: MarkdownStyle,
    /// Link target when the span is inside a link.
    pub link: Option<String>,
}

/// A semantic Markdown block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    /// A heading, with level from one through six.
    Heading { level: u8, spans: Vec<MarkdownSpan> },
    /// A paragraph.
    Paragraph { spans: Vec<MarkdownSpan> },
    /// A list item and its marker.
    ListItem {
        marker: String,
        spans: Vec<MarkdownSpan>,
    },
    /// A fenced or indented code block.
    CodeBlock {
        language: Option<String>,
        text: String,
    },
    /// A Mermaid code block rendered as SVG.
    DiagramSvg { kind: PreviewKind, svg: Vec<u8> },
    /// A table row, including whether it is the heading row.
    TableRow {
        header: bool,
        cells: Vec<Vec<MarkdownSpan>>,
    },
    /// Quoted text.
    BlockQuote { spans: Vec<MarkdownSpan> },
    /// A blank separator.
    Spacer,
}

/// Parses Markdown into native preview blocks without executing embedded content.
pub(super) fn markdown_blocks(text: &str) -> Vec<MarkdownBlock> {
    let mut builder = MarkdownBuilder::default();
    let parser = Parser::new_ext(text, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH);
    for event in parser {
        builder.event(event);
    }
    builder.finish()
}

#[derive(Default)]
struct MarkdownBuilder {
    blocks: Vec<MarkdownBlock>,
    spans: Vec<MarkdownSpan>,
    block: Option<BlockKind>,
    styles: Vec<MarkdownStyle>,
    link: Option<String>,
    quote_depth: usize,
    lists: Vec<ListState>,
    table: Vec<MarkdownBlock>,
    row: Vec<Vec<MarkdownSpan>>,
    cell: Vec<MarkdownSpan>,
    cell_active: bool,
    header_row: bool,
    language: Option<String>,
}

#[derive(Clone, Copy)]
enum BlockKind {
    Paragraph,
    Heading(u8),
    ListItem,
}

#[derive(Clone)]
struct ListState {
    next: Option<u64>,
}

impl MarkdownBuilder {
    fn event(&mut self, event: Event<'_>) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => self.push_text(text.as_ref(), self.style()),
            Event::Code(text) => self.push_text(text.as_ref(), MarkdownStyle::Code),
            Event::SoftBreak | Event::HardBreak => self.push_text("\n", self.style()),
            Event::Rule => self.blocks.push(MarkdownBlock::Spacer),
            _ => {}
        }
    }

    fn start(&mut self, tag: Tag<'_>) {
        match tag {
            Tag::Paragraph => {
                self.block = Some(
                    if self.quote_depth == 0 && matches!(self.block, Some(BlockKind::ListItem)) {
                        BlockKind::ListItem
                    } else {
                        BlockKind::Paragraph
                    },
                );
            }
            Tag::Heading { level, .. } => {
                self.block = Some(BlockKind::Heading(heading_level(level)));
            }
            Tag::Item => {
                if matches!(self.block, Some(BlockKind::ListItem)) && !self.spans.is_empty() {
                    self.flush_text_block();
                }
                self.block = Some(BlockKind::ListItem);
            }
            Tag::List(start) => self.lists.push(ListState { next: start }),
            Tag::BlockQuote(_) => {
                if matches!(self.block, Some(BlockKind::ListItem)) && !self.spans.is_empty() {
                    self.flush_text_block();
                }
                self.quote_depth += 1;
            }
            Tag::CodeBlock(kind) => {
                self.block = None;
                self.language = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().map(str::to_string)
                    }
                    CodeBlockKind::Indented => None,
                };
            }
            Tag::Emphasis => self.styles.push(MarkdownStyle::Emphasis),
            Tag::Strong => self.styles.push(MarkdownStyle::Strong),
            Tag::Link { dest_url, .. } => self.link = Some(dest_url.to_string()),
            Tag::Table(_) => self.table.clear(),
            Tag::TableHead => self.header_row = true,
            Tag::TableRow => {
                self.row.clear();
                self.header_row = false;
            }
            Tag::TableCell => {
                self.cell.clear();
                self.cell_active = true;
            }
            _ => {}
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph => self.flush_text_block(),
            TagEnd::Heading(_) => self.flush_text_block(),
            TagEnd::Item => {
                if matches!(self.block, Some(BlockKind::ListItem)) && !self.spans.is_empty() {
                    self.flush_text_block();
                }
            }
            TagEnd::List(_) => {
                self.lists.pop();
            }
            TagEnd::BlockQuote(_) => self.quote_depth = self.quote_depth.saturating_sub(1),
            TagEnd::CodeBlock => self.flush_code_block(),
            TagEnd::Emphasis => self.remove_style(MarkdownStyle::Emphasis),
            TagEnd::Strong => self.remove_style(MarkdownStyle::Strong),
            TagEnd::Link => self.link = None,
            TagEnd::TableHead => self.flush_table_row(),
            TagEnd::TableRow => self.flush_table_row(),
            TagEnd::TableCell => {
                self.cell_active = false;
                self.row.push(std::mem::take(&mut self.cell));
            }
            TagEnd::Table => self.blocks.append(&mut self.table),
            _ => {}
        }
    }

    fn style(&self) -> MarkdownStyle {
        self.styles.last().copied().unwrap_or(MarkdownStyle::Plain)
    }

    fn push_text(&mut self, text: &str, style: MarkdownStyle) {
        if text.is_empty() {
            return;
        }
        let span = MarkdownSpan {
            text: text.to_string(),
            style,
            link: self.link.clone(),
        };
        if self.cell_active {
            self.cell.push(span);
        } else {
            self.spans.push(span);
        }
    }

    fn flush_text_block(&mut self) {
        if self.spans.is_empty() {
            self.block = None;
            return;
        }
        let spans = std::mem::take(&mut self.spans);
        let block = match self.block.take() {
            Some(BlockKind::Heading(level)) => MarkdownBlock::Heading { level, spans },
            Some(BlockKind::ListItem) => MarkdownBlock::ListItem {
                marker: self.list_marker(),
                spans,
            },
            _ if self.quote_depth > 0 => MarkdownBlock::BlockQuote { spans },
            _ => MarkdownBlock::Paragraph { spans },
        };
        self.blocks.push(block);
    }

    fn list_marker(&mut self) -> String {
        let Some(list) = self.lists.last_mut() else {
            return "•".to_string();
        };
        match list.next {
            Some(index) => {
                list.next = index.checked_add(1);
                format!("{index}.")
            }
            None => "•".to_string(),
        }
    }

    fn flush_code_block(&mut self) {
        let text = self
            .spans
            .drain(..)
            .map(|span| span.text)
            .collect::<String>();
        let language = self.language.take();
        if language.as_deref() == Some("mermaid") {
            if let Ok(svg) = mermaid_svg::render(&text) {
                self.blocks.push(MarkdownBlock::DiagramSvg {
                    kind: PreviewKind::Mermaid,
                    svg: svg.into_bytes(),
                });
                return;
            }
        }
        self.blocks
            .push(MarkdownBlock::CodeBlock { language, text });
    }

    fn flush_table_row(&mut self) {
        if self.row.is_empty() {
            return;
        }
        let cells = std::mem::take(&mut self.row);
        let block = MarkdownBlock::TableRow {
            header: self.header_row,
            cells,
        };
        self.table.push(block);
        self.header_row = false;
    }

    fn remove_style(&mut self, style: MarkdownStyle) {
        if let Some(index) = self.styles.iter().rposition(|active| *active == style) {
            self.styles.remove(index);
        }
    }

    fn finish(mut self) -> Vec<MarkdownBlock> {
        if !self.spans.is_empty() {
            self.flush_text_block();
        }
        self.blocks.append(&mut self.table);
        self.blocks
    }
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}
