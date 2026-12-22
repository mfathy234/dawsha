//! The regex tester: pattern and flags, test text with its matches, replacement and groups.

use super::tools_parts::{error_line, heading, msg, note, pair, two_fit};
use super::Room;
use crate::app::{tools::ToolPage, tools::ToolResult, tools::ToolsMsg, App, Msg};
use crate::ui::{self, Ground, Ink, Kind, Look, Role};
use dawsha_devtools::{RegexEvaluation, RegexMatch};
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};

const FLAGS: [(&str, &str, char); 5] = [
    ("g", "global", 'g'),
    ("i", "ignore case", 'i'),
    ("m", "multiline", 'm'),
    ("s", "dot matches newline", 's'),
    ("u", "unicode", 'u'),
];
const PREVIEW_HEIGHT: f32 = 106.0;
const LIST_HEIGHT: f32 = 320.0;
/// Match rows and marks drawn.
const MAX_SHOWN: usize = 500;

pub(super) fn actions<'a>(look: &Look) -> Vec<Element<'a, Msg>> {
    vec![
        ui::btn(look, Kind::Default, "Copy pattern")
            .on_press(msg(ToolsMsg::RegexCopyPattern))
            .into(),
        ui::btn(look, Kind::Ghost, "Clear")
            .on_press(msg(ToolsMsg::RegexClear))
            .into(),
    ]
}

/// The pattern box and its five flags.
fn bar<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let pattern = app.tools.for_page(ToolPage::Regex).left.text();
    let pattern = pattern.trim_end_matches('\n').to_owned();
    let mut line = row![ui::field(look, "Pattern, without slashes", pattern)
        .mono()
        .height(34.0)
        .on_input(|value| msg(ToolsMsg::RegexPattern(value)))]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let mut flags = row![].spacing(ui::tokens::SP1);
    for (letter, hint, flag) in FLAGS {
        flags = flags.push(ui::flag(
            look,
            letter,
            hint,
            app.tools.regex_flags.contains(flag),
            msg(ToolsMsg::RegexFlag(flag)),
        ));
    }
    line = line.push(flags);
    line.into()
}

fn presets<'a>(look: &Look) -> Element<'a, Msg> {
    let mut line = row![].spacing(ui::tokens::SP1);
    for preset in dawsha_devtools::regex_presets() {
        line = line.push(
            ui::btn(look, Kind::Ghost, preset.label)
                .on_press(msg(ToolsMsg::RegexPreset(preset.id.into()))),
        );
    }
    line.wrap().into()
}

pub(super) fn body<'a>(app: &'a App, look: &Look, room: Room) -> Element<'a, Msg> {
    let state = app.tools.for_page(ToolPage::Regex);
    let columns = two_fit(room.width);
    let has_pattern = !state.left.is_empty();
    let (evaluation, error) = match &state.result {
        ToolResult::Regex(Ok(done)) if has_pattern => (Some(done), None),
        ToolResult::Regex(Err(why)) if has_pattern && !why.is_empty() => (None, Some(why)),
        _ => (None, None),
    };
    let mut page = column![bar(app, look), presets(look)].spacing(ui::tokens::SP3);
    if let Some(error) = error {
        page = page.push(error_line(look, error.clone()));
    }
    let status = match evaluation {
        _ if !has_pattern => Some("Enter a pattern to test.".into()),
        Some(done) => Some(status(done)),
        None => None,
    };
    if let Some(status) = status {
        page = page.push(note(look, status));
    }
    let lines = state.right.line_count() as f32;
    let tall = (lines * 18.0 + 18.0).clamp(PREVIEW_HEIGHT, 240.0);
    let test = column![
        heading(look, "Test text", Vec::new()),
        ui::area(
            look,
            &state.right,
            "Text to test against",
            |action| msg(ToolsMsg::Right(action)),
            tall,
            Ground::Well,
        )
    ]
    .spacing(ui::tokens::SP2);
    let text = state.right.text();
    let marks = if evaluation.is_some() {
        app.tools
            .regex_ranges
            .get(..app.tools.regex_ranges.len().min(MAX_SHOWN))
            .unwrap_or_default()
    } else {
        &[]
    };
    let preview = container(ui::scroll(look, ui::marked(look, &text, marks)))
        .height(Length::Fixed(tall - 2.0 * ui::tokens::SP3));
    let matches = column![
        heading(look, "Matches", Vec::new()),
        ui::surface_card(look, preview, ui::tokens::R_CARD)
    ]
    .spacing(ui::tokens::SP2);
    page = page.push(pair(columns, test.into(), matches.into()));
    page.push(lower(app, look, evaluation, columns)).into()
}

