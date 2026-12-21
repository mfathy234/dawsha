//! Font discovery and filtering tests use only the fonts shipped with Dawsha.

use dawsha_desktop::font_list::{
    families_from_database, filter_arabic, filter_monospace, group_families, search_families,
    FontFamily,
};
use dawsha_desktop::ui::fonts;

fn bundled() -> Vec<FontFamily> {
    let mut db = fontdb::Database::new();
    for file in fonts::FILES {
        db.load_font_data(file.to_vec());
    }
    families_from_database(&db, &[])
}

#[test]
fn bundled_faces_are_classified_without_loading_system_fonts() {
    let families = bundled();
    assert!(families
        .iter()
        .any(|font| font.name == "JetBrains Mono" && font.monospaced));
    assert!(families
        .iter()
        .any(|font| font.name == "Geist" && !font.monospaced));
    assert!(families
        .iter()
        .any(|font| font.name == "Dawsha Arabic" && font.arabic));
}

#[test]
fn groups_search_and_filters_keep_sorted_names() {
    let families = vec![
        FontFamily {
            name: "Geist".into(),
            monospaced: false,
            arabic: false,
            bundled: true,
            advance_em: Some(0.6),
        },
        FontFamily {
            name: "JetBrains Mono".into(),
            monospaced: true,
            arabic: false,
            bundled: true,
            advance_em: Some(0.6),
        },
        FontFamily {
            name: "Cairo".into(),
            monospaced: false,
            arabic: true,
            bundled: false,
            advance_em: Some(0.62),
        },
    ];
    let groups = group_families(&families, "");
    assert_eq!(groups[0].label, "Comes with Dawsha");
    assert_eq!(groups[1].label, "Installed on this PC");
    assert_eq!(groups[0].fonts.len(), 2);
    assert_eq!(groups[1].fonts[0].name, "Cairo");
    assert_eq!(search_families(&families, "jEtBrAiNs").len(), 1);
    assert!(search_families(&families, "missing family").is_empty());
    assert!(filter_monospace(&families, false)
        .iter()
        .all(|font| font.monospaced));
    assert!(filter_monospace(&families, true).len() >= filter_monospace(&families, false).len());
    assert!(filter_arabic(&families).iter().all(|font| font.arabic));
}

#[test]
fn saved_unavailable_font_uses_default_but_is_preserved() {
    let saved = Some("Missing Typeface".to_string());
    let resolved = dawsha_desktop::font_list::resolve_choice(saved.as_deref(), &bundled(), "Geist");
    assert_eq!(resolved.family, "Geist");
    assert_eq!(resolved.warning.as_deref(), Some("Missing Typeface isn't installed on this PC any more, so Geist is used. Your choice is kept in case it comes back."));
    assert_eq!(saved.as_deref(), Some("Missing Typeface"));
}

#[test]
fn no_match_message_quotes_search() {
    assert_eq!(
        dawsha_desktop::font_list::no_match_message("helvet"),
        "No installed font matches \"helvet\"."
    );
}
