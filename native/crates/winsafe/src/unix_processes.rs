//! Reads the running processes with `ps` and ends chosen ones. Every process is known by its pid and its start time, and
//! is looked up again right before it gets a signal, so a pid that was taken again is never hit.

use std::collections::{HashMap, HashSet};
use std::io;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};

use crate::process_tree::{ProcessEntry, TreeProcess};

/// Dawsha's own programs, which a sweep never ends.
const DAWSHA: [&str; 3] = ["dawsha", "dawsha-native", "dawsha-supervisor"];
/// How often the processes are listed again while new ones still turn up.
const ROUNDS: usize = 20;
/// How long ended processes have to be gone.
const GONE_WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);
/// Seconds between 1601, where creation times count from, and 1970.
const EPOCH_GAP: i64 = 11_644_473_600;

/// One `ps` row.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) process: TreeProcess,
    pub(crate) parent: u32,
    /// It has ended and only waits for its parent to read the exit code.
    ended: bool,
    /// The program, as it was started.
    program: String,
}

impl Row {
    fn name(&self) -> &str {
        name_of(&self.program)
    }

    pub(crate) fn entry(&self) -> ProcessEntry {
        ProcessEntry {
            pid: self.process.pid,
            parent_pid: self.parent,
            created: Some(self.process.created),
            image: self.name().to_string(),
        }
    }
}

fn name_of(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program)
}

/// What a system tool prints, whatever its exit code: `lsof` fails when one of several pids is gone.
pub(crate) fn output(tool: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(tool)
        .args(args)
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// The first word of `line`, and what follows it.
fn word(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_start();
    let end = line.find(' ').unwrap_or(line.len());
    (end > 0).then(|| line.split_at(end))
}

/// A `Mon Jan  2 15:04:05 2006` date in UTC, in 100-nanosecond ticks since 1601 like every creation time here.
fn ticks(month: &str, day: &str, clock: &str, year: &str) -> Option<u64> {
    const MONTHS: &str = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let month = i64::try_from(MONTHS.find(month)? / 3).ok()? + 1;
    let day: i64 = day.parse().ok()?;
    let year: i64 = year.parse().ok()?;
    let mut seconds = 0;
    for part in clock.split(':') {
        seconds = seconds * 60 + part.parse::<i64>().ok()?;
    }
    // Days since 1970, with years that begin in March so a leap day is the last one.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days =
        year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + day - 719_469;
    u64::try_from((days * 86_400 + seconds + EPOCH_GAP) * 10_000_000).ok()
}

fn parse_row(line: &str) -> Option<Row> {
    let (pid, rest) = word(line)?;
    let (parent, rest) = word(rest)?;
    let (state, rest) = word(rest)?;
    let (_, rest) = word(rest)?;
    let (month, rest) = word(rest)?;
    let (day, rest) = word(rest)?;
    let (clock, rest) = word(rest)?;
    let (year, program) = word(rest)?;
    Some(Row {
        process: TreeProcess {
            pid: pid.parse().ok()?,
            created: ticks(month, day, clock, year)?,
        },
        parent: parent.parse().ok()?,
        ended: state.starts_with('Z'),
        program: program.trim().to_string(),
    })
}

/// The processes that run now. Empty when `ps` cannot be asked.
pub(crate) fn rows() -> Vec<Row> {
    let listed = output(
        "/bin/ps",
        &["-axww", "-o", "pid=,ppid=,stat=,lstart=,comm="],
    );
    let rows = listed.unwrap_or_default();
    rows.lines()
        .filter_map(parse_row)
        .filter(|row| !row.ended)
        .collect()
}

/// `roots` and everything under them, a parent always before its children.
pub(crate) fn below<'a>(rows: &'a [Row], roots: &[TreeProcess]) -> Vec<&'a Row> {
    let mut found: Vec<&Row> = rows
        .iter()
        .filter(|row| roots.contains(&row.process))
        .collect();
    let mut next = 0;
    while let Some(parent) = found.get(next).copied() {
        next += 1;
        for child in rows.iter().filter(|row| row.parent == parent.process.pid) {
            if !found.iter().any(|row| row.process.pid == child.process.pid) {
                found.push(child);
            }
        }
    }
    found
}

