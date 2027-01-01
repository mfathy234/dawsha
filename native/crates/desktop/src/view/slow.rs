//! The What is slow page: a heading made from the measurements, what was waited for, and the processor now.

use super::home_marks::agent_mark;
use crate::app::slow::{Ask, SlowMsg};
use crate::app::{App, Msg};
use crate::slow::cpu::Use;
use crate::slow::report::{duration, Period, Source, Wait, Waiting};
use crate::theme::Palette;
use crate::ui::segmented::SegStyle;
use crate::ui::{self, icons, Ink, Kind, Look, Role};
use dawsha_core::ids::SessionId;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, row, stack, Space};
use iced::{Color, Element, Length, Padding};

const WIDTH: f32 = 980.0;
const BAR: f32 = 190.0;
const VALUE: f32 = 70.0;
const ACTIONS: f32 = 230.0;
const ICON: f32 = 22.0;
const ROW: f32 = 67.0;
const HEADING: f32 = 24.0;

fn send(message: SlowMsg) -> Msg {
    Msg::Slow(message)
}

#[allow(clippy::too_many_arguments)]
fn line<'a>(
    look: &Look,
    mark: Element<'a, Msg>,
    title: String,
    sub: String,
    part: Option<(f32, Color)>,
    value: String,
    actions: Vec<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    let words = column![
        ui::line(look, Role::CardTitle, Ink::Text, title),
        ui::line(look, Role::Secondary, Ink::Text2, sub),
    ]
    .spacing(ui::tokens::SP_H);
    let measure = match part {
        Some((part, color)) => ui::meter(look, part, color, BAR),
        None => Space::new().width(Length::Fixed(BAR)).into(),
    };
    let actions = actions
        .into_iter()
        .fold(row![].spacing(ui::tokens::SP2), |held, action| {
            held.push(action)
        })
        .align_y(Vertical::Center);
    let content = row![
        container(mark).center_x(Length::Fixed(ICON)),
        container(words).width(Length::Fill).clip(true),
        measure,
        container(ui::line(look, Role::CardTitle, Ink::Text, value))
            .width(Length::Fixed(VALUE))
            .align_x(Horizontal::Right),
        container(actions)
            .width(Length::Fixed(ACTIONS))
            .align_x(Horizontal::Right),
    ]
    .spacing(ui::tokens::SP4)
    .align_y(Vertical::Center);
    column![
        ui::seam(look),
        container(content)
            .height(Length::Fixed(ROW))
            .padding(Padding::from([0.0, ui::tokens::SP1]))
            .align_y(Vertical::Center),
    ]
    .into()
}

fn act<'a>(look: &Look, kind: Kind, words: impl Into<String>, message: Msg) -> Element<'a, Msg> {
    ui::btn(look, kind, words.into())
        .size(ui::Size::Md)
        .on_press(message)
        .into()
}

fn wait_row<'a>(app: &App, look: &Look, wait: &Wait, longest: u64) -> Element<'a, Msg> {
    let icon = match wait.source {
        Source::Hook => icons::PLUG,
        Source::Check => icons::CHECK,
        Source::Server => icons::TOOL_MCP,
    };
    let actions = match app.slow.done.get(&wait.key) {
        Some((done, _)) => vec![
            ui::line(look, Role::Secondary, Ink::Done, *done).into(),
            act(
                look,
                Kind::Ghost,
                "Undo",
                send(SlowMsg::Undo(wait.key.clone())),
            ),
        ],
        None => wait
            .actions
            .iter()
            .map(|action| {
                let ask = Ask::Change(wait.key.clone(), action.clone());
                act(look, Kind::Default, action.button, send(SlowMsg::Ask(ask)))
            })
            .collect(),
    };
    line(
        look,
        ui::icon_ink(look, icon, ui::tokens::ICON_MD, Ink::Text2),
        wait.title.clone(),
        wait.sub.clone(),
        wait.ms
            .map(|ms| (ms as f32 / longest.max(1) as f32, look.p.needs)),
        wait.ms.map(duration).unwrap_or_default(),
        actions,
    )
}

