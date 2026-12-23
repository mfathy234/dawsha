//! The chat's tool rows and the card under a reply: the files it changed with their diffs, the commit box and the checks.

use crate::app::turns::{finished, TurnMsg};
use crate::app::{App, Msg};
use crate::turn_cards::{DiffRow, FileChange, RowKind, TurnSummary, DIFF_FOLD};
use crate::turns_state::{Card, CardKey, Checks, Commit, Diff};
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_chat::ToolCall;
use dawsha_turns::checks::{status_text, CheckResult, CheckStatus};
use iced::alignment::Alignment;
use iced::widget::{column, container, row, Column};
use iced::{Element, Length};

/// The widest a card with a diff, a commit box or checks grows; command output stops at the same edge.
const CARD_WIDTH: f32 = 640.0;
/// A card of file names alone stops at 76% of the 720 px thread.
const PLAIN_CARD_WIDTH: f32 = 547.0;
const TARGET_CHARS: usize = 64;
const OUTPUT_LINES: usize = 24;
/// Keeps a path that starts with right-to-left letters in left-to-right order.
const LTR: &str = "\u{200E}";

fn turn(message: TurnMsg) -> Msg {
    Msg::Turn(message)
}

/// One tool call: what was done to what, and its output when opened.
pub(super) fn tool_row(app: &App, look: &Look, call: &ToolCall) -> Element<'static, Msg> {
    let icon = match call.verb.as_str() {
        "Ran" => icons::TERMINAL,
        "Searched" => icons::SEARCH,
        _ => icons::FILE,
    };
    let ink = match (call.failed, call.done) {
        (true, _) => Ink::Danger,
        (false, false) => Ink::Accent,
        _ => Ink::Text3,
    };
    let target = ui::fit_text(&call.target.replace('\n', " "), TARGET_CHARS);
    let target = format!("{LTR}{target}");
    let mut line = row![
        ui::icon_ink(look, icon, ui::tokens::ICON_MD, ink),
        ui::line(look, Role::Secondary, ink, call.verb.clone()),
        ui::line(look, Role::MonoSm, Ink::Text2, target),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if call.added > 0 || call.removed > 0 {
        line = line.push(counts(look, call.added, call.removed));
    }
    let message = turn(TurnMsg::Tool(call.id.clone()));
    let mut body = column![ui::content_button(look, Kind::Ghost, line, message)];
    if app.turns.open_tools.contains(&call.id) && !call.output.is_empty() {
        let well = output_well(look, &call.output, ui::InsetFill::Surface);
        body = body.push(container(well).max_width(CARD_WIDTH));
    }
    body.spacing(ui::tokens::SP1).into()
}

fn output_well(look: &Look, output: &str, fill: ui::InsetFill) -> Element<'static, Msg> {
    let shown: Vec<&str> = output.lines().take(OUTPUT_LINES).collect();
    let mut text = shown.join("\n");
    if output.lines().count() > OUTPUT_LINES {
        text.push_str("\n…");
    }
    ui::inset(look, fill, ui::tc(look, Role::MonoSm, Ink::Text2, text))
        .padding([ui::tokens::SP2, ui::tokens::SP3])
        .width(Length::Fill)
        .into()
}

fn counts(look: &Look, added: u64, removed: u64) -> Element<'static, Msg> {
    row![
        ui::line(look, Role::MonoSm, Ink::Done, format!("+{added}")),
        ui::line(look, Role::MonoSm, Ink::Danger, format!("−{removed}")),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

/// A quiet link under a card or a diff: 28 px high, its label 8 px in, as the released app's.
fn link(look: &Look, label: impl Into<String>, message: TurnMsg) -> Element<'static, Msg> {
    quiet(look, Ink::Text2, label.into(), message)
}

fn quiet(look: &Look, ink: Ink, label: String, message: TurnMsg) -> Element<'static, Msg> {
    let words = container(ui::line(look, Role::Secondary, ink, label))
        .padding([0.0, ui::tokens::SP2])
        .center_y(Length::Fixed(ui::tokens::H_MD));
    ui::content_button(look, Kind::Ghost, words, turn(message))
}

