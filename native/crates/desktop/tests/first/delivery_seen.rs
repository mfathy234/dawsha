use dawsha_desktop::delivery_seen::{load_seen, save_seen, SeenComments, SEEN_FILE};
use std::path::PathBuf;

const PR_URL: &str = "https://github.test/acme/app/pull/12";
const OTHER_URL: &str = "https://github.test/acme/app/pull/13";

fn temp_folder(name: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-seen-{}", std::process::id()))
        .join(name)
}

#[test]
fn marking_reviewed_clears_the_unread_count_until_new_comments_arrive() {
    let mut seen = SeenComments::default();
    seen.mark_read(PR_URL, 4);
    assert_eq!(seen.unread(PR_URL, 4), 0);
    assert_eq!(seen.unread(PR_URL, 6), 2);
    assert_eq!(seen.unread(OTHER_URL, 3), 3);
}

#[test]
fn saved_totals_load_back_from_a_folder_with_spaces() {
    let path = temp_folder("with space").join(SEEN_FILE);
    let mut seen = SeenComments::default();
    seen.mark_read(PR_URL, 11);
    save_seen(&path, &seen).expect("the seen totals save into a new folder");
    let loaded = load_seen(&path);
    assert_eq!(loaded.unread(PR_URL, 12), 1);
    let _ = std::fs::remove_dir_all(temp_folder("with space"));
}
