//! Pull request status and actions shown in an agent pane header, plus the merge confirmation.

use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::pr_watch_ui::{self as pw, MenuState, PrWatchMsg, FIX_CI_LABEL, MERGE_TITLE};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_devops::watch_text::pr_line;
use iced::widget::{column, container, mouse_area, Space};
use iced::{Element, Length, Padding};

const MENU_WIDTH: f32 = 300.0;
/// The full menu: seven rows with a second line, one without, three separators and the padding.
const MENU_HEIGHT: f32 = 376.0;

fn act(message: PrWatchMsg) -> Msg {
    Msg::PrWatch(message)
}

fn link_note(look: &Look, label: String, note: String) -> Element<'static, Msg> {
    let words = column![
        ui::tc(look, Role::Body, Ink::Text3, label),
        ui::tc(look, Role::Caption, Ink::Text3, note),
    ];
    container(words)
        .width(Length::Fill)
        .padding([6.0, 10.0])
        .into()
}

/// The pull request line of a pane and its chip, which opens the pull request menu.
pub(super) fn header_chip(
    app: &App,
    pane: &Pane,
    look: &Look,
) -> Option<(String, Element<'static, Msg>)> {
    let key = pane.snapshot.session.0.to_string();
    let state = app.pr_watch.states.get(&key)?;
    let tone = if state.failed_count > 0 {
        Tone::Error
    } else {
        Tone::Muted
    };
    let words = pr_line(state);
    let chip = ui::chip(look, tone, words.clone())
        .icon(ui::icons::PR_OPEN)
        .on_press(act(PrWatchMsg::ToggleMenu(key)))
        .into();
    Some((words, chip))
}

/// The button beside the chip that goes to the pull request in the browser.
pub(super) fn go_button(app: &App, pane: &Pane, look: &Look) -> Option<Element<'static, Msg>> {
    let key = pane.snapshot.session.0.to_string();
    app.pr_watch.states.get(&key)?;
    Some(ui::icon_btn(
        look,
        ui::icons::OPEN_OUT,
        "Go to the pull request",
        ui::IconSize::Sm,
        false,
        Some(act(PrWatchMsg::OpenInBrowser(key))),
    ))
}

/// The actions of a pane's pull request, for its menu: what each says and sends.
pub(super) fn actions(app: &App, pane: &Pane) -> Vec<(String, Option<Msg>)> {
    let key = pane.snapshot.session.0.to_string();
    let Some(state) = app.pr_watch.states.get(&key) else {
        return Vec::new();
    };
    let mut items = vec![(
        format!("Go to PR #{}", state.number),
        Some(act(PrWatchMsg::OpenInBrowser(key.clone()))),
    )];
    if pw::fix_failed(Some(state)).is_some() {
        let busy = app.pr_watch.fixing.contains(&key);
        let press = (!busy).then(|| act(PrWatchMsg::Fix(key.clone())));
        items.push((FIX_CI_LABEL.to_string(), press));
    }
    if pw::can_merge(Some(state)) {
        let armed = app.pr_watch.armed.contains_key(&key);
        let (label, message) = if armed {
            (
                format!("Merge armed #{}", state.number),
                PrWatchMsg::DisarmMerge(key.clone()),
            )
        } else {
            (
                "Merge when green".to_string(),
                PrWatchMsg::AskMerge(key.clone()),
            )
        };
        items.push((label, Some(act(message))));
    }
    items
}

