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
