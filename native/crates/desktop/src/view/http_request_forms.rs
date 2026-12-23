//! The request Settings and the pieces the request forms share.

use crate::app::http::{HttpMenu, HttpMsg, HttpState};
use crate::app::Msg;
use crate::ui::http_field::{self, CellStyle};
use crate::ui::{self, http_buttons, http_kit, Ink, Look, Role};
use iced::alignment::Vertical;
use iced::widget::{column, container, row};
use iced::{Element, Length, Padding};
use serde_json::Value;

pub(super) const AUTH_TYPES: [(&str, &str); 9] = [
    ("inherit", "Inherit from collection"),
    ("none", "No auth"),
    ("bearer", "Bearer token"),
    ("basic", "Basic auth"),
    ("apikey", "API key"),
    ("oauth2", "OAuth 2.0"),
    ("digest", "Digest"),
    ("aws", "AWS Signature"),
    ("ntlm", "NTLM"),
];

pub(super) fn section(state: &HttpState) -> Value {
    serde_json::from_str(&state.section_editor.text()).unwrap_or(Value::Null)
}

pub(super) fn with(object: &Value, key: &str, value: Value) -> Msg {
    let mut next = object.clone();
    if let Some(fields) = next.as_object_mut() {
        fields.insert(key.to_owned(), value);
    }
    Msg::Http(HttpMsg::SetSectionData(next.to_string()))
}

pub(super) fn label_of(list: &[(&str, &'static str)], value: &str) -> &'static str {
    list.iter()
        .find(|item| item.0 == value)
        .map_or(list[0].1, |item| item.1)
}

/// A button that opens a list of choices and writes the chosen one into `key`.
pub(super) fn choice<'a>(
    state: &HttpState,
    look: &Look,
    menu: HttpMenu,
    current: &str,
    list: &'static [(&'static str, &'static str)],
    width: Length,
    make: &dyn Fn(&str) -> Msg,
) -> Element<'a, Msg> {
    let popup = (state.menu == Some(menu)).then(|| {
        let items = list
            .iter()
            .map(|(value, label)| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    *label,
                    None,
                    *value == current,
                    Some(make(value)),
                )
            })
            .collect();
        ui::menu(look, 220.0, items)
    });
    ui::hung_menu(
        http_buttons::drop_button(
            look,
            None,
            label_of(list, current),
            width,
            Msg::Http(HttpMsg::ToggleMenu(Some(menu))),
        ),
        popup,
        Msg::Http(HttpMsg::ToggleMenu(None)),
    )
}

/// The Settings section: one setting per line.
pub(super) fn settings<'a>(state: &'a HttpState, look: &Look) -> Element<'a, Msg> {
    let settings = section(state);
    let flag = |key: &str, default: bool| settings[key].as_bool().unwrap_or(default);
    let verify = settings["verifySsl"].as_str() == Some("on");
    let line = |title: &'static str, note: &'static str, control: Element<'a, Msg>| {
        http_kit::ruled(
            look,
            container(
                row![
                    column![
                        ui::tc(look, Role::Body, Ink::Text, title),
                        ui::tc(look, Role::Caption, Ink::Text3, note)
                    ]
                    .spacing(ui::tokens::SP_H)
                    .width(Length::Fill),
                    control
                ]
                .spacing(ui::tokens::SP3)
                .align_y(Vertical::Center),
            )
            .padding(Padding::from([10.0, ui::tokens::SP3])),
        )
    };
    let switch = |key: &'static str, on: bool| {
        let object = settings.clone();
        ui::toggle(look, on, move |next| with(&object, key, Value::Bool(next)))
    };
    let number = |key: &'static str, default: u64| -> Element<'a, Msg> {
        let object = settings.clone();
        let value = settings[key].as_u64().unwrap_or(default).to_string();
        let input = http_field::cell(
            look,
            "",
            &value,
            &[],
            CellStyle {
                mono: true,
                ..CellStyle::default()
            },
            Some(Box::new(move |text| {
                with(
                    &object,
                    key,
                    Value::from(text.trim().parse::<u64>().unwrap_or(0)),
                )
            })),
        );
        http_kit::fill(look.p.raised, ui::tokens::R_CONTROL, input)
            .width(Length::Fixed(90.0))
            .into()
    };
    let verify_object = settings.clone();
    let verify_switch = ui::toggle(look, verify, move |next| {
        with(
            &verify_object,
            "verifySsl",
            Value::String(if next { "on" } else { "off" }.to_owned()),
        )
    });
    column![
        line(
            "Verify SSL certificates",
            match settings["verifySsl"].as_str() {
                Some("on") => "Always, for this request",
                Some("off") => "Off for this request",
                _ => "Automatic: off for localhost, on everywhere else",
            },
            verify_switch
        ),
        line(
            "Follow redirects",
            "Up to the limit below, keeping the method on 307 and 308",
            switch("followRedirects", flag("followRedirects", true))
        ),
        line(
            "Send cookies from the jar",
            "Cookies set by earlier responses on the same host",
            switch("useCookieJar", flag("useCookieJar", true))
        ),
        line(
            "Encode URL automatically",
            "Percent-encode the path and query",
            switch("encodeUrl", flag("encodeUrl", true))
        ),
        line(
            "Use the system proxy",
            "Reads HTTPS_PROXY and the OS settings",
            switch("useSystemProxy", flag("useSystemProxy", false))
        ),
        line("Maximum redirects", "", number("maxRedirects", 10)),
        line("Timeout", "In milliseconds", number("timeoutMs", 30_000)),
    ]
    .into()
}
