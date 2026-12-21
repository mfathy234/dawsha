//! The Files screen's test discovery, run controls, result tree and failure details.

use crate::app::Msg;
use crate::files_ui::{FilesMsg, TestingState};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Tone};
use dawsha_testing::model::TestOutcome;
use iced::widget::{column, row, scrollable};
use iced::{Element, Length};

/// Draws the discovered tests, their latest outcomes and failure messages.
pub(super) fn testing_view(state: &TestingState, p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let (passed, failed, skipped) = state.summary();
    let actions = row![
        ui::btn(&look, Kind::Primary, "Run all").on_press(Msg::Files(FilesMsg::TestingRunAll)),
        ui::btn(&look, Kind::Default, "Run failed")
            .on_press(Msg::Files(FilesMsg::TestingRunFailed)),
        ui::chip(
            &look,
            if state.coverage {
                Tone::Accent
            } else {
                Tone::Muted
            },
            if state.coverage {
                "Coverage on"
            } else {
                "Coverage"
            },
        )
        .on_press(Msg::Files(FilesMsg::TestingCoverage(!state.coverage))),
        ui::btn(
            &look,
            if state.running {
                Kind::DangerQuiet
            } else {
                Kind::Default
            },
            if state.running { "Stop" } else { "Refresh" },
        )
        .on_press(if state.running {
            Msg::Files(FilesMsg::TestingCancel)
        } else {
            Msg::Files(FilesMsg::TestingDiscover)
        }),
    ]
    .spacing(ui::tokens::SP2)
    .wrap();
    let mut body = column![
        ui::page_header(
            &look,
            "Tests",
            Some(format!(
                "{passed} passed · {failed} failed · {skipped} skipped"
            )),
            Vec::new(),
        ),
        actions,
    ]
    .spacing(ui::tokens::SP4);
    if let Some(message) = &state.message {
        body = body.push(ui::t(&look, Role::Secondary, message.clone()));
    }
    if let Some(percent) = state.covered_percent {
        body = body.push(ui::t(
            &look,
            Role::Secondary,
            format!(
                "Coverage: {percent}% ({}/{})",
                state.covered_lines, state.total_lines
            ),
        ));
    }
    if state.tests.is_empty() {
        body = body.push(ui::empty_line(
            &look,
            "No tests yet. Open a test file to see its tests here, or press Refresh to list them with the project's own runner.",
        ));
    }
    for test in &state.tests {
        let result = state.results.get(&test.id);
        let status = result.map_or("Not run", |result| match result.outcome {
            TestOutcome::Pass => "Passed",
            TestOutcome::Fail => "Failed",
            TestOutcome::Skip => "Skipped",
        });
        let tone = result.map_or(Tone::Muted, |result| match result.outcome {
            TestOutcome::Pass => Tone::Done,
            TestOutcome::Fail => Tone::Error,
            TestOutcome::Skip => Tone::Muted,
        });
        body = body.push(
            ui::list_row(&look, test.name.clone())
                .trailing(ui::chip(&look, tone, status))
                .trailing(ui::t(
                    &look,
                    Role::MonoSm,
                    format!("{} ms", result.map_or(0, |r| r.ms)),
                ))
                .on_press(Msg::Files(FilesMsg::TestingRunOne(test.id.clone()))),
        );
        if let Some(result) = result.filter(|result| result.outcome == TestOutcome::Fail) {
            if let Some(file) = &result.file {
                let line = result
                    .line
                    .and_then(|line| usize::try_from(line).ok())
                    .unwrap_or(1);
                body = body.push(
                    ui::btn(&look, Kind::Ghost, format!("Open {file}:{line}"))
                        .on_press(Msg::Files(FilesMsg::Open(file.clone(), Some(line)))),
                );
            }
            if let Some(message) = &result.message {
                if let Some(first) = message.lines().next() {
                    body = body.push(ui::tc(
                        &look,
                        Role::Secondary,
                        Ink::Danger,
                        first.to_owned(),
                    ));
                }
            }
            for (label, value) in [("Expected", &result.expected), ("Actual", &result.actual)] {
                if let Some(value) = value {
                    body = body.push(ui::t(&look, Role::Secondary, format!("{label}: {value}")));
                }
            }
            if let Some(stack) = &result.stack {
                for line in stack.lines().take(4) {
                    body = body.push(ui::t(&look, Role::MonoSm, line.to_owned()));
                }
            }
        }
    }
    scrollable(body.spacing(ui::tokens::SP2).padding(ui::tokens::SP4))
        .height(Length::Fill)
        .into()
}
