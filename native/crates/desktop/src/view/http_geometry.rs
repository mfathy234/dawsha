//! Calculates the HTTP workspace pane bounds for headless layout checks.

use crate::app::http::HttpLayout;

/// A rectangle occupied by one HTTP workspace region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HttpRegion {
    /// Left edge in logical pixels.
    pub x: f32,
    /// Top edge in logical pixels.
    pub y: f32,
    /// Region width in logical pixels.
    pub width: f32,
    /// Region height in logical pixels.
    pub height: f32,
}

/// The side rail, main area and request/response bounds at a given window size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HttpRegionPlan {
    /// HTTP navigation and collection side pane.
    pub sidebar: HttpRegion,
    /// Request workspace bounds.
    pub request: HttpRegion,
    /// Response workspace bounds when visible.
    pub response: Option<HttpRegion>,
    /// The seam between request and response when visible.
    pub seam: Option<HttpRegion>,
    /// Request code drawer when open.
    pub code_drawer: Option<HttpRegion>,
}

/// Calculates non-overlapping bounds using the Electron HTTP pane widths.
pub fn http_region_plan(width: f32, height: f32, layout: HttpLayout) -> HttpRegionPlan {
    let sidebar_width = width.min(272.0);
    let content_width = (width - sidebar_width).max(0.0);
    let content_x = sidebar_width;
    let drawer_width = if layout == HttpLayout::Code {
        content_width.min(380.0)
    } else {
        0.0
    };
    let main_width = (content_width - drawer_width).max(0.0);
    let side = HttpRegion {
        x: 0.0,
        y: 0.0,
        width: sidebar_width,
        height,
    };
    let gap = 8.0_f32.min(main_width);
    let pane_width = ((main_width - gap) / 2.0).max(0.0);
    let request = match layout {
        HttpLayout::Stack => HttpRegion {
            x: content_x,
            y: 0.0,
            width: main_width,
            height: ((height - gap) / 2.0).max(0.0),
        },
        HttpLayout::Side | HttpLayout::Code => HttpRegion {
            x: content_x,
            y: 0.0,
            width: pane_width,
            height,
        },
    };
    let (response, seam) = match layout {
        HttpLayout::Side => (
            Some(HttpRegion {
                x: content_x + pane_width + gap,
                y: 0.0,
                width: pane_width,
                height,
            }),
            Some(HttpRegion {
                x: content_x + pane_width,
                y: 0.0,
                width: gap,
                height,
            }),
        ),
        HttpLayout::Stack => (
            Some(HttpRegion {
                x: content_x,
                y: request.height + gap,
                width: main_width,
                height: ((height - gap) / 2.0).max(0.0),
            }),
            Some(HttpRegion {
                x: content_x,
                y: request.height,
                width: main_width,
                height: gap,
            }),
        ),
        HttpLayout::Code => (
            Some(HttpRegion {
                x: content_x + pane_width + gap,
                y: 0.0,
                width: pane_width,
                height,
            }),
            Some(HttpRegion {
                x: content_x + pane_width,
                y: 0.0,
                width: gap,
                height,
            }),
        ),
    };
    let code_drawer = (drawer_width > 0.0).then_some(HttpRegion {
        x: content_x + main_width,
        y: 0.0,
        width: drawer_width,
        height,
    });
    HttpRegionPlan {
        sidebar: side,
        request,
        response,
        seam,
        code_drawer,
    }
}
