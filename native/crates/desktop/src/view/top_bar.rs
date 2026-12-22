//! The single top bar: the logo, the views, the Sessions layouts, utilities and New session.
//! Built only from the design system (`crate::ui`).

use crate::app::clips::{ClipsMsg, NotesMsg};
use crate::app::{App, Layout, Msg, LAUNCHERS};
use crate::pane::Kind as Agent;
use crate::theme::{mark, Palette};
use crate::ui::tokens::{H_LG, H_MD, SP1, SP3, SP4, SP_H};
use crate::ui::{
    self, icons, Anchor, IconSize, Kind, Lead, Look, Role, SegStyle, Severity, Size, View,
};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::alignment::Vertical;
use iced::widget::{responsive, row};
use iced::{Element, Length};

/// Whether `layout` is one of the Sessions layouts.
pub fn is_sessions(layout: Layout) -> bool {
    matches!(layout, Layout::Grid | Layout::Focus | Layout::Chat)
}

const VIEWS: [(&str, Layout); 9] = [
    ("Home", Layout::Home),
    ("Sessions", Layout::Grid),
    ("Missions", Layout::Missions),
    ("Files", Layout::Files),
    ("Work", Layout::Delivery),
    ("HTTP", Layout::Http),
    ("Tools", Layout::Tools),
    ("Databases", Layout::Databases),
    ("Services", Layout::Services),
];

const MORE_WIDTH: f32 = 72.0;
const NEW_SESSION_WIDTH: f32 = 150.0;
const CONTEXT_WIDTH: f32 = 260.0;
const UTILITY_WIDTH: f32 = H_LG + SP1;
const PILL_WIDTH: f32 = 120.0;
const BAR_GAPS: f32 = 5.0 * SP3;

/// Whether `layout` is the view a top-bar entry stands for.
fn is_current(app: &App, layout: Layout) -> bool {
    if layout == Layout::Grid {
        is_sessions(app.layout)
    } else {
        app.layout == layout
    }
}

/// The width a view's pill takes in the switch, with the gap after it.
fn view_width(label: &str) -> f32 {
    ui::text_width(label, Role::Label, None) + 2.0 * SP3 + SP_H
}

/// The width left for the view switch once the rest of the top bar has its share.
fn views_available(app: &App, width: f32) -> f32 {
    let utilities = 5.0 * UTILITY_WIDTH
        + if app.settings.account_settings.show_in_topbar && width >= 900.0 {
            2.0 * UTILITY_WIDTH
        } else {
            0.0
        }
        + if show_pill(&app.update) {
            PILL_WIDTH
        } else {
            0.0
        };
    let context = if is_sessions(app.layout) {
        CONTEXT_WIDTH
    } else {
        0.0
    };
    width - 2.0 * SP4 - H_MD - utilities - NEW_SESSION_WIDTH - context - BAR_GAPS
}

/// The indices of the views that stay in the top bar at this window width.
fn inline_indices(app: &App, width: f32) -> Vec<usize> {
    let widths: Vec<f32> = VIEWS.iter().map(|(label, _)| view_width(label)).collect();
    let selected = VIEWS
        .iter()
        .position(|(_, layout)| is_current(app, *layout));
    ui::inline_views(&widths, selected, views_available(app, width), MORE_WIDTH)
}

/// The view switch with the views that fit, and a More button when some fold away.
fn view_switch_at<'a>(app: &'a App, look: &Look, width: f32) -> Element<'a, Msg> {
    let inline = inline_indices(app, width);
    let views = inline
        .iter()
        .map(|&at| {
            let (label, layout) = VIEWS[at];
            View {
                label,
                current: is_current(app, layout),
                on_press: Msg::SetLayout(layout),
            }
        })
        .collect();
    let switch = ui::view_switch(look, views);
    if inline.len() == VIEWS.len() {
        return switch;
    }
    let more: Element<'_, Msg> = ui::btn(look, Kind::Ghost, "More")
        .size(Size::Sm)
        .on_press(Msg::ToggleMore)
        .into();
    row![switch, more]
        .spacing(SP_H)
        .align_y(Vertical::Center)
        .into()
}

pub(super) fn top_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    responsive(move |size| bar_at(app, p, size.width))
        // Without this the bar takes a share of the window's height instead of its own.
        .height(Length::Shrink)
        .into()
}

