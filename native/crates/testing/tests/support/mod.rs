//! Test support: temp folders under the system temp dir and a fake command runner that answers from fixture files.

#![allow(dead_code)]

use dawsha_testing::exec::{CommandSpec, ExecOptions, ExecResult, TestExec};
use dawsha_testing::safety::canonical_path;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

/// A temporary folder tree removed when dropped. Its path is canonical, so comparisons match what the app computes.
pub struct TempTree {
    root: PathBuf,
}

impl TempTree {
    /// Creates an empty folder named after this process and a counter.
    pub fn new(label: &str) -> Self {
        let index = NEXT.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "dawsha-testing-{label}-{}-{index}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp root");
        Self {
            root: canonical_path(&root),
        }
    }

    /// The canonical path of the tree's root.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The path of a file or folder inside the tree.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    /// Writes a file inside the tree, creating its folders.
    pub fn write(&self, rel: &str, text: &str) {
        let path = self.root.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        let mut file = fs::File::create(&path).expect("create file");
        file.write_all(text.as_bytes()).expect("write file");
    }

    /// Reads a file inside the tree.
    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.root.join(rel)).unwrap_or_default()
    }

    /// Copies every file of a fixture folder into the tree at `rel`.
    pub fn copy_fixtures(&self, from: &Path, rel: &str) {
        let target = self.root.join(rel);
        fs::create_dir_all(&target).expect("create fixture target");
        for entry in fs::read_dir(from).expect("read fixtures").flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                fs::copy(entry.path(), target.join(entry.file_name())).expect("copy fixture");
            }
        }
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The folder of the shared testing fixtures.
pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("testing")
}

fn option(args: &[String], name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    for (index, arg) in args.iter().enumerate() {
        if arg == name {
            return args.get(index + 1).cloned();
        }
        if let Some(value) = arg.strip_prefix(&prefix) {
            return Some(value.to_owned());
        }
    }
    None
}

fn read_or_empty(dir: &Path, name: &str) -> String {
    fs::read_to_string(dir.join(name)).unwrap_or_default()
}

fn place(dir: &Path, name: &str, to: &Path) {
    if let Some(parent) = to.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::copy(dir.join(name), to);
}

/// Answers every command from the files of a stub folder and logs each command to `runs.log`.
pub struct FakeExec {
    dir: PathBuf,
}

impl FakeExec {
    /// A fake whose answers and log live in `dir`.
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    fn log(&self, command: &CommandSpec) {
        let line = format!("{} {}\n", command.program, command.args.join(" "));
        let path = self.dir.join("runs.log");
        let mut text = fs::read_to_string(&path).unwrap_or_default();
        text.push_str(&line);
        let _ = fs::write(path, text);
    }

    fn answer(&self, command: &CommandSpec) -> ExecResult {
        let args = &command.args;
        let plain = |stdout: String| ExecResult {
            code: Some(0),
            stdout,
            ..ExecResult::default()
        };
        if args.iter().any(|arg| arg == "--list-tests") {
            return plain(read_or_empty(&self.dir, "dotnet-list.txt"));
        }
        if args.iter().any(|arg| arg == "--collect-only") {
            return plain(read_or_empty(&self.dir, "pytest-collect.txt"));
        }
        if args.iter().any(|arg| arg == "list") && args.iter().any(|arg| arg == "--json") {
            let text = read_or_empty(&self.dir, "vitest-list.json");
            return plain(if text.is_empty() {
                "[]".to_owned()
            } else {
                text
            });
        }
        if command.program == "dotnet" {
            if let Some(results) = option(args, "--results-directory") {
                let results = PathBuf::from(results);
                place(&self.dir, "dotnet.trx", &results.join("run.trx"));
                if args.iter().any(|arg| arg == "--collect") {
                    place(
                        &self.dir,
                        "dotnet.cobertura.xml",
                        &results.join("guid").join("coverage.cobertura.xml"),
                    );
                }
            }
            return failed("stub dotnet test");
        }
        if args.iter().any(|arg| arg.contains("pytest")) {
            if let Some(report) = option(args, "--junitxml") {
                place(&self.dir, "pytest.xml", Path::new(&report));
            }
            return failed("stub pytest");
        }
        if let Some(report) = option(args, "--outputFile") {
            place(&self.dir, "vitest-results.json", Path::new(&report));
        }
        if let Some(coverage) = option(args, "--coverageDirectory")
            .or_else(|| option(args, "--coverage.reportsDirectory"))
        {
            place(
                &self.dir,
                "lcov.info",
                &PathBuf::from(coverage).join("lcov.info"),
            );
        }
        failed("stub script run")
    }
}

fn failed(stdout: &str) -> ExecResult {
    ExecResult {
        code: Some(1),
        stdout: stdout.to_owned(),
        ..ExecResult::default()
    }
}

impl TestExec for FakeExec {
    fn run(&self, command: &CommandSpec, options: &ExecOptions) -> ExecResult {
        self.log(command);
        if let Ok(text) = fs::read_to_string(self.dir.join("delay-ms.txt")) {
            let delay = Duration::from_millis(text.trim().parse::<u64>().unwrap_or(0));
            let started = Instant::now();
            while started.elapsed() < delay {
                if options.cancel.is_cancelled() {
                    return ExecResult {
                        cancelled: true,
                        ..ExecResult::default()
                    };
                }
                thread::sleep(Duration::from_millis(10));
            }
        }
        if let Ok(text) = fs::read_to_string(self.dir.join("fail.txt")) {
            return ExecResult {
                code: Some(1),
                stderr: text.trim().to_owned(),
                ..ExecResult::default()
            };
        }
        self.answer(command)
    }
}

/// Waits until a predicate holds or the timeout passes; returns whether it held.
pub fn wait_until(timeout: Duration, mut done: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < timeout {
        if done() {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    done()
}
