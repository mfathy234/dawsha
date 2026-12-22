use dawsha_desktop::browser::{
    browser_profile_dir, is_web_url, parse_browser_address, record_console_error,
    valid_browser_bounds, BrowserBounds, MAX_CONSOLE_ERRORS,
};

#[test]
fn parses_local_and_remote_addresses_like_the_desktop_app() {
    assert_eq!(
        parse_browser_address("localhost:5173").ok().as_deref(),
        Some("http://localhost:5173/")
    );
    assert_eq!(
        parse_browser_address("127.0.0.1:3000/app").ok().as_deref(),
        Some("http://127.0.0.1:3000/app")
    );
    assert_eq!(
        parse_browser_address("[::1]:8080").ok().as_deref(),
        Some("http://[::1]:8080/")
    );
    assert_eq!(
        parse_browser_address("example.com/docs").ok().as_deref(),
        Some("https://example.com/docs")
    );
    assert_eq!(
        parse_browser_address("  https://example.com  ")
            .ok()
            .as_deref(),
        Some("https://example.com/")
    );
}

#[test]
fn refuses_local_schemes_credentials_and_invalid_input() {
    for address in [
        "file:///C:/secret.txt",
        "file:///C:/Users/علي/secret.txt",
        "javascript:alert(1)",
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
        "http://",
        "",
        "   ",
    ] {
        assert!(parse_browser_address(address).is_err(), "{address}");
    }
    assert!(parse_browser_address(&format!("http://a.com/{}", "x".repeat(3000))).is_err());
    assert!(parse_browser_address("http://a.com/\0").is_err());
}

#[test]
fn canonicalizes_web_schemes_and_preserves_arabic_address_input() {
    assert_eq!(
        parse_browser_address("HTTPS://example.com/مرحبا")
            .ok()
            .as_deref(),
        Some("https://example.com/%D9%85%D8%B1%D8%AD%D8%A8%D8%A7")
    );
    assert!(parse_browser_address("http://localhost:3000/مرحبا").is_ok());
    assert!(!is_web_url("file:///C:/Users/علي/page.html"));
}

#[test]
fn url_checks_reject_credentials_and_non_web_schemes() {
    assert!(is_web_url("https://example.com/"));
    assert!(is_web_url("http://localhost:5173/"));
    assert!(!is_web_url("file:///C:/secret.txt"));
    assert!(!is_web_url("http://user:pw@example.com"));
}

#[test]
fn accepts_unicode_paths_and_arabic_host_text_safely() {
    assert!(parse_browser_address("https://example.com/مرحبا").is_ok());
    assert!(parse_browser_address("مثال.اختبار").is_ok());
}

#[test]
fn errors_keep_only_the_latest_fifty_clipped_lines() {
    let mut errors = Vec::new();
    for index in 0..(MAX_CONSOLE_ERRORS + 2) {
        record_console_error(&mut errors, &format!("error {index}"));
    }
    assert_eq!(errors.len(), MAX_CONSOLE_ERRORS);
    assert_eq!(errors.first().map(String::as_str), Some("error 2"));
    record_console_error(&mut errors, &"x".repeat(700));
    assert_eq!(errors.len(), MAX_CONSOLE_ERRORS);
    assert_eq!(errors.last().map(String::len), Some(500));
}

#[test]
fn profile_stays_under_the_given_native_data_folder_and_bounds_are_finite() {
    let data_dir = std::env::temp_dir().join(format!("dawsha-browser-{}", std::process::id()));
    assert_eq!(
        browser_profile_dir(&data_dir),
        data_dir.join("dawsha-browser")
    );
    assert!(valid_browser_bounds(BrowserBounds {
        x: 2.0,
        y: 4.0,
        width: 640.0,
        height: 480.0
    }));
    assert!(!valid_browser_bounds(BrowserBounds {
        x: f64::NAN,
        y: 0.0,
        width: 1.0,
        height: 1.0
    }));
    assert!(!valid_browser_bounds(BrowserBounds {
        x: 100_000.0,
        y: 0.0,
        width: 1.0,
        height: 1.0
    }));
}
