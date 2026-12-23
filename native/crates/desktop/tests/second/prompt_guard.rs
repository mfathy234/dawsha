use dawsha_desktop::prompt_guard::refusal;

#[test]
fn an_exited_session_refuses_even_a_shell() {
    assert_eq!(
        refusal("Build", "claude", true, false, ""),
        Some("Build has exited.".into())
    );
    assert_eq!(
        refusal("Shell", "shell", true, false, ""),
        Some("Shell has exited.".into())
    );
}

#[test]
fn a_shell_never_refuses_typed_text() {
    assert_eq!(
        refusal("Shell", "shell", false, true, "Do you want to proceed?"),
        None
    );
}

#[test]
fn a_session_waiting_for_an_approval_refuses_with_the_approval_sentence() {
    assert_eq!(
        refusal("Build", "claude", false, true, "plain text"),
        Some("Build is waiting for your approval; answer it first".into())
    );
}

#[test]
fn a_permission_prompt_on_screen_refuses_too() {
    let tail = "Bash command\n  npm publish\nDo you want to proceed?\n❯ 1. Yes\n  2. No";
    assert_eq!(
        refusal("Build", "claude", false, false, tail),
        Some("Build is waiting for your approval; answer it first".into())
    );
}

#[test]
fn a_plain_session_accepts_text() {
    assert_eq!(
        refusal("Build", "claude", false, false, "Working on the change…"),
        None
    );
}
