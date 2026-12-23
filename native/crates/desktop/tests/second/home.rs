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
