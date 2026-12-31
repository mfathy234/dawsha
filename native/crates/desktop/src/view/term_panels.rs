//! The panels that cover a terminal: the Reading view, the block outline and the session summary.

use super::term_tools::{msg, small, text};
use crate::app::term_tools::{self as tools, TermMsg};
use crate::app::{App, Msg};
use crate::pane::{Kind, Pane};
use crate::term_blocks::{self, BlockKind, Status};
use crate::term_state::{Cache, Summary};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::widget::{column, container, row, Column, Space};
use iced::{Element, Length, Padding};

const MOST_BODY_LINES: usize = 3000;
const OUTLINE_ROW: f32 = 28.0;

/// The rows of one block as lines of coloured text; wrapped rows are joined.
fn block_lines<'a>(
    app: &App,
    cache: &Cache,
    kind: Kind,
    from: usize,
    to: usize,
    look: &Look,
) -> Column<'a, Msg> {
    let lines = term_blocks::lines(&cache.rows, from, to, kind);
    let more = lines.len().saturating_sub(MOST_BODY_LINES);
    let mut out = Column::new().width(Length::Fill);
    for line in lines.into_iter().take(MOST_BODY_LINES) {
        let rows = cache.rows.get(line.row..line.row + line.rows);
        out = out.push(super::terminal::history_line(
            app,
            rows.unwrap_or_default(),
            kind,
            look.p,
        ));
    }
    if more > 0 {
        out = out.push(text(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{more} more lines in the terminal"),
        ));
    }
    out
}

pub(super) fn reading<'a>(
    app: &App,
    pane: &Pane,
    cache: &Cache,
    unfolded: &std::collections::HashSet<usize>,
    look: &Look,
) -> Element<'a, Msg> {
    let mut list = Column::new()
        .padding(Padding::from([0.0, 16.0]))
        .width(Length::Fill);
    if cache.blocks.is_empty() {
        list = list.push(ui::empty_line(look, "Nothing to read yet."));
    }
    for (index, block) in cache.blocks.iter().enumerate() {
        match block.kind {
            BlockKind::Prompt => {
                list = list.push(
                    container(
                        row![
                            text(look, Role::Body, Ink::Accent, "›".into()),
                            ui::t(look, Role::Body, block.title.clone())
                        ]
                        .spacing(ui::tokens::SP2),
                    )
                    .padding(Padding::from([6.0, 0.0])),
                );
            }
            BlockKind::Reply | BlockKind::Question => {
                list = list.push(block_lines(
                    app,
                    cache,
                    pane.kind,
                    block.start,
                    block.end,
                    look,
                ));
            }
            BlockKind::Tool | BlockKind::Command => {
                let open = unfolded.contains(&index);
                let (ink, outcome) = match block.status {
                    Status::Failed => (Ink::Danger, term_blocks::failure_label(block)),
                    Status::Running => (Ink::Working, "running".into()),
                    Status::Ok => (Ink::Text3, block.detail.clone().unwrap_or_default()),
                };
                let count = term_blocks::count_label(block);
                let meta = match block.duration {
                    Some(ms) => format!("{count} · {}", term_blocks::format_duration(ms)),
                    None => count,
                };
                let chevron = if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                };
                let content = row![
                    ui::icon_sized(chevron, 12.0, look.p.text3),
                    container(text(look, Role::Body, Ink::Text2, block.title.clone()))
                        .width(Length::Fill)
                        .clip(true),
                    text(look, Role::Body, ink, outcome),
                    text(look, Role::Secondary, Ink::Text3, meta),
                ]
                .spacing(ui::tokens::SP2)
                .width(Length::Fill)
                .align_y(iced::Alignment::Center);
                list = list.push(ui::content_button(
                    look,
                    ui::Kind::Ghost,
                    content,
                    msg(TermMsg::Fold(index)),
                ));
                if block.status == Status::Failed && !block.errors.is_empty() {
                    let mut errors = Column::new().padding(Padding::ZERO.left(20.0));
                    for (_, line) in block.errors.iter().take(3) {
                        errors = errors.push(text(look, Role::Mono, Ink::Danger, line.clone()));
                    }
                    // No side padding, so its words start where the lines above do.
                    let send = format!("Send to {}", pane.kind.label());
                    errors = errors.push(ui::content_button(
                        look,
                        ui::Kind::Ghost,
                        container(text(look, Role::Label, Ink::Text, send))
                            .padding(Padding::from([ui::tokens::SP1, 0.0])),
                        msg(TermMsg::SendFailure(index)),
                    ));
                    list = list.push(errors);
                }
                if open && block.end > block.start {
                    let from = block.start + 1;
                    list = list.push(
                        container(block_lines(app, cache, pane.kind, from, block.end, look))
                            .padding(Padding::ZERO.left(20.0).bottom(8.0)),
                    );
                }
            }
        }
    }
    let head = row![
        text(look, Role::Secondary, Ink::Text2, "Reading".into()),
        text(look, Role::Secondary, Ink::Text3, "Esc for live".into()),
    ]
    .spacing(ui::tokens::SP2)
    .padding(Padding::from([8.0, 16.0]));
    let foot = row![
        small(look, "Fold all", TermMsg::FoldAll(false)),
        small(look, "Unfold all", TermMsg::FoldAll(true)),
        Space::new().width(Length::Fill),
        small(look, "Back to live ↓", TermMsg::Close),
    ]
    .spacing(ui::tokens::SP1)
    // The companion sits over the bottom right corner.
    .padding(Padding::from([8.0, 16.0]).right(96.0));
    let scroll = ui::scroll_named(look, "term-reading", list);
    ui::term_cover(look, column![head, scroll, ui::seam(look), foot])
}

