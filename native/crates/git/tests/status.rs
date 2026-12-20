use dawsha_git::{parse_numstat_z, parse_status_v2, with_counts, GitFileEntry, NumstatEntry};

fn entry(path: &str) -> GitFileEntry {
    GitFileEntry {
        path: path.into(),
        orig_path: None,
        index: '.',
        worktree: '.',
        untracked: false,
        conflicted: false,
        added: None,
        removed: None,
    }
}

#[test]
fn status_header_gives_branch_upstream_and_counts() {
    let info = parse_status_v2(
        "# branch.oid abc\0# branch.head feature/x\0# branch.upstream origin/feature/x\0# branch.ab +2 -1\0",
    );
    assert_eq!(info.branch.as_deref(), Some("feature/x"));
    assert_eq!(info.upstream.as_deref(), Some("origin/feature/x"));
    assert_eq!((info.ahead, info.behind), (2, 1));
    assert!(info.files.is_empty());
}

#[test]
fn detached_head_and_bad_counts_are_not_a_branch() {
    let info = parse_status_v2("# branch.head (detached)\0# branch.ab +x -1\0");
    assert_eq!(info.branch, None);
    assert_eq!((info.ahead, info.behind), (0, 0));
}

#[test]
fn ordinary_untracked_and_rename_records_are_read() {
    let info = parse_status_v2(
        "1 .M N... 100644 100644 100644 abc abc src/a b.ts\0\
         2 R. N... 100644 100644 100644 abc abc R100 new name.ts\0old name.ts\0\
         ? src/عربي.ts\0\
         u UU N... 100644 100644 100644 100644 abc abc abc src/conflict.ts\0",
    );
    let files = &info.files;
    assert_eq!(files.len(), 4);
    assert_eq!(
        (files[0].path.as_str(), files[0].index, files[0].worktree),
        ("src/a b.ts", '.', 'M')
    );
    assert_eq!(files[1].path, "new name.ts");
    assert_eq!(files[1].orig_path.as_deref(), Some("old name.ts"));
    assert_eq!((files[1].index, files[1].worktree), ('R', '.'));
    assert!(files[2].untracked);
    assert_eq!((files[2].index, files[2].worktree), ('?', '?'));
    assert_eq!(files[2].path, "src/عربي.ts");
    assert!(files[3].conflicted);
    assert_eq!(files[3].path, "src/conflict.ts");
}

#[test]
fn an_empty_status_has_no_files() {
    assert!(parse_status_v2("").files.is_empty());
}

#[test]
fn numstat_reads_counts_binary_files_and_renames() {
    assert_eq!(
        parse_numstat_z("2\t1\tsrc/عربي.ts\0-\t-\timage.png\0"),
        vec![
            NumstatEntry {
                path: "src/عربي.ts".into(),
                added: Some(2),
                removed: Some(1)
            },
            NumstatEntry {
                path: "image.png".into(),
                added: None,
                removed: None
            },
        ]
    );
    assert_eq!(
        parse_numstat_z("3\t0\t\0old.ts\0new.ts\0"),
        vec![NumstatEntry {
            path: "new.ts".into(),
            added: Some(3),
            removed: Some(0)
        }]
    );
}

#[test]
fn numstat_keeps_tabs_inside_a_file_name() {
    assert_eq!(
        parse_numstat_z("4\t2\tweird\tname.txt\0"),
        vec![NumstatEntry {
            path: "weird\tname.txt".into(),
            added: Some(4),
            removed: Some(2)
        }]
    );
}

#[test]
fn numstat_skips_empty_and_broken_records() {
    assert!(parse_numstat_z("").is_empty());
    assert!(parse_numstat_z("no tabs here\0").is_empty());
    assert!(parse_numstat_z("1\t2\t\0").is_empty());
}

#[test]
fn counts_are_applied_by_path_and_missing_ones_stay_empty() {
    let files = vec![entry("a.ts"), entry("b.ts")];
    let counts = vec![NumstatEntry {
        path: "a.ts".into(),
        added: Some(5),
        removed: None,
    }];
    let merged = with_counts(files, &counts);
    assert_eq!((merged[0].added, merged[0].removed), (Some(5), None));
    assert_eq!((merged[1].added, merged[1].removed), (None, None));
}
