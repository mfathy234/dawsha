//! Text typed into the request's code editors is what the request holds, whatever is switched next.

use dawsha_desktop::app::http::code::{CodeMsg, CodeSlot};
use dawsha_desktop::app::http::{HttpMsg, RequestSection};
use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::ui::code_editor::Event;
use iced::keyboard::{self, key, Key, Location, Modifiers};
use serde_json::{json, Value};

fn run(app: &mut App, message: HttpMsg) {
    let _ = update(app, Msg::Http(message));
}

fn type_into(app: &mut App, slot: CodeSlot, text: &str) {
    let press = Event::Press {
        offset: 0,
        clicks: 1,
    };
    run(app, HttpMsg::Code(CodeMsg::Pointer(slot, press)));
    let _ = update(
        app,
        Msg::Key(keyboard::Event::KeyPressed {
            key: Key::Character(text.into()),
            modified_key: Key::Character(text.into()),
            physical_key: key::Physical::Code(key::Code::KeyX),
            location: Location::Standard,
            modifiers: Modifiers::default(),
            text: Some(text.into()),
            repeat: false,
        }),
    );
}

fn saved(app: &App) -> Value {
    serde_json::from_str(&app.http.editor.text()).unwrap_or_default()
}

#[test]
fn typed_text_survives_section_tab_and_phase_switches() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.layout = Layout::Http;
    let request = |id: &str| {
        json!({"id":id,"name":id,"method":"POST","url":"https://example.test","params":[],"headers":[],
            "body":{"type":"raw","language":"json","text":"a\r\nb"},"scripts":{"postResponse":""}})
    };
    app.http.workspace = Some(json!({"collections":[{"id":"c","order":["one","two"],
        "requests":{"one":request("one"),"two":request("two")}}]}));
    app.http.collection_id = Some("c".to_owned());
    run(&mut app, HttpMsg::SelectRequest("one".to_owned()));
    run(&mut app, HttpMsg::SetRequestSection(RequestSection::Body));
    assert_eq!(app.http.body_editor.text(), "a\r\nb");

    type_into(&mut app, CodeSlot::Body, "x");
    assert_eq!(saved(&app)["body"]["text"], "xa\r\nb");

    run(
        &mut app,
        HttpMsg::SetRequestSection(RequestSection::Scripts),
    );
    type_into(&mut app, CodeSlot::Script, "s");
    run(&mut app, HttpMsg::ScriptPhase(true));
    run(&mut app, HttpMsg::SelectRequest("two".to_owned()));
    run(&mut app, HttpMsg::SetRequestSection(RequestSection::Body));
    assert_eq!(app.http.body_editor.text(), "a\r\nb");

    run(&mut app, HttpMsg::ActivateRequest("one".to_owned()));
    run(&mut app, HttpMsg::SetRequestSection(RequestSection::Body));
    assert_eq!(app.http.body_editor.text(), "xa\r\nb");
    assert_eq!(saved(&app)["scripts"]["postResponse"], "s");
}
