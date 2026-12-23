//! The room the HTML preview is placed over, and the bar above it in Files.

use crate::app::html_view::HtmlMsg;
use crate::app::Msg;
use crate::file_actions::FileAction;
use crate::files_ui::FilesMsg;
use crate::ui::{self, Ink, Kind, Look, Role};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Tree, Widget};
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Event, Length, Rectangle, Renderer, Size, Theme};

const NOTE: &str = "Runs in a sandbox with no network. Scripts are off.";

/// The preview of an HTML tab.
pub(super) fn files<'a>(look: &Look, path: &str) -> Element<'a, Msg> {
    let open = Msg::Files(FilesMsg::FileAction(
        FileAction::OpenBrowser,
        Some(path.to_string()),
    ));
    let bar = row![
        container(ui::line(look, Role::Secondary, Ink::Text2, NOTE))
            .width(Length::Fill)
            .clip(true),
        ui::btn(look, Kind::Default, "Open in browser")
            .size(ui::Size::Sm)
            .on_press(open),
    ]
    .spacing(ui::tokens::SP3)
    .align_y(Alignment::Center)
    .padding([ui::tokens::SP2, ui::tokens::SP4]);
    column![bar, stage(Place::Files)].into()
}

/// Which screen the room is on, so that moving between them reports it again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    Files,
    Response,
    Side,
}

/// The empty room the native view covers; it reports where it is.
pub(super) fn stage<'a>(place: Place) -> Element<'a, Msg> {
    Element::new(Stage(place))
}

struct Stage(Place);

type Told = Option<(Place, Rectangle)>;

impl Widget<Msg, Theme, Renderer> for Stage {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Told>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Told::None)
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
        _event: &Event,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Msg>,
        _viewport: &Rectangle,
    ) {
        let now = Some((self.0, layout.bounds()));
        let told = tree.state.downcast_mut::<Told>();
        if *told != now {
            *told = now;
            shell.publish(Msg::Html(HtmlMsg::Stage(layout.bounds())));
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
