//! Font discovery and pure helpers for grouping, filtering and resolving saved choices.

use crate::system_words::THIS_PC;
use std::collections::{BTreeMap, BTreeSet};

/// One de-duplicated family available in a font database.
#[derive(Debug, Clone, PartialEq)]
pub struct FontFamily {
    /// The display and saved family name.
    pub name: String,
    /// Whether at least one face in this family is monospaced.
    pub monospaced: bool,
    /// Whether at least one face contains Arabic alef (U+0627).
    pub arabic: bool,
    /// Whether Dawsha bundles this family.
    pub bundled: bool,
    /// The horizontal advance of `M`, relative to one em, when the face exposes it.
    pub advance_em: Option<f32>,
}

/// A font menu section with its display label and sorted choices.
#[derive(Debug, Clone, PartialEq)]
pub struct FontGroup {
    /// Section heading.
    pub label: &'static str,
    /// Families in alphabetical order.
    pub fonts: Vec<FontFamily>,
}

/// A resolved font and the optional warning needed for an unavailable saved family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedChoice {
    /// The family to draw with.
    pub family: String,
    /// Warning callout text, if the saved family is not installed.
    pub warning: Option<String>,
}

/// Reads sorted family metadata from a database, with `installed` naming system families.
pub fn families_from_database(
    database: &fontdb::Database,
    installed: &[String],
) -> Vec<FontFamily> {
    let installed: BTreeSet<String> = installed.iter().map(|name| name.to_lowercase()).collect();
    let mut families = BTreeMap::<String, (bool, bool, Option<f32>)>::new();
    for face in database.faces() {
        let metadata = database
            .with_face_data(face.id, |data, index| {
                ttf_parser::Face::parse(data, index).ok().map(|font| {
                    let arabic = font.glyph_index('\u{0627}').is_some();
                    let advance = font
                        .glyph_index('M')
                        .and_then(|glyph| font.glyph_hor_advance(glyph))
                        .map(|units| f32::from(units) / f32::from(font.units_per_em()));
                    (arabic, advance)
                })
            })
            .flatten();
        let arabic = metadata.as_ref().is_some_and(|(has_arabic, _)| *has_arabic);
        let advance = metadata.and_then(|(_, advance)| advance);
        for (raw_name, _) in &face.families {
            let name = display_family(raw_name);
            let current = families.entry(name).or_default();
            current.0 |= face.monospaced;
            current.1 |= arabic;
            if current.2.is_none() {
                current.2 = advance;
            }
        }
    }
    families
        .into_iter()
        .map(|(name, (monospaced, arabic, advance_em))| {
            let bundled = is_bundled(&name);
            let listed = installed.contains(&name.to_lowercase());
            FontFamily {
                name,
                monospaced,
                arabic,
                bundled: bundled || !listed,
                advance_em,
            }
        })
        .collect()
}

fn display_family(name: &str) -> String {
    name.to_string()
}

fn is_bundled(name: &str) -> bool {
    ["Geist", "JetBrains Mono", "Dawsha Arabic"]
        .iter()
        .any(|bundled| name.eq_ignore_ascii_case(bundled))
}

/// Splits families into the two menu sections, preserving alphabetical order.
pub fn group_families(families: &[FontFamily], query: &str) -> Vec<FontGroup> {
    let filtered = search_families(families, query);
    let bundled = filtered
        .iter()
        .filter(|font| font.bundled)
        .cloned()
        .collect();
    let installed = filtered.into_iter().filter(|font| !font.bundled).collect();
    vec![
        FontGroup {
            label: "Comes with Dawsha",
            fonts: bundled,
        },
        FontGroup {
            label: crate::system_words::on("Installed on this PC", "Installed on this Mac"),
            fonts: installed,
        },
    ]
}

/// Filters family names by a case-insensitive substring.
pub fn search_families(families: &[FontFamily], query: &str) -> Vec<FontFamily> {
    let needle = query.to_lowercase();
    families
        .iter()
        .filter(|font| font.name.to_lowercase().contains(&needle))
        .cloned()
        .collect()
}

/// Keeps monospaced families unless `show_all` is enabled.
pub fn filter_monospace(families: &[FontFamily], show_all: bool) -> Vec<FontFamily> {
    families
        .iter()
        .filter(|font| show_all || font.monospaced)
        .cloned()
        .collect()
}

/// Keeps only families with an Arabic alef glyph.
pub fn filter_arabic(families: &[FontFamily]) -> Vec<FontFamily> {
    families
        .iter()
        .filter(|font| font.arabic)
        .cloned()
        .collect()
}

/// Resolves an optional saved family against installed families and builds its warning.
pub fn resolve_choice(
    saved: Option<&str>,
    families: &[FontFamily],
    default: &str,
) -> ResolvedChoice {
    match saved.filter(|name| !name.trim().is_empty()) {
        Some(name) if families.iter().any(|font| font.name.eq_ignore_ascii_case(name)) => {
            ResolvedChoice {
                family: name.to_string(),
                warning: None,
            }
        }
        Some(name) => ResolvedChoice {
            family: default.to_string(),
            warning: Some(format!(
                "{name} isn't installed on {THIS_PC} any more, so {default} is used. Your choice is kept in case it comes back."
            )),
        },
        None => ResolvedChoice {
            family: default.to_string(),
            warning: None,
        },
    }
}

/// Returns the no-match message used by the searchable font menu.
pub fn no_match_message(query: &str) -> String {
    format!("No installed font matches \"{query}\".")
}

/// Loads bundled and system font metadata for the settings picker.
pub fn load_system_families() -> Vec<FontFamily> {
    let mut database = fontdb::Database::new();
    for file in crate::ui::fonts::FILES {
        database.load_font_data(file.to_vec());
    }
    let bundled = families_from_database(&database, &[]);
    database.load_system_fonts();
    let installed = database
        .faces()
        .flat_map(|face| face.families.iter().map(|(name, _)| display_family(name)))
        .filter(|name| !is_bundled(name))
        .collect::<Vec<_>>();
    families_from_database(&database, &installed)
        .into_iter()
        .map(|mut family| {
            if bundled.iter().any(|font| font.name == family.name) {
                family.bundled = true;
            }
            family
        })
        .collect()
}
