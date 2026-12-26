//! The Mini window: every session on a card of its own, and Pip's face. Clicking a card shows that session's
//! detail; its expand button goes to it in the main window.

use crate::app::{App, MiniMsg, Msg};
use crate::mini::{self, Pill, Row};
use crate::ui::{self, icons, Ink, Look, Role, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, mouse_area, row, stack, Space};
use iced::{Alignment, Element, Length, Padding};

use super::companion::{motion, pip, pip_for};
use super::mini_detail::{composer, detail};
use super::mini_rows::{answers, asked_command, changes_words, review, session_mark, state_line};
use super::mini_start::start_form;

/// Pip's size in the Mini window's header, in pixels.
const PIP_SIZE: f32 = 28.0;
/// The gaps the counter and the "needs you" words take before them.
const COUNT_ROOM: f32 = 12.0;
const NEEDS_ROOM: f32 = 10.0;
/// The header's height.
const HEADER: f32 = 30.0;
/// How many other sessions the detail header offers, and how many the folded window stacks.
const TILES_MAX: usize = 4;
const STACK_MAX: usize = 3;
/// How wide the strip that resizes the window is.
const EDGE: f32 = 5.0;
const CARD_RADIUS: f32 = 12.0;
const MARK: f32 = 32.0;
const MARK_COMPACT: f32 = 22.0;
/// The gap between a card's mark and its words.
const MARK_GAP: f32 = 12.0;

/// The Mini window's contents: the list of sessions, one session's detail, or the New session form.
pub fn mini_window(app: &App) -> Element<'_, Msg> {
    let p = crate::theme::palette_of(&app.settings);
    let look = Look::new(p);
    let rows = mini::visible_rows(&app.panes, &app.mini_hidden);
    let hidden = app
        .panes
        .iter()
        .filter(|pane| app.mini_hidden.contains(&pane.snapshot.session.0))
        .count();
    let selected = app.mini.selected.filter(|session| {
        app.panes
            .iter()
            .any(|pane| pane.snapshot.session == *session)
    });
    let folded = app.settings.mini_folded;
    let header = if folded {
        folded_header(app, &look, &rows)
    } else {
        header(app, &look, &rows, selected)
    };
    let content = if folded {
        None
    } else if let Some(form) = &app.mini.start {
        Some(column![ui::scroll(&look, start_form(app, &look, form))])
    } else if let Some(session) = selected {
        Some(column![
            ui::scroll(&look, detail(app, &look, session)),
            composer(app, &look, session)
        ])
    } else {
        Some(column![ui::scroll(
            &look,
            session_list(app, &look, rows, hidden)
        )])
    };
    // The window has no title bar: its top, down to the content, is what it is moved by.
    let handle = mouse_area(
        container(container(header).center_y(Length::Fixed(HEADER))).padding(Padding {
            bottom: 0.0,
            top: if folded { 11.0 } else { ui::tokens::SP3 },
            ..Padding::from(ui::tokens::SP3)
        }),
    )
    .on_press(Msg::Mini(MiniMsg::Drag));
    let mut page = column![handle].spacing(ui::tokens::SP2);
    if let Some(content) = content {
        page = page.push(
            container(content.spacing(ui::tokens::SP3)).padding(Padding {
                top: 0.0,
                ..Padding::from(ui::tokens::SP3)
            }),
        );
    }
    let page = ui::region(p.chrome, page)
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![page, edges()];
    if app.show_mini_menu {
        layers = layers.push(options(app, &look, hidden));
    }
    layers.into()
}

