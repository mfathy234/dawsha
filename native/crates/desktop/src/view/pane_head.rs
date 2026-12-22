//! The header of a terminal pane: mark, number and name, state, the Terminal and Chat switch and the
//! pane's buttons. What does not fit the pane's width falls away, or moves into the "…" menu.

use super::{home_marks, pr_watch};
use crate::app::sidebar::{pane_state, Menu, SidebarMsg};
use crate::app::{App, Layout, Msg, PaneGitStatus};
use crate::frame::model::State;
use crate::pane::{Kind as Agent, Pane};
use crate::pr_watch_ui::PrWatchMsg;
use crate::theme::{Palette, GAP};
use crate::ui::tokens::{ICON_XL, SP2, TOP_BAR};
use crate::ui::{self, icons, IconSize, Ink, Look, Role, SegStyle, Tone};
use iced::widget::container;
use iced::{Element, Length, Rectangle};

/// An icon button's width.
const BUTTON: f32 = 28.0;
/// What a chip's icon adds to its words.
const CHIP_ICON: f32 = 18.0;
/// The header's padding and the frame's border.
const EDGES: f32 = 18.0;

/// What a header of one width shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    agent_name: bool,
    state_word: bool,
    inventory: bool,
    switch: bool,
    branch: bool,
    pull_request: bool,
    long_note: bool,
}

fn fit(width: f32, agent: bool, maximized: bool) -> Fit {
    Fit {
        agent_name: width >= 520.0,
        state_word: width >= 520.0,
        inventory: agent && width >= 416.0,
        switch: agent && width >= 380.0,
        // The branch is in the header only when the pane is maximised, as in the released app.
        branch: maximized && width >= 640.0,
        pull_request: width >= 640.0,
        long_note: width >= 560.0,
    }
}

fn short_name(kind: Agent) -> &'static str {
    match kind {
        Agent::Claude => "Claude",
        other => other.label(),
    }
}

/// What the session does, as the sidebar says it.
fn state_of(app: &App, pane: &Pane) -> State {
    app.sidebar
        .clocks
        .get(&pane.snapshot.session.0)
        .map_or_else(|| pane_state(pane), |clock| clock.state)
}

fn git_line(app: &App, pane: &Pane) -> Option<(String, bool)> {
    let launch = pane.launch.as_ref()?;
    let status = app
        .pane_git_roots
        .get(&launch.cwd)
        .and_then(|root| app.pane_git_status.get(root))
        .or_else(|| app.pane_git_status.get(&launch.cwd))?;
    match status {
        PaneGitStatus::Ready(status) => {
            let branch = status.info.branch.as_deref()?;
            let line = format!(
                "{branch} · {} changed · ↑{} ↓{}",
                status.info.files.len(),
                status.info.ahead,
                status.info.behind
            );
            Some((line, true))
        }
        PaneGitStatus::Failed(error) => Some((format!("Git: {error}"), false)),
        PaneGitStatus::NotRepository => None,
    }
}

fn note(pane: &Pane, long: bool) -> Option<String> {
    if let Some(code) = pane.exit {
        return Some(match (long, code) {
            (true, Some(c)) => format!("Ended with code {c}. Press Enter to close."),
            (true, None) => "Ended. Press Enter to close.".into(),
            (false, _) => "Ended".into(),
        });
    }
    (pane.offset > 0).then(|| {
        if long {
            format!(
                "{} lines back. Type or Shift+PageDown to return.",
                pane.offset
            )
        } else {
            format!("{} lines back", pane.offset)
        }
    })
}

fn icon_button<'a>(
    look: &Look,
    icon: icons::Icon,
    tip: &'a str,
    on: bool,
    message: Msg,
) -> Element<'a, Msg> {
    ui::icon_btn(look, icon, tip, IconSize::Md, on, Some(message))
}

fn send(message: SidebarMsg) -> Msg {
    Msg::Sidebar(message)
}

/// The agent's mark in a square of its own, so every title starts at the same place.
pub(super) fn mark_box<'a>(look: &Look, app: &App, kind: Agent) -> Element<'a, Msg> {
    container(home_marks::agent_mark(look, kind, app.settings.theme))
        .center_x(Length::Fixed(ICON_XL))
        .center_y(Length::Fixed(ICON_XL))
        .into()
}

