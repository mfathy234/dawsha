use dawsha_desktop::layout::{grid, term_size, Rect};

const AREA: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 1000.0,
    h: 600.0,
};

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
    let roomy = Rect {
        x: 0.0,
        y: 0.0,
        w: 400.0,
        h: 200.0,
    };
    assert_eq!(term_size(roomy, 8.0, 16.0, 10.0), (47, 11));
}
