use dawsha_desktop::home_needs::{card_ask, prompt_line, quick_replies, QuickReply, WAITING_TEXT};

const CLAUDE_EDIT: &str = " Edit file
 src/sender.ts
 ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
  12   const wait = backoff(attempt)
 Do you want to make this edit to sender.ts?
 ❯ 1. Yes
   2. Yes, and don't ask again this session (shift+tab)
   3. No, and tell Claude what to do differently (esc)";

const MODEL_MENU: &str =
    " Select model\n ❯ 1. Default\n   2. Sonnet\n   3. Haiku\n Enter to confirm · Esc to exit";

#[test]
fn a_permission_prompt_offers_allow_and_deny_as_enter_and_escape() {
    let (rule, dashes) = ("─".repeat(40), "╌".repeat(40));
    let shown = format!("{rule}\n Bash command\n Test\n{dashes}\nnpm test\n{dashes}\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No");
    let replies = quick_replies(&shown);
    assert_eq!(replies, vec![QuickReply::Allow, QuickReply::Deny]);
    assert_eq!(quick_replies(CLAUDE_EDIT), [QuickReply::Deny]);
    assert_eq!(replies[0].label(), "Allow");
    assert_eq!(replies[0].bytes(), b"\r".to_vec());
    assert_eq!(replies[1].label(), "Deny");
    assert_eq!(replies[1].bytes(), b"\x1b".to_vec());
    assert!(prompt_line(CLAUDE_EDIT).contains("backoff"));
}

#[test]
fn a_menu_offers_its_numbered_rows_and_types_the_digit() {
    let replies = quick_replies(MODEL_MENU);
    let labels: Vec<String> = replies.iter().map(QuickReply::label).collect();
    assert_eq!(labels, vec!["1. Default", "2. Sonnet", "3. Haiku"]);
    assert_eq!(replies[1].bytes(), b"2".to_vec());
    assert_eq!(prompt_line(MODEL_MENU), "Select model");
}

#[test]
fn a_screen_with_no_question_says_it_waits_and_offers_nothing() {
    assert_eq!(prompt_line("plain output"), WAITING_TEXT);
    assert!(quick_replies("plain output").is_empty());
}

#[test]
fn a_command_that_does_not_fit_a_card_can_be_denied_there_but_not_allowed() {
    let screen = |command: &str| {
        let (rule, dashes) = ("─".repeat(40), "╌".repeat(40));
        format!("{rule}\n Bash command\n Tidy up\n{dashes}\n{command}\n{dashes}\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No")
    };
    let short = screen("echo cleaning\nrm -rf build");
    assert_eq!(quick_replies(&short), [QuickReply::Allow, QuickReply::Deny]);
    assert_eq!(card_ask(&short), "Run echo cleaning ↵ rm -rf build?");
    assert_eq!(
        quick_replies(&screen(&"echo a; ".repeat(60))),
        [QuickReply::Deny]
    );
}
