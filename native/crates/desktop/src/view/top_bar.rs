//! The single top bar: the logo, the views, the Sessions layouts, utilities and New session.
//! Built only from the design system (`crate::ui`).

use crate::app::clips::{ClipsMsg, NotesMsg};
use crate::app::{App, Layout, Msg, LAUNCHERS};
use crate::pane::Kind as Agent;
use crate::theme::{mark, Palette};
use crate::ui::{self, icons, Anchor, IconSize, Kind, Lead, Look, SegStyle, Severity, Size, View};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::Element;

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    matches!(layout, Layout::Grid | Layout::Focus | Layout::Chat)
}

pub(super) fn top_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let views = [
        ("Home", Layout::Home),
        ("Sessions", Layout::Grid),
        ("Missions", Layout::Missions),
        ("Files", Layout::Files),
        ("Work", Layout::Delivery),
        ("HTTP", Layout::Http),
        ("Tools", Layout::Tools),
        ("Databases", Layout::Databases),
        ("Services", Layout::Services),
    ]
    .into_iter()
    .map(|(label, layout)| View {
        label,
        current: if layout == Layout::Grid {
            is_sessions(app.layout)
        } else {
            app.layout == layout
        },
        on_press: Msg::SetLayout(layout),
    })
    .collect();
    let context = is_sessions(app.layout).then(|| {
        ui::segmented(
            &look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment(
                    "Grid",
                    app.layout == Layout::Grid,
                    Msg::SetLayout(Layout::Grid),
                ),
                ui::segment(
                    "Focus",
                    app.layout == Layout::Focus,
                    Msg::SetLayout(Layout::Focus),
                ),
                ui::segment(
                    "Chat",
                    app.layout == Layout::Chat,
                    Msg::SetLayout(Layout::Chat),
                ),
            ],
        )
    });
    let mut utilities: Vec<Element<'_, Msg>> = Vec::new();
    if show_pill(&app.update) {
        let action = match app.update.status {
            UpdateStatus::Available => Some(Msg::ShowUpdateOffer),
            UpdateStatus::Ready | UpdateStatus::Error => Some(Msg::UpdatePressed),
            _ => None,
        };
        utilities.push(
            ui::btn(&look, Kind::Default, pill_label(&app.update))
                .size(Size::Sm)
                .on_press_maybe(action)
                .into(),
        );
        if matches!(
            app.update.status,
            UpdateStatus::Available | UpdateStatus::Error | UpdateStatus::Ready
        ) {
            utilities.push(ui::icon_btn(
                &look,
                icons::CLOSE,
                "Dismiss update",
                IconSize::Sm,
                false,
                Some(Msg::DismissUpdate),
            ));
        }
    }
    utilities.push(ui::icon_btn(
        &look,
        icons::COPY,
        "Clipboard history",
        IconSize::Lg,
        app.clips.open,
        Some(Msg::Clips(ClipsMsg::Toggle)),
    ));
    utilities.push(ui::icon_btn(
        &look,
        icons::BELL,
        "Notifications",
        IconSize::Lg,
        app.notes.open,
        Some(Msg::Notes(NotesMsg::Toggle)),
    ));
    utilities.push(ui::icon_btn(
        &look,
        icons::PANEL_RIGHT,
        "Side panel",
        IconSize::Lg,
        app.panel.open,
        Some(Msg::TogglePanel),
    ));
    utilities.push(
        ui::btn(&look, Kind::Default, "View")
            .size(Size::Sm)
            .on_press(Msg::ToggleViewMenu)
            .into(),
    );
    utilities.push(ui::icon_btn(
        &look,
        icons::SETTINGS,
        "Settings",
        IconSize::Lg,
        app.show_settings,
        Some(Msg::ToggleSettings),
    ));
    let main = if app.link.is_some() {
        Msg::Start(1)
    } else {
        Msg::ToggleNew
    };
    let new_session = ui::split(
        &look,
        Kind::Primary,
        Size::Lg,
        "New session",
        None,
        main,
        Msg::ToggleNew,
    );
    ui::top_bar(
        &look,
        ui::logo_button(&look, Msg::SetLayout(Layout::Home)),
        ui::view_switch(&look, views),
        context,
        utilities,
        new_session,
    )
}

/// The View menu, including the always-on-top Mini window and its keyboard shortcut.
pub(super) fn view_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    ui::popup_layer(
        ui::menu(
            &look,
            220.0,
            vec![
                ui::menu_group(&look, "View"),
                ui::menu_item(
                    &look,
                    ui::Lead::None,
                    "Mini window",
                    Some("Ctrl+Alt+M".into()),
                    app.mini_window.is_some(),
                    Some(Msg::ToggleMini),
                ),
            ],
        ),
        ui::Anchor::TopEnd(ui::tokens::SP4),
        Msg::ToggleViewMenu,
    )
}

/// The New session menu: every agent and the shell, resume, the folder and the worktree option.
pub(super) fn new_session_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let theme = app.settings.theme;
    let linked = app.link.is_some();
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    let mut items: Vec<Element<'_, Msg>> = vec![
        ui::menu_group(&look, "Folder"),
        ui::menu_item(
            &look,
            Lead::Icon(icons::FOLDER),
            folder,
            Some("Change".into()),
            false,
            Some(Msg::ToggleFolders),
        ),
        ui::menu_separator(&look),
        ui::menu_group(&look, "Start"),
    ];
    for (i, (kind, _, _)) in LAUNCHERS.iter().enumerate() {
        let lead = if *kind == Agent::Shell {
            Lead::Icon(icons::TERMINAL)
        } else {
            let (letter, bg, fg) = mark(*kind, theme);
            Lead::Element(ui::mark(&look, letter, bg, fg, ui::tokens::ICON_XL))
        };
        items.push(ui::menu_item(
            &look,
            lead,
            kind.label(),
            None,
            false,
            linked.then_some(Msg::Start(i)),
        ));
    }
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::HISTORY),
        "Resume a session",
        None,
        false,
        linked.then_some(Msg::ToggleResume),
    ));
    items.push(ui::menu_separator(&look));
    items.push(ui::menu_item(
        &look,
        Lead::Icon(icons::BRANCH),
        "In a new worktree",
        None,
        app.worktree_launch,
        Some(Msg::ToggleWorktreeLaunch),
    ));
    ui::popup_layer(
        ui::menu(&look, 280.0, items),
        Anchor::TopEnd(ui::tokens::SP4),
        Msg::ToggleNew,
    )
}

/// The status note as a toast: an error the user should see, with its actions.
pub(super) fn status_toast(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    let failed_setup = app.setup_runs.iter().find(|run| run.failed);
    if app.status.is_empty() && failed_setup.is_none() {
        return None;
    }
    let mut actions: Vec<Element<'_, Msg>> = Vec::new();
    let message = if let Some(run) = failed_setup {
        actions.push(
            ui::btn(&look, Kind::Ghost, "Retry")
                .size(Size::Sm)
                .on_press(Msg::RetryWorktreeSetup(run.cwd.clone()))
                .into(),
        );
        actions.push(
            ui::btn(&look, Kind::Ghost, "Start anyway")
                .size(Size::Sm)
                .on_press(Msg::StartAnywayWorktreeSetup(run.cwd.clone()))
                .into(),
        );
        "The worktree setup failed; the agent did not start.".to_string()
    } else {
        app.status.clone()
    };
    Some(ui::toast(
        &look,
        Severity::Error,
        message,
        actions,
        Msg::DismissStatus,
    ))
}
