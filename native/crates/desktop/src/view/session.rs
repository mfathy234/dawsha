//! The Session tab: how full the focused session's context is, and the files it wrote.

use crate::app::turns::TurnMsg;
use crate::app::{App, Msg};
use crate::pane::{Kind as PaneKind, Pane};
use crate::panel::SessionState;
use crate::session_outputs::SessionOutput;
use crate::theme::Palette;
use crate::ui::{self, icons, BarSize, IconSize, Kind, Lead, Level, Look, Role, Size};
use iced::widget::{column, row, Column};
use iced::Element;

/// The Context section's line when there is no context reading yet.
const NO_CONTEXT: &str = "Send a message to see context usage.";
/// The Outputs section's line when the session has written nothing (or has no log).
const EMPTY_OUTPUTS: &str = "Files this session writes show up here.";
/// The Outputs section's line while the first read runs.
const READING_OUTPUTS: &str = "Reading the session log.";
const MENU_WIDTH: f32 = 220.0;

/// The body of the Session tab.
pub(super) fn session_body(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let state = &app.panel.session;
    let pane = app.panes.get(app.focused);
    let mut body = Column::new().spacing(ui::tokens::SP5);
    if let Some(error) = &state.error {
        let retry = ui::btn(&look, Kind::Default, "Try again")
            .size(Size::Sm)
            .on_press(Msg::Turn(TurnMsg::RetrySession));
        body = body.push(ui::error_block_flush(
            &look,
            "Could not read the session log",
            error.clone(),
            vec![retry.into()],
        ));
    }
    body = body.push(context_section(app, &look, pane));
    let folder = pane
        .and_then(|pane| pane.launch.as_ref())
        .map(|launch| launch.cwd.clone());
    body.push(outputs_section(&look, state, folder.as_deref()))
        .into()
}

fn context_section(app: &App, look: &Look, pane: Option<&Pane>) -> Element<'static, Msg> {
    let mut section = column![heading(look, "Context")].spacing(ui::tokens::SP2);
    let status = pane
        .and_then(|pane| pane.agent_session.as_ref())
        .and_then(|session| app.live.statuses.get(session));
    let percent = status.and_then(|status| status.context_percent);
    let window = status
        .and_then(|status| status.context_window)
        .map(|size| crate::format::format_tokens(size as f64));
    match percent {
        Some(percent) => {
            let level = match percent {
                p if p >= 90.0 => Level::Full,
                p if p >= 70.0 => Level::High,
                _ => Level::Normal,
            };
            let share = (percent / 100.0).clamp(0.0, 1.0) as f32;
            let used = match &window {
                Some(window) => format!("{percent:.0}% of {window} used"),
                None => format!("{percent:.0}% used"),
            };
            section = section
                .push(ui::bar(look, Some(share), BarSize::Md, level, false))
                .push(ui::t(look, Role::Secondary, used));
            if let Some(window) = window {
                let line = format!("Model window {window} tokens");
                section = section.push(ui::empty_line(look, line));
            }
        }
        None => section = section.push(ui::empty_line(look, NO_CONTEXT)),
    }
    let agent = pane
        .filter(|pane| matches!(pane.kind, PaneKind::Claude | PaneKind::Codex) && !pane.ended());
    if let Some(pane) = agent {
        let session = pane.snapshot.session;
        section = section.push(
            row![
                ui::btn(look, Kind::Default, "Compact")
                    .size(Size::Sm)
                    .on_press(Msg::Turn(TurnMsg::Compact(session))),
                ui::btn(look, Kind::Default, "Clear")
                    .size(Size::Sm)
                    .on_press(Msg::Turn(TurnMsg::ClearAsk(session))),
            ]
            .spacing(ui::tokens::SP2),
        );
    }
    section.into()
}

fn outputs_section(
    look: &Look,
    state: &SessionState,
    folder: Option<&str>,
) -> Column<'static, Msg> {
    let mut section = column![heading(look, "Outputs")].spacing(2);
    if state.outputs.is_empty() {
        let line = if state.loaded {
            EMPTY_OUTPUTS
        } else {
            READING_OUTPUTS
        };
        return section.push(ui::empty_line(look, line));
    }
    for output in &state.outputs {
        let open = state.menu.as_ref() == Some(&output.path);
        section = section.push(output_row(look, output, folder, open));
    }
    section
}

fn output_row(
    look: &Look,
    output: &SessionOutput,
    folder: Option<&str>,
    open: bool,
) -> Element<'static, Msg> {
    let in_files = folder
        .filter(|_| output.in_project)
        .map(|folder| Msg::Turn(TurnMsg::OpenFile(folder.into(), output.path.clone())));
    let toggle = Msg::Turn(TurnMsg::OutputMenu(output.path.clone()));
    let toggle_at = toggle.clone();
    let more = ui::icon_btn(
        look,
        icons::MORE,
        "More",
        IconSize::Sm,
        open,
        output.in_project.then(|| toggle.clone()),
    );
    let menu = open.then(|| {
        let reveal =
            folder.map(|folder| Msg::Turn(TurnMsg::Reveal(folder.into(), output.path.clone())));
        let entry = |label, message| ui::menu_item(look, Lead::None, label, None, false, message);
        ui::menu(
            look,
            MENU_WIDTH,
            vec![
                entry("Open in Files", in_files.clone()),
                entry("Reveal in File Explorer", reveal),
            ],
        )
    });
    let mut item = ui::list_row(look, format!("\u{200E}{}", output.name))
        .lead(Lead::Element(ui::file_mark(look, &output.path)))
        .meta(output.kind.label())
        .trailing(ui::anchored(more, menu, toggle))
        .on_press_maybe(in_files.clone());
    if !output.folder.is_empty() {
        item = item.secondary(output.folder.clone());
    }
    if !output.in_project {
        return item.into();
    }
    ui::context_area(item, move |_, _| toggle_at.clone()).into()
}

fn heading(look: &Look, title: &'static str) -> Element<'static, Msg> {
    ui::t(look, Role::SectionTitle, title).into()
}
