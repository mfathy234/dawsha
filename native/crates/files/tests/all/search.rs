use crate::support::{temp_folder, write};
use dawsha_files::{
    include_patterns, is_catastrophic, matches_include, search_files, validate_search,
    SearchEngine, SearchRequest,
};

fn request(query: &str) -> SearchRequest {
    SearchRequest {
        query: query.to_string(),
        match_case: false,
        whole_word: false,
        regex: false,
        include: String::new(),
    }
}

#[test]
fn refuses_empty_long_and_outside_requests() {
    assert_eq!(
        validate_search(request("   ")),
        Err("Type something to search for.".to_string())
    );
    assert_eq!(
        validate_search(request(&"q".repeat(501))),
        Err("That search text is too long.".to_string())
    );
    let outside = SearchRequest {
        include: "../secret/*.txt".to_string(),
        ..request("x")
    };
    assert_eq!(
        validate_search(outside),
        Err("The file filter must stay inside this checkout.".to_string())
    );
    let absolute = SearchRequest {
        include: "C:/Users/*".to_string(),
        ..request("x")
    };
    assert!(validate_search(absolute).is_err());
}

#[test]
fn refuses_catastrophic_and_invalid_regular_expressions() {
    assert!(is_catastrophic("(a+)+"));
    assert!(!is_catastrophic("a+b"));
    let nested = SearchRequest {
        regex: true,
        ..request("(a+)+$")
    };
    assert!(validate_search(nested)
        .unwrap_err()
        .starts_with("That regular expression can take far too long"));
    let broken = SearchRequest {
        regex: true,
        ..request("(")
    };
    assert!(validate_search(broken)
        .unwrap_err()
        .starts_with("Not a valid regular expression:"));
}

#[test]
fn include_lists_are_rooted_in_the_checkout() {
    assert_eq!(include_patterns("*.ts", ""), vec!["**/*.ts".to_string()]);
    assert_eq!(include_patterns("src/", ""), vec!["src/**".to_string()]);
    assert_eq!(include_patterns("./a/b.ts", ""), vec!["a/b.ts".to_string()]);
    assert_eq!(
        include_patterns("*.ts", "pkg"),
        vec!["pkg/**/*.ts".to_string()]
    );
    assert!(matches_include("src/deep/a.ts", "*.ts", ""));
    assert!(matches_include("a.ts", "*.ts", ""));
    assert!(!matches_include("a.md", "*.ts", ""));
    assert!(matches_include("anything.md", "", ""));
}

#[test]
fn walk_finds_nested_and_arabic_text_and_skips_dependencies_and_binaries() {
    let root = temp_folder("search-walk");
    write(
        &root,
        "src/app.ts",
        "const greeting = 'مرحبا';\nconst other = 1;\n",
    );
    write(&root, "src/deep/more.md", "greeting in docs\n");
    write(
        &root,
        "node_modules/pkg/index.js",
        "greeting in dependency\n",
    );
    write(&root, "image.png", "greeting\n");
    let folder = root.to_string_lossy().into_owned();
    let found = search_files(&folder, request("greeting")).expect("search should run");
    assert_eq!(found.engine, SearchEngine::Walk);
    let paths: Vec<&str> = found.files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, vec!["src/app.ts", "src/deep/more.md"]);
    assert_eq!(found.total, 2);
    assert!(!found.truncated);
    let arabic = search_files(&folder, request("مرحبا")).expect("search should run");
    assert_eq!(arabic.files[0].matches[0].line, 1);
}
