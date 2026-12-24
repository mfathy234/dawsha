//! The tests tree: run controls, filter, rerun on save, the tests by project and group, the picked failure and totals.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, TestNode, TestStatus, TestingState};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Ink, Kind, Look, Role, Size};
use dawsha_testing::model::{TestOutcome, TestResult};
use iced::widget::{column, container, row, text, Space};
use iced::{Alignment, Element, Length};

const INDENT: f32 = 14.0;
const MARK: f32 = 16.0;

fn msg(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn mark<'a>(look: &Look, status: TestStatus) -> Element<'a, Msg> {
    let icon = match status {
        TestStatus::NotRun => None,
        TestStatus::Skipped => Some((ui::icons::MINUS, look.p.text3)),
        TestStatus::Passed => Some((ui::icons::CIRCLE_CHECK, look.p.done)),
        TestStatus::Failed => Some((ui::icons::CIRCLE_ALERT, look.p.err)),
        TestStatus::Running => {
            return container(ui::spinner::spinner(look))
                .center_x(Length::Fixed(MARK))
                .into()
        }
    };
    let content: Element<'a, Msg> = icon.map_or_else(
        || Space::new().into(),
        |(icon, ink)| ui::icon_sized(icon, ui::tokens::ICON_SM, ink),
    );
    container(content).center_x(Length::Fixed(MARK)).into()
}

fn tree_row<'a>(
    state: &TestingState,
    look: &Look,
    node: &TestNode,
    depth: usize,
) -> Element<'a, Msg> {
    let branch = !node.children.is_empty();
    let chevron: Element<'a, Msg> = if branch {
        let icon = if state.collapsed.contains(&node.key) {
            ui::icons::CHEVRON_RIGHT
        } else {
            ui::icons::CHEVRON_DOWN
        };
        container(ui::icon_sized(icon, ui::tokens::ICON_SM, look.p.text3))
            .center_x(Length::Fixed(MARK))
            .into()
    } else {
        Space::new().width(MARK).into()
    };
    let time = node
        .ms
        .filter(|_| node.status != TestStatus::NotRun && node.status != TestStatus::Running)
        .map(|ms| format!("{ms} ms"))
        .unwrap_or_default();
    let lead = row![
        Space::new().width(depth as f32 * INDENT),
        chevron,
        mark(look, node.status),
    ]
    .align_y(Alignment::Center);
    let base: Element<'a, Msg> = ui::list_row(look, node.label.clone())
        .plain(Ink::Text)
        .compact()
        .lead(ui::Lead::Element(lead.into()))
        .meta(time)
        .selected(state.selected == node.key)
        .on_press(msg(FilesMsg::TestingRow(node.key.clone())))
        .into();
    let run = ui::icon_btn(
        look,
        ui::icons::PLAY,
        "Run",
        IconSize::Sm,
        false,
        (!state.running).then(|| msg(FilesMsg::TestingRunMany(node.ids.clone()))),
    );
    iced::widget::hover(
        base,
        container(run)
            .align_right(Length::Fill)
            .center_y(Length::Fixed(28.0)),
    )
}

fn walk<'a>(
    state: &TestingState,
    look: &Look,
    nodes: &[TestNode],
    depth: usize,
    rows: &mut Vec<Element<'a, Msg>>,
) {
    for node in nodes {
        rows.push(tree_row(state, look, node, depth));
        if !state.collapsed.contains(&node.key) {
            walk(state, look, &node.children, depth + 1, rows);
        }
    }
}

