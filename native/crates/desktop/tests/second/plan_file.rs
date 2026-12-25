use dawsha_agents::inventory::FileTouch;
use dawsha_desktop::plan_file::pick;

fn touch(path: &str, edits: usize, last_at_ms: i64) -> FileTouch {
    FileTouch {
        path: path.into(),
        reads: 1,
        edits,
        created: false,
        added: 0,
        removed: 0,
        last_at_ms,
        by_helper: false,
        via_shell: false,
        seen_by_git: false,
    }
}

#[test]
fn the_plan_is_the_newest_one_written_and_else_the_newest_one_read() {
    let others = [
        touch("C:\\p\\docs\\notes.md", 1, 900),
        touch("C:\\p\\plans.md", 1, 900),
        touch("C:\\p\\plans\\data.json", 1, 900),
    ];
    assert!(pick(&others).is_none());
    let read = [
        touch("C:\\p\\docs\\plans\\old.md", 0, 100),
        touch("C:/Users/a/.claude/plans/new.markdown", 0, 200),
    ];
    let named = |files: &[FileTouch]| pick(files).map(|file| file.path.clone());
    assert_eq!(
        named(&read).as_deref(),
        Some("C:/Users/a/.claude/plans/new.markdown")
    );
    let mut all = read.to_vec();
    all.extend([
        touch("docs/plans/first.md", 1, 50),
        touch("docs/plans/second.md", 2, 60),
    ]);
    all.extend(others);
    assert_eq!(named(&all).as_deref(), Some("docs/plans/second.md"));
}
