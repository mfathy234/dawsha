use dawsha_core::style::{runs_from_looks, Color, Look, Run, BOLD};

fn red() -> Look {
    Look {
        fg: Color::Indexed(1),
        ..Look::default()
    }
}

#[test]
fn bad_colour_numbers_are_rejected() {
    assert_eq!(Color::from_u32(0x0300_0000), None);
    assert_eq!(Color::from_u32(0x0000_0001), None);
    assert_eq!(Color::from_u32(0x0100_0100), None);
    assert_eq!(Color::from_u32(u32::MAX), None);
}

#[test]
fn equal_neighbours_merge_and_trailing_plain_text_is_dropped() {
    let bold = Look {
        flags: BOLD,
        ..Look::default()
    };
    let looks = [
        red(),
        red(),
        Look::default(),
        bold,
        Look::default(),
        Look::default(),
    ];
    assert_eq!(
        runs_from_looks(&looks),
        vec![
            Run {
                len: 2,
                look: red()
            },
            Run {
                len: 1,
                look: Look::default()
            },
            Run { len: 1, look: bold },
        ]
    );
}
