//! Window-state coverage for the current-branch PR tool and session entry point.

use dawsha_desktop::delivery_ui::{
    apply_pr_tool_message, pr_tool_view_model, DeliveryMsg, DeliveryState, PrToolState,
};
use dawsha_devops::flow::Overview;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_FOLDER: AtomicUsize = AtomicUsize::new(1);

fn temporary_folder() -> std::path::PathBuf {
    let folder = std::env::temp_dir().join(format!(
        "dawsha-pr-window-{}-{}",
        std::process::id(),
        NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&folder).expect("create isolated PR folder");
    folder
}

#[test]
fn overview_message_updates_the_create_form_model_and_keeps_arabic_edits() {
    let folder = temporary_folder();
    let folder_text = folder.to_string_lossy().into_owned();
    let mut state = PrToolState {
        open: true,
        busy: true,
        request: 9,
        ..PrToolState::default()
    };
    assert!(apply_pr_tool_message(
        &mut state,
        &folder_text,
        Some(&folder_text),
        DeliveryMsg::PrOverviewRead {
            folder: folder_text.clone(),
            request: 9,
            overview: Overview::Ready {
                branch: "feature/إصلاح-board".into(),
                remote: "origin".into(),
                pr: None,
                checks: Vec::new(),
                comments: Vec::new(),
            },
        },
    ));
    assert!(apply_pr_tool_message(
        &mut state,
        &folder_text,
        Some(&folder_text),
        DeliveryMsg::PrBody("شرح عربي".into()),
    ));

    let model = pr_tool_view_model(&state);
    assert!(!model.busy);
    assert!(model.can_create);
    assert!(model.headline.contains("board"));
    assert_eq!(state.body, "شرح عربي");

    fs::remove_dir_all(folder).expect("remove isolated PR folder");
}

#[test]
fn overview_message_from_a_closed_or_previous_folder_is_ignored() {
    let folder = temporary_folder();
    let folder_text = folder.to_string_lossy().into_owned();
    let other_folder = format!("{folder_text}-other");
    let mut state = PrToolState {
        open: true,
        busy: true,
        request: 4,
        ..PrToolState::default()
    };
    let message = DeliveryMsg::PrOverviewRead {
        folder: other_folder.clone(),
        request: 4,
        overview: Overview::Failed {
            message: "old result".into(),
        },
    };
    assert!(!apply_pr_tool_message(
        &mut state,
        &folder_text,
        Some(&folder_text),
        message,
    ));
    assert!(state.busy);
    assert!(state.overview.is_none());

    state.open = false;
    assert!(!apply_pr_tool_message(
        &mut state,
        &folder_text,
        Some(&folder_text),
        DeliveryMsg::PrOverviewRead {
            folder: folder_text.clone(),
            request: 4,
            overview: Overview::Failed {
                message: "closed result".into(),
            },
        },
    ));

    let window = DeliveryState {
        pr_tool: state,
        ..DeliveryState::default()
    };
    assert!(!pr_tool_view_model(&window.pr_tool).can_create);
    fs::remove_dir_all(folder).expect("remove isolated PR folder");
}
