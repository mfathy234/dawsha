//! A tool call in the thread: its row, the checklist or answers it carries, and what it shows when opened.

use super::{edit, message, Draw};
use crate::app::turns::TurnMsg;
use crate::app::Msg;
use crate::chat::ShownRow as ThreadRow;
use crate::chat_compose::WorkStatus;
use crate::ui::chat_rows::{self, ToolLine};
use crate::ui::chat_text::REPLY;
use crate::ui::{self, icons, Ink, Role};
use dawsha_chat::{TodoState, ToolCall, ToolCard};
use iced::widget::{column, container, Column};
use iced::Element;

/// The most an opened call's output is tall before it scrolls.
const OUTPUT_HEIGHT: f32 = 320.0;

fn present(verb: &str) -> &str {
    match verb {
        "Ran" => "Running",
        "Edited" => "Editing",
        "Created" => "Creating",
        "Read" => "Reading",
        "Searched" => "Searching",
        "Deleted" => "Deleting",
        "Used" => "Using",
        other => other,
    }
}

fn icon(verb: &str) -> icons::Icon {
    match verb {
        "Ran" => icons::TOOL_SHELL,
        "Edited" | "Deleted" => icons::TOOL_EDIT,
        "Created" => icons::TOOL_CREATE,
        "Read" => icons::TOOL_READ,
        "Searched" => icons::TOOL_SEARCH,
        "Task" | "Agent" => icons::TOOL_AGENT,
        "WebFetch" | "WebSearch" => icons::TOOL_WEB,
        "TodoWrite" => icons::TOOL_TODO,
        "Used" => icons::TOOL_MCP,
        "AskUserQuestion" => icons::TOOL_QUESTION,
        other if other.starts_with("mcp__") => icons::TOOL_MCP,
        _ => icons::TOOL_OTHER,
    }
}

/// `path` from `folder` on, or as it is when it lies elsewhere.
fn in_folder(path: &str, folder: &str) -> String {
    let same = |a: char, b: char| {
        let slash = |c: char| c == '/' || c == '\\';
        a.eq_ignore_ascii_case(&b) || (slash(a) && slash(b))
    };
    let mut rest = path.chars();
    for wanted in folder.trim_end_matches(['/', '\\']).chars() {
        if !rest.next().is_some_and(|found| same(found, wanted)) {
            return path.to_string();
        }
    }
    match rest.next() {
        Some('/' | '\\') => rest.as_str().replace('\\', "/"),
        _ => path.to_string(),
    }
}

/// The verb and target a row reads for the tools whose log name is not words, and whether the target is mono.
fn named(call: &ToolCall, verb: &str, folder: Option<&str>) -> (String, String, bool) {
    let target = call.target.replace('\n', " ");
    // A file of the session's own folder reads from there; the whole path would cut off its name.
    let target = match folder {
        Some(folder) if call.path.is_some() => in_folder(&target, folder),
        _ => target,
    };
    if let Some((server, tool)) = call
        .verb
        .strip_prefix("mcp__")
        .and_then(|name| name.split_once("__"))
    {
        return (server.to_string(), tool.to_string(), true);
    }
    match (call.verb.as_str(), &call.card) {
        ("TodoWrite", Some(ToolCard::Todos(todos))) => {
            let done = todos.iter().filter(|todo| todo.1 == TodoState::Done);
            let summary = format!("{} of {} done", done.count(), todos.len());
            ("Todos".into(), summary, false)
        }
        ("ExitPlanMode", _) => ("Plan".into(), "for your approval".into(), false),
        ("AskUserQuestion", Some(ToolCard::Answers(answers))) => {
            let question = answers.first().map_or(target, |answer| answer.0.clone());
            ("Asked".into(), question, false)
        }
        ("AskUserQuestion", _) => ("Asked".into(), target, false),
        ("Task" | "Agent", _) => ("Agent".into(), target, false),
        ("WebFetch", _) => ("Fetched".into(), target, true),
        ("WebSearch", _) => ("Searched".into(), target, false),
        _ => (verb.to_string(), target, true),
    }
}

