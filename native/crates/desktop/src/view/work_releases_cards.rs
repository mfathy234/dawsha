//! The pieces of the Releases tab: the five steps, the failed check, the notes, this release, and the dialogs.

use super::work_releases::act;
use crate::app::{App, Msg};
use crate::release_ui::{ago, stamp_ms, ReleaseMsg as Rm};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, SegStyle, Verb};
use dawsha_devops::release::{check_counts, tag_of};
use dawsha_devops::release_run::{PullState, Run, Step, Verdict};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, responsive, row, Space};
use iced::{Element, Length};

const STEP_HEIGHT: f32 = 96.0;
/// Below this the five steps stand one under another.
const STEPS_NARROW: f32 = 760.0;
const SIDE_NARROW: f32 = 760.0;
const NOTES_HEIGHT: f32 = 320.0;
const DIALOG_WIDTH: f32 = 480.0;

#[derive(Clone, Copy, PartialEq)]
enum Mark {
    Done,
    Now,
    Bad,
    Waits,
}

fn pull_step(run: Option<&Run>, pull: Option<&PullState>) -> (String, String, Mark) {
    let number = run.map(|run| run.pr).or(pull.map(|pull| pull.number));
    let title = number.map_or_else(|| "Pull request".into(), |n| format!("Pull request {n}"));
    if run.is_some_and(|run| run.merge_sha.is_some()) {
        return (title, "Merged".into(), Mark::Done);
    }
    let words = pull.map_or_else(String::new, |pull| {
        if pull.approved.is_empty() {
            "Open".into()
        } else {
            format!("Reviewed by {}", pull.approved.join(", "))
        }
    });
    (title, words, Mark::Done)
}

fn checks_step(run: Option<&Run>, pull: Option<&PullState>, waits: bool) -> (String, String, Mark) {
    let title = "Checks".to_string();
    if run.is_some_and(|run| run.merge_sha.is_some()) {
        return (title, "Passed".into(), Mark::Done);
    }
    let checks = pull.map_or(&[][..], |pull| pull.checks.as_slice());
    let (passed, running, failed) = check_counts(checks);
    let (words, mark) = if failed > 0 {
        (format!("{passed} passed, {failed} failed"), Mark::Bad)
    } else if running > 0 {
        (format!("{passed} passed, {running} running"), Mark::Now)
    } else if checks.is_empty() && waits {
        ("Waiting for checks".into(), Mark::Now)
    } else if checks.is_empty() {
        ("No checks ran".into(), Mark::Done)
    } else {
        (format!("{passed} passed"), Mark::Done)
    };
    (title, words, mark)
}

fn five(app: &App, run: Option<&Run>) -> Vec<(String, String, Mark)> {
    let state = &app.releases;
    let page = state.page();
    let pull = page.and_then(|page| page.pull.as_ref());
    let active = state.is_active();
    let failed = run.and_then(|run| run.failed.as_ref().map(|failure| failure.step));
    let next = run.and_then(Run::next);
    let mark = |done: bool, steps: &[Step]| {
        if done {
            Mark::Done
        } else if failed.is_some_and(|step| steps.contains(&step)) {
            Mark::Bad
        } else if active && next.is_some_and(|step| steps.contains(&step)) {
            Mark::Now
        } else {
            Mark::Waits
        }
    };
    let newest = page.and_then(|page| page.newest_tag.as_deref());
    let tag = run.map_or_else(|| tag_of(&state.version(), newest), |run| run.tag.clone());
    let base = run
        .map(|run| run.base.clone())
        .or_else(|| page.map(|page| page.default_branch.clone()))
        .unwrap_or_default();
    let tagged = run.is_some_and(|run| run.tagged);
    let merge = if tagged {
        format!("{tag} on {base}")
    } else {
        tag
    };
    let shipped = run.and_then(|run| run.shipped.as_ref());
    let by_workflow = run.map_or(page.is_some_and(|page| page.workflow), |run| run.workflow);
    let publish = match shipped {
        Some(shipped) if shipped.files > 0 => "Files and notes".into(),
        Some(_) => "Notes".into(),
        None if by_workflow => "Built by the release workflow".into(),
        None => "Notes only".into(),
    };
    let verdict = run.and_then(|run| run.verdict.as_ref());
    let download = match verdict {
        Some(Verdict::Same { size, .. }) => {
            format!("Same file, {:.1} MB", *size as f64 / 1_048_576.0)
        }
        Some(Verdict::Nothing { .. }) => "Nothing to compare".into(),
        None => "Downloads it and compares".into(),
    };
    vec![
        pull_step(run, pull),
        checks_step(run, pull, state.waits_for_checks()),
        (
            "Merge and tag".into(),
            merge,
            mark(tagged, &[Step::Merge, Step::Tag]),
        ),
        (
            "Publish".into(),
            publish,
            mark(shipped.is_some(), &[Step::Publish]),
        ),
        (
            "Check the download".into(),
            download,
            mark(verdict.is_some(), &[Step::Check]),
        ),
    ]
}

