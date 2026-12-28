//! The Clean up tab: the disk, what is ticked, the three lists and the last question.

use super::Room;
use crate::app::tools::cleanup::{disk_of, ready, CleanupMsg, CleanupPage, Report};
use crate::app::tools::ToolsMsg;
use crate::app::{App, Msg};
use crate::cleanup_rows::{counted, size, whole_size, Row};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_workspace::leftovers::{LeftKind, Note};
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Color, Element, Length, Padding};

/// Below this width the two top cards stand under each other.
const STACK_BELOW: f32 = 700.0;
const SIZE_WIDTH: f32 = 72.0;
/// The width of a tick box, which the lock of a locked row takes too.
const TICK_WIDTH: f32 = 20.0;
const METER: f32 = 10.0;
const DIALOG_WIDTH: f32 = 560.0;
const NAMES_HEIGHT: f32 = 240.0;
/// What the meter is divided into.
const PARTS: u64 = 1000;

fn act(message: CleanupMsg) -> Msg {
    Msg::Tools(ToolsMsg::Cleanup(message))
}

fn looked_text(page: &CleanupPage) -> String {
    if page.looking {
        return "Looking…".into();
    }
    if page.measuring {
        return "Measuring…".into();
    }
    match page.looked.map(|at| at.elapsed().as_secs() / 60) {
        None => String::new(),
        Some(0) => "Looked just now".into(),
        Some(minutes) if minutes < 60 => format!("Looked {minutes} min ago"),
        Some(minutes) => format!("Looked {} h ago", minutes / 60),
    }
}

pub(super) fn actions(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let page = &app.tools.cleanup;
    let mut actions: Vec<Element<'static, Msg>> =
        vec![ui::line(look, Role::Secondary, Ink::Text3, looked_text(page)).into()];
    if page.scope.is_some() {
        actions.push(
            ui::btn(look, Kind::Ghost, "All projects")
                .on_press(act(CleanupMsg::AllProjects))
                .into(),
        );
    }
    let button = if page.measuring {
        ui::btn(look, Kind::Default, "Stop").on_press(act(CleanupMsg::Stop))
    } else {
        let free = !page.looking && !page.deleting();
        ui::btn(look, Kind::Default, "Look again")
            .on_press_maybe(free.then(|| act(CleanupMsg::Look)))
    };
    actions.push(button.into());
    actions
}

fn filled<'a>(color: Color, parts: u64) -> Element<'a, Msg> {
    let width = u16::try_from(parts).unwrap_or(0);
    ui::fills::on_fill(Space::new(), Some(color), 0.0)
        .width(Length::FillPortion(width.max(1)))
        .height(Length::Fixed(METER))
        .into()
}

/// The used part of the disk, then the part that was left behind.
fn meter<'a>(look: &Look, whole: u64, free: u64, left: u64) -> Element<'a, Msg> {
    let part = |bytes: u64| bytes.saturating_mul(PARTS) / whole.max(1);
    let used = part(whole.saturating_sub(free));
    let left = part(left).min(used);
    let mut bar = row![].spacing(2);
    for (color, parts) in [
        (look.p.text3, used - left),
        (look.p.needs, left),
        (look.fill_neutral, PARTS.saturating_sub(used)),
    ] {
        if parts > 0 {
            bar = bar.push(filled(color, parts));
        }
    }
    bar.into()
}

