use dawsha_desktop::delivery_seen::{load_seen, save_seen, unread_rows, SeenComments, SEEN_FILE};
use dawsha_desktop::delivery_ui::PrRow;
use dawsha_devops::model::{PipelineStatus, ProviderKind};
use std::path::PathBuf;

const PR_URL: &str = "https://github.test/acme/app/pull/12";
const OTHER_URL: &str = "https://github.test/acme/app/pull/13";

fn temp_folder(name: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("dawsha-seen-{}", std::process::id()))
        .join(name)
}

fn row(url: &str, new_comments: u64) -> PrRow {
    PrRow {
        folder: "C:/Work/app".into(),
        project: "app".into(),
        number: 12,
        title: "Fix sender".into(),
        url: url.into(),
        source: "#12 / app / GitHub".into(),
        target: "main".into(),
        pipeline: PipelineStatus::Passed,
        reviewers: "—".into(),
        new_comments,
        head_sha: "0123456789abcdef0123456789abcdef01234567".into(),
        provider: Some(ProviderKind::Github),
    }
}

#[test]
fn a_pull_request_never_marked_counts_every_comment_as_unread() {
    let seen = SeenComments::default();
    assert_eq!(seen.unread(PR_URL, 4), 4);
    assert_eq!(seen.unread(PR_URL, 0), 0);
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
fn a_seen_total_above_the_current_total_never_goes_negative() {
    let mut seen = SeenComments::default();
    seen.mark_read(PR_URL, 9);
    assert_eq!(seen.unread(PR_URL, 2), 0);
}

#[test]
fn parse_keeps_whole_numbers_and_drops_bad_entries() {
    let text = r#"{
        "https://github.test/acme/app/pull/12": 5,
        "https://github.test/acme/app/pull/13": "7",
        "https://github.test/acme/app/pull/14": -1,
        "  ": 3
    }"#;
    let seen = SeenComments::parse(text);
    assert_eq!(seen.unread(PR_URL, 8), 3);
    assert_eq!(seen.unread(OTHER_URL, 8), 8);
    assert_eq!(seen.unread("https://github.test/acme/app/pull/14", 2), 2);
}

#[test]
fn parse_gives_nothing_for_text_that_is_not_an_object() {
    assert_eq!(SeenComments::parse(""), SeenComments::default());
    assert_eq!(SeenComments::parse("[1, 2]"), SeenComments::default());
    assert_eq!(SeenComments::parse("{ not json"), SeenComments::default());
}

#[test]
fn urls_with_arabic_text_survive_a_round_trip() {
    let url = "https://dev.azure.com/مايكروتك/app/_git/تطبيق/pullrequest/7";
    let mut seen = SeenComments::default();
    seen.mark_read(url, 2);
    let again = SeenComments::parse(&seen.to_json());
    assert_eq!(again, seen);
    assert_eq!(again.unread(url, 5), 3);
}

#[test]
fn unread_rows_put_the_unread_count_in_the_new_comments_column() {
    let mut seen = SeenComments::default();
    seen.mark_read(PR_URL, 4);
    let rows = unread_rows(vec![row(PR_URL, 6), row(OTHER_URL, 1)], &seen);
    assert_eq!(rows[0].new_comments, 2);
    assert_eq!(rows[1].new_comments, 1);
    assert_eq!(rows[0].url, PR_URL);
}

#[test]
fn a_missing_file_gives_no_seen_totals() {
    let path = temp_folder("missing").join(SEEN_FILE);
    assert_eq!(load_seen(&path), SeenComments::default());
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

#[test]
fn an_unreadable_file_gives_no_seen_totals() {
    let folder = temp_folder("bad");
    std::fs::create_dir_all(&folder).expect("the temp folder is created");
    let path = folder.join(SEEN_FILE);
    std::fs::write(&path, "not json at all").expect("the bad file is written");
    assert_eq!(load_seen(&path), SeenComments::default());
    let _ = std::fs::remove_dir_all(&folder);
}
