//! What in the thread could send a key or delete a comment.

use dawsha_desktop::app::chat_view::comments::{CommentMsg, Place};
use dawsha_desktop::app::chat_view::confirm::{composer_holds, submit_key};
use dawsha_desktop::app::chat_view::ChatViewMsg;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::settings::Settings;

#[test]
fn a_key_is_sent_only_while_the_box_still_holds_the_message() {
    let held = vec![
        "done".to_string(),
        "\u{203a} fix the".to_string(),
        "test".to_string(),
    ];
    assert!(composer_holds(&held, "fix the test"));
    let empty = vec!["fix the test".to_string(), "\u{203a} ".to_string()];
    assert!(!composer_holds(&empty, "fix the test"));
    assert!(!composer_holds(&held, ""));
    assert_eq!(submit_key("Waiting for startup"), None);
    assert_eq!(submit_key("tab to queue message"), Some(b'\t'));
    assert_eq!(submit_key("\u{203a} fix"), Some(b'\r'));
}

#[test]
fn a_comment_is_deleted_only_after_the_question_is_answered_yes() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    let send = |app: &mut App, message| {
        let _ = update(app, Msg::ChatView(ChatViewMsg::Comment(message)));
    };
    let place = Place {
        folder: r"C:\project".into(),
        path: "src/a.rs".into(),
        line: 3,
        text: "let a = 1;".into(),
        snippet: vec![],
    };
    send(&mut app, CommentMsg::Add(place));
    send(&mut app, CommentMsg::Text("rename".into()));
    send(&mut app, CommentMsg::Save);
    let id = app.settings.review_drafts[0].id.clone();
    send(&mut app, CommentMsg::Delete(id.clone()));
    send(&mut app, CommentMsg::DeleteAnswer(false));
    assert_eq!(app.settings.review_drafts.len(), 1);
    send(&mut app, CommentMsg::Delete(id));
    send(&mut app, CommentMsg::DeleteAnswer(true));
    assert!(app.settings.review_drafts.is_empty());
}
