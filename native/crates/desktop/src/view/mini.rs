//! The Mini window: every session with its status chip, and Pip's face. Clicking a row shows that
//! session's detail; Open in Dawsha goes to it in the main window.

use crate::app::{App, MiniMsg, Msg};
use crate::mini::{self, Pill, Row};
use crate::settings::Theme;
use crate::ui::{self, Ink, Lead, Look, Role, Tone};
use dawsha_core::ids::SessionId;
use iced::widget::{column, container, mouse_area, row, stack, Column, Space};
use iced::{Element, Length, Padding};

use super::companion::{motion, pip, pip_for};
use super::home_marks::agent_mark;
use super::mini_detail::{composer, detail};
use super::mini_rows::{row_details, with_pull};
use super::mini_start::start_form;

/// Pip's size in the Mini window's header, in pixels.
const PIP_SIZE: f32 = 28.0;
/// The room the counter and a chip take around their words, with the gap before each.
const COUNT_ROOM: f32 = 20.0;
const CHIP_ROOM: f32 = 28.0;
/// How many other sessions the detail header offers.
const TILES_MAX: usize = 4;
/// The group of the sessions that wait for an answer.
const NEEDS: &str = "Needs you";
/// How wide the strip that resizes the window is.
const EDGE: f32 = 5.0;
/// Where a row's title starts, so Review lines up under it.
const REVIEW_INSET: f32 = 40.0;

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
    let header = header(app, &look, &rows, selected);
    let content = if app.settings.mini_folded {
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
    let handle = mouse_area(container(header).padding(Padding {
        bottom: 0.0,
        ..Padding::from(ui::tokens::SP3)
    }))
    .on_press(Msg::Mini(MiniMsg::Drag));
    let mut page = column![handle].spacing(ui::tokens::SP3);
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

/// The one-line header of whichever page shows.
fn header(
    app: &App,
    look: &Look,
    rows: &[Row],
    selected: Option<SessionId>,
) -> Element<'static, Msg> {
    let icon = |icon, tip: &'static str, on: bool, message: Msg| {
        ui::icon_btn(look, icon, tip, ui::IconSize::Sm, on, Some(message))
    };
    let mut line = row![]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
    let in_form = app.mini.start.is_some();
    let face = app
        .settings
        .companion
        .then(|| (pip_for(app, std::time::Instant::now()), motion(app).calm()));
    let listing = !in_form && selected.is_none();
    if !listing {
        line = line.push(icon(
            ui::icons::CHEVRON_LEFT,
            "Back to all sessions",
            false,
            Msg::MiniSelect(None),
        ));
        if in_form {
            line = line.push(ui::t(look, Role::SectionTitle, "New session"));
        }
        if let Some(face) = face {
            line = line.push(pip(face.0, face.1, PIP_SIZE));
        }
    } else {
        let needs = rows.iter().filter(|row| row.pill == Pill::NeedsYou).count();
        line = line.push(list_name(look, rows.len(), needs, face));
    }
    if selected.is_some() {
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
            let area = mouse_area(agent_mark(look, row.kind, app.settings.theme))
                .on_press(Msg::MiniSelect(Some(session)))
                .interaction(iced::mouse::Interaction::Pointer);
            let tile = ui::focus::stop(area).press(move || vec![Msg::MiniSelect(Some(session))]);
            line = line.push(ui::tip_on(look, tile, row.title.clone()));
        }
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
            ui::icons::PANEL_RIGHT,
            "Open in Dawsha",
            false,
            Msg::MiniFocus(pane),
        ));
    } else if !in_form {
        line = line.push(icon(
            ui::icons::PLUS,
            "Start a session",
            false,
            Msg::MiniNew,
        ));
    }
    line = line.push(icon(
        ui::icons::BELL,
        if app.settings.notification_sound {
            "Sound on"
        } else {
            "Sound off"
        },
        app.settings.notification_sound,
        Msg::MiniToggleSound,
    ));
    if selected.is_none() && !in_form {
        line = line.push(icon(
            ui::icons::MORE,
            "Window options",
            app.show_mini_menu,
            Msg::MiniToggleMenu,
        ));
    }
    let folded = app.settings.mini_folded;
    line.push(icon(
        if folded {
            ui::icons::CHEVRON_DOWN
        } else {
            ui::icons::CHEVRON_UP
        },
        if folded { "Unfold" } else { "Fold" },
        false,
        Msg::MiniToggleFold,
    ))
    .push(icon(
        ui::icons::CLOSE,
        "Close mini window",
        false,
        Msg::ToggleMini,
    ))
    .into()
}

