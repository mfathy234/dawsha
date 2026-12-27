use dawsha_desktop::chat_log::PlanLine;
use dawsha_desktop::mini::progress_of;
use dawsha_desktop::panel::{nothing_yet, ChatCard};
use dawsha_desktop::ui::tabs::kept_tabs;

#[test]
fn side_tabs_fold_from_the_end_and_the_open_one_stays() {
    let widths = [70.0, 60.0, 40.0, 50.0, 40.0];
    assert_eq!(kept_tabs(&widths, 50.0, 260.0, 3), [true; 5]);
    assert_eq!(
        kept_tabs(&widths, 50.0, 230.0, 4),
        [true, true, false, false, true]
    );
    assert_eq!(
        kept_tabs(&widths, 50.0, 200.0, 0),
        [true, true, false, false, false]
    );
}

#[test]
fn only_the_kinds_with_nothing_share_the_nothing_yet_line() {
    let mut inventory = dawsha_agents::inventory::ChatInventory::default();
    inventory.commands.count = 1;
    inventory
        .failed_servers
        .push(dawsha_agents::inventory::FailedServer {
            name: "github".into(),
            error: String::new(),
            at_ms: 0,
        });
    let empty = nothing_yet(&ChatCard::ALL, &inventory, true, 2, 0);
    assert_eq!(
        empty,
        [
            ChatCard::Files,
            ChatCard::Pulls,
            ChatCard::Skills,
            ChatCard::Artifacts,
            ChatCard::Ports,
        ]
    );
}

#[test]
fn a_mini_row_carries_the_to_do_count_or_else_the_steps_of_the_log() {
    let step = |status: &str| PlanLine {
        label: "step".into(),
        status: status.into(),
        active: None,
    };
    let plan = [step("completed"), step("in_progress"), step("pending")];
    let todo = dawsha_chat::todo::Progress {
        done: 2,
        total: 5,
        current: String::new(),
    };
    assert_eq!(progress_of(Some(&todo), Some(&plan)), Some((2, 5)));
    assert_eq!(progress_of(None, Some(&plan)), Some((1, 3)));
    assert_eq!(progress_of(None, Some(&[])), None);
}

#[test]
fn a_dragged_order_of_sections_stays_and_the_old_default_becomes_the_new_one() {
    let read = |cards: Vec<ChatCard>| {
        let start = dawsha_desktop::sessions_prefs::SessionsPrefs {
            chat_order: cards,
            ..Default::default()
        };
        let mut saved = serde_json::Map::new();
        dawsha_desktop::sessions_prefs::write(&start, &mut saved);
        dawsha_desktop::sessions_prefs::read(&saved).chat_order
    };
    assert_eq!(read(ChatCard::BEFORE.to_vec()), ChatCard::ALL);
    let mut dragged = ChatCard::BEFORE.to_vec();
    dragged.swap(0, 3);
    assert_eq!(read(dragged.clone()), dragged);
}

#[test]
fn a_line_that_says_nothing_failed_is_not_marked_as_an_error() {
    use dawsha_desktop::highlights::{default_rules, first_match, Color};
    let rules = default_rules();
    let color = |line: &str| first_match(&rules, line).map(|rule| rule.color);
    assert_eq!(color("It completed with no output and no error,"), None);
    assert_eq!(color("12 passed, 0 failed"), Some(Color::Green));
    assert_eq!(color("10 errors"), Some(Color::Red));
    assert_eq!(color("worker 0 failed: refused"), Some(Color::Red));
    assert_eq!(color("error: no exception handler"), Some(Color::Red));
}
