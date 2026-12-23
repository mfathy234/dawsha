//! The header of a terminal pane: mark, number and name, state, the Terminal and Chat switch and the
//! pane's buttons. What does not fit the pane's width falls away, or moves into the "…" menu.

use super::pane_words::{branch_of, git_line, note};
use super::{home_marks, pr_watch};
use crate::app::carry::{CarryMsg, Thing};
use crate::app::sidebar::{pane_state, Menu, SidebarMsg};
use crate::app::tabs::TabsMsg;
use crate::app::{App, Layout, Msg};
use crate::care::{auto_tag, Tag};
use crate::frame::model::State;
use crate::pane::{Kind as Agent, Pane};
use crate::pr_watch_ui::PrWatchMsg;
use crate::theme::{Palette, GAP};
use crate::ui::drag::drag;
use crate::ui::tokens::{ICON_XL, SP2};
use crate::ui::{self, icons, IconSize, Ink, Look, Role, SegStyle, Tone};
use iced::widget::container;
use iced::{Element, Length, Rectangle};

/// An icon button's width.
const BUTTON: f32 = 28.0;
/// What a chip's icon adds to its words.
const CHIP_ICON: f32 = 18.0;
/// The header's padding and the frame's border.
const EDGES: f32 = 18.0;
/// The least room worth showing a cut agent name in.
const AGENT_ROOM: f32 = 28.0;
/// What the session's name keeps before the branch may take room.
const TITLE_ROOM: f32 = 104.0;

/// What a header of one width shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    state_word: bool,
    inventory: bool,
    switch: bool,
    branch: bool,
    pull_request: bool,
    long_note: bool,
    /// The quiet "new session", the first word to go.
    fresh: bool,
    /// The "opened by" tag.
    origin: bool,
    /// The project's name.
    project: bool,
}

