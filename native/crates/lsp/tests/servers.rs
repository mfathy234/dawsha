use dawsha_lsp::servers::{
    detect_server, tsserver_of, Bundled, DetectDeps, Detection, NodeCommand,
};
use dawsha_lsp::types::Language;
use serde_json::json;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Default)]
struct Fake {
    tools: HashSet<&'static str>,
    csharp_install: bool,
    solution: Option<PathBuf>,
    existing: Mutex<HashSet<PathBuf>>,
    approved: bool,
    node: bool,
    bundled: bool,
}

impl DetectDeps for Fake {
    fn find_executable(&self, name: &str) -> Option<PathBuf> {
        self.tools
            .contains(name)
            .then(|| PathBuf::from(format!("/tools/{name}")))
    }
    fn can_install_csharp(&self) -> bool {
        self.csharp_install
    }
    fn bundled_typescript(&self) -> Option<Bundled> {
        self.bundled.then(|| Bundled {
            cli: PathBuf::from("/bundle/cli.mjs"),
            tsserver: PathBuf::from("/bundle/tsserver.js"),
        })
    }
    fn exists(&self, path: &Path) -> bool {
        self.existing.lock().expect("set").contains(path)
    }
    fn workspace_typescript_approved(&self, _folder: &Path, _tsserver: &Path) -> bool {
        self.approved
    }
    fn solution_for(&self, _folder: &Path, _file: &Path) -> Option<PathBuf> {
        self.solution.clone()
    }
    fn node(&self) -> Option<NodeCommand> {
        self.node.then(|| NodeCommand {
            command: "/node/node".to_string(),
            env: vec![("ELECTRON_RUN_AS_NODE".to_string(), "1".to_string())],
        })
    }
    fn log_directory(&self, root: &Path) -> PathBuf {
        root.join("logs")
    }
}

fn ts_fake() -> Fake {
    Fake {
        bundled: true,
        node: true,
        ..Fake::default()
    }
}

#[test]
fn typescript_uses_the_bundled_server_and_tsserver_by_default() {
    let folder = PathBuf::from("/work/app");
    let found = detect_server(
        Language::TypeScript,
        &folder,
        &folder.join("a.ts"),
        &ts_fake(),
    );
    let Detection::Ok(spec) = found else {
        panic!("expected a typescript server")
    };
    assert_eq!(spec.id, "typescript:/work/app");
    assert_eq!(spec.command, "/node/node");
    assert_eq!(
        spec.args,
        vec!["/bundle/cli.mjs".to_string(), "--stdio".to_string()]
    );
    assert_eq!(
        spec.env,
        vec![("ELECTRON_RUN_AS_NODE".to_string(), "1".to_string())]
    );
    assert!(spec.reports_load);
    let options = spec.initialization_options.expect("options");
    assert_eq!(options["tsserver"]["path"], json!("/bundle/tsserver.js"));
    assert_eq!(options["hostInfo"], json!("dawsha"));
}

#[test]
fn an_approved_project_tsserver_replaces_the_bundled_one() {
    let folder = PathBuf::from("/work/app");
    let own = tsserver_of(&folder);
    let fake = Fake {
        approved: true,
        existing: Mutex::new(HashSet::from([own.clone()])),
        ..ts_fake()
    };
    let Detection::Ok(spec) =
        detect_server(Language::TypeScript, &folder, &folder.join("a.ts"), &fake)
    else {
        panic!("expected a server")
    };
    assert_eq!(
        spec.initialization_options.expect("options")["tsserver"]["path"],
        json!(own.to_string_lossy())
    );
}

#[test]
fn an_unapproved_project_tsserver_is_not_used() {
    let folder = PathBuf::from("/work/app");
    let own = tsserver_of(&folder);
    let fake = Fake {
        approved: false,
        existing: Mutex::new(HashSet::from([own])),
        ..ts_fake()
    };
    let Detection::Ok(spec) =
        detect_server(Language::TypeScript, &folder, &folder.join("a.ts"), &fake)
    else {
        panic!("expected a server")
    };
    assert_eq!(
        spec.initialization_options.expect("options")["tsserver"]["path"],
        json!("/bundle/tsserver.js")
    );
}

#[test]
fn typescript_without_node_or_bundle_is_missing_with_a_reason() {
    let folder = PathBuf::from("/work/app");
    let no_node = Fake {
        bundled: true,
        ..Fake::default()
    };
    match detect_server(
        Language::TypeScript,
        &folder,
        &folder.join("a.ts"),
        &no_node,
    ) {
        Detection::Missing {
            language,
            can_install,
            message,
        } => {
            assert_eq!(language, Language::TypeScript);
            assert!(!can_install);
            assert!(message.contains("Node.js"));
        }
        Detection::Ok(_) => panic!("expected missing"),
    }
}

