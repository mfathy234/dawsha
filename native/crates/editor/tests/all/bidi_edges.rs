//! Lines that once crashed the right-to-left helpers.

use dawsha_editor::bidi::{has_rtl, visual_order};

#[test]
fn empty_and_blank_lines_do_not_crash() {
    for line in [
        "",
        " ",
        "\t",
        "\r",
        "\n",
        "// ملخص الطلبات اليومية",
        "x // ملخص",
        "ملخص\r",
    ] {
        let _ = has_rtl(line);
        let order = visual_order(line);
        assert_eq!(order.len(), line.chars().count(), "line {line:?}");
    }
}
