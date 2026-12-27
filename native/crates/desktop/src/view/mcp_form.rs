//! The Add and Edit MCP server form, in a dialog. Every change goes to the window as a `FormEdit`; the window validates and saves.

use crate::app::Msg;
use crate::mcp_form::{is_secret_row, FormEdit, McpForm, Pair, PairGroup, PairPart, AGENTS};
use crate::theme::Palette;
use crate::ui::segmented::Segment;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle, Severity};
use iced::widget::{column, row, Column, Space};
use iced::{Element, Length};

/// The width of the form dialog, in pixels.
const FORM_WIDTH: f32 = 560.0;

/// The form dialog, drawn over the window while it is open.
pub(super) fn form_dialog<'a>(form: &McpForm, p: Palette) -> Element<'a, Msg> {
    let look = Look::new(p);
    let title = match &form.editing {
        Some(target) => format!("Edit {}", target.draft.name),
        None => "Add MCP server".into(),
    };
    let mut body = Column::new().spacing(ui::tokens::SP3);
    if let Some(text) = form.banner() {
        body = body.push(ui::callout(&look, Severity::Error, text, None));
    }
    body = body
        .push(name_field(form, &look))
        .push(agent_field(form, &look))
        .push(scope_field(form, &look))
        .push(transport_field(form, &look));
    body = if form.transport == "stdio" {
        body.push(command_field(form, &look))
            .push(args_rows(form, &look))
            .push(pair_rows(form, PairGroup::Env, &look))
    } else {
        body.push(url_field(form, &look))
            .push(pair_rows(form, PairGroup::Headers, &look))
    };
    body = body.push(ui::tc(
        &look,
        Role::Secondary,
        Ink::Text3,
        "Dawsha saves a copy of each file before it writes.",
    ));
    let content = column![
        ui::tc(&look, Role::DialogTitle, Ink::Text, title),
        ui::scroll(&look, body),
        actions(form, &look),
    ]
    .spacing(ui::tokens::SP3);
    ui::dialog_layer(&look, ui::dialog_card(&look, FORM_WIDTH, content))
}

fn text_field(
    look: &Look,
    label: &str,
    placeholder: &str,
    value: &str,
    error: Option<&String>,
    on_input: impl Fn(String) -> Msg + 'static,
) -> ui::field::Field<'static, Msg> {
    ui::field(look, placeholder, value)
        .label(label)
        .error(error.cloned())
        .on_input(on_input)
}

fn name_field(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    text_field(
        look,
        "Name",
        "for example context7",
        &form.name,
        form.errors.get("name"),
        |text| Msg::McpForm(FormEdit::Name(text)),
    )
    .into()
}

fn agent_field(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    if let Some(target) = &form.editing {
        return column![
            ui::tc(look, Role::Label, Ink::Text2, "Agent and file"),
            ui::t(look, Role::Body, agent_name(&target.agent)),
        ]
        .spacing(ui::tokens::SP1)
        .into();
    }
    let items = AGENTS
        .into_iter()
        .map(|agent| Segment {
            label: agent_name(agent),
            selected: form.agents.contains(&agent),
            on_press: Some(Msg::McpForm(FormEdit::ToggleAgent(agent))),
            lead: None,
            trail: None,
            key: None,
            count: None,
        })
        .collect();
    column![
        ui::tc(look, Role::Label, Ink::Text2, "Add to"),
        ui::segmented(look, SegStyle::Accent, false, items),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Dawsha writes the server into each agent's own file. Ticking two adds it to both.",
        ),
        error_line(form.errors.get("agents"), look),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn scope_field(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    if let Some(target) = &form.editing {
        return column![
            ui::tc(look, Role::Label, Ink::Text2, "Scope"),
            ui::t(look, Role::Body, scope_name(&target.scope)),
        ]
        .spacing(ui::tokens::SP1)
        .into();
    }
    let off = form.project_scopes_off();
    let project_label = form
        .projects
        .get(form.project)
        .map_or("This project".to_string(), |(name, _)| {
            format!("This project: {name}")
        });
    let items = [
        ("user", "User".to_string()),
        ("project", project_label),
        ("shared", "Shared .mcp.json".to_string()),
    ]
    .into_iter()
    .map(|(scope, label)| Segment {
        label,
        selected: form.scope == scope,
        on_press: (scope == "user" || !off).then_some(Msg::McpForm(FormEdit::Scope(scope))),
        lead: None,
        trail: None,
        key: None,
        count: None,
    })
    .collect();
    let mut column = Column::new()
        .spacing(ui::tokens::SP1)
        .push(ui::tc(look, Role::Label, Ink::Text2, "Scope"))
        .push(ui::segmented(look, SegStyle::Quiet, true, items));
    if form.scope != "user" && form.projects.len() > 1 {
        column = column.push(project_chooser(form, look));
    }
    column
        .push(ui::tc(look, Role::Secondary, Ink::Text3, scope_help(form)))
        .push(error_line(form.errors.get("scope"), look))
        .into()
}

fn project_chooser(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    let items = form
        .projects
        .iter()
        .enumerate()
        .map(|(index, (name, _))| Segment {
            label: name.clone(),
            selected: index == form.project,
            on_press: Some(Msg::McpForm(FormEdit::Project(index))),
            lead: None,
            trail: None,
            key: None,
            count: None,
        })
        .collect();
    ui::segmented(look, SegStyle::Quiet, true, items)
}

fn scope_help(form: &McpForm) -> &'static str {
    if form.project_scopes_off() && form.scope == "user" && form.agents.contains(&"codex") {
        "Codex keeps servers in one user file, so the project choices are off while it is ticked."
    } else {
        match form.scope {
            "project" => "Stored in your local Claude config for this project only.",
            "shared" => {
                "Stored in the project's .mcp.json, shared with everyone who uses the repo."
            }
            _ => "Available in every project you open with Claude Code.",
        }
    }
}

