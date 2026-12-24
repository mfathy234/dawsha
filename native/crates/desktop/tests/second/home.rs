use dawsha_desktop::home::{card_state, CardState};
use dawsha_status::rules::RuleState;

#[test]
fn a_live_session_follows_its_screen() {
    assert_eq!(
        card_state(Some(RuleState::Blocked), false),
        CardState::Needs
    );
    assert_eq!(
        card_state(Some(RuleState::Working), false),
        CardState::Working
    );
    assert_eq!(card_state(Some(RuleState::Idle), false), CardState::Idle);
    assert_eq!(card_state(None, false), CardState::Idle);
}

#[test]
fn a_session_is_listed_once_and_the_live_entry_wins() {
    let entries = [
        (Some("a"), false),
        (None, true),
        (Some("a"), true),
        (Some("b"), false),
        (Some("b"), false),
        (None, true),
    ];
    assert_eq!(
        dawsha_desktop::home::one_per_session(&entries),
        [false, true, true, true, false, true]
    );
}