fn fit(width: f32, agent: bool, maximized: bool) -> Fit {
    Fit {
        state_word: width >= 520.0,
        inventory: agent && width >= 416.0,
        switch: agent && width >= 380.0,
        // The branch is in the header only when the pane is maximised, as in the released app.
        branch: maximized && width >= 460.0,
        pull_request: width >= 640.0,
        long_note: width >= 560.0,
        fresh: width > 720.0,
        origin: width > 560.0,
        project: width > 520.0,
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
    // Quiet panes have no dark header, so the focused one is drawn like the others.
    let quiet = app.settings.appearance.quiet();
    let focused = i == app.focused && !quiet;
    let base = Look::new(p);
    let look = if focused { base.on_anchor() } else { base };
    let session = pane.snapshot.session.0;
    let maximized = crate::app::sessions::single(app.layout);
    let fit = fit(rect.width, pane.kind.agent().is_some(), maximized);
    let mut used = EDGES + ICON_XL + SP2;
    let mut trailing: Vec<Element<'a, Msg>> = Vec::new();
    let mut add = |element: Element<'a, Msg>, width: f32, used: &mut f32| {
        trailing.push(element);
        *used += width + SP2;
    };

    let chip_width = |words: &str| ui::text_width(words, Role::Caption, None) + 24.0;
    let mut branch_at = 0;
    if fit.pull_request {
        if let Some((words, chip)) = pr_watch::header_chip(app, pane, &look) {
            add(chip, chip_width(&words) + CHIP_ICON, &mut used);
            branch_at = 1;
        }
    }
    if let Some((_, slot)) = crate::app::compare::side_of(app, pane.snapshot.session) {
        let words = crate::app::compare::slot_label(slot);
        let tone = if focused { Tone::Accent } else { Tone::Muted };
        let chip = ui::tip_on(
            &look,
            ui::chip(&look, tone, words),
            format!("Side {words} of a comparison"),
        );
        add(chip, chip_width(words), &mut used);
        branch_at += 1;
    }
    // The branch goes here, sized last: it takes only what the buttons and the name leave.
    let noted = note(pane, fit.long_note);
    // An ended pane's note already says so, and its header has no room to say it twice.
    let told = pane.ended() && noted.is_some();
    if let Some(words) = noted {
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
    if !told {
        add(
            ui::state_mark(&look, state, fit.state_word),
            width,
            &mut used,
        );
    }

    if fit.switch {
        let chat = app.chat.shown(pane.snapshot.session);
        let terminal = Msg::FromPane(
            pane.snapshot.session,
            Box::new(Msg::Dock(crate::app::DockMsg::ShowTerminal)),
        );
        let switch = ui::segmented(
            &look,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment("Terminal", !chat, terminal),
                ui::segment("Chat", chat, send(SidebarMsg::PaneChat(session))),
            ],
        );
        let width = ui::text_width("Terminal", Role::Label, None)
            + ui::text_width("Chat", Role::Label, None)
            + 48.0;
        add(
            ui::spotlight::mark("tour-chat-switch", switch),
            width,
            &mut used,
        );
        if chat {
            let owner = pane.snapshot.session;
            app.chat.select(Some(owner));
            let menu = super::chat_head::handover(app, &look)
                .map(move |message| Msg::FromPane(owner, Box::new(message)));
            add(menu, BUTTON, &mut used);
        }
    }
    if fit.inventory {
        let on =
            app.panel.open && app.panel.tab == crate::panel::PanelTab::Session && i == app.focused;
        let message = send(SidebarMsg::PaneInfo(session));
        add(
            icon_button(&look, icons::INVENTORY, "In this chat", on, message),
            BUTTON,
            &mut used,
        );
    }
    // The Side panel layout already shows one session, so it has no maximise button.
    let (icon, tip, message) = if app.layout == Layout::Focus {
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
    if app.layout != Layout::Panel {
        add(
            icon_button(&look, icon, tip, false, message),
            BUTTON,
            &mut used,
        );
    }
    // The menu hangs from its button: left of the close button, under the header.
    let right = app.sidebar_width() + GAP + rect.x + rect.width - 7.0 - BUTTON - SP2;
    let header = crate::app::quiet::chrome(app, pane.snapshot.session).header;
    let top = app.top_height() + GAP + rect.y + header;
    let menu = send(SidebarMsg::Menu(Menu::Pane(session, right, top)));
    let open = matches!(app.sidebar.menu, Some(Menu::Pane(id, ..)) if id == session);
    add(
        icon_button(&look, icons::MORE, "Pane actions", open, menu),
        BUTTON,
        &mut used,
    );
    add(
        icon_button(
            &look,
            icons::CLOSE,
            "Close pane",
            false,
            Msg::Tabs(TabsMsg::AskClosePane(session)),
        ),
        BUTTON,
        &mut used,
    );

    let opener = opened_by(app, pane).filter(|_| fit.origin);
    if let Some(words) = opener {
        let width = chip_width(&words);
        add(
            ui::chip(&look, Tone::Neutral, words).into(),
            width,
            &mut used,
        );
    }

    let title = if quiet {
        pane.name.clone()
    } else {
        format!("{} · {}", crate::app::tabs::number(app, i), pane.name)
    };
    if let Some((words, ready)) = git_line(app, pane).filter(|_| fit.branch) {
        let kept = ui::text_width(&title, Role::CardTitle, None).min(TITLE_ROOM);
        let spare = rect.width - used - kept - SP2 - ui::pane::branch_width("");
        if spare >= AGENT_ROOM {
            let words = ui::fit_width(&ui::fit_text(&words, 40), spare, Role::MonoSm, None);
            used += ui::pane::branch_width(&words) + SP2;
            let press = ready.then_some(Msg::OpenPaneGit(i));
            trailing.insert(branch_at, ui::pane::branch_link(&look, words, press));
        }
    }
    let room = (rect.width - used).max(0.0);
    let shown = ui::fit_width(&title, room, Role::CardTitle, None);
    // The agent's name takes only what the session's name leaves, so it gives way first.
    let left = room - ui::text_width(&shown, Role::CardTitle, None) - SP2;
    let agent = short_name(pane.kind);
    let named = pane.kind.agent().is_some() && pane.name != agent;
    let words = ui::pane_title(&look, focused, shown.clone());
    let words = if shown == title {
        words.into()
    } else {
        ui::tip_on(&look, words, title)
    };
    let mut lead = vec![mark_box(&look, app, pane.kind), words];
    let renamed = !generic_name(pane);
    let project = (renamed && fit.project)
        .then(|| project_name(app, pane))
        .flatten();
    let mut under: Vec<&str> = project.iter().map(String::as_str).collect();
    if pane.kind.agent().is_some() && pane.name != agent {
        under.push(agent);
    }
    let ink = if focused { Ink::Anchor } else { Ink::Text3 };
    let mut spare = left;
    if spare >= AGENT_ROOM && (named || !under.is_empty()) {
        let words = ui::fit_width(&under.join(" · "), spare, Role::Secondary, None);
        spare -= ui::text_width(&words, Role::Secondary, None) + SP2;
        lead.push(ui::line(&look, Role::Secondary, ink, words).into());
    }
    if let Some(tag) = tag_of(app, pane) {
        let word = tag.label().to_lowercase();
        let width = ui::text_width(&word, Role::Secondary, None) + SP2;
        if spare >= width {
            spare -= width;
            let word = ui::line(&look, Role::Secondary, ink, word);
            let word = match (app.settings.color_sessions_by_tag, focused) {
                (false, _) => word,
                (true, true) => word.color(ui::tags::anchor_tag_color(tag)),
                (true, false) => word.color(ui::tags::tag_color(&look, tag)),
            };
            lead.push(word.into());
        }
    }
    if crate::app::tabs::pinned(app, i) && spare >= ICON_XL {
        spare -= ICON_XL + SP2;
        lead.push(ui::icon_ink(&look, icons::PIN, ui::tokens::ICON_SM, ink));
    }
    let fresh = "new session";
    if !renamed && fit.fresh && spare >= ui::text_width(fresh, Role::Secondary, None) {
        lead.push(ui::line(&look, Role::Secondary, ink, fresh).into());
    }
    let header = if quiet {
        ui::pane::quiet_header(lead, trailing)
    } else {
        ui::pane_header(&look, focused, lead, trailing)
    };
    carried(app, i, session, header)
}

/// Pressing the header focuses the pane, twice maximises it, and dragging it moves it.
fn carried<'a>(app: &App, i: usize, session: u64, header: Element<'a, Msg>) -> Element<'a, Msg> {
    let mut grip = drag(header).on_click(Msg::Focus(i));
    match app.layout {
        Layout::Grid => {
            grip = grip
                .on_double_click(send(SidebarMsg::Maximize(session)))
                .source(
                    Msg::Carry(CarryMsg::Start(Thing::Pane(session))),
                    Msg::Carry(CarryMsg::Drop),
                );
        }
        Layout::Focus => grip = grip.on_double_click(send(SidebarMsg::Restore)),
        _ => {}
    }
    grip.into()
}