/// Everything in a card but its buttons starts here; a button's own padding puts its label on the same edge.
fn inset_text<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content).padding([0.0, ui::tokens::SP2]).into()
}

/// The card of one reply.
pub(super) fn card(
    app: &App,
    look: &Look,
    key: CardKey,
    summary: &TurnSummary,
    folder: &str,
) -> Element<'static, Msg> {
    let state = app.turns.cards.get(&key);
    let commit = state.map(|card| &card.commit);
    let committed = matches!(commit, Some(Commit::Done { .. }));
    let checks = state
        .and_then(|card| card.checks.as_ref())
        .filter(|checks| !checks.results.is_empty());
    let wide = checks.is_some()
        || state.is_some_and(|card| !card.open.is_empty())
        || matches!(commit, Some(Commit::Loading | Commit::Editing(_)));
    let mut body = column![inset_text(head(look, summary, state))].spacing(ui::tokens::SP1);
    if !committed {
        for file in &summary.files {
            body = body.push(inset_text(file_row(look, &key, file, state, folder)));
        }
    }
    match commit {
        Some(Commit::Loading) => {
            body = body.push(section(ui::empty_line(look, "Checking the files…")));
        }
        Some(Commit::Editing(form)) => {
            body = body.push(section(super::chat_commit::commit_box(look, &key, form)));
        }
        _ => {}
    }
    if let Some(checks) = checks {
        let mut rows = Column::new().spacing(2);
        for result in &checks.results {
            rows = rows.push(check_row(look, result));
        }
        body = body.push(section(rows));
    }
    body = body.push(actions(app, look, &key, state, folder));
    if committed {
        body = body.push(inset_text(ui::t(
            look,
            Role::Caption,
            "To take this back, use Revert in Files.",
        )));
    }
    let card = ui::reply_card(look, body).padding([ui::tokens::SP2, ui::tokens::SP1]);
    if wide {
        container(card.width(Length::Fill))
            .max_width(CARD_WIDTH)
            .into()
    } else {
        container(card).max_width(PLAIN_CARD_WIDTH).into()
    }
}

/// A part of a card set off from the files above it.
fn section<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content)
        .padding(iced::Padding {
            top: ui::tokens::SP1,
            right: ui::tokens::SP2,
            bottom: 0.0,
            left: ui::tokens::SP2,
        })
        .into()
}

fn head(look: &Look, summary: &TurnSummary, state: Option<&Card>) -> Element<'static, Msg> {
    let count = summary.files.len();
    let plural = if count == 1 { "" } else { "s" };
    let mut head = row![
        ui::t(
            look,
            Role::CardTitle,
            format!("Changed {count} file{plural}")
        ),
        counts(look, summary.added(), summary.removed()),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    if let Some(Commit::Done { hash, .. }) = state.map(|card| &card.commit) {
        head = head.push(ui::line(
            look,
            Role::Caption,
            Ink::Text2,
            format!("Committed {hash}"),
        ));
    }
    head.into()
}

/// The path as the card shows it: under the session's folder when it is inside.
fn shown_path(path: &str, folder: &str) -> (String, String) {
    let plain = path.replace('\\', "/");
    let base = format!("{}/", folder.replace('\\', "/").trim_end_matches('/'));
    let rest = plain
        .get(..base.len())
        .filter(|head| head.eq_ignore_ascii_case(&base))
        .and_then(|_| plain.get(base.len()..))
        .unwrap_or(&plain);
    match rest.rsplit_once('/') {
        Some((folder, name)) => (format!("{folder}/"), name.to_string()),
        None => (String::new(), rest.to_string()),
    }
}

