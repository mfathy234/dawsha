//! The Files bottom panel's Browser tab: the bar, the pick composer and the room the native page is placed over.

use crate::app::{App, Msg};
use crate::browser_ui::{address_id, note_id, BrowserMenu, BrowserMsg, Composer};
use crate::theme::Palette;
use crate::ui::{self, files_icons, icons, Ink, Kind, Look, Role};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::Tree;
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::widget::{column, container, responsive, row, stack, Space};
use iced::{keyboard, Alignment, Element, Event, Length, Rectangle, Renderer, Size, Theme};

/// Narrower than this and "Pick element" and "Send errors" become icons, so the bar stays one line.
const WORDS_FROM: f32 = 520.0;
const BAR: f32 = 36.0;
const MESSAGE_MAX: f32 = 84.0;
const NAME_CHARS: usize = 22;
const HINT: &str =
    "Type an address above, for example localhost:5173, to preview your running app here.";

fn send(message: BrowserMsg) -> Msg {
    Msg::Browser(message)
}

/// Draws the tab.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let bar = responsive(move |size| bar(app, &look, size.width >= WORDS_FROM));
    let mut body = column![container(bar).height(Length::Fixed(BAR))];
    if let Some(problem) = problem(app, &look) {
        body = body.push(problem);
    }
    if let Some(composer) = &app.browser.composer {
        let content = composer_view(app, &look, composer);
        body = body.push(ui::scroll_fit(&look, content, f32::INFINITY));
    }
    let body = body.push(stage(app, &look));
    let menu = send_menu(app, &look);
    ui::anchored(body, menu, send(BrowserMsg::CloseMenu))
}

fn bar<'a>(app: &App, look: &Look, words: bool) -> Element<'a, Msg> {
    let state = &app.browser;
    let open = state.open;
    let tool = |icon, tip: &str, enabled: bool, message: BrowserMsg| {
        ui::icon_btn_above(
            look,
            icon,
            tip.to_string(),
            false,
            enabled.then(|| send(message)),
        )
    };
    let address = ui::field(look, "localhost:5173", state.address.clone())
        .id(address_id())
        .compact()
        .on_input(|value| send(BrowserMsg::Address(value)))
        .on_submit(send(BrowserMsg::Navigate));
    let can_pick = open && !state.url.is_empty() && !state.loading;
    let pick_label = if state.picking {
        "Cancel pick"
    } else {
        "Pick element"
    };
    let pick: Element<'a, Msg> = if words {
        ui::btn(look, Kind::Ghost, pick_label)
            .size(ui::Size::Sm)
            .on_press_maybe(can_pick.then(|| send(BrowserMsg::Pick)))
            .into()
    } else {
        ui::icon_btn_above(
            look,
            files_icons::PICK,
            pick_label,
            state.picking,
            can_pick.then(|| send(BrowserMsg::Pick)),
        )
    };
    let count = state.errors.len();
    let errors_label = match count {
        0 => "Send errors".to_string(),
        1 => "Send 1 error".to_string(),
        count => format!("Send {count} errors"),
    };
    let has_errors = open && count > 0;
    let errors: Element<'a, Msg> = if words {
        ui::btn(look, Kind::Ghost, errors_label)
            .size(ui::Size::Sm)
            .on_press_maybe(has_errors.then(|| send(BrowserMsg::SendErrors)))
            .into()
    } else {
        tool(
            files_icons::ERRORS,
            &errors_label,
            has_errors,
            BrowserMsg::SendErrors,
        )
    };
    let bar = row![
        tool(
            icons::CHEVRON_LEFT,
            "Back",
            open && state.back,
            BrowserMsg::Back
        ),
        tool(
            icons::CHEVRON_RIGHT,
            "Forward",
            open && state.forward,
            BrowserMsg::Forward
        ),
        tool(icons::REFRESH, "Reload", open, BrowserMsg::Reload),
        container(address).width(Length::Fill),
        pick,
        tool(
            icons::CODE,
            "Open developer tools",
            open,
            BrowserMsg::DevTools
        ),
        tool(
            files_icons::CAMERA,
            "Send a screenshot to an agent",
            open,
            BrowserMsg::Screenshot
        ),
        errors,
        tool(icons::CLOSE, "Close the browser", open, BrowserMsg::Close),
    ]
    .spacing(ui::tokens::SP1)
    .align_y(Alignment::Center)
    .padding([0.0, ui::tokens::SP2]);
    container(bar)
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}

fn problem<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    let (words, ink) = if app.browser.picking {
        (
            "Click an element, or use Tab and Enter. Esc cancels.".to_string(),
            Ink::Text2,
        )
    } else {
        (app.browser.failure.clone()?, Ink::Danger)
    };
    let install = words == dawsha_browser::NO_WEBVIEW;
    let mut line = row![container(ui::tc(look, Role::Secondary, ink, words)).width(Length::Fill)]
        .spacing(ui::tokens::SP2)
        .align_y(Alignment::Center);
    if install {
        line = line.push(
            ui::btn(look, Kind::Ghost, "Install WebView2")
                .size(ui::Size::Sm)
                .on_press(send(BrowserMsg::InstallWebView)),
        );
    }
    Some(
        container(line)
            .padding([ui::tokens::SP1, ui::tokens::SP3])
            .into(),
    )
}

