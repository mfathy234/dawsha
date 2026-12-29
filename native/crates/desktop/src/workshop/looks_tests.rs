use super::{Choices, Decor, Light, Scenery};
use crate::settings::{parse, to_json, Settings};

#[test]
fn saved_choices_come_back_and_unknown_ones_fall_back() {
    for decor in Decor::ALL {
        for (scenery, light) in Scenery::ALL.into_iter().zip(Light::ALL.into_iter().cycle()) {
            let workshop = Choices {
                decor,
                scenery,
                light,
            };
            let saved = to_json(&Settings {
                workshop,
                ..Settings::default()
            });
            assert_eq!(parse(&saved).0.workshop, workshop);
        }
    }
    let odd = r#"{"workshopLook":"castle","workshopScenery":7,"workshopLight":"Night"}"#;
    assert_eq!(parse(odd).0.workshop, Choices::default());
    for key in ["workshopLook", "workshopScenery", "workshopLight"] {
        assert!(crate::settings_transfer::KEYS.contains(&key));
    }
}