#[test]
fn csharp_ls_gets_the_solution_argument() {
    let folder = PathBuf::from("/work/app");
    let solution = folder.join("App.sln");
    let fake = Fake {
        tools: HashSet::from(["csharp-ls"]),
        solution: Some(solution.clone()),
        ..Fake::default()
    };
    let Detection::Ok(spec) = detect_server(Language::CSharp, &folder, &folder.join("A.cs"), &fake)
    else {
        panic!("expected csharp-ls")
    };
    assert_eq!(spec.label, "csharp-ls");
    assert_eq!(
        spec.args,
        vec![
            "--solution".to_string(),
            solution.to_string_lossy().into_owned()
        ]
    );
    assert_eq!(spec.cwd, folder);
    assert!(spec.reopen_after_load);
}

#[test]
fn roslyn_opens_the_solution_after_initialize() {
    let folder = PathBuf::from("/work/app");
    let solution = folder.join("App.sln");
    let fake = Fake {
        tools: HashSet::from(["Microsoft.CodeAnalysis.LanguageServer"]),
        solution: Some(solution),
        ..Fake::default()
    };
    let Detection::Ok(spec) = detect_server(Language::CSharp, &folder, &folder.join("A.cs"), &fake)
    else {
        panic!("expected roslyn")
    };
    assert_eq!(spec.label, "Roslyn language server");
    assert!(spec.args.contains(&"--stdio".to_string()));
    assert_eq!(
        spec.after_initialize
            .first()
            .map(|(method, _)| method.as_str()),
        Some("solution/open")
    );
}

#[test]
fn roslyn_without_a_solution_opens_no_projects() {
    let folder = PathBuf::from("/work/app");
    let fake = Fake {
        tools: HashSet::from(["Microsoft.CodeAnalysis.LanguageServer"]),
        ..Fake::default()
    };
    let Detection::Ok(spec) = detect_server(Language::CSharp, &folder, &folder.join("A.cs"), &fake)
    else {
        panic!("expected roslyn")
    };
    assert_eq!(
        spec.after_initialize
            .first()
            .map(|(method, _)| method.as_str()),
        Some("project/open")
    );
}

#[test]
fn omnisharp_is_the_third_choice_for_csharp() {
    let folder = PathBuf::from("/work/app");
    let fake = Fake {
        tools: HashSet::from(["omnisharp"]),
        ..Fake::default()
    };
    let Detection::Ok(spec) = detect_server(Language::CSharp, &folder, &folder.join("A.cs"), &fake)
    else {
        panic!("expected omnisharp")
    };
    assert_eq!(spec.label, "OmniSharp");
    assert_eq!(spec.args, vec!["--languageserver".to_string()]);
}

#[test]
fn csharp_with_nothing_offers_install_when_the_sdk_is_there() {
    let folder = PathBuf::from("/work/app");
    let fake = Fake {
        csharp_install: true,
        ..Fake::default()
    };
    match detect_server(Language::CSharp, &folder, &folder.join("A.cs"), &fake) {
        Detection::Missing {
            can_install,
            message,
            ..
        } => {
            assert!(can_install);
            assert_eq!(message, "No C# language server found.");
        }
        Detection::Ok(_) => panic!("expected missing"),
    }
}

#[test]
fn python_prefers_pyright_and_names_basedpyright_by_its_own_name() {
    let folder = PathBuf::from("/work/py");
    let fake = Fake {
        tools: HashSet::from(["basedpyright-langserver"]),
        ..Fake::default()
    };
    let Detection::Ok(spec) = detect_server(Language::Python, &folder, &folder.join("a.py"), &fake)
    else {
        panic!("expected basedpyright")
    };
    assert_eq!(spec.label, "basedpyright");
    assert_eq!(spec.args, vec!["--stdio".to_string()]);
    let both = Fake {
        tools: HashSet::from(["pyright-langserver", "basedpyright-langserver"]),
        ..Fake::default()
    };
    let Detection::Ok(spec) = detect_server(Language::Python, &folder, &folder.join("a.py"), &both)
    else {
        panic!("expected pyright")
    };
    assert_eq!(spec.label, "pyright");
}

#[test]
fn python_without_a_server_is_missing_and_not_installable() {
    let folder = PathBuf::from("/work/py");
    match detect_server(
        Language::Python,
        &folder,
        &folder.join("a.py"),
        &Fake::default(),
    ) {
        Detection::Missing {
            can_install,
            message,
            ..
        } => {
            assert!(!can_install);
            assert_eq!(message, "No Python language server found.");
        }
        Detection::Ok(_) => panic!("expected missing"),
    }
}