fn signal(signal: &str, processes: &[TreeProcess]) {
    if processes.is_empty() {
        return;
    }
    // One of them may have ended by itself, so the exit code says nothing.
    let _ = Command::new("/bin/kill")
        .arg(signal)
        .args(processes.iter().map(|process| process.pid.to_string()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// What `end` may hit.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    All,
    /// All but apps, Dawsha's own programs and everything under them.
    SpareApps,
}

/// Ends what `pick` finds, and says whether all of it is gone. Each process is held still first, so none can start
/// another one between the last look and its end.
fn end(pick: impl Fn(&[Row]) -> Vec<TreeProcess>, reach: Reach) -> bool {
    let me = std::process::id();
    let mut held: Vec<TreeProcess> = Vec::new();
    let mut known: HashSet<TreeProcess> = HashSet::new();
    let mut spared: HashSet<TreeProcess> = HashSet::new();
    for _ in 0..ROUNDS {
        let rows = rows();
        let mut found = pick(&rows);
        found.retain(|process| process.pid > 1 && process.pid != me);
        if reach == Reach::SpareApps {
            found.retain(|process| {
                lineage(&rows, process)
                    .iter()
                    .all(|row| !spared.contains(&row.process) && !is_spared(&row.program))
            });
            let unknown: Vec<&Row> = found
                .iter()
                .flat_map(|process| lineage(&rows, process))
                .filter(|row| known.insert(row.process))
                .collect();
            if !unknown.is_empty() {
                // This takes a while, so the processes are listed again before any of them gets a signal.
                spared.extend(apps_among(&unknown));
                continue;
            }
        }
        found.retain(|process| !held.contains(process));
        if found.is_empty() {
            break;
        }
        signal("-STOP", &found);
        held.extend(found);
    }
    if held.is_empty() {
        return true;
    }
    let running = || -> Vec<TreeProcess> {
        rows()
            .iter()
            .map(|row| row.process)
            .filter(|process| held.contains(process))
            .collect()
    };
    signal("-KILL", &running());
    let started = Instant::now();
    while !running().is_empty() {
        if started.elapsed() >= GONE_WAIT {
            return false;
        }
        std::thread::sleep(POLL);
    }
    true
}

/// Ends a process and everything it started.
pub fn end_tree(pid: u32) -> io::Result<()> {
    let refused = || io::Error::other("The process could not be stopped.");
    if pid <= 1 || pid == std::process::id() {
        return Err(refused());
    }
    let rows = rows();
    if rows.is_empty() {
        // Without a list only the process itself is known.
        signal("-KILL", &[TreeProcess { pid, created: 0 }]);
        return Ok(());
    }
    let Some(root) = rows.iter().find(|row| row.process.pid == pid) else {
        return Ok(());
    };
    end_tree_of(&root.process).then_some(()).ok_or_else(refused)
}

/// Ends `process` and everything it started, only while its pid still names the process created at that time. Says
/// whether all of it is gone.
pub fn end_tree_of(process: &TreeProcess) -> bool {
    let roots = [*process];
    let tree = |rows: &[Row]| below(rows, &roots).iter().map(|row| row.process).collect();
    end(tree, Reach::All)
}

/// Whether a sweep leaves this program alone: an app with windows of its own, or Dawsha. Python runs its scripts from
/// inside a small app bundle, which is no such app.
fn is_spared(program: &str) -> bool {
    let lower = program.to_ascii_lowercase();
    let python = lower.ends_with("/resources/python.app/contents/macos/python")
        && lower
            .split_once("/python.framework/versions/")
            .is_some_and(|(before, _)| !before.contains(".app/"));
    DAWSHA.contains(&name_of(program)) || (lower.contains(".app/") && !python)
}

/// The real path of each process's program. `ps` only knows how it was typed, which can be from inside the bundle.
fn programs(pids: &[u32]) -> HashMap<u32, String> {
    let list: Vec<String> = pids.iter().map(u32::to_string).collect();
    let args = ["-nPw", "-a", "-d", "txt", "-Fn", "-p", &list.join(",")];
    let mut found = HashMap::new();
    let mut pid = 0;
    for line in output("/usr/sbin/lsof", &args).unwrap_or_default().lines() {
        if let Some(next) = line.strip_prefix('p') {
            pid = next.parse().unwrap_or(0);
        } else if let Some(path) = line.strip_prefix('n') {
            // The program comes first, then the libraries it loaded.
            found.entry(pid).or_insert_with(|| path.to_string());
        }
    }
    found
}

/// Those of `rows` that are to be left alone by the real path of their program.
fn apps_among(rows: &[&Row]) -> Vec<TreeProcess> {
    let pids: Vec<u32> = rows.iter().map(|row| row.process.pid).collect();
    let real = programs(&pids);
    rows.iter()
        .filter(|row| {
            let program = real.get(&row.process.pid).unwrap_or(&row.program);
            !program.starts_with('/') || is_spared(program)
        })
        .map(|row| row.process)
        .collect()
}

/// A process and the ones above it, up to this one.
fn lineage<'a>(rows: &'a [Row], process: &TreeProcess) -> Vec<&'a Row> {
    let me = std::process::id();
    let mut chain: Vec<&Row> = Vec::new();
    let mut next = process.pid;
    while next > 1 && next != me && !chain.iter().any(|row| row.process.pid == next) {
        let Some(row) = rows.iter().find(|row| row.process.pid == next) else {
            break;
        };
        chain.push(row);
        next = row.parent;
    }
    chain
}

