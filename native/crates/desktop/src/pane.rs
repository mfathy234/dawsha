//! One terminal pane as the window sees it: the screen, what runs in it and the user's view of it.

use crate::selection::Selection;
use dawsha_core::snapshot::Snapshot;
use dawsha_supervisor::pane_env::Launch;

/// What runs in a pane, decided by the launched program's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Shell,
    Claude,
    Codex,
    Antigravity,
}

impl Kind {
    /// The agent name the status rules use, or None for a shell.
    pub fn agent(self) -> Option<&'static str> {
        match self {
            Kind::Shell => None,
            Kind::Claude => Some("claude"),
            Kind::Codex => Some("codex"),
            Kind::Antigravity => Some("agy"),
        }
    }

    /// The name shown for this kind.
    pub fn label(self) -> &'static str {
        match self {
            Kind::Shell => "Shell",
            Kind::Claude => "Claude Code",
            Kind::Codex => "Codex",
            Kind::Antigravity => "Antigravity",
        }
    }

    /// On Windows, Claude Code lays out right-to-left text itself and prints it in visual order. Elsewhere it leaves
    /// that to the terminal.
    pub fn prints_visual_order(self) -> bool {
        cfg!(windows) && self == Kind::Claude
    }
}

/// The kind of program a session runs. Only the launched program counts (after `cmd.exe` and its switches), not folder
/// names in its path. A `cmd.exe /d /k` tab stays open after its command, so it is a shell whatever it ran.
pub fn kind_of(command: &str) -> Kind {
    let command = command.trim().to_ascii_lowercase();
    let mut program = program_of(&command);
    if stem(program) == "cmd" {
        let mut words = command[program.len()..].trim_start();
        let mut switches = Vec::new();
        while words.starts_with('/') || words.starts_with("call ") {
            let (word, rest) = words.split_once(' ').unwrap_or((words, ""));
            switches.push(word);
            words = rest.trim_start();
        }
        if switches.contains(&"/d") && switches.contains(&"/k") {
            return Kind::Shell;
        }
        program = program_of(words);
    }
    match stem(program) {
        "claude" => Kind::Claude,
        "codex" => Kind::Codex,
        "agy" | "antigravity" => Kind::Antigravity,
        _ => Kind::Shell,
    }
}

/// The program a command begins with. A full path may hold spaces, so it ends at its extension.
fn program_of(command: &str) -> &str {
    let word = command.split(' ').next().unwrap_or(command);
    if !command.get(1..).is_some_and(|rest| rest.starts_with(':')) {
        return word;
    }
    [".exe", ".cmd", ".bat"]
        .iter()
        .flat_map(|extension| command.match_indices(extension))
        .map(|(at, extension)| at + extension.len())
        .filter(|end| command[*end..].is_empty() || command[*end..].starts_with(' '))
        .min()
        .map_or(word, |end| &command[..end])
}

fn stem(program: &str) -> &str {
    let name = program.rsplit(['\\', '/']).next().unwrap_or(program);
    name.split('.').next().unwrap_or_default()
}

