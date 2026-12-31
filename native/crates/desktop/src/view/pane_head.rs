//! The header of a terminal pane: mark, number and name, state, the Terminal and Chat switch and the
//! pane's buttons. What does not fit the pane's width falls away, or moves into the "…" menu.

use super::pane_words::{branch_of, git_line, note};
use super::{clash, home_marks, pr_watch};
use crate::app::carry::{CarryMsg, Thing};
use crate::app::pane_menu::{PaneMenuMsg, Sub};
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
/// The room a session's title keeps before its account's name takes any.
const TITLE_ROOM: f32 = 96.0;
/// Under this width the to-do and expand buttons are in the pane's menu instead.
const FOLDS_UNDER: f32 = 520.0;

/// What a header of one width shows.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fit {
    expand: bool,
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
        expand: width >= FOLDS_UNDER,
        state_word: width >= 520.0,
        inventory: agent && width >= FOLDS_UNDER,
        switch: agent && width >= 380.0,
        // The branch is in the header only when the pane is maximised, as in Dawsha 1.
        branch: maximized && width >= 460.0,
        pull_request: width >= 640.0,
        // Beside the Terminal and Chat switch the long note would push the name and Close away.
        long_note: width >= if agent { 760.0 } else { 560.0 },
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

/// The clock and "Silent for 12 min" of a session that works and says nothing.
pub(super) fn silent_mark<'a>(look: &Look, minutes: u64) -> Element<'a, Msg> {
    iced::widget::row![
        ui::icon_ink(look, icons::CLOCK, ui::tokens::ICON_SM, Ink::Needs),
        ui::line(
            look,
            Role::Caption,
            Ink::Needs,
            crate::silence::words(minutes)
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(iced::Alignment::Center)
    .into()
}

/// What the session does, as the sidebar says it.
pub(super) fn state_of(app: &App, pane: &Pane) -> State {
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

/// What a tab or a row shows before a session's name, and its width: the mark of the agent that answers.
pub(super) fn session_mark<'a>(look: &Look, app: &App, pane: &Pane) -> (Element<'a, Msg>, f32) {
    if pane.local {
        let mark = super::chat_picker::mark(app, look, dawsha_models::Maker::Local);
        let boxed = container(mark).center_y(Length::Fixed(ICON_XL));
        return (boxed.into(), ICON_XL);
    }
    (mark_box(look, app, pane.kind), ICON_XL)
}

/// The header of pane `i`, which stands at `rect` in the grid.
pub(super) fn pane_header<'a>(
    app: &'a App,
    pane: &'a Pane,
    i: usize,
    rect: Rectangle,
    p: Palette,
) -> Element<'a, Msg> {
    let quiet = app.settings.appearance.quiet();
    let focused = i == app.focused;
    let look = Look::new(p);
    let session = pane.snapshot.session.0;
    // One session under the tabs: its tab has the mark, the name and the close button.
    let maximized = crate::app::sessions::single(app.layout);
    let fit = fit(rect.width, pane.kind.agent().is_some(), maximized);
    // The gaps after the mark and after the title.
    let mut used = EDGES + ICON_XL + 2.0 * SP2;
    let mut trailing: Vec<Element<'a, Msg>> = Vec::new();
    let mut add = |element: Element<'a, Msg>, width: f32, used: &mut f32| {
        trailing.push(element);
        *used += width + SP2;
    };

    let chip_width = |words: &str| ui::text_width(words, Role::Caption, None) + 24.0;
    if let Some((chip, width)) = clash::chip(app, pane, &look, rect.width) {
        add(chip, width, &mut used);
    }
    if let Some((record, _)) = crate::app::race::of(app, pane.snapshot.session) {
        let words = format!("Compare {}", record.entries.len());
        let button = ui::btn(&look, ui::Kind::Ghost, words.clone())
            .size(crate::ui::Size::Sm)
            .on_press(Msg::Race(crate::app::race::RaceMsg::Compare(
                record.id.clone(),
            )));
        let button = ui::tip_on(&look, button, record.task.clone());
        add(button, chip_width(&words), &mut used);
    }
    if fit.pull_request {
        if let Some((words, chip)) = pr_watch::header_chip(app, pane, &look) {
            add(chip, chip_width(&words) + CHIP_ICON, &mut used);
        }
        if let Some(button) = pr_watch::go_button(app, pane, &look) {
            add(button, ui::tokens::H_SM, &mut used);
        }
    }
    if let Some((_, slot)) = crate::app::compare::side_of(app, pane.snapshot.session) {
        let words = crate::app::compare::slot_label(slot);
        let chip = ui::tip_on(
            &look,
            ui::chip(&look, Tone::Muted, words),
            format!("Side {words} of a comparison"),
        );
        add(chip, chip_width(words), &mut used);
    }
    // The account's list hangs from its name, so the name waits until what stands right of it is known.
    let before_account = used;
    let account_at = trailing.len();
    let mut add = |element: Element<'a, Msg>, width: f32, used: &mut f32| {
        trailing.push(element);
        *used += width + SP2;
    };
    let noted = note(pane, fit.long_note);
    // An ended pane's note already says so, and its header has no room to say it twice.
    let told = pane.ended() && noted.is_some();
    if let Some(words) = noted {
        let width = chip_width(&words);
        add(ui::chip(&look, Tone::Needs, words).into(), width, &mut used);
    }

    if let Some(minutes) = crate::app::silence::silent_minutes(app, pane) {
        let width = ui::text_width(&crate::silence::words(minutes), Role::Caption, None)
            + ui::tokens::ICON_SM
            + ui::tokens::SP1;
        add(silent_mark(&look, minutes), width, &mut used);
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
            ui::state_mark(&look, state, fit.state_word, Some(pane.snapshot.session.0)),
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
            SegStyle::Inset,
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
    }
    if fit.inventory {
        let on = app.side_tab_on_screen().is_some() && i == app.focused;
        let message = send(SidebarMsg::ToggleInventory(session));
        add(
            ui::icon_toggle(&look, icons::INVENTORY, "In this chat", on, Some(message)),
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
    if app.layout != Layout::Panel && fit.expand {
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
    let open = !app.pane_menu.picker
        && matches!(app.sidebar.menu, Some(Menu::Pane(id, ..)) if id == session);
    add(
        ui::icon_btn_menu(
            &look,
            icons::MORE,
            "Pane actions",
            IconSize::Md,
            open,
            Some(menu),
        ),
        BUTTON,
        &mut used,
    );
    if !maximized {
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
    }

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
        app.shown_name(pane).into_owned()
    } else {
        format!(
            "{} · {}",
            crate::app::tabs::number(app, i),
            app.shown_name(pane)
        )
    };
    let kept = ui::text_width(&title, Role::Name, None).min(TITLE_ROOM);
    let account_room = rect.width - used - kept;
    // The list's left edge stands under the name's.
    let after_account = right + BUTTON + SP2 - (used - before_account);
    let list = |width: f32| {
        let list_right = after_account - width + super::pane_menu::WIDTH;
        Msg::PaneMenu(PaneMenuMsg::List(Sub::Account, session, list_right, top))
    };
    if let Some((name, width)) = super::own_account::badge(app, &look, pane, account_room, list) {
        trailing.insert(account_at, name);
        used += width + SP2;
    }

    if maximized {
        let room = (rect.width - used).max(0.0);
        let lead = under_tab(app, pane, i, &look, room, fit);
        return carried(app, i, session, ui::pane_header(quiet, lead, trailing));
    }
    let room = (rect.width - used).max(0.0);
    let shown = ui::fit_width(&title, room, Role::Name, None);
    // The agent's name takes only what the session's name leaves, so it gives way first.
    let left = room - ui::text_width(&shown, Role::Name, None) - SP2;
    let model = app.chat.model_name_of(pane.snapshot.session);
    let local = model.as_deref().filter(|_| pane.local);
    let agent = local.unwrap_or(short_name(pane.kind));
    // A name that already says the agent is not followed by it again; the mark stays.
    let named = pane.kind.agent().is_some() && !pane.name.contains(agent);
    let words = ui::pane_title(&look, focused, shown.clone());
    let words = if shown == title {
        words.into()
    } else {
        ui::tip_on(&look, words, title)
    };
    let mut lead = vec![session_mark(&look, app, pane).0, words];
    let renamed = !generic_name(pane);
    let project = (renamed && fit.project)
        .then(|| project_name(app, pane))
        .flatten();
    let mut under: Vec<&str> = project.iter().map(String::as_str).collect();
    if named {
        under.push(agent);
    }
    let ink = Ink::Text3;
    let mut spare = left;
    if spare >= AGENT_ROOM && (named || !under.is_empty()) {
        let all = under.join(" · ");
        let fits = |words: &str| ui::text_width(words, Role::Secondary, None) <= spare;
        // Whole words or none: a cut stub says nothing, so the agent goes before the project is cut.
        let words = [Some(all.as_str()), under.first().copied()]
            .into_iter()
            .flatten()
            .find(|words| fits(words));
        if let Some(words) = words.map(str::to_string) {
            spare -= ui::text_width(&words, Role::Secondary, None) + SP2;
            lead.push(ui::line(&look, Role::Secondary, ink, words).into());
        }
    }
    if let Some(tag) = tag_of(app, pane) {
        let word = tag.label().to_lowercase();
        let width = ui::text_width(&word, Role::Secondary, None) + SP2;
        if spare >= width {
            spare -= width;
            let word = ui::line(&look, Role::Secondary, ink, word);
            let word = if app.settings.color_sessions_by_tag {
                word.color(ui::tags::tag_color(&look, tag))
            } else {
                word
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
    carried(app, i, session, ui::pane_header(quiet, lead, trailing))
}

/// What the header says of a session whose tab already has its mark and name: the project, the branch and its tag.
fn under_tab<'a>(
    app: &'a App,
    pane: &Pane,
    i: usize,
    look: &Look,
    room: f32,
    fit: Fit,
) -> Vec<Element<'a, Msg>> {
    let mut spare = room;
    let mut lead: Vec<Element<'a, Msg>> = Vec::new();
    let place = project_name(app, pane).unwrap_or_else(|| short_name(pane.kind).to_string());
    let (role, ink) = if look.sharp() {
        (Role::Head, Ink::Text)
    } else {
        (Role::Label, Ink::Text2)
    };
    let place = ui::fit_width(&place, spare, role, None);
    spare -= ui::text_width(&place, role, None) + SP2;
    lead.push(ui::line(look, role, ink, place).into());
    if let Some((words, ready)) = git_line(app, pane).filter(|_| fit.branch) {
        let bare = ui::pane::branch_width("");
        if spare >= bare + AGENT_ROOM {
            let words = ui::fit_width(&words, spare - bare, Role::Secondary, None);
            spare -= ui::pane::branch_width(&words) + SP2;
            let press = ready.then_some(Msg::OpenPaneGit(i));
            lead.push(ui::pane::branch_link(look, words, press));
        }
    }
    if let Some(tag) = tag_of(app, pane) {
        let word = tag.label().to_lowercase();
        let width = ui::text_width(&word, Role::Secondary, None) + SP2;
        if spare >= width {
            spare -= width;
            let word = ui::line(look, Role::Secondary, Ink::Text3, word);
            lead.push(if app.settings.color_sessions_by_tag {
                word.color(ui::tags::tag_color(look, tag)).into()
            } else {
                word.into()
            });
        }
    }
    if crate::app::tabs::pinned(app, i) && spare >= ICON_XL {
        lead.push(ui::icon_ink(
            look,
            icons::PIN,
            ui::tokens::ICON_SM,
            Ink::Text3,
        ));
    }
    lead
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
    let sessions = crate::app::sidebar::sessions(app);
    let project = sessions.iter().find(|s| s.pane == id)?.project.clone();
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
    items.extend(clash::menu_item(app, pane, rect.1.w));
    if agent && !fit.switch {
        if app.chat.shown(app.panes[i].snapshot.session) {
            let back = Msg::Dock(crate::app::DockMsg::ShowTerminal);
            let back = Msg::FromPane(app.panes[i].snapshot.session, Box::new(back));
            items.push(("Terminal".into(), Some(back)));
        } else {
            items.push(("Chat".into(), Some(send(SidebarMsg::PaneChat(session)))));
        }
    }
    if !fit.expand && app.layout != Layout::Panel {
        items.push(match app.layout {
            Layout::Focus => (
                "Restore pane to grid".into(),
                Some(send(SidebarMsg::Restore)),
            ),
            _ => (
                "Maximize pane".into(),
                Some(send(SidebarMsg::Maximize(session))),
            ),
        });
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
