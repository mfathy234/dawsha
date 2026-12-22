//! The design system's foundations: fonts load and every icon is a valid SVG document.

use dawsha_desktop::ui::{fonts, icons};

#[test]
fn every_bundled_font_is_a_truetype_file() {
    assert_eq!(fonts::FILES.len(), 9);
    for file in fonts::FILES {
        assert!(file.len() > 10_000);
        assert_eq!(&file[..4], &[0, 1, 0, 0], "TrueType header");
    }
}

#[test]
fn every_icon_is_a_complete_svg() {
    assert_eq!(icons::ALL.len(), 87);
    for (name, icon) in icons::ALL {
        let document = icon.document();
        assert!(
            document.starts_with("<svg") && document.ends_with("</svg>"),
            "{name}"
        );
        assert!(
            !icon.body.contains("currentColor"),
            "{name} must be tinted by style"
        );
        assert!(icon.size >= 8 && icon.stroke > 0.0, "{name}");
    }
}