/// A pane: the last screen received, plus the window's own state for it.
pub struct Pane {
    pub snapshot: Snapshot,
    pub kind: Kind,
    /// Set when the program ended: the pane stays, showing its last screen, until dismissed.
    pub exit: Option<Option<i32>>,
    /// Lines scrolled back into the history; 0 is the live screen.
    pub offset: u32,
    /// The end of the terminal while the view is scrolled back.
    pub live: Option<Vec<String>>,
    pub selection: Option<Selection>,
    /// The name shown in the session list and the pane header, such as "Claude Code 2".
    pub name: String,
    /// What the agent is doing, read from its screen about once a second; None for shells.
    pub activity: Option<dawsha_status::rules::RuleState>,
    /// How many looks in a row missed a working agent's status line.
    pub activity_doubts: u8,
    /// The process and folder the supervisor started the pane's program with; None until it reports them.
    pub launch: Option<Launch>,
    /// The folder that was current when the window first saw this session, for one that reports none.
    pub folder: Option<String>,
    /// The agent session the pane runs, once matched; None when nothing matches.
    pub agent_session: Option<String>,
    /// The name read from that session's log.
    pub topic: Option<crate::session_title::Topic>,
    /// The repository state recorded when this session started.
    pub baseline: Option<dawsha_git::SessionBaseline>,
    /// Where the pane stands in the numbering of names; a restarted pane keeps the old one's.
    pub rank: dawsha_core::ids::SessionId,
    /// The given name, tag, pin, note and snooze.
    pub mine: crate::care::Mine,
    /// The hyperlinks the program printed on the screen now.
    pub links: Vec<dawsha_core::snapshot::LinkRun>,
    /// The pane this session is a tab of, when it shares one.
    pub group: Option<dawsha_core::ids::SessionId>,
    /// Whether another tab of its pane is in front.
    pub behind: bool,
    /// One of several agents of a chat, which shows as one entry.
    pub member: bool,
    /// An agent of a chat that another one answers for now: it is in no list.
    pub aside: bool,
    /// A Codex session on a model served by this PC.
    pub local: bool,
    /// The chat's name, kept while other agents answer.
    pub chat_title: Option<String>,
    /// The cells that inline images cover, as link runs of their own scheme.
    pub images: Vec<dawsha_core::snapshot::LinkRun>,
    /// The saved folder that cannot be opened; set on a restored pane that has no program.
    pub missing: Option<String>,
    /// The project of the pane's folder as it was when the pane was launched; agents' facts go by this alone.
    pub place: Option<dawsha_knowledge::place::Place>,
    /// When the program last printed something.
    pub output_at: std::time::Instant,
    /// Its chat was handed to another agent at a usage limit: nothing started for it again has full access.
    pub handed: bool,
    /// Started without full access for that reason.
    pub capped: bool,
    /// The saved Claude account it runs on by itself, as the supervisor says; None for the main one.
    pub account: Option<String>,
    /// The other account's conversation it goes on in a copy of, which is not this pane's own.
    pub copied_from: Option<String>,
}

impl Pane {
    /// A new pane for a snapshot; `kind` comes from the session's command.
    pub fn new(snapshot: Snapshot, kind: Kind) -> Self {
        let rank = snapshot.session;
        Self {
            output_at: std::time::Instant::now(),
            handed: false,
            capped: false,
            account: None,
            copied_from: None,
            rank,
            snapshot,
            kind,
            exit: None,
            offset: 0,
            live: None,
            selection: None,
            name: kind.label().to_string(),
            activity: None,
            activity_doubts: 0,
            launch: None,
            folder: None,
            agent_session: None,
            topic: None,
            baseline: None,
            mine: Default::default(),
            links: Vec::new(),
            group: None,
            behind: false,
            member: false,
            aside: false,
            local: false,
            chat_title: None,
            images: Vec::new(),
            missing: None,
            place: None,
        }
    }

    /// The text to draw for one row. The text shaper applies the bidi algorithm, so a visual-order
    /// row (Claude Code) is first put back into reading order; the shaper then draws it the way
    /// Claude did. Rows from other programs are already in reading order.
    pub fn display_line(&self, line: &str) -> String {
        display_line(line, self.kind.prints_visual_order())
    }

    /// The rows at the end of the terminal, also while the view is scrolled back to older ones. What the program
    /// does or asks now is read from these.
    pub fn live_lines(&self) -> &[String] {
        match &self.live {
            Some(live) if self.offset > 0 => live,
            _ => &self.snapshot.lines,
        }
    }

    /// [`Pane::live_lines`] as the user reads them: always reading order.
    pub fn reading_lines(&self) -> Vec<String> {
        self.live_lines()
            .iter()
            .map(|l| self.display_line(l))
            .collect()
    }