/// The strips along the sides and the corners the window is resized by.
fn edges() -> Element<'static, Msg> {
    use iced::mouse::Interaction;
    use iced::window::Direction;
    let grip = |width: Length, height: Length, direction: Direction, pointer: Interaction| {
        mouse_area(Space::new().width(width).height(height))
            .on_press(Msg::Mini(MiniMsg::Resize(direction)))
            .interaction(pointer)
    };
    let edge = Length::Fixed(EDGE);
    let corner = |direction, pointer| grip(edge, edge, direction, pointer);
    column![
        row![
            corner(Direction::NorthWest, Interaction::ResizingDiagonallyDown),
            grip(
                Length::Fill,
                edge,
                Direction::North,
                Interaction::ResizingVertically
            ),
            corner(Direction::NorthEast, Interaction::ResizingDiagonallyUp),
        ],
        row![
            grip(
                edge,
                Length::Fill,
                Direction::West,
                Interaction::ResizingHorizontally
            ),
            Space::new().width(Length::Fill),
            grip(
                edge,
                Length::Fill,
                Direction::East,
                Interaction::ResizingHorizontally
            ),
        ]
        .height(Length::Fill),
        row![
            corner(Direction::SouthWest, Interaction::ResizingDiagonallyUp),
            grip(
                Length::Fill,
                edge,
                Direction::South,
                Interaction::ResizingVertically
            ),
            corner(Direction::SouthEast, Interaction::ResizingDiagonallyDown),
        ],
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn icon(
    look: &Look,
    icon: icons::Icon,
    tip: &'static str,
    on: bool,
    message: Msg,
) -> Element<'static, Msg> {
    ui::icon_btn(look, icon, tip, ui::IconSize::Sm, on, Some(message))
}

fn fold_button(look: &Look, folded: bool) -> Element<'static, Msg> {
    let chevron = if folded {
        icons::CHEVRON_DOWN
    } else {
        icons::CHEVRON_UP
    };
    let tip = if folded { "Unfold" } else { "Fold" };
    icon(look, chevron, tip, false, Msg::MiniToggleFold)
}

fn close_button(look: &Look) -> Element<'static, Msg> {
    icon(
        look,
        icons::CLOSE,
        "Close mini window",
        false,
        Msg::ToggleMini,
    )
}

/// The folded window: whose sessions are open, and what most wants looking at.
fn folded_header(app: &App, look: &Look, rows: &[Row]) -> Element<'static, Msg> {
    let shown = rows.iter().take(STACK_MAX).collect::<Vec<_>>();
    let chrome = look.p.chrome;
    let step = 14.0;
    let mut marks = stack![Space::new()
        .width(Length::Fixed(
            24.0 + step * shown.len().saturating_sub(1) as f32
        ))
        .height(Length::Fixed(28.0))];
    for (at, row) in shown.iter().enumerate() {
        let mark = session_mark(look, row.kind, app.settings.theme, 24.0);
        let ringed = ui::plate::plate(mark, chrome, 9.0).padding(2);
        marks = marks.push(container(ringed).padding(Padding::ZERO.left(step * at as f32)));
    }
    let mut line = row![].align_y(Alignment::Center);
    if !shown.is_empty() {
        line = line.push(marks).push(Space::new().width(ui::tokens::SP2));
    }
    let needs = mini::waiting(rows);
    let working = rows.iter().filter(|row| row.pill == Pill::Working).count();
    let (count, ink, pill) = if needs > 0 {
        (
            format!("{needs} needs you"),
            Ink::Needs,
            Some(Pill::NeedsYou),
        )
    } else if working > 0 {
        (format!("{working} working"), Ink::Text, Some(Pill::Working))
    } else if rows.is_empty() {
        ("No sessions open".to_string(), Ink::Text2, None)
    } else {
        (
            crate::home_summary::many(rows.len(), "session"),
            Ink::Text,
            None,
        )
    };
    line = line.push(ui::line(look, Role::Secondary, ink, count).font(ui::fonts::ui_medium()));
    let first = pill.and_then(|pill| rows.iter().find(|row| row.pill == pill));
    line = match first {
        Some(first) => line.push(ui::fill_line(
            look,
            Role::Secondary,
            Ink::Text2,
            format!(" · {}", first.title),
        )),
        None => line.push(Space::new().width(Length::Fill)),
    };
    line.push(fold_button(look, true))
        .push(close_button(look))
        .into()
}