/// The disk that holds the most of what was left behind, and how much that is.
fn disk_card<'a>(page: &CleanupPage, look: &Look, rows: &[Row]) -> Element<'a, Msg> {
    let on = |name: &str| -> u64 {
        rows.iter()
            .flat_map(|row| &row.items)
            .filter(|item| disk_of(&item.path) == name)
            .filter_map(|item| page.sizes.get(&item.path))
            .map(|measured| measured.bytes)
            .sum()
    };
    let Some(disk) = page.disks.iter().max_by_key(|disk| on(&disk.name)) else {
        let words = if page.looking {
            "Looking at your projects…"
        } else {
            "No disk to show yet."
        };
        return ui::card(look, ui::line(look, Role::Secondary, Ink::Text3, words))
            .width(Length::Fill)
            .into();
    };
    let left = on(&disk.name);
    let after = page.report.is_some();
    let title = format!(
        "{} is free {}",
        whole_size(disk.free),
        if after { "now" } else { "on this disk" }
    );
    let sentence = match &page.report {
        Some(report) => after_sentence(report, rows),
        None => format!(
            "The coloured part is what Dawsha and your agents left behind: {}.",
            whole_size(left)
        ),
    };
    let head = row![
        ui::line(look, Role::CardTitle, Ink::Text, title),
        Space::new().width(Length::Fill),
        ui::line(look, Role::Secondary, Ink::Text3, whole_size(disk.whole)),
    ];
    let body = column![
        head,
        meter(look, disk.whole, disk.free, if after { 0 } else { left }),
        ui::tc(look, Role::Secondary, Ink::Text3, sentence),
    ]
    .spacing(ui::tokens::SP3);
    ui::card(look, body).width(Length::Fill).into()
}

fn after_sentence(report: &Report, rows: &[Row]) -> String {
    let count = report.deleted.len();
    let items = if count == 1 { "item" } else { "items" };
    let mut words = format!("Deleted {count} {items}.");
    let locked = rows
        .iter()
        .filter(|row| row.locked && row.kind == LeftKind::Worktree)
        .count();
    match locked {
        0 => {}
        1 => words.push_str(" One locked worktree is still here."),
        more => words.push_str(&format!(
            " {} locked worktrees are still here.",
            counted(more)
        )),
    }
    words
}

fn total_card<'a>(page: &CleanupPage, look: &Look, rows: &[Row]) -> Element<'a, Msg> {
    let ticked: Vec<&Row> = rows.iter().filter(|row| row.ticked(&page.ticked)).collect();
    let mut body = column![].spacing(ui::tokens::SP3);
    if let Some(report) = &page.report {
        body = body
            .push(ui::line(look, Role::Secondary, Ink::Text3, "Freed"))
            .push(ui::line(look, Role::Display, Ink::Text, size(report.freed)));
        if report.branches {
            body = body.push(ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                "Branches are listed in the log for 30 days, so you can bring one back.",
            ));
        }
    } else {
        let count = ticked.len();
        let total: u64 = ticked.iter().filter_map(|row| row.bytes).sum();
        let label = if page.deleting() {
            "Deleting…".into()
        } else {
            format!("Delete {count} item{}", if count == 1 { "" } else { "s" })
        };
        let free = !page.deleting() && !page.looking && ready(rows, &page.ticked).is_some();
        body = body
            .push(ui::line(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("{count} ticked"),
            ))
            .push(ui::line(look, Role::Display, Ink::Text, size(total)))
            .push(
                ui::btn(look, Kind::Primary, label)
                    .on_press_maybe(free.then(|| act(CleanupMsg::Ask))),
            );
    }
    ui::card(look, body).width(Length::Fill).into()
}

fn row_view<'a>(page: &CleanupPage, look: &Look, item: &Row, narrow: bool) -> Element<'a, Msg> {
    let ticked = item.ticked(&page.ticked);
    let mark: Element<'a, Msg> = if item.locked {
        container(ui::icon_ink(look, ui::icons::LOCK, 14.0, Ink::Text3))
            .center_x(Length::Fixed(TICK_WIDTH))
            .into()
    } else {
        ui::factory::tick(look, ticked)
    };
    let mut names = row![
        ui::line(look, Role::CardTitle, Ink::Text, item.name.clone()),
        ui::line(look, Role::Body, Ink::Text3, item.project.clone()),
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    if let Some(by) = &item.suggested {
        names = names.push(ui::chip(
            look,
            ui::Tone::Muted,
            format!("Suggested by {by}"),
        ));
    }
    let ink = if item.locked { Ink::Needs } else { Ink::Text3 };
    let note = ui::line(look, Role::Secondary, ink, item.note.clone());
    let size = container(ui::line(look, Role::Secondary, Ink::Text, item.size_text()))
        .width(Length::Fixed(SIZE_WIDTH))
        .align_right(Length::Fixed(SIZE_WIDTH));
    // On a narrow page the reason goes under the name, so neither is cut off.
    let line = if narrow {
        let words = column![names.wrap(), note].spacing(2);
        row![mark, words.width(Length::Fill), size]
    } else {
        let names = container(names).width(Length::Fill).clip(true);
        row![mark, names, note, size]
    }
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center);
    if item.locked || page.deleting() {
        return container(line)
            .width(Length::Fill)
            .padding(Padding::from([9.0, ui::tokens::SP3]))
            .into();
    }
    let tick = act(CleanupMsg::Tick(item.ids(), !ticked));
    ui::factory::pick_row(look, ticked && page.report.is_none(), line, tick)
}

