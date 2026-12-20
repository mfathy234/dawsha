//! Service log filtering and row update planning (serviceLogs.test.ts).

use dawsha_services::service_logs::{
    plan_row_update, service_lines, LogRow, RowUpdate, ServiceOutput,
};

fn row(n: usize) -> LogRow {
    LogRow {
        name: "api".into(),
        message: format!("line {n}"),
        level: "info".into(),
    }
}

fn rows(from: usize, to: usize) -> Vec<LogRow> {
    (from..to).map(row).collect()
}

#[test]
fn filters_commands_by_severity_and_literal_text_without_interpreting_markup() {
    let runs = vec![ServiceOutput {
        name: "Web".into(),
        output: "ready\r\n\u{1b}[31mERROR\u{1b}[0m <script>\nwarn: slow".into(),
    }];
    let errors = service_lines(&runs, "WEB", "error", 400);
    assert_eq!(
        errors,
        vec![LogRow {
            name: "Web".into(),
            message: "ERROR <script>".into(),
            level: "error".into()
        }]
    );
    assert_eq!(service_lines(&runs, "SLOW", "warn", 400).len(), 1);
    assert!(service_lines(&runs, "[", "", 400).is_empty());
}

#[test]
fn limits_rendering_to_the_last_matching_lines_with_no_empty_rows() {
    let runs = vec![ServiceOutput {
        name: "api".into(),
        output: "one\ntwo\nthree\n".into(),
    }];
    let messages: Vec<String> = service_lines(&runs, "", "", 2)
        .into_iter()
        .map(|r| r.message)
        .collect();
    assert_eq!(messages, ["two", "three"]);
}

#[test]
fn leaves_the_pane_alone_when_nothing_changed() {
    assert_eq!(plan_row_update(&rows(0, 5), &rows(0, 5)), RowUpdate::Same);
    assert_eq!(plan_row_update(&[], &[]), RowUpdate::Same);
}

#[test]
fn appends_only_the_new_rows() {
    assert_eq!(
        plan_row_update(&rows(0, 5), &rows(0, 8)),
        RowUpdate::Append { from: 5, drop: 0 }
    );
    assert_eq!(
        plan_row_update(&[], &rows(0, 3)),
        RowUpdate::Append { from: 0, drop: 0 }
    );
}

#[test]
fn drops_old_rows_from_the_front_when_the_window_slides() {
    assert_eq!(
        plan_row_update(&rows(0, 400), &rows(3, 403)),
        RowUpdate::Append { from: 397, drop: 3 }
    );
}

#[test]
fn rebuilds_when_the_rows_are_different_such_as_after_a_filter_change() {
    assert_eq!(
        plan_row_update(&rows(0, 5), &rows(100, 105)),
        RowUpdate::Rebuild
    );
    assert_eq!(plan_row_update(&rows(0, 5), &[]), RowUpdate::Rebuild);
}
