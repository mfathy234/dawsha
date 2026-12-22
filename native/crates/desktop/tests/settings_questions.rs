//! Saved prompts and highlight rules are only removed after the question is answered.

use dawsha_desktop::app::highlights::HighlightMsg;
use dawsha_desktop::app::saved_prompts::SavedMsg;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::saved_prompts::SavedPrompt;
use dawsha_desktop::settings::Settings;

fn app() -> App {
    let settings = Settings {
        saved_prompts: vec![SavedPrompt {
            id: "a".into(),
            name: "Review".into(),
            text: "Read the diff".into(),
        }],
        ..Settings::default()
    };
    App::new(None, String::new(), settings)
}

#[test]
fn a_saved_prompt_stays_until_the_delete_is_confirmed() {
    let mut app = app();
    let _ = update(&mut app, Msg::Saved(SavedMsg::AskDelete("a".into())));
    let _ = update(&mut app, Msg::Saved(SavedMsg::Cancel));
    assert_eq!(app.settings.saved_prompts.len(), 1);
    let _ = update(&mut app, Msg::Saved(SavedMsg::AskDelete("a".into())));
    let _ = update(&mut app, Msg::Saved(SavedMsg::Confirm));
    assert!(app.settings.saved_prompts.is_empty());
}

#[test]
fn highlight_rules_stay_until_the_question_is_confirmed() {
    let mut app = app();
    let rules = app.settings.highlights.rules.clone();
    let _ = update(&mut app, Msg::Highlight(HighlightMsg::AskRemove(0)));
    let _ = update(&mut app, Msg::Highlight(HighlightMsg::Cancel));
    assert_eq!(app.settings.highlights.rules, rules);
    let _ = update(&mut app, Msg::Highlight(HighlightMsg::AskRemove(0)));
    let _ = update(&mut app, Msg::Highlight(HighlightMsg::Confirm));
    assert_eq!(app.settings.highlights.rules, rules[1..]);
}
