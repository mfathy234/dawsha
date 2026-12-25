//! The footer of an agent pane: model, context, session facts, changes and branch. Narrow panes drop parts at the same
//! widths as Dawsha 1.

use crate::app::{App, Msg};
use crate::live_info::{Fit, Foot};
use crate::pane::Pane;
use crate::theme::PANE_FOOT;
use crate::ui::{self, Ink, Look, Role};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

fn words(look: &Look, ink: Ink, text: String) -> Element<'static, Msg> {
    ui::line(look, Role::MonoSm, ink, text).into()
}

fn changes(
    look: &Look,
    index: usize,
    totals: (usize, u64, u64),
    files: bool,
) -> Element<'static, Msg> {
    let (count, added, removed) = totals;
    let content: Element<'static, Msg> = if count == 0 {
        words(look, Ink::Text3, "no changes".into())
    } else {
        let mut parts = row![
            words(look, Ink::Done, format!("+{added}")),
            words(look, Ink::Danger, format!("−{removed}")),
        ]
        .spacing(ui::tokens::SP1);
        if files {
            let plural = if count == 1 { "" } else { "s" };
            parts = parts.push(words(look, Ink::Text3, format!("· {count} file{plural}")));
        }
        parts.into()
    };
    let button = ui::content_button(look, ui::Kind::Ghost, content, Msg::OpenPaneGit(index));
    ui::tip_on(look, button, "Review and commit changes")
}

/// "12 facts": what the session was given of its project's knowledge when it started.
fn started(app: &App, pane: &Pane, look: &Look) -> Option<Element<'static, Msg>> {
    let session = pane.snapshot.session;
    let count = crate::app::knowledge_started::started(app, session)?;
    let facts = if count == 1 { "fact" } else { "facts" };
    let about = crate::app::notebook_links::pane_project(app, session)
        .map(|folder| format!(" about {}", crate::knowledge_work::name_of(&folder)))
        .unwrap_or_default();
    let short = words(look, Ink::Text3, format!("{count} {facts}"));
    Some(ui::tip_on(
        look,
        short,
        format!("Started with {count} {facts}{about}"),
    ))
}

fn items(look: &Look, index: usize, foot: &Foot, fit: Fit) -> Vec<(u8, Element<'static, Msg>)> {
    let mut items = Vec::new();
    if let Some(model) = foot.model.clone().filter(|_| fit.model) {
        items.push((3, words(look, Ink::Text3, model)));
    }
    if let Some(percent) = foot.context {
        let gauge = row![
            words(look, Ink::Text3, "ctx ".into()),
            ui::charge(look, percent),
            words(look, Ink::Text3, format!(" {:.0}%", percent.round())),
        ]
        .spacing(2)
        .align_y(iced::Alignment::Center);
        items.push((1, ui::tip_on(look, gauge, "Context window used")));
    }
    if let Some(elapsed) = foot.elapsed.clone().filter(|_| fit.elapsed) {
        items.push((6, words(look, Ink::Text3, elapsed)));
    }
    if let Some(memory) = foot.memory.clone().filter(|_| fit.memory) {
        let memory = words(look, Ink::Text3, memory);
        items.push((8, ui::tip_on(look, memory, "Session process memory")));
    }
    if let Some(cost) = foot.cost.clone().filter(|_| fit.cost) {
        items.push((5, words(look, Ink::Text3, cost)));
    }
    if let Some(totals) = foot.changes.filter(|_| fit.changes) {
        items.push((2, changes(look, index, totals, fit.files)));
    }
    if let Some(age) = foot.age.clone().filter(|_| fit.age) {
        items.push((7, words(look, Ink::Text3, format!("{age} ago"))));
    }
    if let Some((done, total)) = foot.plan.filter(|_| fit.plan) {
        items.push((4, words(look, Ink::Text3, format!("▸ {done}/{total}"))));
    }
    items
}

/// The footer of pane `index`, `width` wide; None when the pane has none.
pub(super) fn pane_foot(
    app: &App,
    pane: &Pane,
    index: usize,
    width: f32,
    look: &Look,
) -> Option<Element<'static, Msg>> {
    if !app.live.footers.contains(&pane.snapshot.session) {
        return None;
    }
    let rule = app.rule_line(index);
    let foot = crate::app::live_info::pane_foot(app, pane)
        .or_else(|| rule.is_some().then(Default::default))?;
    let fit = crate::app::live_info::fit(app, width);
    let mut left = items(look, index, &foot, fit);
    if let Some((line, failed)) = rule {
        let ink = if failed { Ink::Danger } else { Ink::Text3 };
        let line = ui::fit_width(&line, width * 0.5, Role::MonoSm, None);
        left.push((0, words(look, ink, line)));
    }
    if let Some(facts) = started(app, pane, look) {
        left.push((9, facts));
    }
    let left = ui::fit_row::fit_row(ui::tokens::SP2, left);
    let mut bar = row![container(left).width(Length::Fill)]
        .spacing(ui::tokens::SP3)
        .align_y(iced::Alignment::Center);
    let files = foot.changes.map_or(0, |(count, _, _)| count);
    if files > 0 && fit.review {
        let plural = if files == 1 { "" } else { "s" };
        bar = bar.push(
            ui::btn(
                look,
                ui::Kind::Ghost,
                format!("Review {files} file{plural}"),
            )
            .size(ui::Size::Xs)
            .on_press(Msg::OpenPaneGit(index)),
        );
    }
    if let Some(branch) = foot.branch.filter(|_| fit.branch) {
        let room = (width * fit.branch_share / 7.5).max(8.0);
        let name = ui::dialog::shorten(&branch.name, room as usize);
        let mut chip = row![words(look, Ink::Text3, name)].spacing(ui::tokens::SP2);
        if fit.sync && !branch.sync.is_empty() {
            chip = chip.push(words(look, Ink::Text3, branch.sync));
        }
        bar = bar.push(ui::content_button(
            look,
            ui::Kind::Ghost,
            container(chip).padding([ui::tokens::SP1, ui::tokens::SP2]),
            Msg::OpenPaneGit(index),
        ));
    } else {
        bar = bar.push(Space::new());
    }
    let face = container(bar)
        .height(Length::Fixed(PANE_FOOT - 1.0))
        .width(Length::Fill)
        .align_y(iced::alignment::Vertical::Center)
        .padding(Padding {
            top: 0.0,
            right: ui::tokens::SP2,
            bottom: 0.0,
            left: ui::tokens::SP3,
        });
    let foot = column![ui::seam(look), face];
    Some(ui::spotlight::mark("tour-usage", foot))
}
