use dawsha_agents::text::{clip_words, real_prompt};

#[test]
fn real_prompt_keeps_the_typed_request_and_drops_the_wrapper() {
    assert_eq!(
        real_prompt("<system-reminder>ctx</system-reminder>Fix the login redirect").as_deref(),
        Some("Fix the login redirect")
    );
    assert_eq!(
        real_prompt("[Image #1] how do i get the plan mode on the right side").as_deref(),
        Some("how do i get the plan mode on the right side")
    );
    assert_eq!(
        real_prompt(
            "<pasted_content id=\"aee1\">\nPOST /auth 200\nPUT /auth 409\n</pasted_content>"
        )
        .as_deref(),
        Some("POST /auth 200 PUT /auth 409")
    );
    assert_eq!(
        real_prompt("<command-name>/review</command-name><command-args>PR 12</command-args>")
            .as_deref(),
        Some("/review PR 12")
    );
}

#[test]
fn clip_words_leaves_short_text_alone_and_never_splits_a_character() {
    assert_eq!(clip_words("short", 10), "short");
    let clipped = clip_words(&format!("{}😀{}", "a".repeat(9), "b".repeat(20)), 10);
    assert_eq!(clipped, format!("{}😀…", "a".repeat(9)));
}