fn tile<'a>(look: &Look, (title, words, mark): (String, String, Mark)) -> Element<'a, Msg> {
    let icon: Element<'a, Msg> = match mark {
        Mark::Done => ui::icon_sized(ui::icons::CIRCLE_CHECK, ui::tokens::ICON_MD, look.good),
        Mark::Bad => ui::icon_sized(ui::icons::CIRCLE_ALERT, ui::tokens::ICON_MD, look.p.err),
        Mark::Now => ui::spinner::spinner(look),
        Mark::Waits => ui::icon_sized(ui::icons::CLOCK, ui::tokens::ICON_MD, look.p.text3),
    };
    let tone = match mark {
        Mark::Now => Some(look.accent_soft),
        Mark::Bad => Some(look.danger_soft),
        _ => None,
    };
    let head = row![icon, ui::line(look, Role::CardTitle, Ink::Text, title)]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    ui::card::toned(
        look,
        tone,
        column![head, ui::tc(look, Role::Secondary, Ink::Text3, words)].spacing(ui::tokens::SP1),
    )
    .height(Length::Fixed(STEP_HEIGHT))
    .clip(true)
    .into()
}

pub(super) fn steps<'a>(app: &'a App, look: &Look, run: Option<&Run>) -> Element<'a, Msg> {
    let look = *look;
    let steps = five(app, run);
    responsive(move |size| {
        let tiles = steps.iter().cloned().map(|step| tile(&look, step));
        if size.width < STEPS_NARROW {
            tiles
                .fold(column![], |all, tile| all.push(tile))
                .spacing(ui::tokens::SP2)
                .into()
        } else {
            tiles
                .fold(row![], |all, tile| all.push(tile))
                .spacing(ui::tokens::SP2)
                .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

/// The first failed check, what it said, and its log.
pub(super) fn failing<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let page = app.releases.page();
    let first = page.and_then(|page| page.failing.first());
    let name = first.map_or_else(|| "A check failed".to_string(), |log| log.check.clone());
    let log = first.map(|log| log.log.clone()).unwrap_or_default();
    let line = log
        .lines()
        .find(|line| {
            let lower = line.to_ascii_lowercase();
            ["error", "fail", "expected", "panic"]
                .iter()
                .any(|word| lower.contains(word))
        })
        .or_else(|| log.lines().next())
        .unwrap_or("No log was available.")
        .trim()
        .to_string();
    let words = if app.releases.show_log {
        "Hide the log"
    } else {
        "Show the log"
    };
    let toggle = (!log.is_empty()).then(|| act(Rm::ToggleLog));
    let head = row![
        ui::line(look, Role::CardTitle, Ink::Text, name),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, words).on_press_maybe(toggle),
    ]
    .align_y(Vertical::Center);
    let shown: Element<'a, Msg> = if app.releases.show_log && !log.is_empty() {
        ui::tc(look, Role::Mono, Ink::Text2, log).into()
    } else {
        ui::tc(look, Role::Body, Ink::Text2, line).into()
    };
    ui::card::toned(
        look,
        Some(look.danger_soft),
        column![head, shown].spacing(ui::tokens::SP3),
    )
    .into()
}

/// What a session suggests, waiting for the person.
pub(super) fn suggestion<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let suggestion = app.releases.kept().suggestion?;
    let version = suggestion
        .version
        .map_or_else(String::new, |v| format!(", version {v}"));
    let head = row![
        ui::line(
            look,
            Role::CardTitle,
            Ink::Text,
            format!("Suggested by {}{version}", suggestion.by)
        ),
        Space::new().width(Length::Fill),
        ui::btn(look, Kind::Ghost, "Dismiss").on_press(act(Rm::DismissSuggestion)),
        ui::btn(look, Kind::Default, "Use").on_press(act(Rm::UseSuggestion)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center);
    let words = ui::tc(look, Role::Body, Ink::Text2, suggestion.notes);
    Some(
        ui::card(look, column![head, words].spacing(ui::tokens::SP3))
            .width(Length::Fill)
            .into(),
    )
}