/// How long ago a FILETIME was, in words.
fn ago(filetime: u64) -> String {
    let unix_ms = (filetime / 10_000) as i64 - 11_644_473_600_000;
    let minutes = (chrono::Utc::now().timestamp_millis() - unix_ms).max(0) / 60_000;
    match minutes {
        0 => "just now".into(),
        1 => "1 minute ago".into(),
        2..=59 => format!("{minutes} minutes ago"),
        60..=119 => "1 hour ago".into(),
        _ => format!("{} hours ago", minutes / 60),
    }
}

struct Named {
    title: String,
    agent: &'static str,
    kind: crate::pane::Kind,
    pid: u32,
}

fn named(app: &App, session: SessionId) -> Option<Named> {
    let index = app
        .panes
        .iter()
        .position(|p| p.snapshot.session == session)?;
    let pane = app.panes.get(index)?;
    let title = crate::app::sidebar::sessions(app)
        .into_iter()
        .find(|entry| entry.pane == index)
        .map_or_else(|| pane.name.clone(), |entry| entry.title);
    Some(Named {
        title,
        agent: pane.kind.label(),
        kind: pane.kind,
        pid: pane.launch.as_ref().map_or(0, |launch| launch.pid),
    })
}

fn use_row<'a>(app: &App, look: &Look, used: &Use) -> Option<Element<'a, Msg>> {
    let share = used.share();
    let part = Some(((share / 100.0) as f32, look.p.working));
    let value = format!("{share:.0}%");
    let icon = |icon| ui::icon_ink(look, icon, ui::tokens::ICON_MD, Ink::Text2);
    let open = |session| act(look, Kind::Ghost, "Open", send(SlowMsg::Open(session)));
    Some(match used {
        Use::Session(session, _) => {
            let named = named(app, *session)?;
            line(
                look,
                agent_mark(look, named.kind, app.settings.theme),
                named.title,
                named.agent.to_string(),
                part,
                value,
                vec![open(*session)],
            )
        }
        Use::Program {
            session,
            process,
            name,
            started,
            ..
        } => {
            let named = named(app, *session)?;
            let when = ago(*started);
            let ask = Ask::Stop {
                root: named.pid,
                process: *process,
                name: name.clone(),
                says: format!(
                    "{} started it {when}. It and what it started stop now; unsaved work in it is lost.",
                    named.title
                ),
            };
            line(
                look,
                icon(icons::TERMINAL),
                name.clone(),
                format!("Started by {}, {when}", named.title),
                part,
                value,
                vec![act(
                    look,
                    Kind::DangerQuiet,
                    format!("Stop {name}"),
                    send(SlowMsg::Ask(ask)),
                )],
            )
        }
        Use::Models(_) => line(
            look,
            icon(icons::TERMINAL),
            "Local models".into(),
            crate::system_words::on("Model server on this PC", "Model server on this Mac").into(),
            part,
            value,
            Vec::new(),
        ),
        Use::Dawsha(_) => line(
            look,
            icon(icons::PANEL_RIGHT),
            "Dawsha itself".into(),
            "Window, terminals and companion".into(),
            part,
            value,
            Vec::new(),
        ),
    })
}

fn section<'a>(look: &Look, words: &'static str) -> Element<'a, Msg> {
    container(ui::line(look, Role::SectionTitle, Ink::Text, words))
        .padding(Padding {
            bottom: ui::tokens::SP2,
            ..Padding::ZERO
        })
        .into()
}

fn quiet<'a>(look: &Look, words: &'static str) -> Element<'a, Msg> {
    column![
        ui::seam(look),
        container(ui::line(look, Role::Body, Ink::Text3, words))
            .height(Length::Fixed(ROW))
            .align_y(Vertical::Center),
    ]
    .into()
}