/// The list's title and counts. In a narrow window Pip leaves first, then the "needs you" chip, so the buttons stay.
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
            - ui::text_width("Sessions", Role::SectionTitle, None)
            - ui::text_width(&count.to_string(), Role::Caption, None)
            - COUNT_ROOM;
        let mut line = row![
            ui::t(&look, Role::SectionTitle, "Sessions"),
            ui::counter(&look, Tone::Muted, count.to_string())
        ]
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center);
        if needs > 0 {
            room -= ui::text_width(&words, Role::Caption, None) + CHIP_ROOM;
            if room >= 0.0 {
                line = line.push(ui::chip(&look, Tone::Needs, words).size(ui::ChipSize::Sm));
            }
        }
        if let Some(face) = face.filter(|_| room >= PIP_SIZE) {
            line = line.push(pip(face.0, face.1, PIP_SIZE));
        }
        line.into()
    })
    .height(Length::Shrink)
    .into()
}

fn options(app: &App, look: &Look, hidden: usize) -> Element<'static, Msg> {
    let mut entries = vec![
        ui::menu_group(look, "Window options"),
        ui::menu_item(
            look,
            ui::Lead::None,
            "Compact view",
            None,
            app.settings.mini_compact,
            Some(Msg::MiniToggleCompact),
        ),
        ui::menu_item(
            look,
            ui::Lead::None,
            "Show idle sessions",
            None,
            app.settings.mini_idle_open,
            Some(Msg::MiniToggleIdle),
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

fn session_list(app: &App, look: &Look, rows: Vec<Row>, hidden: usize) -> Element<'static, Msg> {
    let mut list: Column<'static, Msg> = Column::new().spacing(2);
    if rows.is_empty() {
        list = list
            .push(ui::empty_line(
                look,
                if hidden > 0 {
                    "No sessions shown"
                } else {
                    "No sessions open"
                },
            ))
            .push(Space::new().height(ui::tokens::SP3))
            .push(
                ui::btn(look, ui::Kind::Primary, "New session")
                    .icon(ui::icons::PLUS)
                    .on_press(Msg::MiniNew),
            );
    }
    let (idle, busy): (Vec<Row>, Vec<Row>) = rows
        .into_iter()
        .partition(|row| matches!(row.pill, Pill::Idle | Pill::Ended));
    let (needs, working): (Vec<Row>, Vec<Row>) =
        busy.into_iter().partition(|row| row.pill == Pill::NeedsYou);
    // With nothing else on the list the idle sessions always show, so there is nothing to fold.
    let alone = needs.is_empty() && working.is_empty();
    let open = alone || app.settings.mini_idle_open;
    for (title, group, folds) in [
        (NEEDS, needs, false),
        ("Working", working, false),
        ("Idle", idle, !alone),
    ] {
        if group.is_empty() {
            continue;
        }
        let count = group.len();
        list = list.push(if folds {
            ui::fold_head(look, title, count, open, None, Msg::MiniToggleIdle)
        } else {
            group_name(look, title, count)
        });
        if folds && !open {
            continue;
        }
        for row in group {
            list = list.push(listed(app, look, row));
        }
    }
    if hidden > 0 {
        list = list.push(
            row![
                ui::tc(look, Role::Caption, Ink::Text3, format!("{hidden} hidden")),
                ui::btn(look, ui::Kind::Ghost, "Show")
                    .size(ui::Size::Sm)
                    .on_press(Msg::MiniUnhide),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        );
    }
    list.into()
}

/// A group's name and how many sessions it holds.
fn group_name(look: &Look, title: &'static str, count: usize) -> Element<'static, Msg> {
    let ink = if title == NEEDS {
        Ink::Needs
    } else {
        Ink::Text
    };
    row![
        ui::line(look, Role::Label, ink, title),
        ui::line(look, Role::Secondary, Ink::Text3, count.to_string()),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center)
    .padding([ui::tokens::SP1, 0.0])
    .into()
}

/// One session of the list with what it is doing.
fn listed(app: &App, look: &Look, row: Row) -> Element<'static, Msg> {
    let pane = app.panes.get(row.pane);
    let todo = pane.and_then(|pane| app.todo_feed.get(&pane.snapshot.session));
    let plan = pane
        .and_then(|pane| app.todo_plans.get(&pane.snapshot.session))
        .map(Vec::as_slice);
    let prompt = pane.and_then(mini::permission_prompt);
    let session_id = pane.map(|pane| pane.snapshot.session.0);
    let state = pane.map(crate::app::sidebar::pane_state);
    let details = with_pull(app, &row, session_id, row_details(todo, plan, state));
    session_row(look, row, details, prompt, session_id, app.settings.theme)
}

fn session_row(
    look: &Look,
    session: Row,
    details: Option<String>,
    prompt: Option<String>,
    session_id: Option<u64>,
    theme: Theme,
) -> Element<'static, Msg> {
    let tone = match session.pill {
        Pill::NeedsYou => Tone::Needs,
        Pill::Working => Tone::Accent,
        Pill::Idle | Pill::Ended => Tone::Muted,
    };
    let mut row = ui::list_row(look, session.title.clone())
        .light()
        .lead(Lead::Element(agent_mark(look, session.kind, theme)))
        .trailing(ui::chip(look, tone, session.pill.label()).size(ui::ChipSize::Sm));
    let mut below = None;
    if let (Some(prompt), Some(session_id)) = (prompt, session_id) {
        let answers = row![
            ui::btn(look, ui::Kind::Primary, "Allow")
                .consent((session_id, prompt.as_str()))
                .size(ui::Size::Sm)
                .on_press(Msg::NotifyActivated(crate::notify_toast::Activation {
                    session: session_id,
                    answer: Some(true),
                    prompt: Some(prompt.clone()),
                })),
            ui::btn(look, ui::Kind::Default, "Deny")
                .size(ui::Size::Sm)
                .on_press(Msg::NotifyActivated(crate::notify_toast::Activation {
                    session: session_id,
                    answer: Some(false),
                    prompt: Some(prompt),
                })),
        ]
        .spacing(ui::tokens::SP1);
        below = Some(Element::from(answers));
    } else if session.pill != Pill::NeedsYou {
        let hide = ui::icon_btn(
            look,
            ui::icons::MINUS,
            "Hide from Mini",
            ui::IconSize::Sm,
            false,
            Some(Msg::MiniHide(session.pane)),
        );
        let actions = row![
            ui::icon_btn(
                look,
                ui::icons::PANEL_RIGHT,
                "Open in Dawsha",
                ui::IconSize::Sm,
                false,
                Some(Msg::MiniFocus(session.pane))
            ),
            hide
        ]
        .spacing(ui::tokens::SP1)
        .wrap();
        row = row.trailing(actions);
    }
    if let Some(session_id) = session_id {
        row = row.on_press(Msg::MiniSelect(Some(SessionId(session_id))));
    }
    if let Some(details) = details {
        row = row.secondary(details);
    }
    let review =
        session_id.filter(|_| session.kind.agent().is_some() && session.pill != Pill::NeedsYou);
    if let Some(session_id) = review {
        below = Some(
            ui::btn(look, ui::Kind::Ghost, "Review")
                .size(ui::Size::Sm)
                .on_press(Msg::MiniReview(SessionId(session_id)))
                .into(),
        );
    }
    let Some(below) = below else {
        return row.into();
    };
    column![
        row,
        iced::widget::container(below).padding(iced::Padding {
            left: REVIEW_INSET - ui::tokens::SP3 + 2.0,
            ..iced::Padding::ZERO
        })
    ]
    .spacing(2)
    .into()
}