fn composer_view<'a>(app: &App, look: &Look, composer: &'a Composer) -> Element<'a, Msg> {
    let element = &composer.element;
    let picked = if element.name.is_empty() {
        element.selector.clone()
    } else {
        format!("{} ({})", element.selector, element.name)
    };
    let sessions = crate::app::browser::sessions(app);
    let chosen = sessions
        .iter()
        .find(|(session, _)| Some(*session) == composer.session);
    let ready = chosen.is_some() && !composer.note.trim().is_empty();
    let hint = if sessions.is_empty() {
        "Open a session to send this element."
    } else {
        "What should change?"
    };
    let note = ui::field(look, hint, composer.note.clone())
        .id(note_id())
        .compact()
        .on_input(|value| send(BrowserMsg::Note(value)));
    let message = dawsha_browser::element_message(&composer.url, element, &composer.note);
    let message = ui::region(
        look.p.well,
        ui::scroll_fit(
            look,
            container(ui::t(look, Role::MonoSm, message))
                .padding([ui::tokens::SP1, ui::tokens::SP2])
                .width(Length::Fill),
            MESSAGE_MAX,
        ),
    );
    let name = chosen.map_or_else(|| "No session".to_string(), |(_, name)| short(name));
    let choose = ui::btn(look, Kind::Default, name)
        .size(ui::Size::Sm)
        .trailing(icons::CHEVRON_DOWN)
        .on_press_maybe((!sessions.is_empty()).then(|| send(BrowserMsg::SessionMenu)));
    let list = (app.browser.menu == Some(BrowserMenu::Session))
        .then(|| session_menu(look, &sessions, BrowserMsg::ChooseSession));
    let actions = row![
        ui::anchored_start(choose, list, send(BrowserMsg::CloseMenu)),
        ui::btn(look, Kind::Primary, "Send to session")
            .size(ui::Size::Sm)
            .on_press_maybe(ready.then(|| send(BrowserMsg::SendPicked))),
        ui::btn(look, Kind::Ghost, "Cancel")
            .size(ui::Size::Sm)
            .on_press(send(BrowserMsg::DismissPicked)),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(Alignment::Center)
    .wrap()
    .vertical_spacing(ui::tokens::SP2);
    let details = column![
        ui::tc(look, Role::MonoSm, Ink::Text3, picked),
        note,
        actions,
        message
    ]
    .spacing(ui::tokens::SP2)
    .width(Length::Fill);
    row![
        ui::image_preview_sized(composer.preview.clone(), 72.0, 64.0),
        details
    ]
    .spacing(ui::tokens::SP3)
    .padding([ui::tokens::SP2, ui::tokens::SP3])
    .into()
}

/// A session name short enough for its button.
fn short(name: &str) -> String {
    if name.chars().count() <= NAME_CHARS {
        return name.to_string();
    }
    let head: String = name.chars().take(NAME_CHARS - 1).collect();
    format!("{head}…")
}

fn session_menu<'a>(
    look: &Look,
    sessions: &[(dawsha_core::ids::SessionId, String)],
    choose: impl Fn(dawsha_core::ids::SessionId) -> BrowserMsg,
) -> Element<'a, Msg> {
    let items = sessions
        .iter()
        .map(|(session, name)| {
            ui::menu_item(
                look,
                ui::Lead::None,
                name.clone(),
                None,
                false,
                Some(send(choose(*session))),
            )
        })
        .collect();
    ui::menu(look, 240.0, items)
}

fn send_menu<'a>(app: &App, look: &Look) -> Option<Element<'a, Msg>> {
    matches!(app.browser.menu, Some(BrowserMenu::Send(_))).then(|| {
        session_menu(
            look,
            &crate::app::browser::sessions(app),
            BrowserMsg::SendTo,
        )
    })
}

fn stage<'a>(app: &App, look: &Look) -> Element<'a, Msg> {
    let state = &app.browser;
    let surface = Element::new(Surface {
        known: state.stage,
        focused: state.focused,
        escapes: state.picking || state.composer.is_some(),
    });
    let under: Element<'a, Msg> = if state.url.is_empty() {
        container(ui::tc(look, Role::Body, Ink::Text3, HINT.to_string()).align_x(Alignment::Center))
            .center(Length::Fill)
            .padding(ui::tokens::SP4)
            .into()
    } else {
        Space::new().width(Length::Fill).height(Length::Fill).into()
    };
    ui::region(look.p.well, stack![under, surface])
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Reports the room the page gets, and the clicks and Escapes meant for the window.
struct Surface {
    known: Option<Rectangle>,
    focused: bool,
    escapes: bool,
}

impl Widget<Msg, Theme, Renderer> for Surface {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if self.known != Some(bounds) {
            shell.publish(send(BrowserMsg::Stage(bounds)));
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(_))
                if self.focused && !cursor.is_over(bounds) =>
            {
                shell.publish(send(BrowserMsg::ClickedOutside));
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) if self.escapes => shell.publish(send(BrowserMsg::Escape)),
            _ => {}
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}
