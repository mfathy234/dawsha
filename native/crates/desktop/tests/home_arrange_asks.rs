//! Removing a card and taking a preset change nothing until the question about them is answered.

use dawsha_desktop::app::{update, App, HomeBoardMsg, Layout, Msg};
use dawsha_desktop::settings::Settings;

#[test]
fn a_card_is_removed_or_replaced_only_after_the_question() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    app.layout = Layout::Home;
    let before = app.settings.home_layout.clone();
    for ask in [
        HomeBoardMsg::Remove("pip"),
        HomeBoardMsg::Preset("focus"),
        HomeBoardMsg::Reset,
    ] {
        let _ = update(&mut app, Msg::HomeBoard(ask));
        assert_eq!(app.settings.home_layout, before);
        let _ = update(&mut app, Msg::HomeBoard(HomeBoardMsg::CancelAsk));
        assert_eq!(app.settings.home_layout, before);
    }
    let _ = update(&mut app, Msg::HomeBoard(HomeBoardMsg::Remove("pip")));
    let _ = update(&mut app, Msg::HomeBoard(HomeBoardMsg::ConfirmAsk));
    assert_ne!(app.settings.home_layout, before);
    let _ = update(&mut app, Msg::HomeBoard(HomeBoardMsg::Undo));
    assert_eq!(app.settings.home_layout, before);
}
