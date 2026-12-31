//! Claude Code's login on macOS: an item in the login keychain, or the credential file when the keychain cannot be used.

use crate::login::{CredentialStore, FileCredentialStore, LoginPaths};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const SECURITY: &str = "/usr/bin/security";
const SERVICE: &str = "Claude Code-credentials";
/// `security -i` reads lines of up to 4096 bytes; a longer one is refused.
const LINE_MAX: usize = 4000;
/// What `security` answers when there is no such item.
const NOT_FOUND: i32 = 44;
const UNREADABLE: &str = "Claude's login in the keychain could not be read, so it was left alone.";
const REFUSED: &str = "The keychain refused the login.";

/// The keychain item of one Claude folder, with that folder's credential file behind it.
pub struct KeychainCredentialStore {
    service: String,
    account: String,
    file: FileCredentialStore,
    /// Another keychain than the person's own, for tests.
    keychain: Option<PathBuf>,
}

impl KeychainCredentialStore {
    /// The store of the login Claude Code uses now; None when `paths` are not the ones Claude itself would use.
    pub(crate) fn live(paths: &LoginPaths) -> Option<Self> {
        let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        if var("DAWSHA_CLAUDE_HOME").is_some() {
            return None;
        }
        let service = live_service(paths, var("HOME"), var("CLAUDE_CONFIG_DIR"))?;
        Some(Self::new(service, &paths.credentials))
    }

    /// The store of a Claude config folder that sessions are given through `CLAUDE_CONFIG_DIR`.
    pub(crate) fn of_folder(folder: &Path) -> Self {
        Self::new(folder_service(folder), &folder.join(".credentials.json"))
    }

    fn new(service: String, file: &Path) -> Self {
        Self {
            service,
            account: std::env::var("USER")
                .or_else(|_| std::env::var("LOGNAME"))
                .unwrap_or_default(),
            file: FileCredentialStore::new(file),
            keychain: None,
        }
    }

    fn run(&self, verb: &str, more: &[&str]) -> Result<Output, String> {
        Command::new(SECURITY)
            .args([verb, "-s", &self.service, "-a", &self.account])
            .args(more)
            .args(&self.keychain)
            .stdin(Stdio::null())
            .output()
            .map_err(|_| "The keychain could not be opened.".to_string())
    }

    fn read_item(&self) -> Option<String> {
        let output = self.run("find-generic-password", &["-w"]).ok()?;
        let text = String::from_utf8(output.stdout).ok()?;
        let text = text.strip_suffix('\n').unwrap_or(&text);
        (output.status.success() && !text.trim().is_empty()).then(|| plain(text))
    }

    /// Refuses to replace or delete a login that is there but cannot be read, so it is never lost.
    fn check_readable(&self) -> Result<(), String> {
        let found = self.run("find-generic-password", &[])?;
        if found.status.success() && self.read_item().is_none() {
            return Err(UNREADABLE.to_string());
        }
        Ok(())
    }

    fn write_item(&self, text: &str) -> Result<(), String> {
        let hex: String = text.bytes().map(|byte| format!("{byte:02x}")).collect();
        let quoted =
            |value: &str| format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""));
        let keychain = match &self.keychain {
            Some(path) => format!(" {}", quoted(&path.to_string_lossy())),
            None => String::new(),
        };
        let line = format!(
            "add-generic-password -U -s {} -a {} -X {hex}{keychain}\n",
            quoted(&self.service),
            quoted(&self.account)
        );
        // `security` takes a longer secret only as an argument, which `ps` shows to everyone on this Mac while it runs.
        // Claude Code falls back to the same. An item made in-process would make its own `security` calls ask the person.
        let output = if line.len() > LINE_MAX {
            self.run("add-generic-password", &["-U", "-X", &hex])?
        } else {
            send_line(&line)?
        };
        output
            .status
            .success()
            .then_some(())
            .ok_or_else(|| REFUSED.to_string())
    }
}

impl CredentialStore for KeychainCredentialStore {
    fn read(&self) -> Option<String> {
        self.read_item().or_else(|| self.file.read())
    }

    fn write(&self, text: &str) -> Result<(), String> {
        self.check_readable()?;
        self.write_item(text)?;
        if self.file.read().is_some() {
            self.file.write(text)?;
        }
        Ok(())
    }

    fn clear(&self) -> Result<(), String> {
        self.check_readable()?;
        let output = self.run("delete-generic-password", &[])?;
        if !output.status.success() && output.status.code() != Some(NOT_FOUND) {
            return Err("Claude's login could not be removed from the keychain.".to_string());
        }
        self.file.clear()
    }
}

fn send_line(line: &str) -> Result<Output, String> {
    let failed = |_| REFUSED.to_string();
    let mut child = Command::new(SECURITY)
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(failed)?;
    let sent = child
        .stdin
        .take()
        .map_or(Ok(()), |mut input| input.write_all(line.as_bytes()));
    let output = child.wait_with_output().map_err(failed)?;
    sent.map_err(failed)?;
    Ok(output)
}

