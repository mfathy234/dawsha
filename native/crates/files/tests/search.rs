mod common;

use common::{temp_folder, write};
use dawsha_files::{
    include_patterns, is_catastrophic, matcher_for, matches_include, search_files, validate_search,
    SearchEngine, SearchRequest, MAX_MATCHES,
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
fn whole_word_and_case_rules_apply_to_the_matcher() {
    let whole = SearchRequest {
        whole_word: true,
        ..request("foo")
    };
    let matcher = matcher_for(&whole).expect("matcher");
    assert!(matcher.is_match("a foo b"));
    assert!(!matcher.is_match("foobar"));
    let insensitive = matcher_for(&request("hello")).expect("matcher");
    assert!(insensitive.is_match("HELLO there"));
    let exact = SearchRequest {
        match_case: true,
        ..request("hello")
    };
    assert!(!matcher_for(&exact).expect("matcher").is_match("HELLO"));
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

#[test]
fn include_filter_limits_the_walk() {
    let root = temp_folder("search-include");
    write(&root, "a.ts", "needle\n");
    write(&root, "b.md", "needle\n");
    let folder = root.to_string_lossy().into_owned();
    let only_ts = SearchRequest {
        include: "*.ts".to_string(),
        ..request("needle")
    };
    let found = search_files(&folder, only_ts).expect("search should run");
    assert_eq!(found.files.len(), 1);
    assert_eq!(found.files[0].path, "a.ts");
}

#[test]
fn a_search_over_the_match_cap_is_truncated() {
    let root = temp_folder("search-cap");
    let many: String = "hit\n".repeat(70);
    for index in 0..10 {
        write(&root, &format!("file-{index:02}.txt"), &many);
    }
    let found = search_files(&root.to_string_lossy(), request("hit")).expect("search should run");
    assert!(found.truncated);
    assert!(found.total <= MAX_MATCHES + 60);
}

#[test]
fn bad_regular_expressions_fail_the_search() {
    let root = temp_folder("search-bad");
    let folder = root.to_string_lossy().into_owned();
    assert!(search_files(
        &folder,
        SearchRequest {
            regex: true,
            ..request("(")
        }
    )
    .is_err());
}
