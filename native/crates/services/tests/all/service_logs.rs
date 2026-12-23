//! Service log filtering and row update planning (serviceLogs.test.ts).

use dawsha_services::service_logs::{service_lines, LogRow, ServiceOutput};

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