/// What the picked test reported when it failed, with the ways on from there.
fn detail<'a>(state: &TestingState, look: &Look) -> Option<Element<'a, Msg>> {
    let test = state.tests.iter().find(|test| test.id == state.selected)?;
    let result: &TestResult = state
        .results
        .get(&test.id)
        .filter(|result| result.outcome == TestOutcome::Fail)?;
    let mut body = column![row![
        container(ui::fit_line(
            look,
            Role::Label,
            Ink::Text,
            format!("{} failed", test.name)
        ))
        .width(Length::Fill),
        ui::tc(look, Role::Caption, Ink::Text3, format!("{} ms", result.ms)),
    ]
    .spacing(ui::tokens::SP2)]
    .spacing(ui::tokens::SP2);
    if let Some(first) = result.message.as_ref().and_then(|held| held.lines().next()) {
        body = body.push(ui::tc(look, Role::Secondary, Ink::Danger, first.to_owned()));
    }
    for (label, value) in [("Expected", &result.expected), ("Actual", &result.actual)] {
        if let Some(value) = value {
            body = body.push(ui::tc(
                look,
                Role::MonoSm,
                Ink::Text2,
                format!("{label}: {value}"),
            ));
        }
    }
    if let Some(stack) = &result.stack {
        let lines = stack.lines().take(8).collect::<Vec<_>>().join("\n");
        body = body.push(
            ui::tc(look, Role::MonoSm, Ink::Text3, lines).wrapping(text::Wrapping::WordOrGlyph),
        );
    }
    let act = |label: String, message: FilesMsg| -> Element<'a, Msg> {
        ui::btn(look, Kind::Default, label)
            .size(Size::Sm)
            .on_press(msg(message))
            .into()
    };
    let go = match (&result.file, &test.file) {
        (Some(file), _) => {
            let line = result
                .line
                .and_then(|line| usize::try_from(line).ok())
                .unwrap_or(1);
            let name = file.rsplit('/').next().unwrap_or(file);
            Some(act(
                format!("Go to {name}:{line}"),
                FilesMsg::Open(file.clone(), Some(line)),
            ))
        }
        (None, Some(file)) => Some(act(
            "Go to test".to_owned(),
            FilesMsg::Open(
                file.clone(),
                test.line.and_then(|line| usize::try_from(line).ok()),
            ),
        )),
        (None, None) => None,
    };
    let mut actions = row![
        act(
            "Debug test".to_owned(),
            FilesMsg::TestingDebug(test.id.clone())
        ),
        act("Rerun".to_owned(), FilesMsg::TestingRunOne(test.id.clone())),
    ]
    .spacing(ui::tokens::SP2);
    if let Some(go) = go {
        actions = actions.push(go);
    }
    body = body.push(actions.wrap());
    Some(
        container(ui::scroll(look, body))
            .max_height(240.0)
            .padding(ui::tokens::SP2)
            .into(),
    )
}

fn summary<'a>(state: &TestingState, look: &Look) -> Element<'a, Msg> {
    let (passed, failed, skipped) = state.summary();
    let ms: u64 = state.results.values().map(|result| result.ms).sum();
    let part = |ink: Ink, label: String| ui::tc(look, Role::Caption, ink, label);
    let mut parts = row![].spacing(ui::tokens::SP2);
    if !state.pending.is_empty() {
        parts = parts.push(part(Ink::Text, format!("Running {}", state.pending.len())));
    }
    let failed_ink = if failed > 0 { Ink::Danger } else { Ink::Text3 };
    parts = parts
        .push(part(Ink::Text3, format!("{passed} passed")))
        .push(part(failed_ink, format!("{failed} failed")))
        .push(part(Ink::Text3, format!("{skipped} skipped")))
        .push(part(Ink::Text3, format!("{:.2} s", ms as f64 / 1000.0)));
    container(parts.wrap())
        .padding([ui::tokens::SP1, ui::tokens::SP3])
        .into()
}