fn transport_field(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    let items = [("stdio", "Command"), ("http", "HTTP"), ("sse", "SSE")]
        .into_iter()
        .map(|(value, label)| Segment {
            label: label.into(),
            selected: form.transport == value,
            on_press: Some(Msg::McpForm(FormEdit::Transport(value))),
            lead: None,
            trail: None,
            key: None,
            count: None,
        })
        .collect();
    column![
        ui::tc(look, Role::Label, Ink::Text2, "Connection"),
        ui::segmented(look, SegStyle::Quiet, true, items),
        ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "Command starts a program on this computer. HTTP and SSE connect to a URL.",
        ),
        error_line(form.errors.get("transport"), look),
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

fn command_field(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    text_field(
        look,
        "Command",
        "npx",
        &form.command,
        form.errors.get("command"),
        |text| Msg::McpForm(FormEdit::Command(text)),
    )
    .mono()
    .into()
}

fn url_field(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    text_field(
        look,
        "URL",
        "https://example.com/mcp",
        &form.url,
        form.errors.get("url"),
        |text| Msg::McpForm(FormEdit::Url(text)),
    )
    .mono()
    .into()
}

fn args_rows(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    let mut list = Column::new().spacing(ui::tokens::SP2).push(ui::tc(
        look,
        Role::Label,
        Ink::Text2,
        "Arguments",
    ));
    for (index, arg) in form.args.iter().enumerate() {
        let input = ui::field(look, "argument", arg.clone())
            .mono()
            .on_input(move |text| Msg::McpForm(FormEdit::Arg { index, text }));
        list = list.push(
            row![
                Element::from(input),
                ui::btn(look, Kind::Ghost, "Remove")
                    .on_press(Msg::McpForm(FormEdit::RemoveArg(index)))
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    list.push(ui::btn(look, Kind::Ghost, "Add argument").on_press(Msg::McpForm(FormEdit::AddArg)))
        .push(ui::tc(
            look,
            Role::Secondary,
            Ink::Text3,
            "One argument per row. Values that look like keys are hidden after saving.",
        ))
        .push(error_line(form.errors.get("args"), look))
        .into()
}

fn pair_rows(form: &McpForm, group: PairGroup, look: &Look) -> Element<'static, Msg> {
    let (rows, label, prefix, add) = match group {
        PairGroup::Env => (&form.env, "Environment", "env", "Add variable"),
        PairGroup::Headers => (&form.headers, "Headers", "hdr", "Add header"),
    };
    let mut list =
        Column::new()
            .spacing(ui::tokens::SP2)
            .push(ui::tc(look, Role::Label, Ink::Text2, label));
    for (index, pair) in rows.iter().enumerate() {
        list = list.push(pair_row(pair, group, index, look));
        if let Some(message) = form.errors.get(&format!("{prefix}{index}")) {
            list = list.push(error_line(Some(message), look));
        }
    }
    list.push(ui::btn(look, Kind::Ghost, add).on_press(Msg::McpForm(FormEdit::AddPair(group))))
        .into()
}

fn pair_row(pair: &Pair, group: PairGroup, index: usize, look: &Look) -> Element<'static, Msg> {
    let key = ui::field(look, "NAME", pair.key.clone())
        .mono()
        .on_input(move |text| {
            Msg::McpForm(FormEdit::Pair {
                group,
                index,
                part: PairPart::Key,
                text,
            })
        });
    let value = ui::field(look, "value", pair.value.clone())
        .mono()
        .on_input(move |text| {
            Msg::McpForm(FormEdit::Pair {
                group,
                index,
                part: PairPart::Value,
                text,
            })
        });
    let value = if is_secret_row(pair) {
        value.secure()
    } else {
        value
    };
    row![
        key.width(Length::FillPortion(2)),
        value.width(Length::FillPortion(3)),
        ui::btn(look, Kind::Ghost, "Remove")
            .on_press(Msg::McpForm(FormEdit::RemovePair(group, index))),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn actions(form: &McpForm, look: &Look) -> Element<'static, Msg> {
    let save_label = if form.saving {
        "Saving…"
    } else if form.editing.is_some() {
        "Save changes"
    } else {
        "Add server"
    };
    let mut buttons = row![Space::new().width(Length::Fill)].spacing(ui::tokens::SP2);
    if let Some(target) = &form.editing {
        buttons = buttons.push(
            ui::btn(
                look,
                Kind::DangerQuiet,
                format!("Remove {}", target.draft.name),
            )
            .on_press_maybe((!form.saving).then_some(Msg::RemoveFromMcpForm)),
        );
    }
    buttons
        .push(ui::btn(look, Kind::Default, "Cancel").on_press(Msg::CloseMcpForm))
        .push(
            ui::btn(look, Kind::Primary, save_label)
                .on_press_maybe((!form.saving).then_some(Msg::SaveMcpForm)),
        )
        .into()
}

fn error_line(message: Option<&String>, look: &Look) -> Element<'static, Msg> {
    match message {
        Some(text) => ui::tc(look, Role::Secondary, Ink::Danger, text.clone()).into(),
        None => Space::new().height(Length::Fixed(0.0)).into(),
    }
}

fn agent_name(agent: &str) -> String {
    if agent == "codex" {
        "Codex · ~/.codex/config.toml".into()
    } else {
        "Claude Code · ~/.claude.json".into()
    }
}

fn scope_name(scope: &str) -> &'static str {
    match scope {
        "project" => "This project",
        "shared" => "Shared .mcp.json",
        _ => "User",
    }
}