pub(super) fn row(
    draw: &Draw<'_>,
    place: usize,
    row: &ThreadRow,
    call: &ToolCall,
) -> Element<'static, Msg> {
    let look = &draw.look;
    let toggle = Msg::Turn(TurnMsg::Tool(call.id.clone()));
    let line = chat_rows::tool_line(look, line_of(draw, place, call), toggle);
    let mut body = column![line].spacing(ui::tokens::SP1);
    if let Some(card) = card_of(draw, call) {
        body = body.push(chat_rows::inset(card));
    }
    if let Some(found) = message::pictures(draw, row) {
        let found = container(found).padding(iced::Padding::ZERO.left(ui::tokens::SP6));
        body = body.push(chat_rows::inset(found));
    }
    let open = draw.app.turns.open_tools.contains(&call.id);
    let Some(since) = draw.app.chat.view.folded(&call.id, open) else {
        return body.into();
    };
    let detail = container(chat_rows::inset(detail(draw, row, call)))
        .padding(iced::Padding::ZERO.top(ui::tokens::SP1));
    column![body, ui::fold::fold(detail, None, since, open)].into()
}

/// What the call's one row reads.
fn line_of(draw: &Draw<'_>, place: usize, call: &ToolCall) -> ToolLine {
    let working = draw
        .app
        .chat
        .active_session()
        .is_some_and(|session| crate::app::chat_view::working(draw.app, session));
    let running = !call.done && working;
    let ink = match (call.failed, running) {
        (true, _) => Ink::Danger,
        (false, true) => Ink::Accent,
        _ => Ink::Text3,
    };
    let verb = if running {
        present(&call.verb)
    } else {
        &call.verb
    };
    let (verb, mut target, mut mono) = named(call, verb, draw.folder.as_deref());
    if let Some(label) = &call.label {
        target = label.replace('\n', " ");
        mono = !call.described;
    }
    let find = draw.app.chat.view.find.as_ref();
    ToolLine {
        icon: icon(&call.verb),
        ink,
        verb,
        target,
        mono,
        added: call.added,
        removed: call.removed,
        note: call.note.clone().map(|note| {
            let ink = if call.failed { Ink::Danger } else { Ink::Text3 };
            (note, ink)
        }),
        badge: badge(draw, &call.id),
        found: find
            .and_then(|find| find.found.get(find.current))
            .is_some_and(|(found, _)| *found == place),
    }
}

/// Whether the background work this call started still runs.
fn badge(draw: &Draw<'_>, id: &str) -> Option<(&'static str, ui::Tone)> {
    let work = &draw.app.chat.compose.background;
    let found = work.iter().find(|work| work.launch == id)?;
    let tone = match found.status {
        WorkStatus::Running => ui::Tone::Accent,
        WorkStatus::Done => ui::Tone::Done,
        WorkStatus::Failed => ui::Tone::Error,
        WorkStatus::Stopped => ui::Tone::Muted,
    };
    Some((found.status.words(), tone))
}

/// The checklist or the chosen answers a call shows without being opened.
fn card_of(draw: &Draw<'_>, call: &ToolCall) -> Option<Element<'static, Msg>> {
    match &call.card {
        Some(ToolCard::Todos(todos)) => {
            let items: Vec<(u8, String)> = todos
                .iter()
                .map(|(text, state)| {
                    let mark = match state {
                        TodoState::Pending => 0,
                        TodoState::Active => 1,
                        TodoState::Done => 2,
                    };
                    (mark, ui::isolate(text))
                })
                .collect();
            Some(chat_rows::checklist(&draw.look, &items))
        }
        Some(ToolCard::Answers(answers)) => Some(answered(draw, answers)),
        _ => None,
    }
}

fn answered(draw: &Draw<'_>, answers: &[(String, String)]) -> Element<'static, Msg> {
    let look = &draw.look;
    let mut list = Column::new().spacing(ui::tokens::SP1);
    for (question, answer) in answers {
        list = list
            .push(ui::tc(look, Role::Body, Ink::Text3, question.clone()))
            .push(ui::t(look, Role::Label, answer.clone()));
    }
    chat_rows::thread_block(look, list)
}

/// An edit's change, a plan as formatted text; anything else as the command and what it printed.
fn detail(draw: &Draw<'_>, row: &ThreadRow, call: &ToolCall) -> Element<'static, Msg> {
    let look = &draw.look;
    if let Some(diff) = &call.diff {
        return edit::change(draw, call, diff);
    }
    if let Some(ToolCard::Plan(plan)) = &call.card {
        let doc = draw.app.chat.view.doc(plan);
        let place = draw.skipped;
        let body = message::formatted(draw, place, (REPLY, true), row.text, &doc);
        return chat_rows::thread_block(look, body);
    }
    let text = crate::chat_thread::printed(call);
    let words = ui::select_text::code(look, text, draw.selecting.take());
    chat_rows::thread_block(look, ui::scroll_fit(look, words, OUTPUT_HEIGHT))
}