fn bar_at(app: &App, p: Palette, width: f32) -> Element<'_, Msg> {
    let look = Look::new(p);
    let views = view_switch_at(app, &look, width);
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
    utilities.push(ui::icon_btn(
        &look,
        icons::NAV_VIEWS,
        "Mini window · Ctrl+Alt+M",
        IconSize::Lg,
        app.mini_window.is_some(),
        Some(Msg::ToggleMini),
    ));
    utilities.push(ui::icon_btn(
        &look,
        icons::SETTINGS,
        "Settings",
        IconSize::Lg,
        app.show_settings,
        Some(Msg::ToggleSettings),
    ));
    if app.settings.account_settings.show_in_topbar && width >= 900.0 {
        let label = app
            .panel
            .accounts
            .view
            .as_ref()
            .and_then(|view| view.rows.iter().find(|account| account.active))
            .map(|account| ui::fit_text(&account.name, 18))
            .unwrap_or_else(|| "Accounts".to_string());
        utilities.push(
            ui::btn(&look, Kind::Default, label)
                .size(Size::Sm)
                .on_press(Msg::OpenAccountSwitcher)
                .into(),
        );
    }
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
        views,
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

/// The More menu: the views that folded out of the top bar, in their order.
pub(super) fn more_menu(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    responsive(move |size| {
        let inline = inline_indices(app, size.width);
        let offset = SP4
            + H_MD
            + SP3
            + inline
                .iter()
                .map(|&at| view_width(VIEWS[at].0))
                .sum::<f32>();
        let mut items: Vec<Element<'_, Msg>> = Vec::new();
        if app.settings.account_settings.show_in_topbar {
            items.push(ui::menu_item(
                &look,
                Lead::None,
                "Accounts",
                None,
                false,
                Some(Msg::OpenAccountSwitcher),
            ));
            items.push(ui::menu_separator(&look));
        }
        items.extend(
            VIEWS
                .iter()
                .enumerate()
                .filter(|(at, _)| !inline.contains(at))
                .map(|(_, (label, layout))| {
                    ui::menu_item(
                        &look,
                        Lead::None,
                        *label,
                        None,
                        is_current(app, *layout),
                        Some(Msg::SetLayout(*layout)),
                    )
                }),
        );
        items.insert(
            0,
            ui::menu_item(
                &look,
                Lead::None,
                "Mini window",
                Some("Ctrl+Alt+M".into()),
                app.mini_window.is_some(),
                Some(Msg::ToggleMini),
            ),
        );
        ui::popup_layer(
            ui::menu(&look, 200.0, items),
            Anchor::TopStart(offset),
            Msg::ToggleMore,
        )
    })
    .into()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::theme::palette;
    use crate::ui::tokens::TOP_BAR;
    use iced::advanced::layout::{Limits, Node};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::Tree;
    use iced::{Pixels, Size as Area};

    fn lay_out(mut element: Element<'_, Msg>, width: f32) -> Node {
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            Default::default(),
            Pixels(13.0),
            Some("tiny-skia"),
        ))
        .expect("a software renderer");
        let mut tree = Tree::new(&element);
        let limits = Limits::new(Area::ZERO, Area::new(width, 700.0));
        element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits)
    }

    fn app(layout: Layout) -> App {
        let mut app = App::new(None, String::new(), Settings::default());
        app.layout = layout;
        app
    }

    #[test]
    fn the_bar_keeps_its_height_and_nothing_is_squeezed_out() {
        for layout in [Layout::Home, Layout::Grid, Layout::Services] {
            let app = app(layout);
            for width in [760.0, 900.0, 1024.0, 1280.0, 1600.0, 2200.0] {
                let node = lay_out(
                    top_bar(&app, palette(app.settings.theme, app.settings.accent)),
                    width,
                );
                assert_eq!(node.size().height, TOP_BAR, "{layout:?} at {width}");
                let bar = &node.children()[0].children()[0].children()[0];
                let spacer = bar.children()[2].size().width;
                assert!(spacer > 0.0, "{layout:?} at {width}: the bar is over-full");
                let folded = inline_indices(&app, width).len() < VIEWS.len();
                assert!(
                    !folded || spacer < 260.0,
                    "{layout:?} at {width}: views fold while {spacer} px are free"
                );
            }
        }
    }

    #[test]
    fn a_list_row_title_keeps_one_line_in_the_middle_of_the_row() {
        let settings = Settings::default();
        let look = Look::new(palette(settings.theme, settings.accent));
        let long = "a very long session title that cannot fit in a narrow side panel";
        for title in ["build", long] {
            let row: Element<'_, Msg> = ui::list_row(&look, title).into();
            let node = lay_out(row, 220.0);
            let content = &node.children()[0].children()[0];
            let words = &content.children()[0];
            assert_eq!(words.size().height, 20.0, "{title}");
            let above = content.bounds().y + words.bounds().y;
            let below = node.size().height - above - words.size().height;
            assert!((above - below).abs() <= 1.0, "{title}: {above} and {below}");
        }
    }
}
