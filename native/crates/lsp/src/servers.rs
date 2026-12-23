//! Chooses the language server for a file and project: TypeScript, C# and Python, with the arguments Dawsha 1 uses.

use crate::spec::ServerSpec;
use crate::text::root_uri;

use crate::types::Language;
use serde_json::json;
use std::path::{Path, PathBuf};

/// The bundled TypeScript language server: the script run with Node, and the tsserver it loads by default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bundled {
    pub cli: PathBuf,
    pub tsserver: PathBuf,
}

/// Node.js as a command, with its environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeCommand {
    pub command: String,
    pub env: Vec<(String, String)>,
}

/// The outcome of choosing a server.
#[derive(Debug, Clone, PartialEq)]
pub enum Detection {
    Ok(Box<ServerSpec>),
    Missing {
        language: Language,
        can_install: bool,
        message: String,
    },
}

/// What detection asks the machine. The app implements it; tests use a fake.
pub trait DetectDeps: Send + Sync {
    fn find_executable(&self, name: &str) -> Option<PathBuf>;
    fn can_install_csharp(&self) -> bool;
    fn bundled_typescript(&self) -> Option<Bundled>;
    fn exists(&self, path: &Path) -> bool;
    /// Whether the person approved this project's own tsserver at this path in the app's settings.
    fn workspace_typescript_approved(&self, folder: &Path, tsserver: &Path) -> bool;
    fn solution_for(&self, folder: &Path, file: &Path) -> Option<PathBuf>;
    fn node(&self) -> Option<NodeCommand>;
    /// Where a server writes its logs for a project: the app's data folder, never the repository.
    fn log_directory(&self, root: &Path) -> PathBuf;
}

/// The project's own tsserver: `node_modules/typescript/lib/tsserver.js` under the folder.
pub fn tsserver_of(folder: &Path) -> PathBuf {
    folder
        .join("node_modules")
        .join("typescript")
        .join("lib")
        .join("tsserver.js")
}

fn missing(language: Language, can_install: bool, message: &str) -> Detection {
    Detection::Missing {
        language,
        can_install,
        message: message.to_string(),
    }
}

fn typescript(folder: &Path, deps: &dyn DetectDeps) -> Detection {
    let Some(bundled) = deps.bundled_typescript() else {
        return missing(
            Language::TypeScript,
            false,
            "The TypeScript language server is not available.",
        );
    };
    let Some(node) = deps.node() else {
        return missing(
            Language::TypeScript,
            false,
            "Node.js is needed to run the TypeScript language server.",
        );
    };
    let own = tsserver_of(folder);
    let use_own = deps.exists(&own) && deps.workspace_typescript_approved(folder, &own);
    let tsserver = if use_own { own } else { bundled.tsserver };
    let mut spec = ServerSpec::new(
        format!("typescript:{}", folder.display()),
        Language::TypeScript,
        "typescript-language-server",
        node.command,
        vec![
            bundled.cli.to_string_lossy().into_owned(),
            "--stdio".to_string(),
        ],
        folder.to_path_buf(),
    );
    spec.env = node.env;
    spec.reports_load = true;
    spec.initialization_options = Some(json!({
        "hostInfo": "dawsha",
        "tsserver": { "path": tsserver.to_string_lossy() },
        "preferences": { "includePackageJsonAutoImports": "off", "providePrefixAndSuffixTextForRename": false }
    }));
    Detection::Ok(Box::new(spec))
}

fn csharp(folder: &Path, file: &Path, deps: &dyn DetectDeps) -> Detection {
    let solution = deps.solution_for(folder, file);
    let root = solution
        .as_ref()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| folder.to_path_buf());
    let id = format!(
        "csharp:{}",
        solution.as_ref().unwrap_or(&folder.to_path_buf()).display()
    );
    let can_install = deps.can_install_csharp();
    if let Some(csharp_ls) = deps.find_executable("csharp-ls") {
        let args = solution
            .as_ref()
            .map(|path| {
                vec![
                    "--solution".to_string(),
                    path.to_string_lossy().into_owned(),
                ]
            })
            .unwrap_or_default();
        let mut spec = ServerSpec::new(
            id,
            Language::CSharp,
            "csharp-ls",
            csharp_ls.to_string_lossy(),
            args,
            root,
        );
        spec.root_path = folder.to_path_buf();
        spec.reports_load = true;
        spec.reopen_after_load = true;
        return Detection::Ok(Box::new(spec));
    }
    if let Some(roslyn) = deps.find_executable("Microsoft.CodeAnalysis.LanguageServer") {
        let log = deps.log_directory(&root);
        let args = vec![
            "--stdio".into(),
            "--logLevel".into(),
            "Warning".into(),
            "--extensionLogDirectory".into(),
            log.to_string_lossy().into_owned(),
        ];
        let mut spec = ServerSpec::new(
            id,
            Language::CSharp,
            "Roslyn language server",
            roslyn.to_string_lossy(),
            args,
            root,
        );
        spec.root_path = folder.to_path_buf();
        spec.reports_load = true;
        spec.reopen_after_load = true;
        spec.after_initialize = match &solution {
            Some(path) => vec![(
                "solution/open".to_string(),
                json!({ "solution": root_uri(path) }),
            )],
            None => vec![("project/open".to_string(), json!({ "projects": [] }))],
        };
        return Detection::Ok(Box::new(spec));
    }
    let omnisharp = deps
        .find_executable("OmniSharp")
        .or_else(|| deps.find_executable("omnisharp"));
    if let Some(omnisharp) = omnisharp {
        let mut args = vec!["--languageserver".to_string()];
        if let Some(path) = &solution {
            args.push("-s".to_string());
            args.push(path.to_string_lossy().into_owned());
        }
        let mut spec = ServerSpec::new(
            id,
            Language::CSharp,
            "OmniSharp",
            omnisharp.to_string_lossy(),
            args,
            root,
        );
        spec.root_path = folder.to_path_buf();
        spec.reopen_after_load = true;
        return Detection::Ok(Box::new(spec));
    }
    missing(
        Language::CSharp,
        can_install,
        "No C# language server found.",
    )
}

fn python(folder: &Path, deps: &dyn DetectDeps) -> Detection {
    for name in ["pyright-langserver", "basedpyright-langserver"] {
        if let Some(command) = deps.find_executable(name) {
            let label = name.replace("-langserver", "");
            let mut spec = ServerSpec::new(
                format!("python:{}", folder.display()),
                Language::Python,
                label,
                command.to_string_lossy(),
                vec!["--stdio".to_string()],
                folder.to_path_buf(),
            );
            spec.root_path = folder.to_path_buf();
            return Detection::Ok(Box::new(spec));
        }
    }
    missing(Language::Python, false, "No Python language server found.")
}

/// Chooses the server for a language in a project folder, for a file in it.
pub fn detect_server(
    language: Language,
    folder: &Path,
    file: &Path,
    deps: &dyn DetectDeps,
) -> Detection {
    match language {
        Language::TypeScript => typescript(folder, deps),
        Language::CSharp => csharp(folder, file, deps),
        Language::Python => python(folder, deps),
    }
}
