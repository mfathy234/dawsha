use dawsha_desktop::delivery_ui::{item_launcher, ItemAgent};

#[test]
fn work_item_choices_reach_the_launcher_used_by_the_start_message() {
    assert_eq!(item_launcher(ItemAgent::Claude), 1);
    assert_eq!(item_launcher(ItemAgent::Codex), 2);
    assert_eq!(item_launcher(ItemAgent::Antigravity), 3);
}