/// The header of pane `i`, which stands at `rect` in the grid.
pub(super) fn pane_header<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    rect: Rectangle,
    p: Palette,
) -> Element<'a, Msg> {
    let focused = i == app.focused;
    let base = Look::new(p);
    let look = if focused { base.on_anchor() } else { base };
    let session = pane.snapshot.session.0;
    let maximized = app.layout == Layout::Focus;
    let fit = fit(rect.width, pane.kind.agent().is_some(), maximized);
    let mut used = EDGES + ICON_XL + SP2;
    let mut trailing: Vec<Element<'a, Msg>> = Vec::new();
    let mut add = |element: Element<'a, Msg>, width: f32, used: &mut f32| {
        trailing.push(element);
        *used += width + SP2;
    };

    let chip_width = |words: &str| ui::text_width(words, Role::Caption, None) + 24.0;
    if fit.pull_request {
        if let Some((words, chip)) = pr_watch::header_chip(app, pane, &look) {
            add(chip, chip_width(&words) + CHIP_ICON, &mut used);
        }
    }
    if fit.branch {
        if let Some((words, ready)) = git_line(app, pane) {
            let words = ui::fit_text(&words, 40);
            let width = ui::text_width(&words, Role::Label, None) + 24.0;
            let branch = ui::btn(&look, ui::Kind::Ghost, words)
                .size(ui::Size::Sm)
                .on_press_maybe(ready.then_some(Msg::OpenPaneGit(i)));
            add(branch.into(), width, &mut used);
        }
    }
    if let Some(words) = note(pane, fit.long_note) {
        let tone = if focused {
            Tone::NeedsOnDark
        } else {
            Tone::Needs
        };
        let width = chip_width(&words);
        add(ui::chip(&look, tone, words).into(), width, &mut used);
    }

    let state = state_of(app, pane);
    let word = fit.state_word.then(|| state.label());
    let width = 8.0
        + 2.0 * ui::pane::STATE_PAD
        + word.map_or(0.0, |w| {
            ui::text_width(w, Role::Secondary, None) + ui::tokens::SP1 + 2.0
        });
    add(
        ui::state_mark(&look, state, fit.state_word),
        width,
        &mut used,
    );

    if fit.switch {
        let chat = app.layout == Layout::Chat;
        let switch = ui::segmented(
            &look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment("Terminal", !chat, Msg::Focus(i)),
                ui::segment("Chat", chat, send(SidebarMsg::PaneChat(session))),
            ],
        );
        let width = ui::text_width("Terminal", Role::Label, None)
            + ui::text_width("Chat", Role::Label, None)
            + 48.0;
        add(switch, width, &mut used);
    }
    if fit.inventory {
        let on = app.panel.open && app.panel.tab == crate::panel::PanelTab::Session && focused;
        let message = send(SidebarMsg::PaneInfo(session));
        add(
            icon_button(&look, icons::INVENTORY, "In this chat", on, message),
            BUTTON,
            &mut used,
        );
    }
    let (icon, tip, message) = if maximized {
        (
            icons::RESTORE,
            "Restore pane to grid",
            send(SidebarMsg::Restore),
        )
    } else {
        (
            icons::MAXIMIZE,
            "Maximize pane",
            send(SidebarMsg::Maximize(session)),
        )
    };
    add(
        icon_button(&look, icon, tip, false, message),
        BUTTON,
        &mut used,
    );
    // The menu hangs from its button: left of the close button, under the header.
    let right = app.sidebar_width() + GAP + rect.x + rect.width - 7.0 - BUTTON - SP2;
    let top = TOP_BAR + GAP + rect.y + ui::pane::PANE_HEADER;
    let menu = send(SidebarMsg::Menu(Menu::Pane(session, right, top)));
    let open = matches!(app.sidebar.menu, Some(Menu::Pane(id, ..)) if id == session);
    add(
        icon_button(&look, icons::MORE, "Pane actions", open, menu),
        BUTTON,
        &mut used,
    );
    add(
        icon_button(&look, icons::CLOSE, "Close pane", false, Msg::AskClose(i)),
        BUTTON,
        &mut used,
    );

    let title = format!("{} · {}", i + 1, pane.name);
    let agent = short_name(pane.kind);
    let named = fit.agent_name && pane.kind.agent().is_some() && pane.name != agent;
    if named {
        used += ui::text_width(agent, Role::Secondary, None) + SP2;
    }
    let shown = ui::fit_width(&title, (rect.width - used).max(0.0), Role::CardTitle, None);
    let words = ui::pane_title(&look, focused, shown.clone());
    let words = if shown == title {
        words.into()
    } else {
        ui::tip_on(&look, words, title)
    };
    let mut lead = vec![mark_box(&look, app, pane.kind), words];
    if named {
        let ink = if focused { Ink::Anchor } else { Ink::Text3 };
        lead.push(ui::line(&look, Role::Secondary, ink, agent).into());
    }
    ui::pane_header(&look, focused, lead, trailing, Msg::Focus(i))
}