fn file_row(
    look: &Look,
    key: &CardKey,
    file: &FileChange,
    state: Option<&Card>,
    folder: &str,
) -> Element<'static, Msg> {
    let open = state.is_some_and(|card| card.open.contains(&file.path));
    let chevron = if open {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_RIGHT
    };
    let (parent, name) = shown_path(&file.path, folder);
    let status = match file.status {
        'A' => Ink::Done,
        'D' => Ink::Danger,
        _ => Ink::Working,
    };
    let line = row![
        ui::icon_ink(look, chevron, ui::tokens::ICON_SM, Ink::Text3),
        ui::line(look, Role::MonoSm, status, file.status.to_string()),
        row![
            ui::line(look, Role::MonoSm, Ink::Text3, ui::fit_text(&parent, 40)),
            ui::line(
                look,
                Role::MonoSm,
                Ink::Text,
                format!("{LTR}{}", ui::fit_text(&name, 48))
            ),
        ],
        counts(look, file.added, file.removed),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center);
    let message = turn(TurnMsg::File(key.clone(), file.path.clone()));
    let mut body = column![ui::content_button(look, Kind::Ghost, line, message)];
    if open {
        let diff = state.and_then(|card| card.diffs.get(&file.path));
        body = body.push(diff_view(look, key, &file.path, diff, folder));
    }
    body.spacing(ui::tokens::SP1).into()
}

/// A line of words inside the diff's inset.
fn diff_note<'a>(look: &Look, content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    ui::inset(look, ui::InsetFill::Well, content)
        .padding([ui::tokens::SP2, ui::tokens::SP3])
        .width(Length::Fill)
        .into()
}

fn diff_view(
    look: &Look,
    key: &CardKey,
    path: &str,
    diff: Option<&Diff>,
    folder: &str,
) -> Element<'static, Msg> {
    let (rows, changed_since, all) = match diff {
        Some(Diff::Ready {
            rows,
            changed_since,
            open,
        }) => (rows, *changed_since, *open),
        Some(Diff::Failed(error)) => {
            let words = ui::tc(look, Role::Secondary, Ink::Text2, error.clone());
            return diff_note(look, words);
        }
        _ => return diff_note(look, ui::empty_line(look, "Reading the change…")),
    };
    let shown = if all {
        rows.len()
    } else {
        rows.len().min(DIFF_FOLD)
    };
    let digits = rows
        .iter()
        .flat_map(|row| [row.old, row.new])
        .flatten()
        .max()
        .map_or(2, |number| number.to_string().len().max(2));
    let mut lines = Column::new();
    for item in rows.iter().take(shown) {
        lines = lines.push(diff_line(look, item, digits));
    }
    let lines: Element<'static, Msg> = if rows.is_empty() {
        container(ui::empty_line(look, "No text changes to show."))
            .padding([ui::tokens::SP1, ui::tokens::SP3])
            .into()
    } else {
        lines.into()
    };
    let body = column![
        container(lines).padding([ui::tokens::SP1, 0.0]),
        diff_foot(look, key, path, (rows, shown, changed_since), folder),
    ];
    ui::inset(look, ui::InsetFill::Well, body)
        .width(Length::Fill)
        .into()
}

fn diff_foot(
    look: &Look,
    key: &CardKey,
    path: &str,
    (rows, shown, changed_since): (&[DiffRow], usize, bool),
    folder: &str,
) -> Element<'static, Msg> {
    let count = |rows: &[DiffRow]| {
        rows.iter()
            .filter(|row| matches!(row.kind, RowKind::Add | RowKind::Del))
            .count()
    };
    let changes = count(rows);
    let visible = count(rows.get(..shown).unwrap_or(rows));
    let mut words = format!(
        "{visible} of {changes} change{}",
        if changes == 1 { "" } else { "s" }
    );
    if changed_since {
        words.push_str(" · changed since this reply");
    }
    let folded = shown < rows.len();
    let mut foot = row![container(ui::t(look, Role::Caption, words)).width(Length::Fill)]
        .spacing(ui::tokens::SP1)
        .align_y(Alignment::Center);
    if folded {
        foot = foot
            .push(link(
                look,
                "Show all",
                TurnMsg::DiffAll(key.clone(), path.to_string()),
            ))
            .push(link(look, "Open in Review", TurnMsg::Review(folder.into())));
    }
    foot = foot.push(link(
        look,
        "Open in Files",
        TurnMsg::OpenFile(folder.into(), path.into()),
    ));
    container(foot)
        .padding(iced::Padding {
            top: 2.0,
            right: ui::tokens::SP2,
            bottom: 2.0,
            left: ui::tokens::SP3,
        })
        .into()
}

