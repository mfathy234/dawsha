use dawsha_core::style::{is_plain, look_at, runs_from_looks, Color, Look, Run, BOLD, INVERSE};

fn red() -> Look {
    Look {
        fg: Color::Indexed(1),
        ..Look::default()
    }
}

#[test]
fn colours_round_trip_through_u32() {
    for c in [
        Color::Default,
        Color::Indexed(0),
        Color::Indexed(255),
        Color::Rgb(1, 2, 3),
        Color::Rgb(255, 255, 255),
    ] {
        assert_eq!(Color::from_u32(c.to_u32()), Some(c));
    }
    assert_eq!(Color::Default.to_u32(), 0);
    assert_eq!(Color::Indexed(7).to_u32(), 0x0100_0007);
    assert_eq!(Color::Rgb(0x12, 0x34, 0x56).to_u32(), 0x0212_3456);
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

#[test]
fn plain_rows_have_no_runs() {
    assert!(runs_from_looks(&[Look::default(); 10]).is_empty());
    assert!(runs_from_looks(&[]).is_empty());
    assert!(is_plain(&[]));
    assert!(is_plain(&[Run {
        len: 4,
        look: Look::default()
    }]));
    assert!(!is_plain(&[Run {
        len: 4,
        look: red()
    }]));
}

#[test]
fn very_long_runs_are_split() {
    let looks = vec![red(); 70_000];
    let runs = runs_from_looks(&looks);
    assert_eq!(runs.len(), 2);
    assert_eq!(
        runs.iter().map(|r| usize::from(r.len)).sum::<usize>(),
        70_000
    );
    assert!(runs.iter().all(|r| r.look == red()));
}

#[test]
fn look_at_finds_the_run_for_a_character() {
    let inverse = Look {
        flags: INVERSE,
        ..Look::default()
    };
    let runs = [
        Run {
            len: 2,
            look: red(),
        },
        Run {
            len: 3,
            look: inverse,
        },
    ];
    assert_eq!(look_at(&runs, 0), red());
    assert_eq!(look_at(&runs, 1), red());
    assert_eq!(look_at(&runs, 2), inverse);
    assert_eq!(look_at(&runs, 4), inverse);
    assert_eq!(look_at(&runs, 5), Look::default());
    assert_eq!(look_at(&[], 0), Look::default());
}
