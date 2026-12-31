use dawsha_desktop::recent::push;
#[cfg(not(windows))]
use dawsha_desktop::recent::{clean, label, same};

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn the_newest_folder_goes_first_without_duplicates() {
    let list = v(&["C:\\a", "C:\\b", "C:\\c"]);
    assert_eq!(push(&list, "c:/b/", 10), v(&["c:\\b", "C:\\a", "C:\\c"]));
    assert_eq!(push(&list, "C:\\d", 3), v(&["C:\\d", "C:\\a", "C:\\b"]));
    assert_eq!(push(&list, "  ", 2), v(&["C:\\a", "C:\\b"]));
    assert_eq!(push(&list, "C:\\d", 0), Vec::<String>::new());
    assert_eq!(
        list,
        v(&["C:\\a", "C:\\b", "C:\\c"]),
        "the input is not changed"
    );
}

#[cfg(not(windows))]
#[test]
fn a_mac_folder_keeps_its_slashes() {
    assert_eq!(
        clean(" \"/Users/me/My Shop/\" ").as_deref(),
        Some("/Users/me/My Shop")
    );
    assert_eq!(clean("/").as_deref(), Some("/"));
    assert_eq!(
        clean(r"/Users/me/a\b").as_deref(),
        Some(r"/Users/me/a\b"),
        "a backslash is part of a name"
    );
    assert_eq!(label("/Users/me/مشروع/"), "مشروع");
    assert_eq!(label("/"), "/");
    assert!(same("/Users/me/shop/", "/users/me/Shop"));
    assert!(!same("/Users/me/shop", "/Users/me/shop2"));
    let inside = dawsha_desktop::pr_tidy::inside;
    assert!(inside("/Users/me/shop/src", "/Users/me/shop/"));
    assert!(!inside("/Users/me/shop2", "/Users/me/shop"));
    // A folder named in the Windows way reads as on Windows, so an imported list stays whole.
    assert_eq!(label(r"C:\Work\shop\"), "shop");
}

#[cfg(not(windows))]
#[test]
fn a_session_below_a_mac_project_is_listed_under_it() {
    use dawsha_desktop::app::{sidebar, App};
    use dawsha_desktop::settings::Settings;
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.sidebar.add_folder("/Users/me/shop/");
    app.settings.folder = Some("/Users/me/shop/src".into());
    let folders = |app: &App| -> Vec<String> {
        let all = sidebar::projects(app);
        all.into_iter().map(|project| project.folder).collect()
    };
    assert_eq!(folders(&app), ["/Users/me/shop"]);
    app.settings.folder = Some("/Users/me/shop2".into());
    assert_eq!(folders(&app), ["/Users/me/shop", "/Users/me/shop2"]);
}