fn heading<'a>(look: &Look, words: &'static str) -> Element<'a, Msg> {
    container(ui::line(look, Role::Secondary, Ink::Text3, words))
        .padding(Padding {
            bottom: ui::tokens::SP1,
            ..Padding::from([0.0, ui::tokens::SP3])
        })
        .into()
}

fn section<'a>(
    page: &CleanupPage,
    look: &Look,
    words: &'static str,
    rows: &[Row],
    kind: LeftKind,
    narrow: bool,
) -> Option<Element<'a, Msg>> {
    let mine: Vec<&Row> = rows.iter().filter(|row| row.kind == kind).collect();
    if mine.is_empty() {
        return None;
    }
    let lines = mine
        .into_iter()
        .map(|row| row_view(page, look, row, narrow));
    let tick = (!page.deleting())
        .then(|| tick_all(page, look, rows, kind))
        .flatten();
    // The heading's room below it would lift its words above the button's.
    let head: Element<'a, Msg> = match tick {
        Some(tick) => {
            let words = ui::line(look, Role::Secondary, Ink::Text3, words);
            row![
                container(words).padding(Padding::from([0.0, ui::tokens::SP3])),
                tick
            ]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center)
            .into()
        }
        None => heading(look, words),
    };
    Some(column![head, Column::with_children(lines)].into())
}

/// "Tick all", or "Untick all" once every row that can go is ticked. Locked rows are left alone, and so is a folder
/// that will not be measured.
fn tick_all<'a>(
    page: &CleanupPage,
    look: &Look,
    rows: &[Row],
    kind: LeftKind,
) -> Option<Element<'a, Msg>> {
    let free: Vec<&Row> = rows
        .iter()
        .filter(|row| row.kind == kind && !row.locked)
        .filter(|row| page.measuring || row.bytes.is_some())
        .collect();
    if free.is_empty() {
        return None;
    }
    let all = free.iter().all(|row| row.ticked(&page.ticked));
    let words = if all { "Untick all" } else { "Tick all" };
    let ids = free.iter().flat_map(|row| row.ids()).collect();
    let button = ui::btn(look, Kind::Ghost, words)
        .size(ui::Size::Sm)
        .on_press(act(CleanupMsg::Tick(ids, !all)));
    Some(button.into())
}