/// The tag given to the session, else the one its branch or name suggests.
fn tag_of(app: &App, pane: &Pane) -> Option<Tag> {
    pane.mine.tag.or_else(|| {
        let name = match &pane.mine.name {
            Some(given) => given.as_str(),
            None if generic_name(pane) => "",
            None => pane.name.as_str(),
        };
        auto_tag(branch_of(app, pane), name)
    })
}

/// Whether the pane still carries the name it was given by its kind and number.
fn generic_name(pane: &Pane) -> bool {
    pane.name
        .strip_prefix(pane.kind.label())
        .is_some_and(|rest| rest.trim().chars().all(|c| c.is_ascii_digit()))
}

/// The project the pane's folder belongs to.
fn project_name(app: &App, pane: &Pane) -> Option<String> {
    let id = app.panes.iter().position(|p| std::ptr::eq(p, pane))?;
    let project = crate::app::sidebar::sessions(app).get(id)?.project.clone();
    crate::app::sidebar::projects(app)
        .into_iter()
        .find(|p| p.id == project)
        .map(|p| p.name)
}

/// "opened by Claude", for a session an agent started.
fn opened_by(app: &App, pane: &Pane) -> Option<String> {
    let launch = pane.launch.as_ref()?;
    let key = crate::app::files::scm::baseline_key(pane.snapshot.session, launch.started_at);
    let opened = app.settings.agent_opened.get(&key)?;
    let agent = match opened.agent.as_str() {
        "claude" => "Claude",
        "codex" => "Codex",
        "agy" => "Antigravity",
        _ => "an agent",
    };
    Some(format!("opened by {agent}"))
}

