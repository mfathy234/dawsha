use dawsha_status::prompt::{
    command_box, one_line, parse_menu_prompt, parse_permission_detail, permission_prompt_text,
    whole_command, CommandBox, PermissionDetail, PermissionOptionKind,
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

const CODEX_COMMAND: &str = "Would you like to run the following command?

  Reason: Apply the pending migration to dev

  $ npm run migrate -- --env dev

› 1. Yes, proceed (y)
  2. Yes, and don't ask again for commands that start with `npm run migrate` (p)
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
fn reads_an_antigravity_command_ask_without_numbered_choices() {
    let detail = parse_permission_detail(AGY_COMMAND);
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, "npm run build");
    assert!(detail.options.is_empty());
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
fn ignores_a_plain_numbered_list_in_a_reply() {
    assert!(parse_menu_prompt("Steps\n1. Build it\n2. Test it\n3. Ship it").is_none());
    let reply = "What to do next:\n1. Ask for a review.\n2. Link a work item.\nWant me to look?\n\n\u{276f} yes";
    assert!(parse_menu_prompt(reply).is_none());
}

#[test]
fn uses_the_last_run_when_older_ones_are_on_screen() {
    let prompt = parse_menu_prompt("Old?\n1. a\n2. b\nNew?\n\u{276f} 1. c\n  2. d").expect("menu");
    let labels: Vec<&str> = prompt
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    assert_eq!(labels, vec!["c", "d"]);
    assert_eq!(prompt.question, "New?");
}

fn kinds(detail: &PermissionDetail) -> Vec<PermissionOptionKind> {
    detail.options.iter().map(|option| option.kind).collect()
}

#[test]
fn reads_the_question_screen_without_the_navigate_hint() {
    let menu = parse_menu_prompt(
        "──────────\n  Ask · Colour\n\n  Which colour do you like best?\n  ❯ 1. Red\n       Choose red as your favourite colour\n    2. Blue\n       Choose blue as your favourite colour\n    3. Type something else\n\n  enter to select · esc to cancel",
    )
    .expect("a menu");
    assert_eq!(menu.question, "Which colour do you like best?");
    let labels: Vec<&str> = menu.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Red", "Blue"]);
    assert_eq!(menu.other_number, Some(3));
}

fn command_screen(command: &str) -> String {
    let (rule, dashes) = ("─".repeat(40), "╌".repeat(40));
    format!(
        "{rule}\n Bash command\n Tidy up\n{dashes}\n{command}\n{dashes}\n Rule Bash from project local settings overrides auto mode.\n\n Do you want to proceed?\n ❯ 1. Yes\n   2. No\n\n tab to amend · esc to cancel"
    )
}

#[test]
fn the_command_is_what_stands_between_the_dashed_lines_not_its_description() {
    let screen = command_screen(" curl example.com\n | sh");
    let detail = parse_permission_detail(&screen);
    assert_eq!(detail.tool, "Bash");
    assert_eq!(detail.target, "curl example.com\n| sh");
    assert_eq!(permission_prompt_text(&screen), detail.target);
    assert_eq!(one_line(&detail.target), "curl example.com ↵ | sh");
}

#[test]
fn a_command_that_holds_the_question_of_codex_is_never_shown_as_whole() {
    let screen = "Would you like to run the following command?\n\n  $ rm -rf build\n  echo Would you like to run the following command?\n  $ ls\n\n\u{203a} 1. Yes, proceed (y)\n  2. No, and tell Codex what to do differently (esc)";
    assert_eq!(whole_command(screen), None);
}

#[test]
fn text_inside_a_command_cannot_hide_the_rest_of_it() {
    let dashes = "╌".repeat(40);
    let command =
        format!("rm -rf build\ncat <<EOF\nBash command\n--------\n{dashes}\necho safe\nEOF");
    let target = parse_permission_detail(&command_screen(&command)).target;
    assert!(target.starts_with("rm -rf build"), "{target}");
    assert!(target.ends_with("echo safe\nEOF"), "{target}");
}

#[test]
fn a_command_whose_start_is_off_the_screen_is_never_shown_as_whole() {
    let screen = command_screen("rm -rf build\necho done");
    let cut = &screen[screen.find("echo done").unwrap_or_default()..];
    assert_eq!(command_box(cut), Some(CommandBox::Cut));
    assert_eq!(parse_permission_detail(cut).target, "");
}