pub(super) fn outline<'a>(
    app: &App,
    pane: &Pane,
    cache: Option<&Cache>,
    query: &str,
    index: usize,
    look: &Look,
) -> Element<'a, Msg> {
    let blocks = cache.map_or(&[][..], |c| c.blocks.as_slice());
    let entries = term_blocks::outline(blocks, query);
    let field = ui::field(look, "Find a block…", query.to_string())
        .id(tools::outline_id())
        .on_input(|q| msg(TermMsg::Query(q)))
        .on_submit(msg(TermMsg::Enter));
    let mut list = Column::new();
    if entries.is_empty() {
        let none = if term_blocks::outline(blocks, "").is_empty() {
            "No blocks yet."
        } else {
            "No block matches."
        };
        list = list.push(ui::empty_line(look, none));
    }
    // A window of rows around the chosen one stands in for scrolling it into view.
    let first = index.saturating_sub(9);
    for (at_entry, entry) in entries.iter().enumerate().skip(first).take(12) {
        let block = &blocks[entry.block];
        let failed = entry.error || block.status == Status::Failed;
        let mark = match (entry.error, block.kind) {
            (true, _) => "✗",
            (_, BlockKind::Prompt) => "›",
            (_, BlockKind::Question) => "?",
            _ => match block.status {
                Status::Failed => "✗",
                Status::Running => "…",
                Status::Ok => "✓",
            },
        };
        let ink = if failed { Ink::Danger } else { Ink::Text3 };
        let mut content = row![
            container(text(look, Role::Secondary, ink, mark.into())).width(12),
            container(text(
                look,
                Role::Secondary,
                if entry.error { Ink::Danger } else { Ink::Text2 },
                entry.title.clone()
            ))
            .width(Length::Fill)
            .clip(true),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(iced::Alignment::Center);
        if let Some(detail) = &entry.detail {
            content = content.push(text(look, Role::Secondary, Ink::Text3, detail.clone()));
        }
        if entry.error {
            content = content.push(ui::content_button(
                look,
                ui::Kind::Ghost,
                container(text(look, Role::Label, Ink::Text, "Send".into()))
                    .padding(Padding::from([0.0, ui::tokens::SP2])),
                msg(TermMsg::SendFailure(entry.block)),
            ));
        }
        let face = container(content.width(Length::Fill))
            .height(Length::Fixed(OUTLINE_ROW - 2.0 * ui::tokens::SP1))
            .padding(Padding::from([0.0, ui::tokens::SP2]))
            .align_y(iced::Alignment::Center)
            .clip(true);
        list = list.push(ui::press_row(
            look,
            face,
            at_entry == index,
            msg(TermMsg::Jump(at_entry)),
        ));
    }
    let hint = text(
        look,
        Role::Secondary,
        Ink::Text3,
        crate::shortcuts::shown("↑↓ move   Enter jump   Ctrl+C copy output"),
    );
    let width = (f32::from(pane.snapshot.cols) * app.pane_cell(pane).0 - 16.0).min(520.0);
    let pop = ui::term_pop(
        look,
        column![
            field,
            list,
            ui::menu_separator(look),
            container(hint).padding(Padding::from([0.0, ui::tokens::SP2 + ui::tokens::SP1]))
        ]
        .spacing(ui::tokens::SP1)
        .padding(ui::tokens::SP1)
        .width(Length::Fixed(width)),
    );
    container(pop)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding::ZERO.top(12.0))
        .align_x(iced::alignment::Horizontal::Center)
        .into()
}