fn diff_line(look: &Look, item: &DiffRow, digits: usize) -> Element<'static, Msg> {
    let words = |ink, text: String| ui::line(look, Role::MonoSm, ink, text);
    if item.kind == RowKind::Hunk {
        return ui::tint_row(None, words(Ink::Text3, item.text.clone()));
    }
    let number = |value: Option<u64>| {
        let value = value.map_or_else(String::new, |n| n.to_string());
        format!("{value:>digits$}")
    };
    let (mark, sign, text, color) = match item.kind {
        RowKind::Add => ("+", Ink::Done, Ink::Text, Some(look.p.done)),
        RowKind::Del => ("−", Ink::Danger, Ink::Text, Some(look.p.err)),
        _ => (" ", Ink::Text3, Ink::Text2, None),
    };
    let line = row![
        words(Ink::Text3, number(item.old)),
        words(Ink::Text3, number(item.new)),
        words(sign, mark.to_string()),
        words(text, item.text.clone()),
    ]
    .spacing(ui::tokens::SP2);
    ui::tint_row(color, line)
}

pub(super) fn check_row(look: &Look, result: &CheckResult) -> Element<'static, Msg> {
    let (color, ink) = match result.status {
        CheckStatus::Queued => (look.p.text3, Ink::Text3),
        CheckStatus::Running => (look.p.accent, Ink::Text3),
        CheckStatus::Passed => (look.p.done, Ink::Text3),
        CheckStatus::Failed => (look.p.err, Ink::Danger),
    };
    let mut body = column![row![
        ui::swatch(color, 8.0, 8.0, 4.0),
        iced::widget::container(ui::fit_line(
            look,
            Role::MonoSm,
            Ink::Text,
            ui::fit_text(&result.display, TARGET_CHARS)
        ))
        .width(Length::Fill),
        ui::line(look, Role::Caption, ink, status_text(result)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)]
    .spacing(ui::tokens::SP1);
    if result.status == CheckStatus::Failed && !result.excerpt.is_empty() {
        body = body.push(output_well(look, &result.excerpt, ui::InsetFill::Well));
    }
    body.into()
}

fn actions(
    app: &App,
    look: &Look,
    key: &CardKey,
    state: Option<&Card>,
    folder: &str,
) -> Element<'static, Msg> {
    let mut bar = row![].spacing(ui::tokens::SP3).align_y(Alignment::Center);
    if let Some(checks) = state.and_then(|card| card.checks.as_ref()) {
        bar = check_actions(app, look, key, checks, bar);
    }
    let commit = state.map(|card| &card.commit);
    if let Some(Commit::Done { .. }) = commit {
        bar = bar.push(link(look, "Push", TurnMsg::PushAsk(key.clone())));
        let pull = TurnMsg::PullRequest(folder.into());
        bar = bar.push(link(look, "Open pull request", pull));
    }
    if app.turns.rewind.refs.contains_key(&key.1) {
        bar = bar.push(link(
            look,
            "Undo this reply",
            TurnMsg::Rewind(crate::app::turns::RewindMsg::Undo(key.clone())),
        ));
    }
    bar = bar.push(link(look, "Review changes", TurnMsg::Review(folder.into())));
    if matches!(commit, None | Some(Commit::Closed)) {
        bar = bar.push(link(look, "Commit", TurnMsg::CommitOpen(key.clone())));
    }
    bar.wrap().into()
}

fn check_actions<'a>(
    app: &App,
    look: &Look,
    key: &CardKey,
    checks: &Checks,
    mut bar: iced::widget::Row<'a, Msg>,
) -> iced::widget::Row<'a, Msg> {
    if !finished(checks) {
        return bar.push(link(look, "Stop checks", TurnMsg::ChecksStop(key.0)));
    }
    let failed = checks
        .results
        .iter()
        .any(|result| result.status == CheckStatus::Failed);
    if failed && !checks.sent {
        let agent = app
            .panes
            .iter()
            .find(|pane| pane.snapshot.session == key.0)
            .map_or("the agent", |pane| pane.kind.label());
        bar = bar.push(quiet(
            look,
            Ink::Text,
            format!("Send failures to {agent}"),
            TurnMsg::SendFailures(key.clone()),
        ));
    }
    bar.push(link(
        look,
        "Show full output",
        TurnMsg::ShowOutput(Some(key.clone())),
    ))
}
