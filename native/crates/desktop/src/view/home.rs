//! The Home board: the first row and the hero, then the cards the person arranged on a grid.
//! The numbers come from `home`, `home_data` and `home_layout`; these files lay them out with the design system.

use crate::app::{App, HomeBoardMsg, Msg};
use crate::home::CardGroups;
use crate::home_fit::fitted;
use crate::home_layout::{columns_for, filled, place, widget_title, Cell, GRID_COLUMNS};
use crate::theme::Palette;
use crate::ui::resize_grip::resize_grip;
use crate::ui::{self, dash, placed, Look};
use iced::widget::{column, container, mouse_area, responsive, stack};
use iced::{Element, Length, Padding};

use super::home_board::{board_header, hero};
use super::home_day::{day_body, day_tools};
use super::home_digest::{summary_body, summary_tools};
pub(super) use super::home_edit::undo_toast;
use super::home_edit::{edit_bar, handle, remove_tool};
use super::home_limits::limits_column;
use super::home_lists::{prs_body, prs_tools, resume_body, resume_tools, todo_body, todo_tools};
use super::home_needs::{needs_body, needs_tools};
use super::home_overview::{actions_body, brief_body, brief_tools, focus_body, projects_body};
use super::home_ports::ports_body;
use super::home_pr::{pr_body, pr_tools};
use super::home_quiet::rows_needed;
use super::home_scheduled::{scheduled_body, scheduled_tools};
use super::home_tokens::tokens_body;
use super::home_upnext::{upnext_body, upnext_tools};

#[path = "home_away.rs"]
mod away;
#[path = "home_recap.rs"]
mod recap;
#[path = "home_sessions.rs"]
mod sessions;

use self::recap::{recap_body, usage_body, week_body};
use self::sessions::{session_groups, sessions_body, sessions_tools};

/// The height of a grid row and the gap between cells, comfortable then compact.
const ROWS: [(f32, f32); 2] = [(64.0, 16.0), (52.0, 10.0)];

pub(super) fn home_view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let page = responsive(move |size| {
        let groups = session_groups(app);
        let width = size.width - 2.0 * ui::tokens::SP7;
        let mut page = column![board_header(
            app,
            &groups,
            size.width - 2.0 * ui::tokens::SP7,
            p
        )];
        if app.home.board.editing {
            page = page.push(container(edit_bar(app, p)).padding(Padding {
                top: ui::tokens::SP4,
                right: ui::tokens::SP7,
                left: ui::tokens::SP7,
                bottom: 0.0,
            }));
        }
        let columns = columns_for(width);
        let below = column![]
            .push(away::away_card(app, width, p))
            .push(hero(app, &groups, width, p))
            .push(board(app, &groups, columns, width, p));
        let page = page.push(dash::home_page(&look, ui::tokens::SP7, below));
        if app.home.board.editing {
            // A card let go between cards, or dragged off the page, still ends the drag and is saved.
            let drop = || Msg::HomeBoard(HomeBoardMsg::Drop);
            mouse_area(page).on_release(drop()).on_exit(drop()).into()
        } else {
            page.into()
        }
    });
    ui::seat_clear(&app.pip_seated, page)
}

/// The cards under the hero, each on its cells.
fn board<'a>(
    app: &'a App,
    groups: &CardGroups,
    columns: u16,
    width: f32,
    p: Palette,
) -> Element<'a, Msg> {
    let saved = &app.settings.home_layout;
    let layout = saved.below_hero();
    let (row, gap) = ROWS[usize::from(layout.compact)];
    // One column and one row with their gap, and how many columns the grid has.
    let pitch = ((width + gap) / f32::from(columns), row + gap, columns);
    let editing = app.home.board.editing;
    let mut cells = if editing {
        place(&layout, columns)
    } else {
        fitted(&layout, columns, |id, cell| {
            rows_needed(app, groups, id, cell, (row, gap))
        })
    };
    // Cards widen into what a narrower grid, or a hero part saved among them, leaves empty.
    if !editing && (columns < GRID_COLUMNS || layout.widgets.len() < saved.widgets.len()) {
        cells = filled(cells, columns);
    }
    let cards = cells
        .iter()
        .map(|&(id, cell)| {
            // Limit cards side by side with nothing else on their rows are only as high as their words.
            let natural = id == "limits"
                && !editing
                && super::home_limits::side_by_side(cell)
                && !cells.iter().any(|(other, taken)| {
                    *other != id
                        && cell.row < taken.row + taken.rows
                        && taken.row < cell.row + cell.rows
                });
            let card = match natural {
                true => limits_column(app, cell, true, p),
                false => widget(app, groups, id, cell, pitch, p),
            };
            (spot(cell, natural), card)
        })
        .collect::<Vec<_>>();
    if saved.known().is_empty() {
        let look = Look::new(p);
        return ui::empty_line(&look, "Home is empty. Choose Customize to add cards back.");
    }
    placed::grid(columns, row, gap, cards)
}