    /// The selected cells' text as the user reads it.
    pub fn selected_text(&self, selection: Selection) -> String {
        let cells = selection.text(&self.snapshot.lines);
        cells
            .split('\n')
            .map(|line| self.display_line(line))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whether the program has ended.
    pub fn ended(&self) -> bool {
        self.exit.is_some()
    }
}

/// See [`Pane::display_line`].
pub fn display_line(line: &str, visual_order: bool) -> String {
    if visual_order {
        dawsha_terminal::bidi::logical_from_visual(line)
    } else {
        line.to_string()
    }
}

/// Names each pane: the name it was given, else what its session is about, else "Shell", "Shell 2", "Claude Code"...
/// Numbers go in session order, so names stay the same after a window reconnects.
pub fn name_panes(panes: &mut [Pane]) {
    let mut order: Vec<usize> = (0..panes.len()).collect();
    order.sort_by_key(|&i| panes[i].rank);
    let mut counts = std::collections::HashMap::new();
    let folder = |pane: &Pane| {
        let launch = pane.launch.as_ref();
        launch.map_or_else(String::new, |launch| launch.cwd.to_lowercase())
    };
    let mut taken: std::collections::HashSet<(String, String)> = panes
        .iter()
        .filter_map(|pane| Some((folder(pane), pane.mine.name.clone()?)))
        .collect();
    for i in order {
        let n = counts.entry(panes[i].kind.label()).or_insert(0u32);
        *n += 1;
        let place = folder(&panes[i]);
        let topic = panes[i]
            .topic
            .as_ref()
            .filter(|topic| Some(&topic.of) == panes[i].agent_session.as_ref())
            .map(|topic| {
                if topic.manual {
                    return topic.title.clone();
                }
                crate::session_title::unique(&topic.title, |title| {
                    taken.contains(&(place.clone(), title.to_string()))
                })
            });
        if let Some(title) = &topic {
            taken.insert((place, title.clone()));
        }
        let given = panes[i]
            .mine
            .name
            .clone()
            .or_else(|| panes[i].chat_title.clone());
        panes[i].name = match given.or(topic) {
            Some(given) => given,
            None if *n == 1 => panes[i].kind.label().to_string(),
            None => format!("{} {}", panes[i].kind.label(), n),
        };
    }
}

/// Rows from the bottom of the screen the status rules look at (the same as Dawsha 1).
pub const STATUS_TAIL_ROWS: usize = 24;

/// The last rows with text. The empty rows under them don't count: a fresh agent draws at the top of a tall pane, and
/// a question missed there would be answered by the next Enter.
pub fn status_tail(lines: &[String]) -> String {
    crate::chat_compose::screen_tail(lines, STATUS_TAIL_ROWS)
}

/// Reads what an agent pane is doing from the bottom of its screen. Shells and ended sessions
/// have no activity.
pub fn read_activity(
    pane: &Pane,
    overrides: &[dawsha_status::rules::AgentRule],
) -> Option<dawsha_status::rules::RuleState> {
    let agent = pane.kind.agent()?;
    if pane.exit.is_some() {
        return None;
    }
    let text = if agent == "codex" {
        // The bar of a second column gives every empty row text, so it goes before the last rows are counted.
        let own = dawsha_status::rules::main_column(pane.live_lines().to_vec());
        status_tail(&own)
    } else {
        status_tail(pane.live_lines())
    };
    let screen = dawsha_status::rules::Screen {
        text: &text,
        title: None,
    };
    dawsha_status::rules::activity_state(
        agent,
        screen,
        &dawsha_status::rules::DetectionOptions {
            overrides: overrides.to_vec(),
            ..dawsha_status::rules::DetectionOptions::default()
        },
    )
}

/// How many sessions are waiting for the user.
pub fn waiting_count(panes: &[Pane]) -> usize {
    panes
        .iter()
        .filter(|p| !p.aside && p.activity == Some(dawsha_status::rules::RuleState::Blocked))
        .count()
}
