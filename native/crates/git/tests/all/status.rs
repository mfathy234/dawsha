use dawsha_git::{parse_numstat_z, parse_status_v2, NumstatEntry};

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
