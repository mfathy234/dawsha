use dawsha_desktop::layout::{grid, term_size, Rect};

const AREA: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 1000.0,
    h: 600.0,
};

#[test]
fn one_pane_fills_the_area() {
    assert_eq!(grid(1, AREA, 8.0), vec![AREA]);
}

#[test]
fn zero_panes_is_empty() {
    assert_eq!(grid(0, AREA, 8.0), vec![]);
}

#[test]
fn two_panes_side_by_side_with_a_gap() {
    assert_eq!(
        grid(2, AREA, 10.0),
        vec![
            Rect {
                x: 0.0,
                y: 0.0,
                w: 495.0,
                h: 600.0
            },
            Rect {
                x: 505.0,
                y: 0.0,
                w: 495.0,
                h: 600.0
            },
        ]
    );
}

#[test]
fn four_panes_make_a_two_by_two_grid() {
    let r = grid(4, AREA, 0.0);
    assert_eq!(r.len(), 4);
    assert_eq!(
        r[0],
        Rect {
            x: 0.0,
            y: 0.0,
            w: 500.0,
            h: 300.0
        }
    );
    assert_eq!(
        r[3],
        Rect {
            x: 500.0,
            y: 300.0,
            w: 500.0,
            h: 300.0
        }
    );
}

#[test]
fn nine_panes_make_three_by_three_in_row_order() {
    let r = grid(
        9,
        Rect {
            x: 10.0,
            y: 20.0,
            w: 900.0,
            h: 300.0,
        },
        0.0,
    );
    assert_eq!(
        r[1],
        Rect {
            x: 310.0,
            y: 20.0,
            w: 300.0,
            h: 100.0
        }
    );
    assert_eq!(
        r[3],
        Rect {
            x: 10.0,
            y: 120.0,
            w: 300.0,
            h: 100.0
        }
    );
}

#[test]
fn a_short_last_row_stretches_to_full_width() {
    let r = grid(3, AREA, 0.0);
    assert_eq!(r[0].w, 500.0);
    assert_eq!(
        r[2],
        Rect {
            x: 0.0,
            y: 300.0,
            w: 1000.0,
            h: 300.0
        }
    );
}

#[test]
fn term_size_counts_whole_cells_inside_padding() {
    let pane = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 200.0,
    };
    assert_eq!(term_size(pane, 8.0, 16.0, 10.0), (47, 11));
}

#[test]
fn term_size_is_at_least_one_by_one() {
    assert_eq!(
        term_size(
            Rect {
                x: 0.0,
                y: 0.0,
                w: 5.0,
                h: 5.0
            },
            8.0,
            16.0,
            10.0
        ),
        (1, 1)
    );
    assert_eq!(term_size(AREA, 0.0, 16.0, 0.0), (1, 37));
}

#[test]
fn grid_drops_columns_when_panes_would_be_too_narrow() {
    use dawsha_desktop::layout::{grid_min, Rect};
    let area = Rect {
        x: 0.0,
        y: 0.0,
        w: 1000.0,
        h: 800.0,
    };
    // Nine panes are 3 x 3 when there is room...
    assert_eq!(
        grid_min(9, area, 8.0, 300.0)
            .iter()
            .filter(|r| r.y == 0.0)
            .count(),
        3
    );
    // ...but 2 per row when a pane must be at least 450 px wide.
    let narrow = grid_min(9, area, 8.0, 450.0);
    assert_eq!(narrow.len(), 9);
    assert_eq!(narrow.iter().filter(|r| r.y == 0.0).count(), 2);
    assert!(narrow.iter().all(|r| r.w >= 450.0));
    // One column is always allowed.
    assert_eq!(
        grid_min(3, Rect { w: 100.0, ..area }, 8.0, 450.0)
            .iter()
            .filter(|r| r.y == 0.0)
            .count(),
        1
    );
}

#[test]
fn grid_balances_width_and_height_when_both_are_tight() {
    use dawsha_desktop::layout::{grid_fit, Rect};
    // Six panes in a narrow, tall area: one column would make panes 1/6 high.
    let area = Rect {
        x: 0.0,
        y: 0.0,
        w: 660.0,
        h: 740.0,
    };
    let rects = grid_fit(6, area, 8.0, 560.0, 200.0);
    let per_row = rects.iter().filter(|r| r.y == 0.0).count();
    assert_eq!(per_row, 2, "two columns of three beat one column of six");
    // Roomy windows keep the square layout.
    let wide = Rect {
        w: 2400.0,
        h: 1400.0,
        ..area
    };
    assert_eq!(
        grid_fit(9, wide, 8.0, 560.0, 200.0)
            .iter()
            .filter(|r| r.y == 0.0)
            .count(),
        3
    );
}