fn spot(cell: Cell, natural: bool) -> placed::GridSpot {
    placed::GridSpot {
        natural,
        col: cell.col,
        row: cell.row,
        span: cell.span,
        rows: cell.rows,
    }
}

/// Whether the card already shows an answer and another read for it is running.
fn refreshing(app: &App, id: &str) -> bool {
    let home = &app.home;
    let accounts = &app.panel.accounts;
    match id {
        "day" | "summary" | "brief" | "recap" => home.loading && home.recap.is_some(),
        "week" => home.loading && home.reports.is_some(),
        "tokens" | "usage" => home.loading && home.usage.is_some(),
        "pr" | "prs" => home.pr_loading && home.pr.is_some(),
        "resume" => home.cards.resume_loading && home.cards.resume.is_some(),
        "upnext" => accounts.busy && accounts.view.is_some(),
        "ports" => app.services.ports_busy && app.services.ports.is_some(),
        _ => false,
    }
}

/// One card, with its handle and remove button while Home is customized.
fn widget<'a>(
    app: &'a App,
    groups: &CardGroups,
    id: &'static str,
    cell: Cell,
    pitch: (f32, f32, u16),
    p: Palette,
) -> Element<'a, Msg> {
    let look = Look::new(p);
    let editing = app.home.board.editing;
    let who = app.settings.pip.who;
    let title = widget_title(id, who);
    let bare = |content: Element<'a, Msg>| {
        if editing {
            dash::panel_card(
                &look,
                Some(handle(id, p)),
                title,
                vec![remove_tool(id, who, p)],
                content,
                true,
            )
        } else {
            content
        }
    };
    let card = |mut tools: Vec<Element<'a, Msg>>, body: Element<'a, Msg>| {
        let lead = editing.then(|| handle(id, p));
        if editing {
            tools = vec![remove_tool(id, who, p)];
        } else if refreshing(app, id) {
            tools.insert(0, ui::spinner::spinner(&look));
        }
        dash::panel_card(&look, lead, title, tools, body, editing)
    };
    let list = |body: Element<'a, Msg>| {
        ui::scroll(
            &look,
            container(body).width(Length::Fill).padding(Padding {
                top: ui::tokens::SP2,
                right: ui::tokens::SP6,
                bottom: ui::tokens::SP4,
                left: ui::tokens::SP6,
            }),
        )
    };
    let height = f32::from(cell.rows) * pitch.1;
    let content = match id {
        "limits" => bare(limits_column(app, cell, false, p)),
        "day" => card(day_tools(app, p), day_body(app, groups, height, p)),
        "needs" => card(
            needs_tools(app, p),
            list(needs_body(app, groups, height, p)),
        ),
        "pr" => card(pr_tools(app, p), list(pr_body(app, p))),
        "upnext" => card(upnext_tools(app, p), list(upnext_body(app, p))),
        "scheduled" => card(scheduled_tools(p), list(scheduled_body(app, p))),
        "tokens" => card(
            Vec::new(),
            list(tokens_body(
                app,
                height,
                cell.span >= super::home_quiet::TOKENS_WIDE,
                p,
            )),
        ),
        "sessions" => card(sessions_tools(p), list(sessions_body(app, groups, p))),
        "recap" => card(Vec::new(), list(recap_body(app, p))),
        "week" => card(Vec::new(), list(week_body(app, p))),
        "usage" => card(Vec::new(), list(usage_body(app, p))),
        "brief" => card(brief_tools(app, p), brief_body(app, p)),
        "summary" => card(summary_tools(p), list(summary_body(app, p))),
        "focus" => card(Vec::new(), list(focus_body(app, p))),
        "projects" => card(Vec::new(), list(projects_body(app, p))),
        "actions" => card(Vec::new(), list(actions_body(p))),
        "todo" => card(todo_tools(app, p), list(todo_body(app, p))),
        "prs" => card(prs_tools(p), list(prs_body(app, p))),
        "resume" => card(resume_tools(p), list(resume_body(app, p))),
        _ => card(Vec::new(), list(ports_body(app, p))),
    };
    if editing {
        let picked = app.home.board.selected == Some(id);
        let content = stack![
            content,
            container(resize_grip(
                &look,
                Msg::HomeBoard(HomeBoardMsg::ResizeStart(id)),
                move |moved| {
                    let columns = (moved.x / pitch.0).round() * f32::from(GRID_COLUMNS / pitch.2);
                    let rows = (moved.y / pitch.1).round();
                    Msg::HomeBoard(HomeBoardMsg::ResizeBy(columns as i32, rows as i32))
                },
                Msg::HomeBoard(HomeBoardMsg::ResizeEnd),
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_right(Length::Fill)
            .align_bottom(Length::Fill),
        ]
        .push(picked.then(|| dash::picked_ring(&look)))
        .into();
        dash::drop_zone(
            content,
            Msg::HomeBoard(HomeBoardMsg::Over(id)),
            Msg::HomeBoard(HomeBoardMsg::Drop),
        )
    } else {
        content
    }
}
