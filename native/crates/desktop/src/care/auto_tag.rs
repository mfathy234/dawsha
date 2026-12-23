//! A tag guessed from the branch prefix, else from the words of the session's name.

use super::Tag;

const PLAIN: [&str; 3] = ["main", "master", "develop"];

const WORDS: [(Tag, &str); 4] = [
    (
        Tag::Bug,
        "fix bug error crash broken fail fails failing إصلاح خطأ مشكلة عطل تعطل",
    ),
    (
        Tag::Feature,
        "add feature implement build new create إضافة أضف ميزة إنشاء بناء",
    ),
    (Tag::Review, "review مراجعة راجع"),
    (Tag::Docs, "doc docs readme changelog توثيق وثائق"),
];

fn from_branch(branch: &str) -> Option<Tag> {
    let branch = branch.to_lowercase();
    if PLAIN.contains(&branch.as_str()) {
        return None;
    }
    Some(match branch.split_once('/')?.0 {
        "feature" | "feat" => Tag::Feature,
        "fix" | "bug" | "bugfix" | "hotfix" => Tag::Bug,
        "docs" | "doc" => Tag::Docs,
        "review" => Tag::Review,
        "research" | "spike" => Tag::Research,
        _ => return None,
    })
}

/// The guess, or `None` when neither the branch nor the words say.
pub fn auto_tag(branch: Option<&str>, text: &str) -> Option<Tag> {
    if let Some(tag) = branch.and_then(from_branch) {
        return Some(tag);
    }
    let text = text.to_lowercase();
    let said: Vec<&str> = text.split(|c: char| !c.is_alphanumeric()).collect();
    WORDS.iter().find_map(|(tag, words)| {
        words
            .split(' ')
            .any(|word| said.contains(&word))
            .then_some(*tag)
    })
}
