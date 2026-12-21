mod common;

use common::{temp_dir, write};
use dawsha_lsp::csharp::{find_solution, has_sdk, install_csharp_ls, InstallResult};
use dawsha_lsp::launch::ToolOutput;
use std::time::Duration;

#[test]
fn the_only_solution_in_the_folder_owns_the_file() {
    let root = temp_dir("cs-one-sln");
    let sln = write(&root, "App.sln", "Microsoft Visual Studio Solution File");
    let file = write(&root, "src/Program.cs", "class P {}");
    assert_eq!(find_solution(&root, &file), Some(sln));
}

#[test]
fn a_solution_listing_the_nearest_project_is_chosen_over_a_sibling() {
    let root = temp_dir("cs-listed");
    let listing = "Project(\"{X}\") = \"Lib\", \"src\\\\Lib\\\\Lib.csproj\", \"{Y}\"\nProject(\"{X}\") = \"Web\", \"src\\\\Web\\\\Web.csproj\", \"{Z}\"";
    write(&root, "Lib.sln", listing);
    write(&root, "Other.sln", "nothing here");
    write(&root, "src/Lib/Lib.csproj", "<Project />");
    let file = write(&root, "src/Lib/Code.cs", "class C {}");
    let found = find_solution(&root, &file).expect("a solution");
    assert_eq!(
        found.file_name().and_then(|name| name.to_str()),
        Some("Lib.sln")
    );
}

#[test]
fn no_solution_anywhere_means_none() {
    let root = temp_dir("cs-none");
    let file = write(&root, "Program.cs", "class P {}");
    assert_eq!(find_solution(&root, &file), None);
}

#[test]
fn the_search_never_leaves_the_project() {
    let outer = temp_dir("cs-outside");
    write(&outer, "Outside.sln", "x");
    let root = outer.join("project");
    std::fs::create_dir_all(&root).expect("project folder");
    let file = write(&root, "Program.cs", "class P {}");
    assert_eq!(find_solution(&root, &file), None);
}

#[test]
fn an_sdk_line_is_recognised_and_an_empty_list_is_not() {
    let yes = ToolOutput {
        ok: true,
        stdout: "8.0.100 [C:\\dotnet\\sdk]\n".to_string(),
        error: String::new(),
    };
    let no = ToolOutput {
        ok: true,
        stdout: "\n".to_string(),
        error: String::new(),
    };
    let failed = ToolOutput {
        ok: false,
        stdout: "8.0.100 [x]".to_string(),
        error: "boom".to_string(),
    };
    assert!(has_sdk(&yes));
    assert!(!has_sdk(&no));
    assert!(!has_sdk(&failed));
}

#[test]
fn installing_without_dotnet_says_what_to_install() {
    assert_eq!(
        install_csharp_ls(None),
        InstallResult::Failed("Install a dotnet SDK before installing csharp-ls.".to_string())
    );
}

#[test]
fn a_missing_tool_reports_failure_quickly() {
    let output = dawsha_lsp::launch::run_tool(
        std::path::Path::new("Z:/definitely/not/here.exe"),
        &["--list-sdks"],
        Duration::from_secs(2),
    );
    assert!(!output.ok);
    assert!(!output.error.is_empty());
}