/// The session a process is in: the pid of the program its terminal was opened for.
#[allow(unsafe_code)]
fn session_of(pid: u32) -> Option<u32> {
    extern "C" {
        fn getsid(pid: i32) -> i32;
    }
    let pid = i32::try_from(pid).ok()?;
    // SAFETY: getsid takes a plain number, touches no memory of ours and returns -1 when there is no such process.
    u32::try_from(unsafe { getsid(pid) }).ok()
}

/// See [`crate::leftovers::end_session`].
pub(crate) fn end_session(leader: u32, ended: SystemTime) -> bool {
    let ended = ended
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .and_then(|seconds| u64::try_from((seconds + EPOCH_GAP) * 10_000_000).ok());
    let (Some(ended), true) = (ended, leader > 1) else {
        return true;
    };
    let members = |rows: &[Row]| {
        // The leader has ended, so a process with its pid is another one, and so is that one's session.
        if rows.iter().any(|row| row.process.pid == leader) {
            return Vec::new();
        }
        let found: Vec<TreeProcess> = rows
            .iter()
            .map(|row| row.process)
            .filter(|process| session_of(process.pid) == Some(leader))
            .collect();
        // A process is born into its session, and a session's number is not given out again while anyone is in it. So one
        // member from the leader's time proves that this is the leader's session; without one it may be a later one.
        if found.iter().any(|process| process.created <= ended) {
            found
        } else {
            Vec::new()
        }
    };
    end(members, Reach::SpareApps)
}

/// The mark of the process `pid`, for the environment of what it starts.
fn mark_of(process: &TreeProcess) -> String {
    format!("{}-{}", process.pid, process.created)
}

/// See [`crate::leftovers::own_mark`].
pub(crate) fn own_mark() -> Option<String> {
    let me = std::process::id();
    let rows = rows();
    let own = rows.iter().find(|row| row.process.pid == me)?;
    Some(mark_of(&own.process))
}

/// The value of `name` in the environment part of a `ps -E` line. `command` is the same process's line without the
/// environment, so an argument that looks like the variable is not taken for it.
fn variable<'a>(line: &'a str, command: &str, name: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(command)?;
    rest.strip_prefix(' ')?
        .split(' ')
        .find_map(|word| word.strip_prefix(name)?.strip_prefix('='))
}

/// This user's processes that carry a mark, with the mark.
fn marked() -> HashMap<u32, String> {
    let list = |flags| output("/bin/ps", &[flags, "-o", "pid=,command="]).unwrap_or_default();
    let (plain, full) = (list("-xww"), list("-xEww"));
    let commands: HashMap<&str, &str> = plain.lines().filter_map(word).collect();
    full.lines()
        .filter_map(word)
        .filter_map(|(pid, line)| {
            let mark = variable(line, commands.get(pid)?, crate::leftovers::MARK)?;
            Some((pid.parse().ok()?, mark.to_string()))
        })
        .collect()
}

