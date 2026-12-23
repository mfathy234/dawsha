//! Covers request editing behavior through the native window.

#[test]
fn body_picker_confines_a_real_arabic_file_with_a_windows_safe_path(
) -> Result<(), Box<dyn std::error::Error>> {
    let base = std::env::temp_dir().join(format!("dawsha-http-picker-{}", std::process::id()));
    let root = base.join("workspace with spaces");
    let outside = base.join("outside");
    std::fs::create_dir_all(&root)?;
    std::fs::create_dir_all(&outside)?;
    let body = root.join("ملف payload.bin");
    let escape = outside.join("outside.bin");
    std::fs::write(&body, b"harmless test body")?;
    std::fs::write(&escape, b"outside")?;
    let selected = dawsha_desktop::app::http::confine_file(&root, &body)?;
    assert!(selected.contains("ملف payload.bin"));
    assert!(dawsha_desktop::app::http::confine_file(&root, &escape).is_err());
    assert!(dawsha_desktop::app::http::confine_file(&root, &root.join("missing.bin")).is_err());
    std::fs::remove_dir_all(base)?;
    Ok(())
}
