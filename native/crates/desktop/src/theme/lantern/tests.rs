use super::*;
use crate::ui::look::Look;

fn luminance(color: Color) -> f32 {
    let channel = |v: f32| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn laid(under: Color, top: Color) -> Color {
    over(under, top, top.a)
}

#[test]
fn the_colours_survive_a_save_and_bad_values_fall_back() {
    let settings = crate::settings::Settings {
        theme: Theme::LanternLight,
        lantern: Prefs {
            main: Tint::Violet,
            second: Tint::Gold,
            glass: false,
            sisters: [
                Pick::default(),
                Pick {
                    main: Some(Tint::Blue),
                    second: None,
                },
                Pick::default(),
                Pick::default(),
                Pick {
                    main: None,
                    second: Some(Tint::Rose),
                },
                Pick::default(),
                Pick::default(),
                Pick::default(),
                Pick {
                    main: Some(Tint::Gold),
                    second: None,
                },
                Pick::default(),
                Pick::default(),
                Pick::default(),
                Pick::default(),
                Pick::default(),
                Pick::default(),
            ],
            frame: false,
            pen: Pen::Neat,
            notebook: Notebook {
                spiral: false,
                writing: Writing::Hand,
            },
        },
        ..Default::default()
    };
    let (read, warnings) = crate::settings::parse(&crate::settings::to_json(&settings));
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(read.theme, Theme::LanternLight);
    assert_eq!(read.lantern, settings.lantern);

    let read = |text: &str| crate::settings::parse(text).0.lantern;
    assert_eq!(read("{}"), Prefs::default());
    assert_eq!(
        read(r#"{"lantern":{"main":"pink","second":7,"glass":"yes"}}"#),
        Prefs::default()
    );
    assert_eq!(read(r#"{"lantern":"green"}"#), Prefs::default());
    let same = read(r#"{"lantern":{"main":"orange","second":"orange"}}"#);
    assert_eq!((same.main, same.second), (Tint::Orange, Tint::Green));
    let same = read(r#"{"lantern":{"main":"blue","second":"blue"}}"#);
    assert_eq!((same.main, same.second), (Tint::Blue, Tint::Orange));
    let odd = read(r#"{"lantern":{"harbor":{"main":"pink","second":"rose"},"hearth":7}}"#);
    assert_eq!(odd.pick(Member::Harbor).main, None);
    assert_eq!(odd.pick(Member::Harbor).second, Some(Tint::Rose));
    assert_eq!(odd.pick(Member::Hearth), Pick::default());
}

#[test]
fn settings_files_carry_the_colours() {
    assert!(crate::settings_transfer::KEYS.contains(&"lantern"));
}

#[test]
fn one_colour_is_never_chosen_twice() {
    for main in Tint::ALL {
        for second in Tint::ALL {
            let start = Prefs::default();
            for member in Member::ALL {
                let set = |prefs, change| changed(prefs, member, change);
                let picked = set(set(start, Change::Main(main)), Change::Second(second));
                let other_way = set(set(start, Change::Second(second)), Change::Main(main));
                for prefs in [picked, other_way] {
                    let pick = prefs.pick(member);
                    assert_ne!(pick.main, pick.second, "{member:?} {main:?} {second:?}");
                }
            }
        }
    }
    let taken = changed(
        Prefs::default(),
        Member::Lantern,
        Change::Main(Tint::Orange),
    );
    assert_eq!(taken, Prefs::default());
}

/// Every ground the light can make behind a layer on Home, where it is strongest.
fn grounds(theme: Theme, base: Color, l: &Lantern) -> Vec<Color> {
    let (strength, quiet, fill) = if theme.is_light() {
        ([0.18, 0.18, 0.10, 0.12], hex(0x8f_a3_9a), hex(0xe9_b2_5c))
    } else {
        ([0.20, 0.18, 0.10, 0.10], hex(0x9a_a8_a0), hex(0xe0_a4_58))
    };
    let lamps = [
        (l.key, strength[0]),
        (l.second_key, strength[1]),
        (quiet, strength[2]),
    ];
    let mut grounds = vec![base, over(base, fill, strength[3])];
    for (color, share) in lamps {
        let lit = over(base, color, share);
        grounds.push(lit);
        grounds.push(over(lit, fill, strength[3] * 0.5));
    }
    grounds.push(over(
        over(base, lamps[0].0, lamps[0].1 * 0.6),
        lamps[1].0,
        lamps[1].1 * 0.6,
    ));
    grounds
}

#[test]
fn text_reads_on_every_layer_with_every_pair_of_colours() {
    for theme in [Theme::Lantern, Theme::LanternLight] {
        for main in Tint::ALL {
            for second in Tint::ALL.into_iter().filter(|tint| *tint != main) {
                let prefs = Prefs {
                    main,
                    second,
                    ..Prefs::default()
                };
                let p = palette(theme, prefs, true);
                let look = Look::new(p);
                let l = p.lantern.unwrap();
                let glass = l.glass.unwrap();
                let blue = Tint::Blue.shades(theme.is_light()).key;
                let inks = [
                    ("text", p.text),
                    ("text 2", p.text2),
                    ("text 3", p.text3),
                    ("main", look.accent_ink),
                    ("second", look.second),
                    ("working", p.working),
                    ("error", p.err),
                    ("good", look.good),
                ];
                for ground in grounds(theme, p.bg, &l) {
                    let card = laid(ground, glass.card);
                    let mut layers = vec![
                        ("the light", ground),
                        ("chrome", laid(ground, glass.chrome)),
                        ("card", card),
                        ("raised", laid(card, glass.raised_hover)),
                        ("float", p.pop),
                        ("solid card", p.surface),
                    ];
                    for tinted in [l.key, l.second_key, l.working_key, blue] {
                        layers.push(("tinted card", over(card, tinted, 0.12)));
                    }
                    for (layer, fill) in layers {
                        for (name, ink) in inks {
                            let ratio = contrast(ink, fill);
                            assert!(
                                ratio >= 4.5,
                                "{theme:?} {main:?}/{second:?}: {name} on {layer} is {ratio:.2}"
                            );
                        }
                    }
                }
                assert!(
                    contrast(p.on_accent, p.accent) >= 4.5,
                    "{theme:?} {main:?} button"
                );
            }
        }
    }
}

/// Every pair a sister can be given, her own two colours among them.
fn pairs(member: Member) -> Vec<Prefs> {
    let choices: Vec<Option<Tint>> = std::iter::once(None)
        .chain(Tint::ALL.into_iter().map(Some))
        .collect();
    let mut all = Vec::new();
    for main in &choices {
        for second in choices
            .iter()
            .filter(|second| second.is_none() || *second != main)
        {
            let mut prefs = Prefs::default();
            prefs.sisters[member.sister().unwrap()] = Pick {
                main: *main,
                second: *second,
            };
            all.push(prefs);
        }
    }
    all
}

#[test]
fn every_sister_reads_on_base_card_and_raised() {
    let mut weak = std::collections::BTreeMap::<String, (f32, String)>::new();
    let mut note = |place: String, ratio: f32, pick: &Pick| {
        if ratio < weak.get(&place).map_or(4.5, |found| found.0) {
            weak.insert(place, (ratio, format!("{pick:?}")));
        }
    };
    for member in Member::ALL.into_iter().filter(|m| *m != Member::Lantern) {
        for light in [false, true] {
            let theme = member.theme(light);
            for prefs in pairs(member) {
                let p = palette(theme, prefs, true);
                let look = Look::new(p);
                let l = p.lantern.unwrap();
                let glass = l.glass.unwrap();
                let inks = [
                    ("text", p.text),
                    ("text 2", p.text2),
                    ("text 3", p.text3),
                    ("main", look.accent_ink),
                    ("needs", look.second),
                    ("working", p.working),
                    ("error", p.err),
                    ("good", look.good),
                ];
                let mut layers = vec![
                    ("base", p.bg),
                    ("float", p.pop),
                    ("solid card", p.surface),
                    ("solid raised", p.raised),
                ];
                for ground in crate::ui::ambient::samples(&look) {
                    let card = laid(ground, glass.card);
                    layers.push(("card", card));
                    layers.push(("raised", laid(card, glass.raised_hover)));
                    for tinted in [l.key, l.second_key, l.working_key] {
                        layers.push(("tinted card", over(card, tinted, 0.12)));
                    }
                    let chrome = laid(ground, glass.chrome);
                    for (name, ink) in &inks[..3] {
                        let place = format!("{theme:?}: {name} on chrome");
                        note(place, contrast(*ink, chrome), &prefs.pick(member));
                    }
                }
                for (layer, fill) in layers {
                    for (name, ink) in inks {
                        let place = format!("{theme:?}: {name} on {layer}");
                        note(place, contrast(ink, fill), &prefs.pick(member));
                    }
                }
                assert!(contrast(p.on_accent, p.accent) >= 4.5, "{theme:?} button");
            }
            let t = palette(theme, Prefs::default(), false).terminal;
            let ansi = [
                t.foreground,
                t.red,
                t.green,
                t.yellow,
                t.blue,
                t.magenta,
                t.cyan,
                t.white,
                t.bright_black,
            ];
            for ink in ansi {
                assert!(contrast(ink, t.background) >= 4.5, "{theme:?} {ink:?}");
            }
            assert!(contrast(t.selection, t.background) >= 1.2, "{theme:?}");
        }
    }
    assert!(weak.is_empty(), "{weak:#?}");
}

#[test]
fn the_other_themes_carry_no_lantern_colours() {
    for theme in Theme::ALL.into_iter().filter(|theme| !theme.is_lantern()) {
        let p = crate::theme::palette(theme, crate::settings::Accent::Emerald);
        assert!(p.lantern.is_none());
        let look = Look::new(p);
        assert!(look.glass.is_none());
        assert_eq!(look.good, p.done);
        assert_eq!(look.second, look.needs_ink);
        assert_eq!(look.second_fill, p.needs);
    }
}

#[test]
fn the_header_of_a_table_reads_on_glass() {
    for (member, light) in Member::ALL
        .into_iter()
        .flat_map(|m| [(m, false), (m, true)])
    {
        let look = Look::new(palette(member.theme(light), Prefs::default(), true));
        let head = look.head_fill();
        for ink in [look.p.text, look.p.text2] {
            let ratio = contrast(ink, head);
            assert!(ratio >= 4.5, "{member:?} light {light}: {ratio:.1}");
        }
    }
}