fn short_path(path: &str) -> String {
    let parts: Vec<&str> = path.split(['/', '\\']).collect();
    parts[parts.len().saturating_sub(2)..].join("/")
}

pub(super) fn summary<'a>(
    pane: &Pane,
    state: &Summary,
    shown: usize,
    look: &Look,
) -> Element<'a, Msg> {
    let plural = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count == 1 { one } else { many })
    };
    let mut heading = Column::new().spacing(2).width(Length::Fill).push(ui::t(
        look,
        Role::CardTitle,
        pane.name.clone(),
    ));
    let mut list = Column::new()
        .spacing(ui::tokens::SP3)
        .padding(Padding::from([12.0, 16.0]))
        .width(Length::Fill);
    match state {
        Summary::Loading => list = list.push(ui::loading(look, "Reading the session…")),
        Summary::Note(note) => list = list.push(ui::empty_line(look, *note)),
        Summary::Turns(turns) => {
            let files: std::collections::HashSet<&String> =
                turns.iter().flat_map(|t| &t.files).collect();
            let commands = turns.iter().map(|t| t.commands.len()).sum();
            heading = heading.push(text(
                look,
                Role::Secondary,
                Ink::Text2,
                [
                    plural(turns.len(), "turn", "turns"),
                    plural(files.len(), "file changed", "files changed"),
                    plural(commands, "command", "commands"),
                ]
                .join(" · "),
            ));
            let hidden = turns.len().saturating_sub(shown);
            if hidden > 0 {
                let label = format!(
                    "Show {} earlier ({hidden} not shown)",
                    hidden.min(tools::SUMMARY_PAGE)
                );
                list = list.push(
                    ui::btn(look, ui::Kind::Ghost, label)
                        .size(ui::Size::Sm)
                        .on_press(msg(TermMsg::SummaryEarlier)),
                );
            }
            for turn in &turns[hidden..] {
                let mut card = Column::new().spacing(ui::tokens::SP1);
                if !turn.prompt.is_empty() {
                    card = card.push(ui::t(look, Role::Label, turn.prompt.clone()));
                }
                if !turn.gist.is_empty() {
                    card = card.push(ui::tc(look, Role::Body, Ink::Text2, turn.gist.clone()));
                }
                let changed: Vec<String> = turn.files.iter().map(|f| short_path(f)).collect();
                for (label, items, ink) in [
                    ("Changed", &changed, Ink::Text),
                    ("Ran", &turn.commands, Ink::Text2),
                ] {
                    if items.is_empty() {
                        continue;
                    }
                    let mut values = Column::new().width(Length::Fill);
                    for item in items {
                        values = values.push(
                            container(text(look, Role::MonoSm, ink, item.clone()))
                                .width(Length::Fill)
                                .clip(true),
                        );
                    }
                    card = card.push(
                        row![
                            container(text(look, Role::Secondary, Ink::Text2, label.into()))
                                .width(56),
                            values
                        ]
                        .spacing(ui::tokens::SP2),
                    );
                }
                list = list.push(ui::term_card(look, card));
            }
        }
    }
    let head = row![
        heading,
        text(look, Role::Secondary, Ink::Text3, "Esc to close".into()),
        ui::icon_btn(
            look,
            icons::CLOSE,
            "Close session summary",
            ui::IconSize::Sm,
            false,
            Some(msg(TermMsg::ToggleSummary)),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .padding(Padding::from([8.0, 16.0]))
    .align_y(iced::Alignment::Center);
    ui::term_cover(look, column![head, ui::seam(look), ui::scroll(look, list)])
}
