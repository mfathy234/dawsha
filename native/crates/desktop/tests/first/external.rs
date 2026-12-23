//! Browser link validation and injected opening without launching a browser.

use dawsha_desktop::external::{is_web_url, open_with};

#[test]
fn only_absolute_http_and_https_links_reach_the_browser_opener() {
    for url in [
        "https://github.com/mfathy234/dawsha/releases/latest",
        "http://127.0.0.1:5173/",
    ] {
        assert!(is_web_url(url));
    }
    for url in [
        "file:///C:/Users/name/file.html",
        "javascript:alert(1)",
        "https://user@example.com/",
        "https://",
        " https://example.com",
    ] {
        assert!(!is_web_url(url), "unexpectedly accepted {url}");
    }

    let mut opened = String::new();
    let result = open_with("https://example.com/path", |url| {
        opened = url.to_string();
        Ok(())
    });
    assert!(result.is_ok());
    assert_eq!(opened, "https://example.com/path");
}
