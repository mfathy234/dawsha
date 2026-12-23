use crate::common::{temp_dir, write};
use dawsha_lsp::csharp::find_solution;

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
fn the_search_never_leaves_the_project() {
    let outer = temp_dir("cs-outside");
    write(&outer, "Outside.sln", "x");
    let root = outer.join("project");
    std::fs::create_dir_all(&root).expect("project folder");
    let file = write(&root, "Program.cs", "class P {}");
    assert_eq!(find_solution(&root, &file), None);
}