/// Ends the processes whose mark `wanted` accepts, given the marks of all running processes, and everything under them.
fn end_marked(wanted: impl Fn(&str, &HashSet<String>) -> bool) -> bool {
    let before = rows();
    let marks = marked();
    let running: HashSet<String> = before.iter().map(|row| mark_of(&row.process)).collect();
    let roots: Vec<TreeProcess> = before
        .iter()
        .map(|row| row.process)
        .filter(|process| {
            marks
                .get(&process.pid)
                .is_some_and(|mark| wanted(mark, &running))
        })
        .collect();
    if roots.is_empty() {
        return true;
    }
    let trees = |rows: &[Row]| below(rows, &roots).iter().map(|row| row.process).collect();
    end(trees, Reach::SpareApps)
}

/// See [`crate::leftovers::end_own`].
pub(crate) fn end_own() -> bool {
    own_mark().is_none_or(|own| end_marked(|mark, _| mark == own))
}

/// See [`crate::leftovers::end_left_over`].
pub(crate) fn end_left_over() -> bool {
    end_marked(|mark, running| {
        let whole = mark.split_once('-').is_some_and(|(pid, created)| {
            pid.parse::<u32>().is_ok() && created.parse::<u64>().is_ok()
        });
        whole && !running.contains(mark)
    })
}

/// The processor time each process has used, in 100-nanosecond ticks.
pub(crate) fn cpu_ticks() -> HashMap<u32, u64> {
    let listed = output("/bin/ps", &["-axo", "pid=,time="]).unwrap_or_default();
    listed
        .lines()
        .filter_map(word)
        .filter_map(|(pid, time)| Some((pid.parse().ok()?, time_ticks(time.trim())?)))
        .collect()
}

/// `[hh:]mm:ss.cc` in ticks.
fn time_ticks(time: &str) -> Option<u64> {
    let mut seconds = 0.0;
    for part in time.split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Some((seconds * 10_000_000.0).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_keeps_a_program_path_with_spaces() {
        let row = parse_row(
            "  501     1 S+   Thu Dec 31 15:17:36 2026     /Applications/My App.app/Contents/MacOS/My App",
        )
        .unwrap();
        assert_eq!((row.process.pid, row.parent), (501, 1));
        assert_eq!(row.name(), "My App");
        let unix = row.process.created / 10_000_000 - 11_644_473_600;
        assert_eq!(unix, 1_798_730_256);
        assert_eq!(
            ticks("Jan", "1", "00:00:00", "1970"),
            Some(116_444_736_000_000_000)
        );
        assert_eq!(
            ticks("Mar", "1", "00:00:00", "2028").unwrap()
                - ticks("Feb", "28", "00:00:00", "2028").unwrap(),
            2 * 86_400 * 10_000_000
        );
        assert!(parse_row("  1 0 Z+ garbage").is_none());
        assert_eq!(time_ticks("61:01.50"), Some(36_615_000_000));
    }

    #[test]
    fn only_apps_and_dawsha_are_spared() {
        for spared in [
            "/Applications/Visual Studio Code.app/Contents/MacOS/Electron",
            "/Users/me/x/node_modules/electron/dist/Electron.APP/Contents/MacOS/Electron",
            "/Applications/Foo.app/Contents/Frameworks/Python.framework/Versions/3.12/Resources/Python.app/Contents/MacOS/Python",
            "/opt/dawsha/dawsha",
            "/opt/dawsha/dawsha-supervisor",
            "dawsha-native",
        ] {
            assert!(is_spared(spared), "{spared}");
        }
        for ended in [
            "/opt/homebrew/Cellar/python@3.14/3.14.0/Frameworks/Python.framework/Versions/3.14/Resources/Python.app/Contents/MacOS/Python",
            "/Library/Frameworks/Python.framework/Versions/3.12/Resources/Python.app/Contents/MacOS/Python",
            "/opt/homebrew/bin/node",
            "/Users/me/my.app-server/run",
            "/Users/me/dawsha/server",
        ] {
            assert!(!is_spared(ended), "{ended}");
        }
    }

    #[test]
    fn a_mark_is_read_from_the_environment_only() {
        let of = |line, command| variable(line, command, "MARK");
        assert_eq!(
            of("node a.js HOME=/me MARK=1-2 X=y", "node a.js"),
            Some("1-2")
        );
        assert_eq!(of("node MARK=1-2 HOME=/me", "node MARK=1-2"), None);
        assert_eq!(of("node MARK=1-2", "node MARK=1-2"), None);
        assert_eq!(of("node OLD_MARK=1-2 MARKS=1-2", "node"), None);
        assert_eq!(of("other MARK=1-2", "node"), None);
    }
}