/// The one-line header of whichever page shows.
fn header(
    app: &App,
    look: &Look,
    rows: &[Row],
    selected: Option<SessionId>,
) -> Element<'static, Msg> {
    let mut line = row![].spacing(ui::tokens::SP1).align_y(Alignment::Center);
    let in_form = app.mini.start.is_some();
    let face = app
        .settings
        .companion
        .then(|| (pip_for(app, std::time::Instant::now()), motion(app).calm()));
    let listing = !in_form && selected.is_none();
    if !listing {
        line = line.push(icon(
            look,
            icons::CHEVRON_LEFT,
            "Back to all sessions",
            false,
            Msg::MiniSelect(None),
        ));
        if in_form {
            line = line.push(ui::t(look, Role::SectionTitle, "New session"));
            if let Some(face) = face {
                line = line.push(pip(face.0, face.1, PIP_SIZE));
            }
        }
    } else {
        let needs = mini::waiting(rows);
        line = line.push(list_name(look, rows.len(), needs, face));
    }
    if selected.is_some() {
        let mut tiles = row![].spacing(6);
        for row in rows
            .iter()
            .filter(|row| {
                app.panes
                    .get(row.pane)
                    .is_some_and(|pane| Some(pane.snapshot.session) != selected)
            })
            .take(TILES_MAX)
        {
            let session = app.panes[row.pane].snapshot.session;
            let area = mouse_area(session_mark(look, row.kind, app.settings.theme, 24.0))
                .on_press(Msg::MiniSelect(Some(session)))
                .interaction(iced::mouse::Interaction::Pointer);
            let tile = ui::focus::stop(area).press(move || vec![Msg::MiniSelect(Some(session))]);
            tiles = tiles.push(ui::tip_on(look, tile, row.title.clone()));
        }
        line = line.push(container(tiles).padding(Padding::ZERO.left(ui::tokens::SP1)));
    }
    if !listing {
        line = line.push(Space::new().width(Length::Fill));
    }
    if let Some(pane) = selected.and_then(|session| {
        app.panes
            .iter()
            .position(|pane| pane.snapshot.session == session)
    }) {
        line = line.push(icon(
            look,
            icons::MAXIMIZE,
            "Open in Dawsha",
            false,
            Msg::MiniFocus(pane),
        ));
    } else if !in_form {
        line = line.push(icon(
            look,
            icons::PLUS,
            "Start a session",
            false,
            Msg::MiniNew,
        ));
    }
    if listing {
        line = line.push(icon(
            look,
            icons::MORE,
            "Window options",
            app.show_mini_menu,
            Msg::MiniToggleMenu,
        ));
    }
    line.push(fold_button(look, false))
        .push(close_button(look))
        .into()
}

/// The list's title and counts. In a narrow window Pip leaves first, then the "needs you" words, so the buttons stay.
fn list_name(
    look: &Look,
    count: usize,
    needs: usize,
    face: Option<(crate::ui::pip::Pip, super::companion::Motion)>,
) -> Element<'static, Msg> {
    let look = *look;
    iced::widget::responsive(move |size| {
        let words = format!("{needs} needs you");
        let mut room = size.width
            - ui::text_width("Sessions", Role::PageTitle, None)
            - ui::text_width(&count.to_string(), Role::PageTitle, None)
            - COUNT_ROOM;
        let mut line = row![
            ui::t(&look, Role::PageTitle, "Sessions"),
            ui::tc(&look, Role::PageTitle, Ink::Text2, count.to_string()).font(ui::fonts::ui())
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
        if needs > 0 {
            room -= ui::text_width(&words, Role::Secondary, None) + NEEDS_ROOM;
            if room >= 0.0 {
                line = line.push(ui::line(&look, Role::Secondary, Ink::Needs, words));
            }
        }
        if let Some(face) = face.filter(|_| room >= PIP_SIZE + ui::tokens::SP2) {
            line = line.push(pip(face.0, face.1, PIP_SIZE));
        }
        line.into()
    })
    .height(Length::Shrink)
    .into()
}

