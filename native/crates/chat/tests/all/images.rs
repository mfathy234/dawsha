use dawsha_chat::images;
use std::{fs, path::PathBuf};

#[test]
fn validates_header_and_copies_using_chat_hash_name() {
    let root = std::env::temp_dir().join(format!("dawsha-images-{}", crate::support::unique()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).unwrap();
    let source = root.join("shot.png");
    fs::write(
        &source,
        [0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 0],
    )
    .unwrap();
    assert_eq!(images::validate(&source).unwrap(), "png");
    let copied = images::copy_named(&root.join("chat"), &source, "012345abcdef").unwrap();
    assert_eq!(copied.file_name().unwrap(), "chat-012345abcdef.png");
    assert!(images::validate(&PathBuf::from("missing-image.png")).is_err());
    let _ = fs::remove_dir_all(root);
}
