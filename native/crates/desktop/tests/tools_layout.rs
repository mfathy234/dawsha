use dawsha_desktop::app::tools::ToolPage;
use dawsha_desktop::app::App;
use dawsha_desktop::settings::{Accent, Settings, Theme};
use dawsha_desktop::theme::palette;
use dawsha_desktop::view::tools::tools_view;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{Pixels, Size};

fn renderer() -> iced::Renderer {
    iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        dawsha_desktop::ui::fonts::ui(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available")
}

fn layout<'a>(
    app: &'a App,
    width: f32,
    renderer: &iced::Renderer,
) -> (iced::Element<'a, dawsha_desktop::app::Msg>, Tree, Node) {
    let mut element = tools_view(app, palette(app.settings.theme, app.settings.accent));
    let mut tree = Tree::new(&element);
    let node = element.as_widget_mut().layout(
        &mut tree,
        renderer,
        &Limits::new(Size::ZERO, Size::new(f32::from(width), 800.0)),
    );
    (element, tree, node)
}

fn children_fit_width(node: &Node) -> bool {
    node.children().iter().all(|child| {
        child.bounds().x >= -0.5
            && child.bounds().x + child.size().width <= node.size().width + 0.5
            && children_fit_width(child)
    })
}

#[test]
fn tool_regions_fit_across_the_requested_width_theme_and_content_matrix() {
    let pages = [
        ToolPage::Jwt,
        ToolPage::Json,
        ToolPage::Encrypt,
        ToolPage::Regex,
        ToolPage::Diff,
        ToolPage::Converter,
    ];
    let renderer = renderer();
    for theme in [Theme::Midnight, Theme::GithubLight] {
        for filled in [false, true] {
            for page in pages {
                let mut app = App::new(None, String::new(), Settings::default());
                app.settings_file = None;
                app.settings.theme = theme;
                app.settings.accent = Accent::Emerald;
                app.tools.page = page;
                if filled {
                    let active = app.tools.for_page_mut(page);
                    active.left = iced::widget::text_editor::Content::with_text("مرحبا 🙂 example");
                    active.right = iced::widget::text_editor::Content::with_text("مرحبا عالم");
                    active.converter_timestamp = "now".into();
                    active.converter_cron = "*/15 9-17 * * 1-5".into();
                    active.converter_encoding =
                        iced::widget::text_editor::Content::with_text("مرحبا");
                }
                for width in [1000.0, 1280.0, 1600.0] {
                    let (_, _, node) = layout(&app, width, &renderer);
                    assert!(node.size().width <= width + 0.5);
                    assert!(
                        children_fit_width(&node),
                        "a {page:?} region is clipped at {width}px in {theme:?}"
                    );
                }
            }
        }
    }
}
