//! Guards of the Inbox and Projects pages: what may be typed into a session and what may be written into a file.

use dawsha_desktop::home_needs::QuickReply;
use dawsha_desktop::inbox_page::{choice, question};
use dawsha_desktop::shared_block;

const PERMISSION: &str =
    "Bash command\n  npm test\nDo you want to proceed?\n❯ 1. Yes\n  2. No, and tell Claude what to do differently";

#[test]
fn a_changed_screen_is_a_different_question() {
    let shown = question(PERMISSION);
    let now = question(&PERMISSION.replace("npm test", "rm -rf build"));

    assert_ne!(shown.screen, now.screen);
}

#[test]
fn a_number_that_is_not_offered_answers_nothing() {
    let shown = question(PERMISSION);

    assert_eq!(choice(&shown, 7), None);
    // The command does not show whole here, so nothing approves it.
    assert_eq!(choice(&shown, 1), None);
    assert_eq!(choice(&shown, 2), Some(QuickReply::Deny));
}

#[test]
fn applying_shared_text_keeps_everything_outside_the_markers() {
    let before = "# Mine\n\nkeep this\n";

    let after = shared_block::apply(before, "shared").expect("applies");
    let again = shared_block::apply(&after, "changed").expect("applies");

    assert!(again.starts_with(before));
    assert!(!again.contains("\nshared\n"));
}
