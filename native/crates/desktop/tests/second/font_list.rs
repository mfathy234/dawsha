//! Font discovery and filtering tests use only the fonts shipped with Dawsha.

use dawsha_desktop::font_list::{families_from_database, FontFamily};
use dawsha_desktop::ui::fonts;

fn bundled() -> Vec<FontFamily> {
    let mut db = fontdb::Database::new();
    for file in fonts::FILES {
        db.load_font_data(file.to_vec());
    }
    families_from_database(&db, &[])
}

#[test]
fn saved_unavailable_font_uses_default_but_is_preserved() {
    let saved = Some("Missing Typeface".to_string());
    let resolved = dawsha_desktop::font_list::resolve_choice(saved.as_deref(), &bundled(), "Geist");
    assert_eq!(resolved.family, "Geist");
    let here = dawsha_desktop::system_words::THIS_PC;
    assert_eq!(resolved.warning, Some(format!("Missing Typeface isn't installed on {here} any more, so Geist is used. Your choice is kept in case it comes back.")));
    assert_eq!(saved.as_deref(), Some("Missing Typeface"));
}
