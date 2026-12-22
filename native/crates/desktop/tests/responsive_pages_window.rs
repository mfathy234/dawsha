//! Headless render checks for the three layouts at the supported review widths.

use dawsha_desktop::app::{App, Layout};
use dawsha_desktop::services_ui::Page;
use dawsha_desktop::settings::Settings;
use iced::advanced::layout::{Limits, Node};
use iced::advanced::renderer::Headless;
use iced::advanced::widget::Tree;
use iced::{window, Pixels, Size};

fn layout_tree(app: &App, width: f32) -> Node {
    let mut element = dawsha_desktop::view::view(app, window::Id::unique());
    let renderer = iced::futures::executor::block_on(<iced::Renderer as Headless>::new(
        Default::default(),
        Pixels(13.0),
        Some("tiny-skia"),
    ))
    .expect("software renderer is available");
    let mut tree = Tree::new(&element);
    element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &Limits::new(Size::ZERO, Size::new(width, 900.0)),
    )
}

fn descendants_fit_width(node: &Node) -> bool {
    node.children().iter().all(|child| {
        child.bounds().x >= -0.5
            && child.bounds().x + child.size().width <= node.size().width + 0.5
            && descendants_fit_width(child)
    })
}

fn siblings_do_not_overlap(node: &Node) -> bool {
    let children = node.children();
    for left in 0..children.len() {
        for right in left + 1..children.len() {
            let a = &children[left];
            let b = &children[right];
            let same_bounds = (a.bounds().x - b.bounds().x).abs() < 0.5
                && (a.bounds().y - b.bounds().y).abs() < 0.5
                && (a.size().width - b.size().width).abs() < 0.5
                && (a.size().height - b.size().height).abs() < 0.5;
            let overlap_x = a.bounds().x.max(b.bounds().x)
                < (a.bounds().x + a.size().width).min(b.bounds().x + b.size().width) - 0.5;
            let overlap_y = a.bounds().y.max(b.bounds().y)
                < (a.bounds().y + a.size().height).min(b.bounds().y + b.size().height) - 0.5;
            assert!(
                same_bounds || !overlap_x || !overlap_y,
                "sibling content overlaps: {:?} and {:?}",
                a.bounds(),
                b.bounds()
            );
        }
    }
    children.iter().all(siblings_do_not_overlap)
}

fn files_editor_height(node: &Node) -> Option<f32> {
    let children = node.children();
    if children.len() == 2
        && (children[0].size().width - 330.0).abs() < 1.0
        && children[1].size().width > 400.0
    {
        return Some(children[1].size().height);
    }
    children.iter().find_map(files_editor_height)
}

#[test]
fn home_files_and_performance_render_at_narrow_and_wide_review_widths() {
    for width in [900.0, 1280.0] {
        for layout_kind in [Layout::Home, Layout::Files, Layout::Services] {
            let mut app = App::new(None, String::new(), Settings::default());
            app.settings_file = None;
            app.layout = layout_kind;
            app.window = Size::new(width, 900.0);
            if layout_kind == Layout::Services {
                app.services.page = Page::Performance;
            }
            // Printed only when the test fails, to say which page it was.
            println!("{layout_kind:?} at {width}px");
            let tree = layout_tree(&app, width);
            assert!((tree.size().width - width).abs() < 0.5);
            assert!((tree.size().height - 900.0).abs() < 0.5);
            assert!(tree.children().iter().all(|child| {
                child.bounds().y >= -0.5
                    && child.bounds().y + child.size().height <= tree.size().height + 0.5
            }));
            assert!(descendants_fit_width(&tree), "content clipped at {width}px");
            assert!(
                siblings_do_not_overlap(&tree),
                "content overlaps at {width}px"
            );
            if layout_kind == Layout::Files {
                let without_notice =
                    files_editor_height(&tree).expect("Files editor panel is present");
                app.files.language_status = Some("Stopped".into());
                let with_notice = layout_tree(&app, width);
                assert!(
                    descendants_fit_width(&with_notice),
                    "Files notice clipped at {width}px"
                );
                assert!(
                    siblings_do_not_overlap(&with_notice),
                    "Files notice overlaps at {width}px"
                );
                let with_notice_height = files_editor_height(&with_notice)
                    .expect("Files editor panel remains present with a notice");
                assert!(
                    (without_notice - with_notice_height).abs() < 0.5,
                    "Files editor height changed at {width}px"
                );
            }
        }
    }
}