fn notes_card<'a>(app: &'a App, look: &Look, stacked: bool) -> Element<'a, Msg> {
    let title = ui::line(look, Role::CardTitle, Ink::Text, "What people will read");
    // Once a release has started its words are on their way out.
    let words = if app.releases.run().is_none() {
        "Written from the merged work. Change anything."
    } else {
        ""
    };
    let hint = ui::tc(look, Role::Secondary, Ink::Text3, words);
    let head: Element<'a, Msg> = if stacked {
        column![title, hint].into()
    } else {
        row![title, Space::new().width(Length::Fill), hint]
            .align_y(Vertical::Center)
            .into()
    };
    let editor = ui::note_box(
        look,
        &app.releases.notes,
        "What changed",
        NOTES_HEIGHT,
        |action| act(Rm::Edit(action)),
    );
    ui::card(look, column![head, editor].spacing(ui::tokens::SP3))
        .width(Length::Fill)
        .into()
}

fn line_of<'a>(
    look: &Look,
    label: &'static str,
    control: impl Into<Element<'a, Msg>>,
) -> Element<'a, Msg> {
    row![
        container(ui::line(look, Role::Body, Ink::Text, label)).width(Length::Fill),
        control.into()
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center)
    .into()
}

fn version_line<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let state = &app.releases;
    let chosen = state.version();
    let segments = state
        .versions()
        .into_iter()
        .map(|v| ui::segment(v.clone(), v == chosen, act(Rm::Version(v))))
        .collect();
    line_of(
        look,
        "Version",
        ui::segmented(look, SegStyle::Soft, false, segments),
    )
}

fn pull_line<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let page = app.releases.page().filter(|page| page.open.len() > 1)?;
    let choices = page
        .open
        .iter()
        .map(|(number, title)| {
            let words = format!("{number} {title}");
            ui::Choice::new(
                number.to_string(),
                ui::fit_width(&words, 136.0, Role::Body, None),
            )
        })
        .collect();
    let chosen = page.pull.as_ref().map_or(0, |pull| pull.number).to_string();
    let select = ui::select_field(look, choices, &chosen, 190.0, |id| {
        act(Rm::Pull(id.parse().unwrap_or(0)))
    });
    Some(line_of(look, "Pull request", select))
}

fn this_release<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let state = &app.releases;
    let folder = state.project.clone().unwrap_or_default();
    let cost = crate::app::pages::cost_links::release(app, &folder);
    let mut card = column![].spacing(ui::tokens::SP3);
    if state.run().is_none() || cost.is_some() {
        card = card.push(ui::line(look, Role::CardTitle, Ink::Text, "This release"));
    }
    if state.run().is_none() {
        card = card.push(pull_line(app, look));
        if !state.versions().is_empty() {
            card = card.push(version_line(app, look));
        }
        let delete = ui::toggle(look, state.kept().delete_branch, |on| {
            act(Rm::DeleteBranch(on))
        });
        card = card.push(line_of(look, "Delete the branch after", delete));
    }
    if let Some(cost) = cost {
        use crate::app::pages::{cost::CostMsg, PageMsg, UsageMsg};
        let open = Msg::Page(PageMsg::Usage(UsageMsg::Cost(CostMsg::OpenRelease(folder))));
        let amount = ui::btn(look, ui::Kind::Ghost, crate::format::format_usd(cost))
            .size(ui::Size::Sm)
            .on_press(open);
        card = card.push(line_of(look, "What it cost", amount));
    }
    let now = crate::services::now_millis();
    let earlier = state.page().map(|page| page.earlier.clone());
    if let Some(earlier) = earlier.filter(|earlier| !earlier.is_empty()) {
        card = card.push(ui::line(look, Role::CardTitle, Ink::Text, "Before this"));
        for release in earlier {
            let when = stamp_ms(&release.published_at).map_or_else(String::new, |at| ago(at, now));
            card = card.push(
                row![
                    container(ui::line(look, Role::Body, Ink::Text, release.version))
                        .width(Length::Fill),
                    ui::tc(look, Role::Secondary, Ink::Text3, when),
                ]
                .align_y(Vertical::Center),
            );
        }
    } else if state.run().is_some() && cost.is_none() {
        return Space::new().into();
    }
    ui::card(look, card).width(Length::Fill).into()
}

