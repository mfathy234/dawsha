//! Windows names the process that holds a file open.

#[cfg(windows)]
#[test]
fn an_open_file_names_this_process_and_a_closed_one_names_none() {
    let path = std::env::temp_dir().join(format!("dawsha-holder-{}.txt", std::process::id()));
    let file = std::fs::File::create(&path).expect("create file");
    let open = dawsha_winsafe::file_holders(&path);
    drop(file);
    let closed = dawsha_winsafe::file_holders(&path);
    let _ = std::fs::remove_file(&path);
    assert_eq!(open, Some(vec![std::process::id()]));
    assert_eq!(closed, Some(Vec::new()));
}