/// What only this window adds to pane `i`'s "…" menu: whatever its header had no room for, and
/// the actions of its pull request.
pub(super) fn menu_extras(app: &App, i: usize) -> Vec<(String, Option<Msg>)> {
    let Some(pane) = app.panes.get(i) else {
        return Vec::new();
    };
    let Some(rect) = app.visible().into_iter().find(|(at, _)| *at == i) else {
        return Vec::new();
    };
    let look = Look::new(crate::theme::palette(
        app.settings.theme,
        app.settings.accent,
    ));
    let session = pane.snapshot.session.0;
    let agent = pane.kind.agent().is_some();
    let maximized = crate::app::sessions::single(app.layout);
    let fit = fit(rect.1.w, agent, maximized);
    let mut items = Vec::new();
    if agent && !fit.switch {
        if app.chat.shown(app.panes[i].snapshot.session) {
            let back = Msg::Dock(crate::app::DockMsg::ShowTerminal);
            let back = Msg::FromPane(app.panes[i].snapshot.session, Box::new(back));
            items.push(("Terminal".into(), Some(back)));
        } else {
            items.push(("Chat".into(), Some(send(SidebarMsg::PaneChat(session)))));
        }
    }
    // Listed here too while the header may have had no room to show it.
    if !fit.branch || rect.1.w < 640.0 {
        if let Some((words, ready)) = git_line(app, pane) {
            let press = ready.then_some(Msg::OpenPaneGit(i));
            items.push((ui::fit_text(&words, 34), press));
        }
    }
    if !fit.pull_request {
        if let Some((words, _)) = pr_watch::header_chip(app, pane, &look) {
            let key = session.to_string();
            let press = Msg::PrWatch(PrWatchMsg::ToggleMenu(key));
            items.push((ui::fit_text(&words, 34), Some(press)));
        }
    }
    items.extend(pr_watch::actions(app, pane));
    if let Some((pair, _)) = crate::app::compare::side_of(app, pane.snapshot.session) {
        use crate::app::compare::CompareMsg;
        // A pair side by side has these in its footer.
        let footer = crate::app::compare::groups(app)
            .iter()
            .any(|(grouped, _)| grouped.short == pair.short);
        if !footer {
            let short = pair.short.clone();
            let mut pair_item = |label: &str, message: CompareMsg| {
                items.push((label.into(), Some(Msg::Compare(message))));
            };
            pair_item("Keep A", CompareMsg::Keep(short.clone(), 0));
            pair_item("Keep B", CompareMsg::Keep(short.clone(), 1));
            pair_item("Keep both", CompareMsg::KeepBoth(short.clone()));
            if pair.sides.is_some() {
                pair_item("Diff A vs B", CompareMsg::Diff(short));
            }
        }
    }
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
                let band = &node;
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
        assert!(fit(470.0, true, true).branch && !fit(450.0, true, true).branch);
        let narrow = fit(260.0, true, false);
        assert!(!narrow.switch && !narrow.inventory && !narrow.state_word);
        assert!(!fit(900.0, false, false).switch, "a shell has no chat");
    }
}