pub(super) fn notes_and_release<'a>(app: &'a App, look: &Look) -> Element<'a, Msg> {
    let look = *look;
    responsive(move |size| {
        if size.width < SIDE_NARROW {
            column![notes_card(app, &look, true), this_release(app, &look)]
                .spacing(ui::tokens::SP4)
                .into()
        } else {
            row![
                container(notes_card(app, &look, false)).width(Length::FillPortion(2)),
                container(this_release(app, &look)).width(Length::FillPortion(1)),
            ]
            .spacing(ui::tokens::SP4)
            .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

fn said<'a>(look: &Look, words: String) -> Element<'a, Msg> {
    row![
        ui::icon_sized(ui::icons::CHECK, ui::tokens::ICON_MD, look.good),
        ui::tc(look, Role::Body, Ink::Text, words),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Vertical::Center)
    .into()
}

/// What pressing yes will do: only the steps still to come.
fn outward(app: &App, run: &Run) -> Vec<String> {
    let mut lines = Vec::new();
    if run.merge_sha.is_none() {
        let commit: String = run.head_sha.chars().take(7).collect();
        lines.push(format!(
            "Merge pull request {} ({commit}) into {}",
            run.pr, run.base
        ));
    }
    if !run.tagged {
        lines.push(format!("Tag it {}", run.tag));
    }
    if run.shipped.is_none() {
        lines.push("Publish it for everyone to download".to_string());
    } else if run.verdict.is_none() {
        lines.push("Download it again and compare".to_string());
    }
    if run.delete_branch && run.branch_note.is_none() {
        lines.push(format!("Delete the branch {}", run.branch));
    }
    let page = app.releases.page();
    let manifest = page.and_then(|page| {
        page.manifests
            .iter()
            .find(|(_, written)| *written != run.version)
    });
    if let Some((file, written)) = manifest.filter(|_| run.merge_sha.is_none()) {
        lines.push(format!(
            "{file} says {written}. You chose {} anyway",
            run.version
        ));
    }
    let unchecked = page
        .and_then(|page| page.pull.as_ref())
        .is_some_and(|pull| pull.checks.is_empty());
    if unchecked && run.merge_sha.is_none() {
        lines.push("No checks ran on this pull request.".to_string());
    }
    if run.notes.trim().is_empty() {
        lines.push("The notes are empty".to_string());
    }
    lines
}

fn release_question<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let ask = app.releases.ask.as_ref()?;
    let name = ui::fit_text(&super::work_releases::project_name(app, &ask.folder), 28);
    let version = &ask.run.version;
    let lines = outward(app, &ask.run)
        .into_iter()
        .fold(column![].spacing(ui::tokens::SP2), |all, line| {
            all.push(said(look, line))
        });
    let actions = vec![
        ui::btn(look, Kind::Ghost, "Not yet")
            .on_press(act(Rm::Cancel))
            .into(),
        ui::btn(look, Kind::Primary, format!("Release {version}"))
            .on_press(act(Rm::Confirm))
            .into(),
    ];
    let title = format!("Release {name} {version}?");
    Some(
        container(ui::dialog::dialog_frame_sized(
            look,
            title,
            lines.into(),
            actions,
            DIALOG_WIDTH,
        ))
        .align_x(Horizontal::Center)
        .into(),
    )
}

pub(super) fn dialog<'a>(app: &App, p: Palette) -> Option<Element<'a, Msg>> {
    let look = Look::new(p);
    if let Some(folder) = app.releases.forget.as_ref() {
        let run = app.releases.saved.as_ref()?.project(folder).run?;
        let name = format!("{} release", run.version);
        return Some(ui::dialog_layer(
            &look,
            ui::confirm(
                &look,
                Verb::Remove,
                "release record",
                &name,
                &format!(
                    "is removed from Dawsha. Nothing on GitHub changes. {}",
                    run.so_far()
                ),
                act(Rm::Forget),
                act(Rm::Cancel),
            ),
        ));
    }
    Some(ui::dialog_layer(&look, release_question(app, &look)?))
}
