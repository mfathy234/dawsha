//! Release notes that came over the network, drawn as text: no pictures, and only web links are kept.

use crate::app::Msg;
use crate::ui::{self, Look};
use dawsha_files::{markdown_blocks, MarkdownBlock, MarkdownSpan};
use iced::widget::Column;
use iced::Element;

pub(super) fn notes(look: &Look, text: &str) -> Element<'static, Msg> {
    let mut content = Column::new().spacing(ui::tokens::SP2);
    let mut table = Vec::new();
    for block in markdown_blocks(text) {
        if let MarkdownBlock::TableRow { header, cells } = block {
            table.push((header, cells.into_iter().map(web_only).collect()));
            continue;
        }
        if !table.is_empty() {
            content = content.push(ui::markdown_table(look, std::mem::take(&mut table)));
        }
        let block = match block {
            MarkdownBlock::DiagramSvg { .. } => continue,
            MarkdownBlock::Heading { level, spans } => MarkdownBlock::Heading {
                level: level.max(3),
                spans: web_only(spans),
            },
            MarkdownBlock::Paragraph { spans } => MarkdownBlock::Paragraph {
                spans: web_only(spans),
            },
            MarkdownBlock::ListItem { marker, spans } => MarkdownBlock::ListItem {
                marker,
                spans: web_only(spans),
            },
            MarkdownBlock::BlockQuote { spans } => MarkdownBlock::BlockQuote {
                spans: web_only(spans),
            },
            other => other,
        };
        content = content.push(super::files_viewer::markdown_block(block, look));
    }
    if !table.is_empty() {
        content = content.push(ui::markdown_table(look, table));
    }
    content.into()
}

fn web_only(spans: Vec<MarkdownSpan>) -> Vec<MarkdownSpan> {
    spans
        .into_iter()
        .map(|mut span| {
            span.link = span
                .link
                .filter(|link| link.starts_with("https://") || link.starts_with("http://"));
            span
        })
        .collect()
}