/// What pane `i`'s "…" menu lists before the session's own items: whatever its header had no room
/// for, and the actions of its pull request.
pub(super) fn menu_extras<'a>(app: &App, look: &Look, i: usize) -> Vec<Element<'a, Msg>> {
    let Some(pane) = app.panes.get(i) else {
        return Vec::new();
    };
    let Some(rect) = app.visible().into_iter().find(|(at, _)| *at == i) else {
        return Vec::new();
    };
    let session = pane.snapshot.session.0;
    let agent = pane.kind.agent().is_some();
    let fit = fit(rect.1.w, agent, app.layout == Layout::Focus);
    let item = |label: String, press: Option<Msg>| {
        ui::menu_item(look, ui::Lead::None, label, None, false, press)
    };
    let mut items = Vec::new();
    if agent && !fit.switch {
        items.push(item(
            "Chat".into(),
            Some(send(SidebarMsg::PaneChat(session))),
        ));
    }
    if agent && !fit.inventory {
        let press = send(SidebarMsg::PaneInfo(session));
        items.push(item("In this chat".into(), Some(press)));
    }
    if !fit.branch {
        if let Some((words, ready)) = git_line(app, pane) {
            let press = ready.then_some(Msg::OpenPaneGit(i));
            items.push(item(ui::fit_text(&words, 34), press));
        }
    }
    if !fit.pull_request {
        if let Some((words, _)) = pr_watch::header_chip(app, pane, look) {
            let key = session.to_string();
            let press = Msg::PrWatch(PrWatchMsg::ToggleMenu(key));
            items.push(item(ui::fit_text(&words, 34), Some(press)));
        }
    }
    items.extend(
        pr_watch::actions(app, pane)
            .into_iter()
            .map(|(label, press)| item(label, press)),
    );
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    use crate::theme::palette;
    use iced::advanced::layout::{Limits, Node};
    use iced::advanced::renderer::Headless;
    use iced::advanced::widget::Tree;
    use iced::{Pixels, Size};

    fn lay_out(mut element: Element<'_, Msg>, width: f32) -> Node {
        let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
            Default::default(),
            Pixels(13.0),
            Some("tiny-skia"),
        ))
        .expect("a software renderer");
        let mut tree = Tree::new(&element);
        let limits = Limits::new(Size::ZERO, Size::new(width, 100.0));
        element
            .as_widget_mut()
            .layout(&mut tree, &renderer, &limits)
    }

    fn app(kind: &str) -> App {
        let mut app = App::new(None, String::new(), Settings::default());
        let id = dawsha_core::ids::SessionId(1);
        crate::app::apply(
            &mut app,
            dawsha_core::message::Message::Info {
                session: id,
                command: kind.into(),
            },
        );
        crate::app::apply(
            &mut app,
            dawsha_core::message::Message::Snapshot(dawsha_core::snapshot::Snapshot {
                session: id,
                generation: 1,
                seq: 0,
                cols: 20,
                rows: 1,
                lines: vec![String::new()],
                styles: Vec::new(),
                cursor: dawsha_core::snapshot::Cursor { row: 0, col: 0 },
            }),
        );
        app.panes[0].name = "A long session name that cannot fit in a narrow pane".into();
        app
    }

    #[test]
    fn the_header_is_centred_and_nothing_overlaps() {
        for command in ["claude.exe", "cmd.exe"] {
            let app = app(command);
            let p = palette(app.settings.theme, app.settings.accent);
            for width in [260.0, 340.0, 420.0, 560.0, 900.0] {
                let rect = Rectangle::new(iced::Point::ORIGIN, Size::new(width, 300.0));
                let inner = width - 2.0;
                let node = lay_out(pane_header(&app, &app.panes[0], 0, rect, p), inner);
                let band = &node.children()[0];
                assert_eq!(band.size().height, ui::pane::PANE_HEADER);
                let bar = &band.children()[0];
                let parts = bar.children();
                let title = &parts[1];
                let middle = bar.bounds().y + title.bounds().y + title.size().height / 2.0;
                let at = format!("{command} at {width}");
                assert!(
                    (middle - ui::pane::PANE_HEADER / 2.0).abs() <= 1.0,
                    "{at}: the title's middle is {middle}"
                );
                let mut end = 0.0;
                for (n, part) in parts.iter().enumerate() {
                    let x = part.bounds().x;
                    assert!(x + 0.5 >= end, "{at}: part {n} overlaps");
                    end = x + part.size().width;
                }
                assert!(end <= bar.size().width + 0.5, "{at}: cut at the end, {end}");
            }
        }
    }

    #[test]
    fn narrow_headers_move_things_into_the_menu() {
        let wide = fit(900.0, true, true);
        assert!(wide.switch && wide.inventory && wide.branch && wide.state_word);
        let narrow = fit(260.0, true, false);
        assert!(!narrow.switch && !narrow.inventory && !narrow.state_word);
        assert!(!fit(900.0, false, false).switch, "a shell has no chat");
    }
}
