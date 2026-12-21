use dawsha_desktop::delivery_ui::{item_launcher, ItemAgent, DEFAULT_ITEM_LAUNCHER};

#[test]
fn work_item_choices_reach_the_launcher_used_by_the_start_message() {
    assert_eq!(item_launcher(ItemAgent::Claude), 1);
    assert_eq!(item_launcher(ItemAgent::Codex), 2);
    assert_eq!(item_launcher(ItemAgent::Antigravity), 3);
}

#[test]
fn codex_is_the_default_when_no_project_agent_preference_exists() {
    assert_eq!(DEFAULT_ITEM_LAUNCHER, item_launcher(ItemAgent::Codex));
}