fn options(app: &App, look: &Look, hidden: usize) -> Element<'static, Msg> {
    let toggle = |label: &'static str, on: bool, message: Msg| {
        let state = if on { "On" } else { "Off" }.to_string();
        ui::menu_item(
            look,
            ui::Lead::None,
            label,
            Some(state),
            false,
            Some(message),
        )
    };
    let mut entries = vec![
        ui::menu_group(look, "Window options"),
        toggle(
            "Compact view",
            app.settings.mini_compact,
            Msg::MiniToggleCompact,
        ),
        toggle(
            "Show idle sessions",
            app.settings.mini_idle_open,
            Msg::MiniToggleIdle,
        ),
        toggle(
            "Sound",
            app.settings.notification_sound,
            Msg::MiniToggleSound,
        ),
    ];
    // Nothing to show again, so no entry for it.
    if hidden > 0 {
        let noun = if hidden == 1 { "session" } else { "sessions" };
        entries.push(ui::menu_item(
            look,
            ui::Lead::None,
            format!("Show {hidden} hidden {noun}"),
            None,
            false,
            Some(Msg::MiniUnhide),
        ));
    }
    ui::popup_layer(
        ui::menu(look, 220.0, entries),
        ui::Anchor::TopEnd(ui::tokens::SP2),
        Msg::MiniToggleMenu,
    )
}

/// The keys of the things in the list that are no session: they only need to differ from each other.
const NEEDS_KEY: u64 = u64::MAX;
const WORKING_KEY: u64 = u64::MAX - 1;
const IDLE_KEY: u64 = u64::MAX - 2;
const HIDDEN_KEY: u64 = u64::MAX - 3;

fn session_list(app: &App, look: &Look, rows: Vec<Row>, hidden: usize) -> Element<'static, Msg> {
    let mut list: Vec<(u64, Element<'static, Msg>)> = Vec::new();
    if rows.is_empty() {
        let words = if hidden > 0 {
            "No sessions shown"
        } else {
            "No sessions open"
        };
        let empty = column![
            ui::tc(look, Role::Body, Ink::Text2, words),
            ui::btn(look, ui::Kind::Primary, "New session")
                .icon(icons::PLUS)
                .size(ui::Size::Sm)
                .on_press(Msg::MiniNew),
        ]
        .spacing(ui::tokens::SP3)
        .align_x(Alignment::Center);
        list.push((
            NEEDS_KEY,
            container(empty)
                .center_x(Length::Fill)
                .padding([ui::tokens::SP7, ui::tokens::SP3])
                .into(),
        ));
    }
    let (idle, busy): (Vec<Row>, Vec<Row>) = rows
        .into_iter()
        .partition(|row| matches!(row.pill, Pill::Idle | Pill::Ended));
    let (needs, working): (Vec<Row>, Vec<Row>) =
        busy.into_iter().partition(|row| row.pill == Pill::NeedsYou);
    // With nothing else on the list the idle sessions always show, so there is nothing to fold.
    let alone = needs.is_empty() && working.is_empty();
    let open = alone || app.settings.mini_idle_open;
    let compact = app.settings.mini_compact;
    for (key, title, group) in [
        (NEEDS_KEY, "Needs you", needs),
        (WORKING_KEY, "Working", working),
        (IDLE_KEY, "Idle", idle),
    ] {
        if group.is_empty() {
            continue;
        }
        let folds = key == IDLE_KEY && !alone;
        // The compact list names no group, but a folded one still needs the way to open it.
        if !compact || (folds && !open) {
            list.push((
                key,
                group_head(look, title, group.len(), folds.then_some(open)),
            ));
        }
        if folds && !open {
            continue;
        }
        for row in group {
            if let Some(card) = card(app, look, row) {
                list.push(card);
            }
        }
    }
    if hidden > 0 {
        let line = row![
            ui::tc(
                look,
                Role::Secondary,
                Ink::Text3,
                format!("{hidden} hidden")
            ),
            ui::btn(look, ui::Kind::Ghost, "Show")
                .size(ui::Size::Xs)
                .on_press(Msg::MiniUnhide),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center)
        .padding([0.0, ui::tokens::SP1]);
        list.push((HIDDEN_KEY, line.into()));
    }
    ui::glide::glide(ui::tokens::SP2, list)
}