/// Lines under a heading: what went, and what stayed with its reason.
fn told<'a>(look: &Look, words: &'static str, lines: Vec<String>) -> Option<Element<'a, Msg>> {
    if lines.is_empty() {
        return None;
    }
    let lines = lines.into_iter().map(|line| {
        container(ui::tc(look, Role::Secondary, Ink::Text2, line))
            .padding(Padding::from([2.0, ui::tokens::SP3]))
            .into()
    });
    Some(column![heading(look, words), Column::with_children(lines)].into())
}

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let page = &app.tools.cleanup;
    let rows = page.rows();
    let (disk, total) = (disk_card(page, look, &rows), total_card(page, look, &rows));
    let top: Element<'a, Msg> = if room.pane < STACK_BELOW {
        column![disk, total].spacing(ui::tokens::SP4).into()
    } else {
        row![
            container(disk).width(Length::FillPortion(2)),
            container(total).width(Length::FillPortion(1)),
        ]
        .spacing(ui::tokens::SP4)
        .into()
    };
    let mut content = column![top].spacing(ui::tokens::SP4);
    for problem in &page.listing.problems {
        content = content.push(ui::tc(look, Role::Secondary, Ink::Needs, problem.clone()));
    }
    if let Some(report) = &page.report {
        let skipped = report
            .skipped
            .iter()
            .map(|(name, why)| format!("{name}: {why}"))
            .collect();
        content = content.extend(told(look, "Skipped", skipped));
        content = content.extend(told(look, "Deleted", report.deleted.clone()));
    }
    for (words, kind) in [
        ("Worktrees", LeftKind::Worktree),
        ("Build folders", LeftKind::Build),
        ("Finished branches", LeftKind::Branch),
    ] {
        content = content.extend(section(
            page,
            look,
            words,
            &rows,
            kind,
            room.pane < STACK_BELOW,
        ));
    }
    if rows.is_empty() && !page.looking {
        content = content.push(ui::empty_line(look, "Nothing was left behind."));
    }
    content.into()
}

/// What the last question lists: each row, then its folders or branches when it stands for more than its name says.
fn named(rows: &[Row]) -> String {
    let mut lines = Vec::new();
    for item in rows {
        lines.push(item.line());
        lines.extend(
            item.members()
                .into_iter()
                .map(|member| format!("  {member}")),
        );
    }
    lines.join("\n")
}

/// What the last question promises. A folder that is already gone loses only git's record of it.
fn promise(rows: &[Row]) -> String {
    let items = || rows.iter().flat_map(|row| &row.items);
    let gone = items().any(|item| item.note == Note::Gone);
    if gone && items().all(|item| item.note == Note::Gone) {
        return "Their folders are already gone, so only Git's record of each one is removed. Branches and commits stay."
            .into();
    }
    let mut words = String::from(if items().any(|item| item.note == Note::Pushed) {
        "Everything in them is merged, pushed or can be built again. The ones holding unsaved work are not in this list."
    } else {
        "Everything in them is merged or can be built again. The ones holding unsaved work are not in this list."
    });
    if items().any(|item| item.kind == LeftKind::Worktree && item.note != Note::Gone) {
        words.push_str(" Build output git ignores in a worktree goes with it.");
    }
    if gone {
        words.push_str(" For a folder that is already gone, only Git's record of it is removed.");
    }
    words
}

fn question<'a>(look: &Look, rows: &[Row]) -> Element<'a, Msg> {
    let total: u64 = rows.iter().filter_map(|row| row.bytes).sum();
    let (title, button) = match rows {
        [only] => (
            format!("Delete {} for good?", only.name),
            format!("Delete {}", only.name),
        ),
        many => (
            format!("Delete these {} for good?", many.len()),
            format!("Delete these {}, {}", many.len(), size(total)),
        ),
    };
    let names = ui::scroll_fit(
        look,
        ui::mono_block(look, Ink::Text, named(rows)),
        NAMES_HEIGHT,
    );
    let body = column![
        ui::card::tile(look, ui::card::Tile::Well, names).width(Length::Fill),
        ui::tc(look, Role::Body, Ink::Text3, promise(rows)),
    ]
    .spacing(ui::tokens::SP3);
    ui::dialog::dialog_frame_sized(
        look,
        title,
        body.into(),
        vec![
            ui::btn(look, Kind::Default, "Keep them")
                .on_press(act(CleanupMsg::Cancel))
                .into(),
            ui::btn(look, Kind::Danger, button)
                .on_press(act(CleanupMsg::Confirm))
                .into(),
        ],
        DIALOG_WIDTH,
    )
}

pub(super) fn dialogs<'a>(app: &'a App, look: &Look, base: Element<'a, Msg>) -> Element<'a, Msg> {
    let asked = app
        .tools
        .cleanup
        .ask
        .as_ref()
        .filter(|_| app.tools.page == crate::app::tools::ToolPage::Cleanup);
    match asked {
        Some(rows) => ui::modal(look, base, question(look, rows), act(CleanupMsg::Cancel)),
        None => base,
    }
}
