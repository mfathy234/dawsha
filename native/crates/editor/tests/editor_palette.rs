//! TypeScript tokens take the released editor's colours in both schemes.
use dawsha_editor::{language_for_path, SyntaxHighlighter};

fn color_of(source: &str, word: &str, dark: bool) -> [u8; 3] {
    let mut highlighter = SyntaxHighlighter::new(language_for_path("a.ts"), dark);
    highlighter.update(&[source.to_owned()], 0);
    let at = source[..source.find(word).expect("word is in the line")]
        .chars()
        .count();
    highlighter
        .spans(0)
        .iter()
        .find(|span| span.start <= at && at < span.end)
        .expect("the word is coloured")
        .color
}

#[test]
fn dark_and_light_tokens_match_the_editor_palette() {
    let line = "export function total(lines: CartLine[]): number { return 0 } // done";
    for (dark, expected) in [
        (
            true,
            [
                0xc586c0u32,
                0x569cd6,
                0xdcdcaa,
                0x4ec9b0,
                0x4ec9b0,
                0xc586c0,
                0x6a9955,
            ],
        ),
        (
            false,
            [
                0xaf00db, 0x0000ff, 0x795e26, 0x267f99, 0x267f99, 0xaf00db, 0x008000,
            ],
        ),
    ] {
        let words = [
            "export", "function", "total", "CartLine", "number", "return", "done",
        ];
        for (word, rgb) in words.iter().zip(expected) {
            let [_, r, g, b] = rgb.to_be_bytes();
            assert_eq!(color_of(line, word, dark), [r, g, b], "{word} dark={dark}");
        }
    }
}

#[test]
fn words_inside_strings_keep_the_string_colour() {
    let color = color_of("const a = 'return Number'", "return", false);
    assert_eq!(color, [0xa3, 0x15, 0x15]);
}