/// `security` prints a secret with other than plain ASCII characters in hex; a login is JSON, which never looks like that.
fn plain(text: &str) -> String {
    let decoded = (text.len() % 2 == 0 && text.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then(|| {
            (0..text.len())
                .step_by(2)
                .map(|at| u8::from_str_radix(&text[at..at + 2], 16).ok())
                .collect::<Option<Vec<u8>>>()
        })
        .flatten()
        .and_then(|bytes| String::from_utf8(bytes).ok());
    decoded.unwrap_or_else(|| text.to_string())
}

/// Claude Code adds the start of the folder's hash when `CLAUDE_CONFIG_DIR` names one.
fn folder_service(folder: &Path) -> String {
    let hash = Sha256::digest(folder.to_string_lossy().as_bytes());
    let start: String = hash[..4].iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{SERVICE}-{start}")
}

fn live_service(
    paths: &LoginPaths,
    home: Option<OsString>,
    config_dir: Option<OsString>,
) -> Option<String> {
    let folder = paths.credentials.parent()?;
    match config_dir {
        Some(dir) => (folder == Path::new(&dir)).then(|| folder_service(folder)),
        None => (folder == Path::new(&home?).join(".claude")).then(|| SERVICE.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store in a keychain of its own, which is deleted at the end.
    struct Own(KeychainCredentialStore, PathBuf);

    impl Own {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("dawsha-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&root).expect("folder");
            let keychain = root.join("own.keychain-db");
            for verb in ["create-keychain", "unlock-keychain"] {
                let done = Command::new(SECURITY)
                    .args([verb, "-p", "test"])
                    .arg(&keychain)
                    .status();
                assert!(done.is_ok_and(|status| status.success()), "{verb}");
            }
            let mut store = KeychainCredentialStore::of_folder(&root);
            store.account = "a \"quoted\" name".into();
            store.keychain = Some(keychain);
            Self(store, root)
        }
    }

    impl Drop for Own {
        fn drop(&mut self) {
            let _ = Command::new(SECURITY)
                .arg("delete-keychain")
                .args(&self.0.keychain)
                .status();
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }

    #[test]
    fn logins_of_any_length_come_back_as_they_were_and_can_be_removed() {
        let own = Own::new("keychain-round");
        assert_eq!(own.0.read(), None);
        own.0.clear().expect("nothing to remove");
        for text in [
            "{\"a\":1}".to_string(),
            format!("{{\"long\":\"{}\"}}", "x".repeat(9000)),
            "{\"name\":\"محمود\"}\n".to_string(),
        ] {
            own.0.write(&text).expect("written");
            assert_eq!(own.0.read(), Some(text));
        }
        assert!(!own.1.join(".credentials.json").exists());
        own.0.clear().expect("removed");
        assert_eq!(own.0.read(), None);
    }

    #[test]
    fn a_login_kept_in_the_file_is_read_and_kept_in_step() {
        let own = Own::new("keychain-file");
        own.0.file.write("{\"old\":1}").expect("file");
        assert_eq!(own.0.read().as_deref(), Some("{\"old\":1}"));
        own.0.write("{\"new\":1}").expect("written");
        assert_eq!(own.0.file.read().as_deref(), Some("{\"new\":1}"));
        own.0.clear().expect("removed");
        assert_eq!(own.0.read(), None);
    }

    #[test]
    fn a_login_that_cannot_be_read_is_never_replaced_or_removed() {
        let own = Own::new("keychain-blank");
        own.0.write_item(" ").expect("an item without a login");
        assert_eq!(own.0.write("{}"), Err(UNREADABLE.to_string()));
        assert_eq!(own.0.clear(), Err(UNREADABLE.to_string()));
    }

    #[test]
    fn the_item_is_named_as_claude_code_names_it() {
        assert_eq!(
            folder_service(Path::new("/tmp/claude-home")),
            "Claude Code-credentials-ee668b60"
        );
        let paths = |folder: &str| LoginPaths {
            config_json: "/x/.claude.json".into(),
            credentials: Path::new(folder).join(".credentials.json"),
        };
        let home = || Some(OsString::from("/Users/me"));
        let service = |folder: &str, dir: Option<&str>| {
            live_service(&paths(folder), home(), dir.map(OsString::from))
        };
        assert_eq!(service("/Users/me/.claude", None).as_deref(), Some(SERVICE));
        assert_eq!(service("/tmp/other", None), None);
        assert_eq!(
            service("/tmp/other", Some("/tmp/other")),
            Some(folder_service(Path::new("/tmp/other")))
        );
        assert_eq!(service("/Users/me/.claude", Some("/tmp/other")), None);
    }
}
