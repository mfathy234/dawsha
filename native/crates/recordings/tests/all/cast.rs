use dawsha_recordings::cast::event_line;

fn parse(line: &str) -> serde_json::Value {
    serde_json::from_str(line.trim_end()).expect("valid JSON line")
}

#[test]
fn event_data_keeps_arabic_and_escapes_quotes_and_controls() {
    let data = "مرحبا \"quoted\" \u{1b}[31m";
    let parsed = parse(&event_line(0, 'o', data));
    assert_eq!(parsed[2], data);
}