/// A group's name and how many sessions it holds. `open` is given for the group that folds.
fn group_head(
    look: &Look,
    title: &'static str,
    count: usize,
    open: Option<bool>,
) -> Element<'static, Msg> {
    let ink = if title == "Needs you" {
        Ink::Needs
    } else {
        Ink::Text2
    };
    let mut line = row![].spacing(6).align_y(Alignment::Center);
    if let Some(open) = open {
        let chevron = if open {
            icons::CHEVRON_DOWN
        } else {
            icons::CHEVRON_RIGHT
        };
        line = line.push(ui::icon_sized(chevron, 12.0, look.p.text3));
    }
    let line = line
        .push(ui::line(look, Role::Secondary, ink, title).font(ui::fonts::ui_medium()))
        .push(ui::line(
            look,
            Role::Secondary,
            Ink::Text3,
            count.to_string(),
        ));
    let padding = Padding {
        top: ui::tokens::SP_H,
        right: ui::tokens::SP1,
        bottom: 0.0,
        left: ui::tokens::SP1,
    };
    if open.is_none() {
        return container(line).padding(padding).into();
    }
    ui::press::press(line)
        .width(Length::Fill)
        .padding(padding)
        .ring(ui::tokens::R_CONTROL)
        .key("mini-idle")
        .on_press(Msg::MiniToggleIdle)
        .words(look.p.text2, look.p.text)
        .into()
}

/// A card's surface: the whole of it opens the session's detail.
fn surface(
    look: &Look,
    content: impl Into<Element<'static, Msg>>,
    padding: [f32; 2],
    session: u64,
) -> Element<'static, Msg> {
    let (fill, over, ink) = (look.p.surface, ui::plate::lifted(look), look.p.text);
    ui::press::press(content)
        .row()
        .width(Length::Fill)
        .padding(padding)
        .key(("mini-card", session))
        .on_press(Msg::MiniSelect(Some(SessionId(session))))
        .filled(Some(fill), over, ink, CARD_RADIUS)
        .into()
}

/// `card` with `actions` at its end while the pointer is on it, `top` below its upper edge.
fn hovered(
    look: &Look,
    card: Element<'static, Msg>,
    actions: Element<'static, Msg>,
    top: f32,
    right: f32,
) -> Element<'static, Msg> {
    let over = ui::plate::lifted(look);
    let actions = ui::plate::plate(actions, over, ui::tokens::R_CONTROL);
    let layer = container(actions)
        .align_right(Length::Fill)
        .padding(Padding {
            top,
            right,
            bottom: 0.0,
            left: 0.0,
        });
    iced::widget::hover(card, layer)
}

fn name(look: &Look, title: String, role: Role) -> Element<'static, Msg> {
    ui::fill_line(look, role, Ink::Text, title)
}

/// One session of the list, with the key that follows it when it changes group.
fn card(app: &App, look: &Look, session: Row) -> Option<(u64, Element<'static, Msg>)> {
    let pane = app.panes.get(session.pane)?;
    let id = pane.snapshot.session;
    let session = Row {
        progress: mini::progress_of(
            app.todo_feed.get(&id),
            app.todo_plans.get(&id).map(Vec::as_slice),
        ),
        changes: crate::app::live_info::pane_changes(app, pane),
        ..session
    };
    let prompt = mini::permission_prompt(pane);
    let element = if app.settings.mini_compact {
        compact_card(app, look, &session, id.0, prompt)
    } else {
        full_card(app, look, &session, pane, prompt)
    };
    Some((id.0, element))
}

fn hide_button(look: &Look, pane: usize) -> Element<'static, Msg> {
    icon(
        look,
        icons::MINUS,
        "Hide from Mini",
        false,
        Msg::MiniHide(pane),
    )
}

fn open_button(look: &Look, pane: usize) -> Element<'static, Msg> {
    icon(
        look,
        icons::MAXIMIZE,
        "Open in Dawsha",
        false,
        Msg::MiniFocus(pane),
    )
}