/// The open pull request menu, placed under the header of its pane inside the grid.
pub(super) fn menu(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let key = app.pr_watch.menu.as_deref()?;
    let state = app.pr_watch.states.get(key)?;
    let (index, rect) = app.visible().into_iter().find(|(i, _)| {
        app.panes
            .get(*i)
            .is_some_and(|pane| pane.snapshot.session.0.to_string() == key)
    })?;
    let folder = app.panes[index]
        .launch
        .as_ref()
        .map(|launch| launch.cwd.as_str())
        .unwrap_or_default();
    let project = app
        .pr_watch
        .projects
        .get(folder)
        .cloned()
        .unwrap_or_default();
    let menu_state = MenuState {
        fix_auto: app.pr_watch.fix_auto.contains_key(key),
        fixing: app.pr_watch.fixing.contains(key),
        armed: app.pr_watch.armed.contains_key(key),
        tidy: pw::has_project(&app.settings.tidy_up, &project),
        command: app
            .settings
            .merge_commands
            .get(&project)
            .cloned()
            .unwrap_or_else(|| pw::MERGE_COMMAND.to_string()),
        project,
    };
    let look = Look::new(p);
    let link_only = state.phase == "link";
    let items = pw::menu_rows(key, state, &menu_state)
        .into_iter()
        .map(|row| match row {
            pw::MenuRow::Separator => ui::menu_separator(&look),
            pw::MenuRow::Entry {
                label,
                detail: Some(note),
                press: None,
                ..
            } if link_only => link_note(&look, label, note),
            pw::MenuRow::Entry {
                label,
                detail,
                checked,
                press,
            } => ui::menu::menu_entry(&look, label, detail, checked, press.map(act)),
        })
        .collect();
    let area = app.grid_area();
    let (left, top) = pw::menu_position(
        (rect.x, rect.y, rect.w),
        (area.w, area.h),
        (MENU_WIDTH, MENU_HEIGHT),
    );
    let at = Padding {
        top,
        left,
        right: 0.0,
        bottom: 0.0,
    };
    let backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(act(PrWatchMsg::CloseMenu));
    let placed = container(crate::ui::focus::layer(iced::widget::opaque(ui::menu(
        &look, MENU_WIDTH, items,
    ))))
    .padding(at);
    Some(iced::widget::stack![backdrop, placed].into())
}

/// The merge command dialog.
pub(super) fn command_dialog(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    let edit = app.pr_watch.command_edit.as_ref()?;
    let body = ui::field(&look, "gh pr merge <n> --squash", edit.text.clone())
        .label("Run this when a pull request is green")
        .help("For example gh pr merge <n> --squash --admin. Only plain flags are allowed.")
        .error(edit.error.clone())
        .mono()
        .on_input(|text| act(PrWatchMsg::CommandText(text)))
        .on_submit(act(PrWatchMsg::SaveCommand));
    let actions = vec![
        ui::btn(&look, Kind::Default, "Cancel")
            .on_press(act(PrWatchMsg::CancelCommand))
            .into(),
        ui::btn(&look, Kind::Primary, "Save")
            .on_press(act(PrWatchMsg::SaveCommand))
            .into(),
    ];
    Some(ui::dialog_layer(
        &look,
        ui::dialog_frame(&look, "Merge command", body.into(), actions),
    ))
}

/// The merge-when-green confirm, when one is waiting for an answer.
pub(super) fn merge_confirm(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(p);
    let ask = app.pr_watch.ask.as_ref()?;
    let body = ui::tc(&look, Role::Body, Ink::Text2, ask.body.clone());
    let actions = vec![
        ui::btn(&look, Kind::Default, "Cancel")
            .on_press(act(PrWatchMsg::CancelAsk))
            .into(),
        ui::btn(&look, Kind::Primary, ask.confirm_label.clone())
            .on_press(act(PrWatchMsg::ConfirmMerge))
            .into(),
    ];
    Some(ui::dialog_layer(
        &look,
        ui::dialog_frame(&look, MERGE_TITLE, body.into(), actions),
    ))
}

/// The named question shown before enabling tidy after merge for a project.
pub(super) fn tidy_confirm(app: &App, palette: Palette) -> Option<Element<'static, Msg>> {
    let look = Look::new(palette);
    let ask = app.pr_watch.tidy_ask.as_ref()?;
    let body = format!(
        "After PR #{} ({}) is merged or closed, Dawsha will close its session and safely remove its clean worktree. Worktrees with changes stay on disk.",
        ask.number, ask.title
    );
    let actions = vec![
        ui::btn(&look, Kind::Default, "Cancel")
            .on_press(act(PrWatchMsg::CancelTidy))
            .into(),
        ui::btn(
            &look,
            Kind::Primary,
            format!("Tidy after PR #{}", ask.number),
        )
        .on_press(act(PrWatchMsg::ConfirmTidy))
        .into(),
    ];
    Some(ui::dialog_layer(
        &look,
        ui::dialog_frame(
            &look,
            "Tidy up after a merge?",
            ui::tc(&look, Role::Body, Ink::Text2, body).into(),
            actions,
        ),
    ))
}
