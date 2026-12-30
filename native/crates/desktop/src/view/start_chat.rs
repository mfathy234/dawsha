//! The "New chat" dialog.

use crate::app::start_chat::{ChatDialog, ChatMsg};
use crate::app::start_flow::StartMsg;
use crate::app::{App, Msg};
use crate::model_list::kind_of;
use crate::pane::Kind;
use crate::theme::Palette;
use crate::ui::tokens::{ICON_MD, SP1, SP2, SP3, SP6};
use crate::ui::{self, icons, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};

const WIDTH: f32 = 560.0;
const LIST_HEIGHT: f32 = 168.0;
const PROMPT_HEIGHT: f32 = 96.0;
const PLACEHOLDER: &str = "The login page redirects twice after sign-in, can you fix it?";

fn act(message: ChatMsg) -> Msg {
    Msg::StartUi(StartMsg::Chat(message))
}

fn note(dialog: &ChatDialog) -> String {
    let Some(probe) = &dialog.probe else {
        return "Checking the folder...".into();
    };
    if !probe.is_repo {
        return "This folder is not a git repository, so every agent works in the project folder."
            .into();
    }
    if !probe.has_commits {
        return "This repository has no commits yet, so a worktree cannot start from HEAD.".into();
    }
    let from = probe
        .branch
        .as_ref()
        .map_or(String::new(), |branch| format!(" made from {branch}"));
    format!("Every agent that joins works in one new worktree{from}.")
}

fn full_access<'a>(app: &App, look: &Look, dialog: &ChatDialog) -> Element<'a, Msg> {
    let name = kind_of(dialog.model.maker).label();
    let agent = kind_of(dialog.model.maker);
    if app.settings.full_access.on(agent) {
        return column![
            ui::check_maybe::<Msg>(look, format!("Start {name} with full access"), true, None),
            ui::t(
                look,
                Role::Secondary,
                format!("Full access is on in Settings: {name} starts without approval prompts.")
            ),
        ]
        .spacing(SP1)
        .into();
    }
    ui::check(
        look,
        format!("Start {name} with full access (no approval prompts)"),
        dialog.full_access,
        |on| act(ChatMsg::FullAccess(on)),
    )
}

fn dialog_view<'a>(app: &'a App, look: &Look, dialog: &'a ChatDialog) -> Element<'a, Msg> {
    let choices = crate::app::sidebar::projects(app)
        .into_iter()
        .map(|p| ui::picker::Choice::new(p.id, p.name))
        .collect();
    let catalog = app.models.now();
    let mut state = dialog.search.clone();
    state.selected = crate::model_list::shown(&catalog, &state.query)
        .iter()
        .position(|m| m.maker == dialog.model.maker && m.id == dialog.model.id)
        .unwrap_or(usize::MAX);
    let models = column![
        ui::field(look, "Find a model", state.query.clone())
            .search()
            .on_input(|query| act(ChatMsg::Search(query))),
        // The dialog keeps its size while the search narrows the list.
        container(super::chat_picker::list(
            app,
            look,
            &catalog,
            &state,
            None,
            LIST_HEIGHT,
            |model| act(ChatMsg::Model(model))
        ))
        .height(Length::Fixed(LIST_HEIGHT)),
    ]
    .spacing(SP1);
    let usable = dialog
        .probe
        .as_ref()
        .is_some_and(|probe| probe.is_repo && probe.has_commits);
    let toggle = (usable && !dialog.busy)
        .then(|| Box::new(|on| act(ChatMsg::Worktree(on))) as Box<dyn Fn(bool) -> Msg>);
    let mut body = column![
        row![
            ui::icon_ink(look, icons::PLUS, ICON_MD, Ink::Accent),
            ui::t(look, Role::DialogTitle, "New chat"),
        ]
        .spacing(SP2)
        .align_y(Vertical::Center),
        ui::t(
            look,
            Role::Secondary,
            "One chat. Change the model whenever you like and the chat comes with it."
        ),
        column![
            ui::t(look, Role::Label, "Project"),
            ui::picker::select_field(look, choices, &dialog.project, WIDTH - 2.0 * SP6, |id| act(
                ChatMsg::Project(id)
            )),
        ]
        .spacing(SP1),
        column![
            // The chosen model can be further down the list than it shows.
            row![
                ui::t(look, Role::Label, "Model"),
                ui::t(look, Role::Secondary, dialog.model.name.clone()),
            ]
            .spacing(SP2)
            .align_y(Vertical::Center),
            models
        ]
        .spacing(SP1),
        column![
            ui::t(look, Role::Label, "First message"),
            ui::text_box_hinted(
                look,
                &dialog.prompt,
                PLACEHOLDER,
                |action| act(ChatMsg::Prompt(action)),
                PROMPT_HEIGHT
            ),
        ]
        .spacing(SP1),
        column![
            ui::check_maybe(look, "Start in a new git worktree", dialog.worktree, toggle),
            ui::t(look, Role::Secondary, note(dialog)),
        ]
        .spacing(SP1),
        full_access(app, look, dialog),
    ]
    .spacing(SP3);
    if kind_of(dialog.model.maker) == Kind::Claude {
        let chosen = dialog.account.as_deref();
        body = body.push(super::own_account::field(
            app,
            look,
            chosen,
            WIDTH - 2.0 * SP6,
            |id| act(ChatMsg::Account(id)),
        ));
    }
    if let Some(error) = &dialog.error {
        body = body.push(ui::callout(look, ui::Severity::Error, error.clone(), None));
    }
    let cancel = ui::btn(look, ui::Kind::Ghost, "Cancel")
        .on_press_maybe((!dialog.busy).then(|| act(ChatMsg::Cancel)));
    let label = if dialog.busy {
        "Starting..."
    } else {
        "Start chat"
    };
    let start = ui::btn(look, ui::Kind::Primary, label)
        .on_press_maybe((!dialog.busy && dialog.probe.is_some()).then(|| act(ChatMsg::Start)));
    let actions = row![Space::new().width(Length::Fill), cancel, start].spacing(SP2);
    ui::dialog_card(look, WIDTH, body.push(actions))
}

pub(super) fn layer(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let dialog = app.start.chat.as_ref()?;
    let look = Look::new(p);
    Some(ui::dialog_layer(&look, dialog_view(app, &look, dialog)))
}
