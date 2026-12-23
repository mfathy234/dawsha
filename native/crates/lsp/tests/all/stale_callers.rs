use crate::common::{temp_dir, write};
use dawsha_lsp::stale_callers::{
    stale_callers, ChangedSymbol, FindKind, Found, Hit, Lookup, StaleOptions, SymbolRef,
    SymbolSource,
};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

struct Symbols;

impl SymbolSource for Symbols {
    fn discover(
        &self,
        _path: &str,
        text: &str,
        lines: &BTreeSet<u64>,
        _names: &[String],
        limit: usize,
    ) -> Vec<ChangedSymbol> {
        text.lines()
            .enumerate()
            .filter(|(index, _)| lines.contains(&(*index as u64 + 1)))
            .filter_map(|(index, line)| line.find("function ").map(|at| (index, at, line)))
            .take(limit)
            .map(|(index, at, line)| ChangedSymbol {
                name: line[at + 9..]
                    .split('(')
                    .next()
                    .unwrap_or_default()
                    .to_string(),
                line: index as u64 + 1,
                column: at as u64 + 10,
                preview: line.trim().to_string(),
            })
            .collect()
    }
}

struct Callers;

impl Lookup for Callers {
    fn find(
        &self,
        _folder: &str,
        symbol: &SymbolRef,
        _deleted: bool,
        kind: FindKind,
    ) -> Result<Found, String> {
        let hits = match kind {
            FindKind::References => vec![
                Hit {
                    path: "src/caller.ts".to_string(),
                    line: 2,
                    column: 1,
                    preview: format!("{}()", symbol.name),
                },
                Hit {
                    path: symbol.path.clone(),
                    line: 9,
                    column: 1,
                    preview: "same file".to_string(),
                },
            ],
            FindKind::Implementations => Vec::new(),
        };
        Ok(Found {
            hits,
            engine: "name".to_string(),
        })
    }
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.autocrlf=false",
        ])
        .args(args)
        .current_dir(root)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

#[test]
fn a_change_with_callers_outside_it_is_reported_as_stale() {
    let root = temp_dir("stale-scan");
    git(&root, &["init", "-q"]);
    write(
        &root,
        "src/lib.ts",
        "export function run(a: number) {\n  return a;\n}\n",
    );
    write(
        &root,
        "src/caller.ts",
        "import { run } from './lib';\nrun(1);\n",
    );
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "base"]);
    write(
        &root,
        "src/lib.ts",
        "export function run(a: number, b: number) {\n  return a + b;\n}\n",
    );
    let folder = root.to_string_lossy().into_owned();
    let report = stale_callers(&folder, &Symbols, &Callers, StaleOptions::default()).expect("scan");
    assert_eq!(report.symbols.len(), 1);
    let stale = &report.symbols[0];
    assert_eq!(stale.symbol.path, "src/lib.ts");
    assert_eq!(stale.symbol.line, 1);
    assert_eq!(stale.references.len(), 1);
    assert_eq!(stale.references[0].path, "src/caller.ts");
    assert_eq!(stale.engine, "name");
    assert!(!report.stopped_early);
}
