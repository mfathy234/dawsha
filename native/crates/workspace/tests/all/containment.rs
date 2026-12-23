use dawsha_workspace::contains_project_path;
use std::path::Path;

#[cfg(windows)]
#[test]
fn rejects_other_drives_traversal_and_sibling_prefixes_on_windows() {
    let root = Path::new(r"C:\project");
    assert!(!contains_project_path(
        root,
        Path::new(r"D:\outside\.editorconfig")
    ));
    assert!(!contains_project_path(root, Path::new(r"C:\project2\file")));
    assert!(!contains_project_path(root, Path::new(r"C:\outside\file")));
    assert!(!contains_project_path(
        root,
        Path::new(r"C:\project\..\outside\file")
    ));
    assert!(contains_project_path(
        root,
        Path::new(r"C:\project\src\file")
    ));
    assert!(contains_project_path(root, Path::new(r"c:\project")));
}

#[cfg(unix)]
#[test]
fn keeps_the_root_itself_and_descendants_inside_on_posix() {
    let root = Path::new("/project");
    assert!(contains_project_path(root, Path::new("/project")));
    assert!(contains_project_path(
        root,
        Path::new("/project/src/.editorconfig")
    ));
    assert!(!contains_project_path(
        root,
        Path::new("/project-elsewhere/file")
    ));
    assert!(!contains_project_path(root, Path::new("/outside/file")));
    assert!(!contains_project_path(
        root,
        Path::new("/project/../outside/file")
    ));
}