/// Draws the Tests view.
pub(super) fn testing_view(
    state: &TestingState,
    rerun_on_save: bool,
    p: Palette,
) -> Element<'static, Msg> {
    let look = Look::new(p);
    let icon = |icon, tip, on: bool, message: Option<FilesMsg>| {
        ui::icon_btn(&look, icon, tip, IconSize::Sm, on, message.map(msg))
    };
    let idle = !state.running;
    let count = state.tests.len();
    let plural = if count == 1 { "test" } else { "tests" };
    let count = match state.covered_percent.filter(|_| state.coverage) {
        Some(percent) => format!("{count} {plural} \u{b7} {percent}% of lines"),
        None => format!("{count} {plural}"),
    };
    let mut head = row![
        container(ui::tc(&look, Role::Label, Ink::Text, "Tests")).width(Length::Fill),
        icon(
            ui::icons::PLAY,
            "Run all tests",
            false,
            idle.then_some(FilesMsg::TestingRunAll)
        ),
        icon(
            ui::icons::REPLAY,
            "Run failed tests",
            false,
            (idle && !state.failed_ids().is_empty()).then_some(FilesMsg::TestingRunFailed)
        ),
        icon(
            ui::icons::REFRESH,
            "Refresh tests",
            false,
            idle.then_some(FilesMsg::TestingDiscover)
        ),
        icon(
            ui::icons::CHART,
            "Coverage",
            state.coverage,
            Some(FilesMsg::TestingCoverage(!state.coverage))
        ),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Alignment::Center);
    if state.running {
        head = head.push(icon(
            ui::files_icons::STOP,
            "Stop the test run",
            false,
            Some(FilesMsg::TestingCancel),
        ));
    }
    let filter = ui::field(&look, "Filter tests", state.filter.clone())
        .compact()
        .on_input(|value| msg(FilesMsg::TestingFilter(value)));
    let rerun = row![
        container(ui::tc(&look, Role::Label, Ink::Text, "Rerun on save")).width(Length::Fill),
        ui::toggle(&look, rerun_on_save, |on| msg(
            FilesMsg::TestingRerunOnSave(on)
        )),
    ]
    .align_y(Alignment::Center);
    let hint = if rerun_on_save {
        "Saving a file reruns its tests, or the last run when it is a source file."
    } else {
        "Off. Use Run all or the icons beside each test."
    };
    let mut top = column![
        head,
        ui::tc(&look, Role::Caption, Ink::Text3, count),
        filter,
        rerun,
        ui::tc(&look, Role::Caption, Ink::Text3, hint),
    ]
    .spacing(ui::tokens::SP2)
    .padding(ui::tokens::SP2);
    if let Some(message) = &state.message {
        top = top.push(ui::tc(&look, Role::Caption, Ink::Text2, message.clone()));
    }
    let mut rows = Vec::new();
    walk(state, &look, &state.tree(), 0, &mut rows);
    let tree: Element<'static, Msg> = if rows.is_empty() {
        let empty = if state.tests.is_empty() {
            "No tests yet. Open a test file to see its tests here, or press Refresh to list them with the project\u{2019}s own runner."
        } else {
            "No test matches this filter."
        };
        container(ui::tc(&look, Role::Secondary, Ink::Text3, empty))
            .padding(ui::tokens::SP3)
            .height(Length::Fill)
            .into()
    } else {
        container(ui::scroll(
            &look,
            column(rows).padding([0.0, ui::tokens::SP1]),
        ))
        .height(Length::Fill)
        .into()
    };
    let mut body = column![top, tree].height(Length::Fill);
    if let Some(detail) = detail(state, &look) {
        body = body.push(ui::seam(&look)).push(detail);
    }
    body.push(ui::seam(&look))
        .push(summary(state, &look))
        .into()
}

/// The Test results panel: each failure of the last run as log lines under the totals.
pub(super) fn results_view(state: &TestingState, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let (passed, failed, skipped) = state.summary();
    let ms: u64 = state.results.values().map(|result| result.ms).sum();
    let total = format!(
        "{passed} passed, {failed} failed, {skipped} skipped in {:.2} s",
        ms as f64 / 1000.0
    );
    let mut lines = column![ui::tc(&look, Role::Label, Ink::Text, total)].spacing(ui::tokens::SP1);
    let mut any = false;
    for test in &state.tests {
        let Some(result) = state
            .results
            .get(&test.id)
            .filter(|result| result.outcome == TestOutcome::Fail)
        else {
            continue;
        };
        any = true;
        let header = row![
            ui::tc(&look, Role::MonoSm, Ink::Danger, "Failed"),
            ui::tc(
                &look,
                Role::MonoSm,
                Ink::Text,
                format!("{} [{} ms]", test.name, result.ms)
            ),
        ]
        .spacing(ui::tokens::SP2);
        let opens = result.file.clone().map(|file| {
            let line = result.line.and_then(|line| usize::try_from(line).ok());
            msg(FilesMsg::Open(file, Some(line.unwrap_or(1))))
        });
        let header: Element<'static, Msg> = match opens {
            Some(open) => iced::widget::mouse_area(header)
                .on_press(open)
                .interaction(iced::mouse::Interaction::Pointer)
                .into(),
            None => header.into(),
        };
        lines = lines.push(header);
        let message = result
            .message
            .as_ref()
            .and_then(|held| held.lines().next())
            .map(str::to_owned);
        let expected = result
            .expected
            .as_ref()
            .map(|value| format!("  Expected: {value}"));
        let actual = result
            .actual
            .as_ref()
            .map(|value| format!("  Actual:   {value}"));
        let stack = result
            .stack
            .iter()
            .flat_map(|stack| stack.lines().take(4).map(str::to_owned));
        for text in message
            .into_iter()
            .chain(expected)
            .chain(actual)
            .chain(stack)
            .filter(|text| !text.trim().is_empty())
        {
            lines = lines.push(ui::tc(&look, Role::MonoSm, Ink::Text3, text));
        }
    }
    if !any {
        let words = if passed + skipped > 0 {
            "No failures in the last run."
        } else {
            "Run the tests to see their results here."
        };
        lines = lines.push(ui::tc(&look, Role::Secondary, Ink::Text3, words));
    }
    ui::scroll(
        &look,
        container(lines)
            .width(Length::Fill)
            .padding([ui::tokens::SP2, ui::tokens::SP3]),
    )
}