fn head<'a>(app: &App, look: &Look, waiting: Option<&Waiting>) -> Element<'a, Msg> {
    let (heading, words) = waiting.map_or_else(
        || ("Looking at what was slow".to_string(), String::new()),
        |waiting| (waiting.heading.clone(), waiting.words.clone()),
    );
    let periods = [
        (Period::Now, "Now"),
        (Period::Today, "Today"),
        (Period::Week, "This week"),
    ]
    .map(|(period, label)| {
        ui::segment(
            label,
            app.slow.period == period,
            send(SlowMsg::Period(period)),
        )
    });
    let title = column![
        ui::t(look, Role::PageTitle, heading).size(HEADING),
        ui::t(look, Role::Body, words).color(look.p.text2),
    ]
    .spacing(ui::tokens::SP1);
    row![
        container(title).width(Length::Fill),
        ui::segmented(look, SegStyle::Quiet, false, periods.into()),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Vertical::Bottom)
    .into()
}

fn dialog<'a>(look: &Look, ask: &Ask) -> Element<'a, Msg> {
    let (title, says, button_words, kind) = match ask {
        Ask::Change(_, action) => (
            action.question.clone(),
            action.says.clone(),
            action.button.to_string(),
            Kind::Primary,
        ),
        Ask::Stop { name, says, .. } => (
            format!("Stop {name}?"),
            says.clone(),
            format!("Stop {name}"),
            Kind::Danger,
        ),
    };
    let body = ui::t(look, Role::Body, says).color(look.p.text2);
    ui::dialog::dialog_frame(
        look,
        title,
        body.into(),
        vec![
            act(look, Kind::Default, "Cancel", send(SlowMsg::No)),
            act(look, kind, button_words, send(SlowMsg::Yes)),
        ],
    )
}

pub(super) fn page(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let waiting = app.slow.waiting.as_ref();
    let mut content = column![head(app, &look, waiting)];
    if let Some(error) = &app.slow.error {
        content = content.push(
            container(ui::line(&look, Role::Body, Ink::Needs, error.clone()))
                .padding(Padding::from([ui::tokens::SP2, 0.0])),
        );
    }
    content = content.push(Space::new().height(Length::Fixed(ui::tokens::SP5)));
    content = content.push(section(&look, "Waiting"));
    match waiting {
        Some(waiting) if waiting.rows.is_empty() => {
            content = content.push(quiet(&look, "Nothing kept you waiting. Carry on."));
        }
        Some(waiting) => {
            let longest = waiting.rows.iter().filter_map(|row| row.ms).max();
            for wait in &waiting.rows {
                content = content.push(wait_row(app, &look, wait, longest.unwrap_or(0)));
            }
            if waiting.rows.iter().any(|row| row.source == Source::Hook) {
                let words = "Hooks are commands your agent's own settings or plugins run around each tool. A hook whose name the agent does not log is shown by its number.";
                content = content.push(ui::tc(&look, Role::Secondary, Ink::Text3, words));
            }
        }
        None => content = content.push(quiet(&look, "Reading the logs…")),
    }
    content = content.push(Space::new().height(Length::Fixed(ui::tokens::SP7)));
    content = content.push(section(&look, "Processor, now"));
    if app.slow.uses.is_empty() {
        content = content.push(quiet(&look, "Measuring…"));
    }
    for used in &app.slow.uses {
        content = content.push(use_row(app, &look, used).unwrap_or_else(|| Space::new().into()));
    }
    content = content.push(
        container(ui::line(
            &look,
            Role::Body,
            Ink::Text2,
            "Dawsha changes nothing by itself. A button shows what will change before it does it.",
        ))
        .padding(Padding {
            top: ui::tokens::SP4,
            ..Padding::ZERO
        }),
    );
    let column = container(content)
        .max_width(WIDTH)
        .padding(Padding::from([ui::tokens::SP6 + 4.0, ui::tokens::SP6]));
    let sheet = ui::sheet(
        &look,
        ui::scroll(&look, container(column).center_x(Length::Fill)),
    );
    let page = container(sheet).padding(ui::tokens::SP2);
    let Some(ask) = &app.slow.ask else {
        return page.into();
    };
    stack![
        page,
        ui::modal(&look, Space::new(), dialog(&look, ask), send(SlowMsg::No))
    ]
    .into()
}
