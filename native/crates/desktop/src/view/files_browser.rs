//! The Files browser controls and the child-window placeholder.

use crate::app::{App, Msg};
use crate::browser::BrowserBounds;
use crate::files_ui::{BrowserMsg, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, Kind, Look, Role};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::Widget;
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::widget::{column, row};
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme};

/// Draws the address controls, page status, errors, and native child area.
pub(super) fn browser(app: &App, palette: Palette) -> Element<'static, Msg> {
    let look = Look::new(palette);
    let state = &app.files.browser;
    let address = ui::field(&look, "localhost:5173", state.address.clone())
        .compact()
        .mono()
        .on_input(|value| Msg::Files(FilesMsg::Browser(BrowserMsg::Address(value))))
        .on_submit(Msg::Files(FilesMsg::Browser(BrowserMsg::Navigate)));
    let controls = row![
        ui::btn(&look, Kind::Default, "Back").on_press(Msg::Files(FilesMsg::Browser(
            BrowserMsg::Command(dawsha_browser::Operation::Back)
        ))),
        ui::btn(&look, Kind::Default, "Forward").on_press(Msg::Files(FilesMsg::Browser(
            BrowserMsg::Command(dawsha_browser::Operation::Forward)
        ))),
        ui::btn(&look, Kind::Default, "Reload").on_press(Msg::Files(FilesMsg::Browser(
            BrowserMsg::Command(dawsha_browser::Operation::Reload)
        ))),
        ui::btn(&look, Kind::Primary, "Open")
            .on_press(Msg::Files(FilesMsg::Browser(BrowserMsg::Navigate))),
        ui::btn(&look, Kind::Default, "Clear site data")
            .on_press(Msg::Files(FilesMsg::Browser(BrowserMsg::AskClear))),
        ui::btn(
            &look,
            Kind::Default,
            if state.picking {
                "Cancel pick"
            } else {
                "Pick element"
            },
        )
        .on_press(Msg::Files(FilesMsg::Browser(BrowserMsg::Pick(
            !state.picking
        )))),
        ui::btn(&look, Kind::Danger, "Close browser").on_press(Msg::Files(FilesMsg::Browser(
            BrowserMsg::Command(dawsha_browser::Operation::Close)
        ))),
    ]
    .spacing(ui::tokens::SP2)
    .wrap()
    .vertical_spacing(ui::tokens::SP2);
    let mut content = column![address, controls].spacing(ui::tokens::SP3);
    if let Some(problem) = &state.failure {
        let mut actions = Vec::new();
        if problem.contains("WebView2") {
            actions.push(
                ui::btn(&look, Kind::Default, "Install WebView2")
                    .on_press(Msg::Files(FilesMsg::Browser(BrowserMsg::OpenInstallPage)))
                    .into(),
            );
        }
        content = content.push(ui::error_block(
            &look,
            "Browser problem",
            problem.clone(),
            None,
            actions,
        ));
    }
    if !state.title.is_empty() {
        content = content.push(ui::t(&look, Role::Secondary, state.title.clone()));
    }
    if state.picking {
        content = content.push(ui::callout(
            &look,
            ui::Severity::Info,
            "Click an element in the page, or press Escape to cancel.",
            None,
        ));
    }
    if let Some(element) = &state.picked {
        let target = app
            .panes
            .get(app.focused)
            .filter(|pane| pane.kind.agent().is_some())
            .map_or_else(|| "No agent focused".to_string(), |pane| pane.name.clone());
        let details = column![
            ui::t(&look, Role::Mono, element.selector.clone()),
            ui::t(&look, Role::Secondary, element.name.clone()),
            ui::field(&look, "What should change?", state.pick_note.clone())
                .on_input(|note| Msg::Files(FilesMsg::Browser(BrowserMsg::PickNote(note)))),
            ui::t(&look, Role::Secondary, format!("Send to {target}")),
            row![
                ui::btn(&look, Kind::Primary, "Send element to agent")
                    .on_press(Msg::Files(FilesMsg::Browser(BrowserMsg::SendPicked))),
                ui::btn(&look, Kind::Default, "Cancel")
                    .on_press(Msg::Files(FilesMsg::Browser(BrowserMsg::DismissPicked))),
            ]
            .spacing(ui::tokens::SP2)
            .wrap()
            .vertical_spacing(ui::tokens::SP2),
        ]
        .spacing(ui::tokens::SP2);
        content = content.push(ui::card_headed(
            &look,
            "Selected page element",
            Vec::new(),
            details,
        ));
    }
    if !state.errors.is_empty() {
        let mut error_lines = column![].spacing(ui::tokens::SP1);
        for line in state.errors.iter().rev() {
            error_lines = error_lines.push(ui::t(&look, Role::MonoSm, line.clone()));
        }
        let lines = ui::scroll(&look, error_lines);
        content = content.push(
            ui::card_headed(&look, "Console errors", Vec::new(), lines)
                .height(Length::Fixed(150.0)),
        );
    }
    let surface_visible = crate::app::files::browser::surface_visible(app);
    let surface: Element<'static, Msg> = BrowserSurface {
        visible: surface_visible,
    }
    .into();
    content = content.push(
        ui::card(&look, surface)
            .width(Length::Fill)
            .height(Length::Fill),
    );
    if state.clear_confirm {
        let dialog = ui::confirm(
            &look,
            ui::Verb::Delete,
            "browser data",
            "browser site data",
            "removes cookies and saved site storage",
            Msg::Files(FilesMsg::Browser(BrowserMsg::ClearChoice(true))),
            Msg::Files(FilesMsg::Browser(BrowserMsg::ClearChoice(false))),
        );
        ui::modal(
            &look,
            content,
            dialog,
            Msg::Files(FilesMsg::Browser(BrowserMsg::ClearChoice(false))),
        )
    } else {
        content.into()
    }
}

struct SurfaceState {
    last: Option<(BrowserBounds, bool)>,
}

struct BrowserSurface {
    visible: bool,
}

impl Widget<Msg, Theme, Renderer> for BrowserSurface {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SurfaceState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SurfaceState { last: None })
    }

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
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _viewport: &Rectangle,
    ) {
        if !matches!(
            event,
            Event::Window(_) | Event::Mouse(_) | Event::Touch(_) | Event::Keyboard(_)
        ) {
            return;
        }
        let bounds = layout.bounds();
        let clipped = bounds.intersection(_viewport);
        let current = BrowserBounds {
            x: f64::from(bounds.x),
            y: f64::from(bounds.y),
            width: f64::from(bounds.width),
            height: f64::from(bounds.height),
        };
        let state = tree.state.downcast_mut::<SurfaceState>();
        let visible =
            self.visible && clipped.is_some_and(|area| area.width > 0.0 && area.height > 0.0);
        if state.last != Some((current, visible)) {
            state.last = Some((current, visible));
            shell.publish(Msg::Files(FilesMsg::Browser(BrowserMsg::Bounds(
                current, visible,
            ))));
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

impl From<BrowserSurface> for Element<'static, Msg> {
    fn from(surface: BrowserSurface) -> Self {
        Element::new(surface)
    }
}
