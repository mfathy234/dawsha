//! The Files screen's test discovery, run controls, result tree and failure details.

use crate::app::Msg;
use crate::files_ui::TestingState;
use crate::theme::Palette;
use dawsha_testing::model::TestOutcome;
use iced::widget::{button, column, row, scrollable, text};
use iced::{Element, Length};

/// Draws the discovered tests, their latest outcomes and failure messages.
pub(super) fn testing_view(state: &TestingState, p: Palette) -> Element<'static, Msg> {
    let (passed, failed, skipped) = state.summary();
    let mut body = column![
        row![
            text("Tests").size(16),
            text(format!(
                "{passed} passed · {failed} failed · {skipped} skipped"
            ))
            .size(12)
        ],
        row![
            button(text("Run all").size(12))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::TestingRunAll)),
            button(text("Run failed").size(12))
                .on_press(Msg::Files(crate::files_ui::FilesMsg::TestingRunFailed)),
            button(
                text(if state.coverage {
                    "Coverage on"
                } else {
                    "Coverage"
                })
                .size(12)
            )
            .on_press(Msg::Files(crate::files_ui::FilesMsg::TestingCoverage(
                !state.coverage
            ))),
            button(text(if state.running { "Stop" } else { "Refresh" }).size(12)).on_press(
                Msg::Files(if state.running {
                    crate::files_ui::FilesMsg::TestingCancel
                } else {
                    crate::files_ui::FilesMsg::TestingDiscover
                })
            ),
        ],
    ]
    .spacing(8);
    if let Some(message) = &state.message {
        body = body.push(text(message.clone()).size(12).color(p.text2));
    }
    if state.tests.is_empty() {
        body = body.push(text("No tests yet. Open a test file to see its tests here, or press Refresh to list them with the project's own runner.").size(12).color(p.text2));
    }
    for test in &state.tests {
        let status = state
            .results
            .get(&test.id)
            .map_or("Not run", |result| match result.outcome {
                TestOutcome::Pass => "Passed",
                TestOutcome::Fail => "Failed",
                TestOutcome::Skip => "Skipped",
            });
        body = body.push(row![
            button(
                text(format!("{status}  {}", test.name))
                    .width(Length::Fill)
                    .size(12)
            )
            .on_press(Msg::Files(crate::files_ui::FilesMsg::TestingRunOne(
                test.id.clone()
            ))),
            text(format!(
                "{} ms",
                state.results.get(&test.id).map_or(0, |result| result.ms)
            ))
            .size(11)
        ]);
        if let Some(result) = state
            .results
            .get(&test.id)
            .filter(|result| result.outcome == TestOutcome::Fail)
        {
            if let Some(message) = &result.message {
                body = body.push(text(message.clone()).size(11).color(p.err));
            }
        }
    }
    scrollable(body.spacing(5).padding(8))
        .height(Length::Fill)
        .into()
}
