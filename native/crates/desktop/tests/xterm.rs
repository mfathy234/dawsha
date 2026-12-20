use dawsha_desktop::xterm::{ansi16, cube_or_grey};

#[test]
fn the_first_sixteen_come_from_the_theme() {
    assert_eq!(cube_or_grey(0), None);
    assert_eq!(cube_or_grey(15), None);
    assert_eq!(ansi16(1, true), Some((0xff, 0x7b, 0x7b)));
    assert_eq!(ansi16(1, false), Some((0xb3, 0x26, 0x1e)));
    assert_eq!(ansi16(15, false), Some((0x14, 0x1a, 0x22)));
    assert_eq!(ansi16(16, true), None);
}

#[test]
fn the_colour_cube_matches_xterm() {
    assert_eq!(cube_or_grey(16), Some((0, 0, 0)));
    assert_eq!(cube_or_grey(17), Some((0, 0, 95)));
    assert_eq!(cube_or_grey(21), Some((0, 0, 255)));
    assert_eq!(cube_or_grey(196), Some((255, 0, 0)));
    assert_eq!(cube_or_grey(208), Some((255, 135, 0)));
    assert_eq!(cube_or_grey(231), Some((255, 255, 255)));
}

#[test]
fn the_grey_ramp_matches_xterm() {
    assert_eq!(cube_or_grey(232), Some((8, 8, 8)));
    assert_eq!(cube_or_grey(244), Some((128, 128, 128)));
    assert_eq!(cube_or_grey(255), Some((238, 238, 238)));
}
