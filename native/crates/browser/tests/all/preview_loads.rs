//! A preview of untrusted HTML is only ever answered from its own origin, never above its folder.

use dawsha_browser::{load_of, Load};

#[test]
fn only_the_page_and_files_below_its_folder_are_answered() {
    let origin = "http://dawsha-preview.localhost";
    assert_eq!(
        load_of(&format!("{origin}/?dawsha-page#part")),
        Load::Document
    );
    assert_eq!(
        load_of(&format!("{origin}/img/a%20b.png?v=2")),
        Load::Asset("img/a b.png".to_string())
    );
    for url in [
        "https://example.com/a.png",
        "http://dawsha-preview.localhost.example.com/a.png",
        "http://127.0.0.1/a.png",
        "file:///C:/Windows/win.ini",
        "http://dawsha-preview.localhost/",
        "http://dawsha-preview.localhost/%2e%2e/secret.png",
        "http://dawsha-preview.localhost/a%2f..%2fsecret.png",
        "http://dawsha-preview.localhost/c%3a/secret.png",
        "http://dawsha-preview.localhost/%5c%5cserver/a.png",
    ] {
        assert_eq!(load_of(url), Load::Blocked, "{url}");
    }
}
