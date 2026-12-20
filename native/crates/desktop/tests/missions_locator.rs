//! Tests for finding the worker CLIs: the native program on PATH or in the installer folders, the npm shims resolved to the program
//! they start, the `DAWSHA_NATIVE_*` overrides, and refusing a shim. Only temp folders are used; nothing real is started.

use std::fs;
use std::path::{Path, PathBuf};

use dawsha_desktop::missions_ui::locator::{locate, override_var, search_from_env, Search};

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
fn a_codex_shim_without_its_vendor_program_is_refused() {
    let top = root("codex-shim");
    let dir = top.join("npm");
    touch(&dir.join("codex.cmd"));
    let search = windows_search(vec![dir], vec![], vec![]);
    assert_eq!(
        locate("codex", None, &search),
        Err("Install the native worker CLI.".into())
    );
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn antigravity_is_found_on_path_then_in_its_installer_folder() {
    let top = root("agy");
    let installer = top.join("local").join("agy").join("bin");
    let installed = touch(&installer.join("agy.exe"));
    let search = windows_search(vec![], vec![], vec![installer.clone()]);
    assert_eq!(locate("agy", None, &search), Ok(installed));

    let on_path = touch(&top.join("path").join("agy.exe"));
    let search = windows_search(vec![top.join("path")], vec![], vec![installer]);
    assert_eq!(locate("agy", None, &search), Ok(on_path));

    let empty = windows_search(vec![], vec![], vec![]);
    assert_eq!(
        locate("agy", None, &empty),
        Err("Install the Antigravity CLI.".into())
    );
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn an_absolute_override_names_the_program_to_run() {
    let top = root("override-abs");
    let program = touch(&top.join("tools").join("claude-dev.exe"));
    let search = windows_search(vec![], vec![], vec![]);
    let value = program.to_string_lossy().into_owned();
    assert_eq!(locate("claude", Some(&value), &search), Ok(program));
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
fn a_plain_name_override_is_searched_on_path_with_exe_added() {
    let top = root("override-name");
    let dir = top.join("path");
    let program = touch(&dir.join("claude-dev.exe"));
    let search = windows_search(vec![dir], vec![], vec![]);
    assert_eq!(locate("claude", Some("claude-dev"), &search), Ok(program));
    let error = locate("claude", Some("missing-tool"), &search).expect_err("not found");
    assert!(error.contains("missing-tool"), "{error}");
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn an_override_that_is_a_missing_file_is_reported_by_name() {
    let top = root("override-missing");
    let search = windows_search(vec![], vec![], vec![]);
    let value = top.join("nope.exe").to_string_lossy().into_owned();
    let error = locate("codex", Some(&value), &search).expect_err("missing");
    assert!(error.contains("nope.exe"), "{error}");
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn an_unknown_provider_is_refused() {
    let search = windows_search(vec![], vec![], vec![]);
    assert_eq!(
        locate("shell", None, &search),
        Err("Choose Claude, Codex or Antigravity.".into())
    );
}

#[test]
fn the_override_variables_are_the_window_launchers() {
    assert_eq!(override_var("claude"), Some("DAWSHA_NATIVE_CLAUDE"));
    assert_eq!(override_var("codex"), Some("DAWSHA_NATIVE_CODEX"));
    assert_eq!(override_var("agy"), Some("DAWSHA_NATIVE_AGY"));
    assert_eq!(override_var("shell"), None);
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

#[test]
fn a_folder_with_arabic_letters_is_searched_like_any_other() {
    let top = root("arabic");
    let dir = top.join("أداة-مهام");
    let program = touch(&dir.join("claude.exe"));
    let search = windows_search(vec![dir], vec![], vec![]);
    assert_eq!(locate("claude", None, &search), Ok(program));
    let _ = fs::remove_dir_all(&top);
}

#[test]
fn without_windows_the_program_has_no_exe_and_no_shim_is_used() {
    let top = root("unix");
    let dir = top.join("bin");
    let plain = touch(&dir.join("codex"));
    touch(&dir.join("codex.cmd"));
    let search = Search {
        windows: false,
        path_dirs: vec![dir],
        claude_dirs: vec![],
        agy_dirs: vec![],
    };
    assert_eq!(locate("codex", None, &search), Ok(plain));
    let _ = fs::remove_dir_all(&top);
}