/// The compact card: the mark, the name and the state. Its buttons come with the pointer.
fn compact_card(
    app: &App,
    look: &Look,
    session: &Row,
    id: u64,
    prompt: Option<String>,
) -> Element<'static, Msg> {
    let tone = match session.pill {
        Pill::NeedsYou => Tone::Needs,
        Pill::Working => Tone::Accent,
        Pill::Idle | Pill::Ended => Tone::Muted,
    };
    let line = row![
        session_mark(look, session.kind, app.settings.theme, MARK_COMPACT),
        name(look, session.title.clone(), Role::CardTitle),
        ui::chip(look, tone, session.pill.label()).size(ui::ChipSize::Sm),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    let card = surface(look, line, [6.0, 10.0], id);
    let actions: Element<'static, Msg> = match prompt {
        Some(prompt) => answers(look, id, prompt).into(),
        None if session.pill == Pill::NeedsYou => open_button(look, session.pane),
        None => row![
            hide_button(look, session.pane),
            open_button(look, session.pane)
        ]
        .spacing(ui::tokens::SP1)
        .into(),
    };
    hovered(look, card, actions, 5.0, 8.0)
}

fn full_card(
    app: &App,
    look: &Look,
    session: &Row,
    pane: &crate::pane::Pane,
    prompt: Option<String>,
) -> Element<'static, Msg> {
    let id = pane.snapshot.session.0;
    let needs = session.pill == Pill::NeedsYou;
    let said = state_line(app, session, pane, prompt.as_deref());
    let ink = if needs { Ink::Needs } else { Ink::Text2 };
    let mut state = row![].spacing(6).align_y(Alignment::Center);
    if session.pill == Pill::Working {
        state = state.push(ui::spinner::working(look));
    }
    state = state.push(ui::fill_line(look, Role::Secondary, ink, said));
    let mut words = column![name(look, session.title.clone(), Role::SectionTitle), state]
        .spacing(ui::tokens::SP_H)
        .width(Length::Fill);
    if let Some((done, total)) = session.progress {
        let counted = row![
            ui::line(
                look,
                Role::Secondary,
                Ink::Accent,
                format!("{done}/{total}")
            )
            .font(ui::fonts::ui_semi()),
            ui::line(look, Role::Secondary, Ink::Text2, "Plan"),
        ]
        .spacing(ui::tokens::SP1);
        words = words
            .push(container(counted).padding(Padding::ZERO.top(ui::tokens::SP1)))
            .push(
                container(ui::bar::thin(look, done as f32 / total.max(1) as f32))
                    .padding(Padding::ZERO.top(ui::tokens::SP1)),
            );
    }
    let mut top = row![
        session_mark(look, session.kind, app.settings.theme, MARK),
        words,
    ]
    .spacing(MARK_GAP);
    if !needs {
        // The room of the button that comes with the pointer, so it never covers the name.
        top = top.push(Space::new().width(Length::Fixed(ui::tokens::H_SM)));
    }
    let top = top.push(open_button(look, session.pane));
    let mut body = column![top];
    if let Some(prompt) = prompt {
        let command = asked_command(pane, &prompt);
        let well = ui::well_card(
            look,
            ui::mono_block::<Msg>(look, Ink::Text, command),
            ui::tokens::R_CONTROL,
        )
        .padding([ui::tokens::SP2, 10.0]);
        let answered = answers(look, id, prompt).push(
            ui::btn(look, ui::Kind::Ghost, "Open in Dawsha")
                .size(ui::Size::Xs)
                .on_press(Msg::MiniFocus(session.pane)),
        );
        body = body
            .push(container(well).padding(Padding::ZERO.top(10)))
            .push(container(answered).padding(Padding::ZERO.top(10)));
    }
    let changed = session
        .changes
        .filter(|_| session.kind.agent().is_some() && !needs);
    if let Some((files, added, removed)) = changed {
        let foot = row![
            ui::fill_line(
                look,
                Role::Secondary,
                Ink::Text2,
                changes_words(files, added, removed)
            ),
            review(look, id),
        ]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
        body = body.push(container(foot).padding(Padding {
            top: 6.0,
            left: MARK + MARK_GAP,
            ..Padding::ZERO
        }));
    }
    let card = surface(look, body, [10.0, ui::tokens::SP3], id);
    if needs {
        return card;
    }
    let beside = ui::tokens::SP3 + ui::tokens::H_SM + MARK_GAP;
    hovered(look, card, hide_button(look, session.pane), 10.0, beside)
}
