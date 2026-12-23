//! Taskbar state changes are sent once and cleared when no sessions need attention.

use dawsha_winsafe::taskbar::{TaskbarController, TaskbarProgress, TaskbarSink, TaskbarState};

#[derive(Default)]
struct Fake(Vec<TaskbarState>);

impl TaskbarSink for Fake {
    fn apply(&mut self, state: TaskbarState) -> Result<(), String> {
        self.0.push(state);
        Ok(())
    }
}

#[test]
fn taskbar_updates_only_when_wait_count_or_progress_changes_and_clears() {
    let mut controller = TaskbarController::new(Fake::default());
    let state = TaskbarState {
        waiting: 2,
        progress: Some(TaskbarProgress {
            state: 1,
            percent: 45,
        }),
    };
    assert!(controller.update(state).expect("first update"));
    assert!(!controller.update(state).expect("same update is skipped"));
    assert!(controller
        .update(TaskbarState::default())
        .expect("clear update"));
    assert_eq!(controller.sink().0, vec![state, TaskbarState::default()]);
}
