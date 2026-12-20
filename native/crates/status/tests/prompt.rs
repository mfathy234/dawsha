use dawsha_status::prompt::{
    parse_menu_prompt, parse_permission_detail, permission_prompt_text, submit_row_number,
    PermissionDetail, PermissionOptionKind,
};

const CLAUDE_BASH: &str = "╭──────────────────────────────────────────────────────╮
│ Bash command                                         │
│                                                      │
│   npm run migrate -- --env dev                       │
│   Apply the pending migration to the dev database    │
│                                                      │
│ Do you want to proceed?                              │
│ ❯ 1. Yes                                             │
│   2. Yes, and don't ask again for npm run commands   │
│      in /home/me/app                                 │
│   3. No, and tell Claude what to do differently (esc)│
╰──────────────────────────────────────────────────────╯";

const CLAUDE_EDIT: &str = " Edit file
 src/sender.ts
 ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
  12   const wait = backoff(attempt)
 Do you want to make this edit to sender.ts?
 ❯ 1. Yes
   2. Yes, and don't ask again this session (shift+tab)
   3. No, and tell Claude what to do differently (esc)";

const CLAUDE_WRITE_ONCE: &str = " Create file
 docs/notes.md
Do you want to create notes.md?
 ❯ 1. Yes
   2. No, and tell Claude what to do differently (esc)";

const CODEX_COMMAND: &str = "Would you like to run the following command?

  Reason: Apply the pending migration to dev

  $ npm run migrate -- --env dev

› 1. Yes, proceed (y)
  2. Yes, and don't ask again for commands that start with `npm run migrate` (p)
  3. No, and tell Codex what to do differently (esc)";

const CODEX_EDIT: &str = "Would you like to make the following edits?

Reason: Keep the retry count in sync

  src/sender.ts (+3 -1)

› 1. Yes, proceed (y)
  2. Yes, and don't ask again for these files (a)
  3. No, and tell Codex what to do differently (esc)";

const AGY_COMMAND: &str = "Run this command?
  npm run build
> Yes, allow once
  No, deny";

const CLAUDE_MENU: &str = "────────────────────────────
← ☐ Color  ✔ Submit →

Which color?

❯ 1. Red
     Warm
  2. Blue
     Cool
  3. Type something.
────────────────────────────
  4. Chat about this

Enter to select · ↑/↓ to navigate · Esc to cancel
";

#[test]
fn permission_text_is_the_line_above_the_question() {
    let tail = "│ Bash command │\n│   npm run build   │\n\nDo you want to proceed?\n1. Yes\n3. No";
    assert_eq!(permission_prompt_text(tail), "npm run build");
}

#[test]
fn permission_text_is_empty_without_a_question() {
    assert_eq!(permission_prompt_text("just output"), "");
}

#[test]
fn permission_text_truncates_long_lines_to_160_characters() {
    let tail = format!("{}\nDo you want to proceed?\n1. Yes", "x".repeat(400));
    let text = permission_prompt_text(&tail);
    assert_eq!(text.chars().count(), 160);
    assert!(text.ends_with('…'));
}

#[test]
fn permission_text_keeps_arabic_intact() {
    let tail = "شغل الأمر npm test\nDo you want to proceed?\n1. Yes";
    assert_eq!(permission_prompt_text(tail), "شغل الأمر npm test");
}

#[test]
fn compact_claude_command_keeps_the_exact_command() {
    let command = format!("npm test -- {}", "invoices ".repeat(24).trim_end());
    let detail = parse_permission_detail(&format!(
        "{command}\nDo you want to run this command?\n❯ 1. Yes\n2. No"
    ));
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, command);
    assert_eq!(
        kinds(&detail),
        vec![PermissionOptionKind::Once, PermissionOptionKind::Deny]
    );
}

#[test]
fn reads_the_command_tool_and_three_choices_from_a_claude_bash_prompt() {
    let detail = parse_permission_detail(CLAUDE_BASH);
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, "npm run migrate -- --env dev");
    assert_eq!(
        kinds(&detail),
        vec![
            PermissionOptionKind::Once,
            PermissionOptionKind::Always,
            PermissionOptionKind::Deny
        ]
    );
    assert_eq!(detail.options[1].number, 2);
    assert_eq!(
        detail.options[1].label,
        "Yes, and don't ask again for npm run commands in /home/me/app"
    );
}

#[test]
fn reads_the_file_from_a_claude_edit_prompt() {
    let detail = parse_permission_detail(CLAUDE_EDIT);
    assert_eq!(detail.tool, "Edit");
    assert_eq!(detail.target, "src/sender.ts");
    assert_eq!(
        kinds(&detail),
        vec![
            PermissionOptionKind::Once,
            PermissionOptionKind::Always,
            PermissionOptionKind::Deny
        ]
    );
}

#[test]
fn file_creation_is_a_write_without_an_always_choice() {
    let detail = parse_permission_detail(CLAUDE_WRITE_ONCE);
    assert_eq!(detail.tool, "Write");
    assert_eq!(detail.target, "docs/notes.md");
    assert_eq!(
        kinds(&detail),
        vec![PermissionOptionKind::Once, PermissionOptionKind::Deny]
    );
}

