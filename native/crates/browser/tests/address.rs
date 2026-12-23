//! The address rules, with the released app's own cases. Nothing here starts a web view.

use dawsha_browser::{is_web_url, navigation_allowed, parse_browser_address};

#[test]
fn local_servers_open_over_http_and_everything_else_over_https() {
    for (typed, url) in [
        ("localhost:5173", "http://localhost:5173/"),
        ("127.0.0.1:3000/app", "http://127.0.0.1:3000/app"),
        ("[::1]:8080", "http://[::1]:8080/"),
        ("example.com/docs", "https://example.com/docs"),
        ("  https://example.com  ", "https://example.com/"),
        (
            "http://localhost:3000/a?b=1#c",
            "http://localhost:3000/a?b=1#c",
        ),
        (
            "localhost:3000/?next=http://a.b",
            "http://localhost:3000/?next=http://a.b",
        ),
    ] {
        assert_eq!(parse_browser_address(typed).as_deref(), Ok(url), "{typed}");
    }
}

#[test]
fn everything_that_is_not_plain_web_is_refused() {
    let long = format!("http://a.com/{}", "x".repeat(3000));
    for bad in [
        "file:///C:/secret.txt",
        "javascript:alert(1)",
        "JAVASCRIPT:alert(1)",
        "data:text/html,<b>x</b>",
        "about:blank",
        "chrome://gpu",
        "devtools://x",
        "view-source:http://a.com",
        "ftp://a.com",
        "ws://a.com",
        "blob:http://a/1",
        "mailto:a@b.c",
        "http://user:pw@host.com",
        "http://exa mple.com",
        "http://a.com/\u{0}",
        "",
        "   ",
        "http://",
        long.as_str(),
    ] {
        assert!(parse_browser_address(bad).is_err(), "{bad}");
    }
    for bad in ["file:///x", "javascript:1", "http://u:p@a.com", "nonsense"] {
        assert!(!is_web_url(bad), "{bad}");
    }
}

#[test]
fn pages_and_frames_load_only_http_and_https() {
    for in_frame in [false, true] {
        assert!(navigation_allowed("https://a.com/x", in_frame));
        assert!(navigation_allowed("http://localhost:1", in_frame));
        for bad in [
            "file:///C:/x",
            "data:text/html,x",
            "javascript:1",
            "ms-settings:",
        ] {
            assert!(!navigation_allowed(bad, in_frame), "{bad}");
        }
    }
    assert!(!navigation_allowed("about:srcdoc", false));
}