fn status(done: &RegexEvaluation) -> String {
    let count = done.matches.len();
    let word = if count == 1 { "match" } else { "matches" };
    if done.truncated {
        format!("{count}+ {word}. Only the first 500 are shown.")
    } else {
        format!("{count} {word}")
    }
}

/// Replacement with its preview, beside the match details.
fn lower<'a>(
    app: &'a App,
    look: &Look,
    evaluation: Option<&RegexEvaluation>,
    columns: bool,
) -> Element<'a, Msg> {
    let mut replacement = column![
        heading(look, "Replacement", Vec::new()),
        ui::field(
            look,
            "Replacement, for example $1-$<name>",
            app.tools.regex_replacement.clone()
        )
        .mono()
        .height(34.0)
        .on_input(|value| msg(ToolsMsg::RegexReplacement(value)))
    ]
    .spacing(ui::tokens::SP2);
    let replaced = evaluation
        .filter(|_| !app.tools.regex_replacement.is_empty())
        .and_then(|done| done.replaced.clone());
    if let Some(replaced) = replaced {
        let text = ui::mono_block(look, Ink::Text, replaced);
        replacement = replacement.push(ui::surface_card(
            look,
            column![ui::t(look, Role::CardTitle, "Replace preview"), text].spacing(ui::tokens::SP2),
            ui::tokens::R_CARD,
        ));
    }
    let found = evaluation.map_or(&[][..], |done| done.matches.as_slice());
    let mut list = column![].spacing(ui::tokens::SP2);
    for entry in found.iter().take(MAX_SHOWN) {
        list = list.push(entry_row(look, entry));
    }
    let body: Element<'a, Msg> = if found.len() > 4 {
        container(ui::scroll(look, list))
            .height(Length::Fixed(LIST_HEIGHT))
            .into()
    } else {
        list.into()
    };
    let details =
        column![heading(look, "Match details", Vec::new()), body].spacing(ui::tokens::SP2);
    pair(columns, replacement.into(), details.into())
}

fn entry_row<'a>(look: &Look, entry: &RegexMatch) -> Element<'a, Msg> {
    let matched = if entry.matched.is_empty() {
        "(empty match)".to_owned()
    } else {
        ui::fit_text(&entry.matched, 400)
    };
    let top = row![
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("#{}", entry.index + 1)
        ),
        ui::mono_block(look, Ink::Text, matched),
        ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("{}-{}", entry.start, entry.end)
        ),
    ]
    .spacing(ui::tokens::SP3);
    let mut content = column![top].spacing(ui::tokens::SP1);
    for (index, value) in entry.groups.iter().enumerate() {
        let name = entry
            .named_groups
            .iter()
            .find(|(_, named)| *named == value && value.is_some())
            .map(|(name, _)| name.as_str());
        let label = name.map_or_else(
            || (index + 1).to_string(),
            |name| format!("{} {name}", index + 1),
        );
        let value = value
            .as_deref()
            .map_or_else(|| "(not captured)".into(), |value| ui::fit_text(value, 400));
        content = content.push(
            row![
                container(ui::line(look, Role::Secondary, Ink::Text3, label))
                    .width(Length::Fixed(96.0)),
                ui::mono_block(look, Ink::Text, value),
            ]
            .spacing(ui::tokens::SP4),
        );
    }
    ui::well_card(look, content, ui::tokens::R_CONTROL)
        .padding(Padding::from([ui::tokens::SP2, ui::tokens::SP3]))
        .into()
}