#[test]
fn reads_the_command_from_a_codex_run_prompt_and_drops_hotkeys() {
    let detail = parse_permission_detail(CODEX_COMMAND);
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, "npm run migrate -- --env dev");
    assert_eq!(
        kinds(&detail),
        vec![
            PermissionOptionKind::Once,
            PermissionOptionKind::Always,
            PermissionOptionKind::Deny
        ]
    );
    assert_eq!(
        detail.options[1].label,
        "Yes, and don't ask again for commands that start with `npm run migrate`"
    );
    assert_eq!(detail.options[0].label, "Yes, proceed");
}

#[test]
fn reads_the_changed_file_from_a_codex_edit_prompt() {
    let detail = parse_permission_detail(CODEX_EDIT);
    assert_eq!(detail.tool, "Edit");
    assert_eq!(detail.target, "src/sender.ts");
    assert_eq!(
        kinds(&detail),
        vec![
            PermissionOptionKind::Once,
            PermissionOptionKind::Always,
            PermissionOptionKind::Deny
        ]
    );
}

#[test]
fn reads_an_antigravity_command_ask_without_numbered_choices() {
    let detail = parse_permission_detail(AGY_COMMAND);
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, "npm run build");
    assert!(detail.options.is_empty());
}

#[test]
fn falls_back_to_an_inline_call_and_to_a_generic_label() {
    let plain = parse_permission_detail("Do you want to proceed?\n 1. Yes\n 2. No");
    assert_eq!(plain.tool, "Requested action");
    assert_eq!(plain.target, "");
    let inline = parse_permission_detail(
        "Bash(git push --force origin main)\nDo you want to proceed?\n❯ 1. Yes",
    );
    assert_eq!(inline.tool, "Bash");
    assert_eq!(inline.target, "git push --force origin main");
}

#[test]
fn returns_no_options_without_numbered_choices() {
    assert!(parse_permission_detail("Working on it…").options.is_empty());
    assert_eq!(parse_permission_detail("").tool, "Requested action");
}

#[test]
fn reads_a_claude_picker_as_a_menu_with_other_apart() {
    let prompt = parse_menu_prompt(CLAUDE_MENU).expect("menu");
    assert_eq!(prompt.question, "Which color?");
    let rows: Vec<(u32, &str, &str)> = prompt
        .options
        .iter()
        .map(|option| {
            (
                option.number,
                option.label.as_str(),
                option.description.as_str(),
            )
        })
        .collect();
    assert_eq!(rows, vec![(1, "Red", "Warm"), (2, "Blue", "Cool")]);
    assert_eq!(prompt.other_number, Some(3));
}

#[test]
fn shows_a_titled_model_picker() {
    let screen =
        " Select model\n ❯ 1. Default\n   2. Sonnet\n   3. Haiku\n Enter to confirm · Esc to exit";
    let prompt = parse_menu_prompt(screen).expect("menu");
    assert_eq!(prompt.question, "Select model");
    let labels: Vec<&str> = prompt
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(labels, vec!["Default", "Sonnet", "Haiku"]);
}

#[test]
fn shows_the_codex_update_screen() {
    let screen = "  ✨ Update available! 0.163.0 -> 0.166.0
  Release notes: https://github.com/openai/codex/releases/latest
› 1. Update now (runs `npm install -g @openai/codex`)
  2. Skip
  3. Skip until next version
  Press enter to continue · esc skip";
    let prompt = parse_menu_prompt(screen).expect("menu");
    let numbers: Vec<u32> = prompt.options.iter().map(|option| option.number).collect();
    assert_eq!(numbers, vec![1, 2, 3]);
    assert!(prompt.question.contains("Update available"));
}

#[test]
fn ignores_a_plain_numbered_list_in_a_reply() {
    assert!(parse_menu_prompt("Steps\n1. Build it\n2. Test it\n3. Ship it").is_none());
}

#[test]
fn needs_two_numbered_rows() {
    assert!(parse_menu_prompt("Pick\n1. Only one\nEnter to select").is_none());
    assert!(parse_menu_prompt("no menu here").is_none());
}

#[test]
fn uses_the_last_run_when_older_ones_are_on_screen() {
    let prompt = parse_menu_prompt("Old?\n1. a\n2. b\nNew?\n1. c\n2. d").expect("menu");
    let labels: Vec<&str> = prompt
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(labels, vec!["c", "d"]);
    assert_eq!(prompt.question, "New?");
}

#[test]
fn reads_an_arabic_question_above_the_rows() {
    let prompt =
        parse_menu_prompt("هل تريد المتابعة؟\n❯ 1. نعم\n  2. لا\nEnter to select").expect("menu");
    assert_eq!(prompt.question, "هل تريد المتابعة؟");
    assert_eq!(prompt.options[0].label, "نعم");
}

#[test]
fn finds_the_submit_row_of_a_review_screen() {
    assert_eq!(
        submit_row_number("Ready to submit?\n❯ 1. Submit answers\n  2. Cancel"),
        Some(1)
    );
    assert_eq!(submit_row_number(CLAUDE_MENU), None);
}

fn kinds(detail: &PermissionDetail) -> Vec<PermissionOptionKind> {
    detail.options.iter().map(|option| option.kind).collect()
}
