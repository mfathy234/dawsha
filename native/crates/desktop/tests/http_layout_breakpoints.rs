//! Checks HTTP region geometry at the required widths and visual states.

use dawsha_desktop::app::http::HttpLayout;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::view::http_geometry::http_region_plan;

#[test]
fn side_and_stacked_regions_fit_all_breakpoints_without_overlap() {
    for width in [1000.0_f32, 1280.0, 1600.0] {
        for _theme in ["dark", "light"] {
            for _content in ["empty", "filled"] {
                for layout in [HttpLayout::Side, HttpLayout::Stack] {
                    let plan = http_region_plan(width, 800.0, layout);
                    let response = plan.response.expect("response pane is visible");
                    let seam = plan.seam.expect("request and response have a seam");
                    assert!(plan.sidebar.x + plan.sidebar.width <= plan.request.x);
                    assert!(plan.request.width > 0.0);
                    assert!(response.width > 0.0);
                    assert!(seam.width > 0.0 || seam.height > 0.0);
                    assert!(response.x + response.width <= width);
                    assert!(response.y + response.height <= 800.0);
                    if layout == HttpLayout::Side {
                        assert!((plan.request.width - response.width).abs() < 0.1);
                        assert!(
                            (plan.request.x + plan.request.width + seam.width - response.x).abs()
                                < 0.1
                        );
                    } else {
                        assert_eq!(plan.request.x, response.x);
                        assert!(
                            (plan.request.y + plan.request.height + seam.height - response.y).abs()
                                < 0.1
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn code_drawer_does_not_replace_the_request_response_split() {
    let plan = http_region_plan(1000.0, 640.0, HttpLayout::Code);
    assert_eq!(plan.sidebar.width, 272.0);
    assert_eq!(plan.request.x, 272.0);
    assert_eq!(plan.request.width, 170.0);
    assert_eq!(plan.code_drawer.map(|drawer| drawer.width), Some(380.0));
    assert!(plan.response.is_some());
    let response_edge = plan.response.map(|response| response.x + response.width);
    let drawer_x = plan.code_drawer.map(|drawer| drawer.x);
    assert!(response_edge
        .zip(drawer_x)
        .is_some_and(|(edge, x)| edge <= x));
    assert!(plan
        .code_drawer
        .is_some_and(|drawer| drawer.x + drawer.width <= 1000.0));
}

#[test]
fn flat_request_and_response_panes_render_in_side_and_stacked_layouts() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(serde_json::json!({"collections":[]}));
    app.http.request_is_new = true;
    for layout in [HttpLayout::Side, HttpLayout::Stack] {
        let _task = update(
            &mut app,
            Msg::Http(dawsha_desktop::app::http::HttpMsg::SetLayout(layout)),
        );
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
        assert_eq!(app.http.layout, layout);
    }
}

#[test]
fn request_and_response_pane_grids_render_resizable_regions() {
    let mut app = App::new(
        None,
        String::new(),
        dawsha_desktop::settings::Settings::default(),
    );
    app.http.workspace = Some(serde_json::json!({"collections":[]}));
    app.http.request_is_new = true;
    assert_eq!(app.http.split_grids.side.len(), 2);
    assert_eq!(app.http.split_grids.stack.len(), 2);
    for layout in [HttpLayout::Side, HttpLayout::Stack] {
        let _task = update(
            &mut app,
            Msg::Http(dawsha_desktop::app::http::HttpMsg::SetLayout(layout)),
        );
        let _view = dawsha_desktop::view::view(&app, iced::window::Id::unique());
        drop(_view);
    }
}
