mod common;

use dawsha_files::{
    all_resolved, conflict_count, detect_eol, diff3_merge, merged_text, split_lines, MergeChunk,
    Resolution,
};

#[test]
fn changes_on_different_lines_merge_cleanly() {
    let merge = diff3_merge("a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n");
    assert_eq!(conflict_count(&merge.chunks), 0);
    assert!(all_resolved(&merge, &[]));
    assert_eq!(merged_text(&merge, &[]), "A\nb\nC\n");
}

#[test]
fn the_same_change_on_both_sides_applies_once() {
    let merge = diff3_merge("a\nb\n", "a\nX\n", "a\nX\n");
    assert_eq!(conflict_count(&merge.chunks), 0);
    assert_eq!(merged_text(&merge, &[]), "a\nX\n");
}

#[test]
fn overlapping_different_changes_are_conflicts_until_resolved() {
    let merge = diff3_merge("a\nb\nc\n", "a\nmine\nc\n", "a\ntheirs\nc\n");
    assert_eq!(conflict_count(&merge.chunks), 1);
    assert!(!all_resolved(&merge, &[None]));
    let unresolved = merged_text(&merge, &[None]);
    assert_eq!(
        unresolved,
        "a\n<<<<<<< mine\nmine\n=======\ntheirs\n>>>>>>> theirs\nc\n"
    );
    assert_eq!(
        merged_text(&merge, &[Some(Resolution::Mine)]),
        "a\nmine\nc\n"
    );
    assert_eq!(
        merged_text(&merge, &[Some(Resolution::Theirs)]),
        "a\ntheirs\nc\n"
    );
    assert_eq!(
        merged_text(&merge, &[Some(Resolution::Both)]),
        "a\nmine\ntheirs\nc\n"
    );
    assert_eq!(merged_text(&merge, &[Some(Resolution::Base)]), "a\nb\nc\n");
    assert!(all_resolved(&merge, &[Some(Resolution::Base)]));
}

#[test]
fn a_crlf_file_merges_with_crlf_line_endings() {
    let merge = diff3_merge("a\r\nb\r\n", "a\r\nmine\r\n", "a\r\nb\r\n");
    assert_eq!(merge.eol, "\r\n");
    assert_eq!(merged_text(&merge, &[]), "a\r\nmine\r\n");
}

#[test]
fn chunks_hold_the_clean_parts_around_a_conflict() {
    let merge = diff3_merge("x\nb\ny\n", "x\nM\ny\n", "x\nT\ny\n");
    assert!(
        matches!(merge.chunks.first(), Some(MergeChunk::Ok { lines }) if lines == &vec!["x".to_string()])
    );
    assert!(matches!(
        merge.chunks.get(1),
        Some(MergeChunk::Conflict { .. })
    ));
}

#[test]
fn splitting_and_eol_detection_follow_the_editor_rules() {
    assert_eq!(
        split_lines("a\r\nb"),
        vec!["a".to_string(), "b".to_string()]
    );
    assert_eq!(split_lines("a\r"), vec!["a\r".to_string()]);
    assert_eq!(split_lines(""), vec![String::new()]);
    assert_eq!(detect_eol(&["no breaks", "x\r\ny"]), "\r\n");
    assert_eq!(detect_eol(&["x\ny"]), "\n");
    assert_eq!(detect_eol(&["\nfirst"]), "\n");
}
