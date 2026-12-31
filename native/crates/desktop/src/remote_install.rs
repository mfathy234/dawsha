//! Installing Cloudflare Tunnel with Windows Package Manager, or Homebrew on a Mac, after the person agreed to the exact
//! command. A fixed program and fixed arguments, started from the home folder, never through a shell.

use std::io::Read;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

/// The program that is run.
#[cfg(not(target_os = "macos"))]
pub const PROGRAM: &str = "winget";
#[cfg(target_os = "macos")]
pub const PROGRAM: &str = "brew";
/// Its arguments, all fixed.
#[cfg(target_os = "macos")]
pub const ARGS: [&str; 2] = ["install", "cloudflared"];
/// Where Homebrew puts itself on Apple silicon and on Intel. An app opened from Finder may not have them on its PATH.
#[cfg(target_os = "macos")]
const HOMEBREW: [&str; 2] = ["/opt/homebrew/bin/brew", "/usr/local/bin/brew"];
/// Its arguments, all fixed.
#[cfg(not(target_os = "macos"))]
pub const ARGS: [&str; 9] = [
    "install",
    "--id",
    "Cloudflare.cloudflared",
    "--exact",
    "--source",
    "winget",
    "--accept-source-agreements",
    "--accept-package-agreements",
    "--disable-interactivity",
];
const TIME_LIMIT: Duration = Duration::from_secs(600);
const LINE_LIMIT: usize = 200;

/// What the running install reports.
#[derive(Debug)]
pub enum InstallEvent {
    /// The last thing the installer said.
    Progress(String),
    /// It ended.
    Done(Result<(), String>),
}

/// Where the install stands, as the window shows it.
#[derive(Debug, Default)]
pub struct InstallState {
    /// The question is open.
    pub asking: bool,
    /// Reports of the run in progress.
    pub running: Option<Receiver<InstallEvent>>,
    /// The last line of progress.
    pub progress: String,
    /// Why the last run failed.
    pub error: Option<String>,
    /// The last run ended well.
    pub installed: bool,
}

impl InstallState {
    /// Takes what arrived since the last look.
    pub fn drain(&mut self) {
        let Some(receiver) = self.running.as_ref() else {
            return;
        };
        let events = receiver.try_iter().collect::<Vec<_>>();
        for event in events {
            match event {
                InstallEvent::Progress(line) => self.progress = line,
                InstallEvent::Done(result) => {
                    self.installed = result.is_ok();
                    self.error = result.err();
                    self.running = None;
                }
            }
        }
    }
}

/// The command exactly as it runs.
pub fn command_line() -> String {
    format!("{PROGRAM} {}", ARGS.join(" "))
}

/// Runs the install off the window thread.
pub fn start() -> Receiver<InstallEvent> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result = run(&sender);
        let _ = sender.send(InstallEvent::Done(result));
    });
    receiver
}

/// Whether the install can be offered: winget comes with Windows, Homebrew only where the person installed it.
pub fn is_available() -> bool {
    #[cfg(target_os = "macos")]
    return homebrew(&HOMEBREW).is_some();
    #[cfg(not(target_os = "macos"))]
    true
}

#[cfg(target_os = "macos")]
fn homebrew(places: &[&str]) -> Option<PathBuf> {
    places
        .iter()
        .map(PathBuf::from)
        .find(|program| program.is_file())
}

/// The install, ready to run from the home folder.
#[cfg(target_os = "macos")]
fn installer() -> Result<Command, String> {
    let brew = homebrew(&HOMEBREW).ok_or_else(|| {
        "Homebrew was not found, so nothing was run. Install it from brew.sh, or install cloudflared yourself from developers.cloudflare.com.".to_owned()
    })?;
    let mut command = Command::new(brew);
    command
        .env("NONINTERACTIVE", "1")
        .current_dir(folder("HOME")?)
        .stderr(Stdio::piped());
    Ok(command)
}

/// The install, ready to run from the home folder.
#[cfg(not(target_os = "macos"))]
fn installer() -> Result<Command, String> {
    let winget = folder("LOCALAPPDATA")?
        .join("Microsoft")
        .join("WindowsApps")
        .join("winget.exe");
    let mut command = Command::new(winget);
    command
        .current_dir(folder("USERPROFILE")?)
        .stderr(Stdio::null());
    Ok(command)
}

fn folder(name: &str) -> Result<PathBuf, String> {
    std::env::var_os(name)
        .map(PathBuf::from)
        .ok_or_else(|| "Could not find the home folder, so nothing was run.".to_owned())
}

fn run(sender: &Sender<InstallEvent>) -> Result<(), String> {
    let mut command = installer()?;
    command
        .args(ARGS)
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(|_| {
        crate::system_words::on(
            "Windows Package Manager (winget) could not be started. Install cloudflared yourself from developers.cloudflare.com.",
            "Homebrew could not be started. Install cloudflared yourself from developers.cloudflare.com.",
        )
        .to_owned()
    })?;
    let last = child.stdout.take().map(|output| {
        let sender = sender.clone();
        thread::spawn(move || report(output, &sender))
    });
    // Homebrew says there why it failed.
    let problem = child.stderr.take().map(|output| {
        let sender = sender.clone();
        thread::spawn(move || report(output, &sender))
    });
    let status = wait(&mut child)?;
    let said = [problem, last]
        .into_iter()
        .flatten()
        .filter_map(|reader| reader.join().ok())
        .find(|said| !said.is_empty())
        .unwrap_or_default();
    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{} could not install Cloudflare Tunnel. {said}",
            crate::system_words::on("winget", "Homebrew")
        ))
    }
}

fn wait(child: &mut Child) -> Result<ExitStatus, String> {
    let deadline = Instant::now() + TIME_LIMIT;
    loop {
        if let Ok(Some(status)) = child.try_wait() {
            return Ok(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The install took more than ten minutes and was stopped.".to_owned());
        }
        thread::sleep(Duration::from_millis(200));
    }
}

/// Sends each line that has words, and returns the last one. Progress bars are left out.
fn report(mut output: impl Read, sender: &Sender<InstallEvent>) -> String {
    let mut buffer = [0_u8; 1024];
    let mut pending = Vec::new();
    let mut last = String::new();
    while let Ok(count @ 1..) = output.read(&mut buffer) {
        pending.extend_from_slice(buffer.get(..count).unwrap_or_default());
        while let Some(end) = pending
            .iter()
            .position(|byte| matches!(byte, b'\r' | b'\n'))
        {
            let line = pending.drain(..=end).collect::<Vec<_>>();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim();
            if line.chars().any(char::is_alphabetic) {
                last = line.chars().take(LINE_LIMIT).collect();
                let _ = sender.send(InstallEvent::Progress(last.clone()));
            }
        }
    }
    last
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn homebrew_is_taken_from_the_first_place_that_has_it() {
        assert_eq!(command_line(), "brew install cloudflared");
        assert_eq!(homebrew(&["/no/brew", "/bin/sh"]), Some("/bin/sh".into()));
        assert_eq!(homebrew(&["/no/brew"]), None);
    }
}
