//! Project tiles: their letters and colours, the pictures found in a folder, and the saved choice.

use dawsha_desktop::app::project_care::ProjectMsg;
use dawsha_desktop::app::project_icon_dialog::{IconMsg, IconTab};
use dawsha_desktop::app::sidebar::SidebarMsg;
use dawsha_desktop::app::{update, App, Msg};
use dawsha_desktop::frame::model::{monogram, project_color, PROJECT_COLORS};
use dawsha_desktop::project_icons::detected_icon_label;
use dawsha_desktop::settings::Settings;
use std::fs;
use std::path::PathBuf;

const SQUARE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8"/></svg>"#;
const WIDE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="30" height="8"/>"#;

#[test]
fn letters_follow_the_words_and_old_colours_keep_their_place() {
    for (name, letters) in [
        ("InfrastructureServices", "IS"),
        ("WorkflowDesigner", "WD"),
        ("Microtec.HR", "MH"),
        ("MFE-Apps", "MA"),
        ("MicrotePackages", "MP"),
        ("Sha2ElZa7ma", "SE"),
        ("HRPortal", "HP"),
        ("agent-sync", "AS"),
        ("dawsha", "DA"),
        ("مشروع جديد", "مج"),
        ("دوشة2", "دو"),
        ("2048", "20"),
        ("...", "?"),
    ] {
        assert_eq!(monogram(name), letters, "{name}");
    }
    assert_eq!(project_color("a", Some("#7c9cd6")), PROJECT_COLORS[0]);
    assert_eq!(project_color("a", Some("#c07f8f")), PROJECT_COLORS[7]);
    assert_eq!(project_color("a", Some("#8a6418")), PROJECT_COLORS[5]);
}

#[test]
fn an_icon_is_found_in_a_web_project_and_never_through_a_link_out_of_the_folder() {
    let root = temp("found");
    let outside = temp("outside");
    fs::write(outside.join("favicon.svg"), SQUARE).expect("outside icon");
    let project = root.join("project");
    let served = project.join("Src/Group/Web/wwwroot");
    fs::create_dir_all(&served).expect("web project");
    #[cfg(windows)]
    {
        let linked = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(project.join("public"))
            .arg(&outside)
            .output()
            .expect("link command");
        assert!(linked.status.success());
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(&outside, project.join("public")).expect("link");
    assert!(project.join("public/favicon.svg").is_file(), "it leads out");
    let folder = project.to_string_lossy().into_owned();
    fs::write(served.join("logo.svg"), WIDE).expect("wordmark");
    assert_eq!(detected_icon_label(&folder), Ok(None));
    fs::write(served.join("icon.svg"), SQUARE).expect("icon");
    assert_eq!(
        detected_icon_label(&folder),
        Ok(Some("Src/Group/Web/wwwroot/icon.svg".into()))
    );
    #[cfg(windows)]
    fs::remove_dir(project.join("public")).expect("link is removed");
    #[cfg(unix)]
    fs::remove_file(project.join("public")).expect("link is removed");
    fs::remove_dir_all(root).expect("temporary project is removed");
    fs::remove_dir_all(outside).expect("temporary folder is removed");
}

#[test]
fn the_icon_dialog_saves_the_chosen_symbol_and_colour_in_the_project() {
    let root = temp("dialog");
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings_file = None;
    // The name sets the colour a project starts with, so it is not left to the process id.
    let folder = root.join("ledger");
    fs::create_dir(&folder).expect("project folder");
    app.settings.sidebar.add_folder(&folder.to_string_lossy());
    let id = app.settings.sidebar.projects[0].id.clone();
    for msg in [
        IconMsg::Open(id),
        IconMsg::Tab(IconTab::Symbol),
        IconMsg::Symbol("database"),
        IconMsg::Colour(PROJECT_COLORS[3]),
        IconMsg::Save,
    ] {
        let message = Msg::Sidebar(SidebarMsg::Project(ProjectMsg::Icon(msg)));
        let _ = update(&mut app, message);
    }
    let saved = &app.settings.sidebar.projects[0];
    assert_eq!(saved.saved_text("iconSymbol"), Some("database"));
    assert!(saved.initials());
    assert_eq!(saved.color.as_deref(), Some("#82529a"));
    fs::remove_dir_all(root).expect("temporary project is removed");
}

fn temp(name: &str) -> PathBuf {
    let temp = std::env::temp_dir();
    let full = fs::canonicalize(&temp).unwrap_or(temp);
    let text = full.to_string_lossy().into_owned();
    let plain = text.strip_prefix(r"\\?\").unwrap_or(&text);
    let folder = PathBuf::from(plain).join(format!("dawsha-icon-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("temporary folder");
    folder
}
