//! Full access starts an agent without its permission questions: only the person turns it on.

use dawsha_desktop::pane::Kind;
use dawsha_desktop::settings::{parse, to_json, Settings};
use dawsha_desktop::settings_start::{add_full_access, FullAccess};

#[test]
fn a_file_turns_full_access_on_only_where_it_says_true() {
    let (parsed, _) = parse(r#"{"fullAccess":{"claude":"yes","codex":1}}"#);

    assert_eq!(parsed.full_access, FullAccess::default());
    assert_eq!(parse("{}").0.full_access, FullAccess::default());
    let (again, _) = parse(&to_json(&Settings::default()));
    assert_eq!(again.full_access, FullAccess::default());
}

#[test]
fn no_flag_is_added_while_it_is_off() {
    for kind in [Kind::Claude, Kind::Codex, Kind::Antigravity, Kind::Shell] {
        let mut args = vec!["resume".to_string()];
        add_full_access(&mut args, kind, FullAccess::default());

        assert_eq!(args, ["resume"]);
    }
}
