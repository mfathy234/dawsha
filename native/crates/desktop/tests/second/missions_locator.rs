//! Tests for finding the worker CLIs: the native program on PATH or in the installer folders, the npm shims resolved to the program
//! they start, the `DAWSHA_NATIVE_*` overrides, and refusing a shim. Only temp folders are used; nothing real is started.

use std::fs;
use std::path::{Path, PathBuf};

use dawsha_desktop::missions_ui::locator::{locate, search_from_env, Search};

fn root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("dawsha-locator-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("a temp folder");
    root
}

fn touch(path: &Path) -> PathBuf {
    fs::create_dir_all(path.parent().expect("a parent folder")).expect("a folder");
    fs::write(path, b"program").expect("a file");
    path.to_path_buf()
}

fn windows_search(path: Vec<PathBuf>, claude: Vec<PathBuf>, agy: Vec<PathBuf>) -> Search {
    Search {
        windows: true,
        path_dirs: path,
        claude_dirs: claude,
        agy_dirs: agy,
    }
}

fn claude_package_exe(dir: &Path) -> PathBuf {
    dir.join("node_modules")
        .join("@anthropic-ai")
        .join("claude-code")
        .join("bin")
        .join("claude.exe")
}

fn codex_vendor_exe(base: &Path) -> PathBuf {
    base.join("@openai")
        .join("codex-win32-x64")
        .join("vendor")
        .join("x86_64-pc-windows-msvc")
        .join("bin")
        .join("codex.exe")
}

#[test]
fn a_native_claude_on_path_wins_over_the_installer_folders() {
    let top = root("native-first");
    let path_dir = top.join("path");
    let fallback = top.join("fallback");
    let on_path = touch(&path_dir.join("claude.exe"));
    touch(&fallback.join("claude.exe"));
    let search = windows_search(vec![path_dir], vec![fallback], vec![]);
    assert_eq!(locate("claude", None, &search), Ok(on_path));
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn an_npm_shim_resolves_to_the_native_program_and_never_to_the_cmd() {
    let top = root("npm-shim");
    let npm = top.join("npm");
    touch(&npm.join("claude.cmd"));
    let native = touch(&claude_package_exe(&npm));
    let search = windows_search(vec![], vec![npm], vec![]);
    let found = locate("claude", None, &search).expect("the native program is found");
    assert_eq!(found, native);
    assert_ne!(found.extension().and_then(|e| e.to_str()), Some("cmd"));
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn a_shim_without_its_native_program_is_refused_with_an_install_message() {
    let top = root("shim-only");
    let npm = top.join("npm");
    touch(&npm.join("claude.cmd"));
    let search = windows_search(vec![npm], vec![], vec![]);
    assert_eq!(
        locate("claude", None, &search),
        Err("Install the native worker CLI.".into())
    );
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn codex_is_found_in_its_vendor_folder_nested_or_hoisted() {
    let top = root("codex-vendor");
    let nested_dir = top.join("nested");
    touch(&nested_dir.join("codex.cmd"));
    let nested = touch(&codex_vendor_exe(
        &nested_dir
            .join("node_modules")
            .join("@openai")
            .join("codex")
            .join("node_modules"),
    ));
    let search = windows_search(vec![nested_dir], vec![], vec![]);
    assert_eq!(locate("codex", None, &search), Ok(nested));

    let hoisted_dir = top.join("hoisted");
    touch(&hoisted_dir.join("codex.cmd"));
    let hoisted = touch(&codex_vendor_exe(&hoisted_dir.join("node_modules")));
    let search = windows_search(vec![hoisted_dir], vec![], vec![]);
    assert_eq!(locate("codex", None, &search), Ok(hoisted));
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn an_override_that_points_at_a_script_shim_is_refused() {
    let top = root("override-shim");
    let shim = touch(&top.join("claude.cmd"));
    let search = windows_search(vec![], vec![], vec![]);
    let value = shim.to_string_lossy().into_owned();
    let error = locate("claude", Some(&value), &search).expect_err("a shim is refused");
    assert!(error.contains("script shim"), "{error}");
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn search_folders_keep_only_absolute_path_entries_and_read_the_installer_folders() {
    let top = root("search-env");
    let absolute = top.join("bin");
    let path_value =
        std::env::join_paths([absolute.clone(), PathBuf::from("relative")]).expect("a PATH value");
    let appdata = top.join("roaming");
    let appdata_text = appdata.to_string_lossy().into_owned();
    let lookup = move |name: &str| match name {
        "APPDATA" => Some(appdata_text.clone()),
        _ => None,
    };
    let search = search_from_env(&path_value, &lookup, Some(&top));
    assert_eq!(search.path_dirs, vec![absolute]);
    assert!(search.claude_dirs.contains(&appdata.join("npm")));
    assert!(search.claude_dirs.contains(&top.join(".local").join("bin")));
    assert_eq!(
        search.agy_dirs,
        vec![top.join("AppData").join("Local").join("agy").join("bin")]
    );
    let _ = fs::remove_dir_all(&top);
}
