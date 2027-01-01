//! Built-in rule tables for Claude Code, Codex and Antigravity, and the legacy permission rule every agent gets.

use super::model::{AgentRule, Matcher, Region, RuleState};
use std::sync::OnceLock;

/// The live boundary Codex draws above its prompt: the last line that starts with `›`.
pub const CODEX_ANCHOR: &str = r"^›[^\n]*$";

fn contains(text: &str) -> Matcher {
    Matcher {
        contains: Some(text.to_string()),
        ..Matcher::default()
    }
}

fn regex(text: &str) -> Matcher {
    regex_with(text, "im")
}

fn regex_with(text: &str, flags: &str) -> Matcher {
    Matcher {
        regex: Some(text.to_string()),
        flags: Some(flags.to_string()),
        ..Matcher::default()
    }
}

fn any(children: Vec<Matcher>) -> Matcher {
    Matcher {
        any: Some(children),
        ..Matcher::default()
    }
}

fn all(children: Vec<Matcher>) -> Matcher {
    Matcher {
        all: Some(children),
        ..Matcher::default()
    }
}

fn not(inner: Matcher) -> Matcher {
    Matcher {
        not: Some(Box::new(inner)),
        ..Matcher::default()
    }
}

fn rule(
    agent: &str,
    id: &str,
    state: RuleState,
    priority: i64,
    region: Region,
    matchers: Vec<Matcher>,
) -> AgentRule {
    AgentRule {
        agent: agent.to_string(),
        id: id.to_string(),
        state,
        priority,
        region,
        anchor: None,
        matchers,
    }
}

fn codex_rule(
    id: &str,
    state: RuleState,
    priority: i64,
    region: Region,
    matchers: Vec<Matcher>,
) -> AgentRule {
    let anchor = (region == Region::AfterLastRule).then(|| CODEX_ANCHOR.to_string());
    AgentRule {
        anchor,
        ..rule("codex", id, state, priority, region, matchers)
    }
}

/// The rule every agent gets: a numbered `1. Yes` choice with a `No` or a `Do you want to` prompt.
pub fn legacy_rule(agent: &str) -> AgentRule {
    rule(
        agent,
        "legacy_permission",
        RuleState::Blocked,
        800,
        Region::BottomLines(18),
        vec![
            regex_with(r"\b1\.\s+Yes\b", ""),
            any(vec![
                regex_with(r"\b\d\.\s+No\b", ""),
                regex_with("Do you want to|Esc to cancel", "i"),
            ]),
        ],
    )
}

/// Every built-in rule of every agent, in table order.
pub fn builtin_rules() -> &'static [AgentRule] {
    static RULES: OnceLock<Vec<AgentRule>> = OnceLock::new();
    RULES.get_or_init(|| [claude_rules(), codex_rules(), agy_rules()].concat())
}

fn claude_rules() -> Vec<AgentRule> {
    use Region::{AfterLastRule, BottomLines, Recent, Title};
    use RuleState::{Blocked, Idle, Working};
    vec![
        rule(
            "claude",
            "title_working",
            Working,
            650,
            Title,
            vec![regex(r"^[\u2800-\u28ff\u25d0-\u25d3] ")],
        ),
        rule(
            "claude",
            "mcp_elicitation",
            Blocked,
            1090,
            BottomLines(24),
            vec![
                regex(r#"^[ \t]*MCP server ["“].+["”] requests your input\s*$"#),
                regex(r"^[ \t]*(?:❯[ \t]*)?(?:Accept|Decline)\b"),
                contains("esc to cancel"),
            ],
        ),
        rule(
            "claude",
            "dynamic_workflow",
            Blocked,
            1080,
            AfterLastRule,
            vec![
                contains("run a dynamic workflow?"),
                contains("esc to cancel"),
            ],
        ),
        rule(
            "claude",
            "blocked_form",
            Blocked,
            1070,
            AfterLastRule,
            vec![
                // A conversation of another account is asked about with "esc to exit".
                any(vec![
                    contains("esc to cancel"),
                    contains("enter to confirm · esc to exit"),
                ]),
                any(vec![
                    contains("enter to confirm"),
                    regex(r"^[ \t]*enter to select\s*·\s*esc to cancel\s*$"),
                    all(vec![
                        contains("enter to select"),
                        regex(r"(?:tab/arrow keys|arrow keys|arrows|↑/↓|↑↓) to navigate"),
                    ]),
                ]),
            ],
        ),
        rule(
            "claude",
            "proceed",
            Blocked,
            1060,
            AfterLastRule,
            vec![
                contains("do you want to proceed?"),
                regex(r"^[ \t]*(?:❯[ \t]*)?(?:[1-3]\.[ \t]*)?(?:yes|no)\b"),
            ],
        ),
        rule(
            "claude",
            "named_form",
            Blocked,
            1050,
            Recent,
            vec![regex(
                r"(?:^|\n)enter\s+to\s+(?:confirm|select[^\n]*)\s*·\s*esc\s+to\s+cancel\s*\n─{3,}[^\n]*(?:\n\s*)*$",
            )],
        ),
        rule(
            "claude",
            "live_turn",
            Working,
            970,
            BottomLines(12),
            vec![any(vec![
                // Claude indents its last line.
                regex(r"^[ \t]*[⏸⏵].*esc to interrupt(?:\s|·|$)"),
                // While hooks run, their count stands before the time.
                regex(r"^[*·✢✳✶✻✽]\s+\S.*…(?:\s+\((?:[^()\n]*·\s+)?[0-9]+[smh](?:\s|·)|\s*$)"),
            ])],
        ),
        rule(
            "claude",
            "background_agents",
            Working,
            965,
            BottomLines(5),
            vec![regex(
                r"^[*·✢✶✻✽]\s+Waiting for [1-9][0-9]* background agents? to finish\s*$",
            )],
        ),
        // Its helpers are listed under the prompt and push the line up. Right above the prompt
        // box it is still the latest word.
        rule(
            "claude",
            "background_agents_listed",
            Working,
            965,
            BottomLines(30),
            vec![regex(
                r"^[*·✢✳✶✻✽]\s+Waiting for [1-9][0-9]* background agents? to finish[ \t]*\n[ \t]*─{3,}[^\n]*\n[ \t]*❯",
            )],
        ),
        rule(
            "claude",
            "background_mcp",
            Working,
            965,
            BottomLines(12),
            vec![
                regex(
                    r"^[*·✢✶✻✽][ \t]+\S[^\n]*(?:\n[ \t][^\n]*){0,3}·[ \t]+[1-9][0-9]*[ \t]+MCP[ \t]+tasks?[ \t]+still[ \t]+running[ \t]*$",
                ),
                not(any(vec![
                    contains("esc to cancel"),
                    contains("waiting for permission"),
                    contains("do you want to proceed?"),
                ])),
            ],
        ),
        rule(
            "claude",
            "permission_footer",
            Blocked,
            700,
            AfterLastRule,
            vec![
                any(vec![
                    contains("waiting for permission"),
                    contains("do you want to allow this connection?"),
                    contains("tab to amend"),
                    contains("ctrl+e to explain"),
                    contains("review your answers"),
                    contains("skip interview and plan immediately"),
                ]),
                not(regex(r"^❯\s*$")),
            ],
        ),
        rule(
            "claude",
            "prompt_idle",
            Idle,
            100,
            BottomLines(3),
            vec![regex(r"^❯\s*$"), not(contains("esc to cancel"))],
        ),
    ]
}

fn codex_rules() -> Vec<AgentRule> {
    use Region::{AfterLastRule, BottomLines, Recent, Title};
    use RuleState::{Blocked, Idle, Working};
    vec![
        codex_rule(
            "title_blocked",
            Blocked,
            1100,
            Title,
            vec![contains("Action Required")],
        ),
        codex_rule(
            "title_working",
            Working,
            550,
            Title,
            vec![regex(r"(?:^| )[\u2800-\u28ff\u25d0-\u25d3](?: |$)")],
        ),
        codex_rule(
            "trust_directory",
            Blocked,
            950,
            Recent,
            vec![
                any(vec![
                    regex(r"^> You are in [^\n]+"),
                    contains("Folder access"),
                ]),
                any(vec![
                    regex(r"Do\s+you\s+trust\s+the\s+contents\s+of\s+this\s+directory\?"),
                    all(vec![
                        contains("Trust this folder?"),
                        contains("Codex can read, edit, and run files here"),
                        any(vec![
                            contains("Trust and continue"),
                            contains("enter continue"),
                        ]),
                    ]),
                ]),
            ],
        ),
        codex_rule(
            "startup_update",
            Blocked,
            950,
            BottomLines(20),
            vec![any(vec![
                all(vec![
                    contains("Update available!"),
                    contains("Update now"),
                    regex(r"Skip\s+until\s+next\s+version"),
                    regex(r"Press enter to continue\s*$"),
                ]),
                all(vec![
                    regex(r"^\s*Update\s+available\s+·"),
                    regex(r"enter\s+continue\s+·\s+esc\s+skip\s*$"),
                ]),
            ])],
        ),
        codex_rule(
            "live_blocker",
            Blocked,
            900,
            AfterLastRule,
            vec![any(vec![
                contains("press enter to confirm or esc to cancel"),
                contains("enter to submit answer"),
                contains("enter to submit all"),
                contains("allow command?"),
                all(vec![
                    contains("All Results"),
                    contains("Filesystem Only"),
                    contains("Plugins"),
                ]),
            ])],
        ),
        codex_rule(
            "weak_blocker",
            Blocked,
            600,
            AfterLastRule,
            vec![any(vec![
                contains("[y/n]"),
                contains("yes (y)"),
                all(vec![
                    any(vec![
                        contains("do you want to"),
                        contains("would you like to"),
                    ]),
                    any(vec![contains("yes"), contains("❯")]),
                ]),
            ])],
        ),
        codex_rule(
            "screen_working",
            RuleState::Working,
            500,
            // A long draft or queue under the status line pushes it up, so the whole tail is read.
            BottomLines(24),
            vec![
                // The status line, also cut short by a narrow pane or without its timer, then only what Codex draws
                // under it, such as the lines round its message box.
                regex(
                    r"^(?:(?:[•◦]\s+)?[^\s›•◦■✗✓─][^\n]* \((?:[0-9]+[hm] )*[0-9]+s(?:(?: • [^\n]+? to interrupt)?\)(?: · [^\n]*)?| •[^\n)]*…)|[•◦] Working)(?:\n(?:[ \t]+\S[^\n]*|─{3,}|›[^\n]*|•[ \t]+(?:Queued follow-up inputs|Messages to be submitted)[^\n]*|[ \t]*(?=\n|(?![\s\S]))))*(?![\s\S])",
                ),
                not(contains("Reconnect failed")),
            ],
        ),
        codex_rule(
            "prompt_idle",
            Idle,
            100,
            BottomLines(3),
            vec![regex(r"^›\s*$")],
        ),
    ]
}

fn agy_rules() -> Vec<AgentRule> {
    use Region::{BottomLines, Recent};
    use RuleState::{Blocked, Idle, Working};
    vec![
        rule(
            "agy",
            "trust_folder",
            Blocked,
            950,
            Recent,
            vec![
                contains("Do you trust the contents of this project?"),
                regex(r"^\s*>?\s*Yes, I trust this folder"),
            ],
        ),
        rule(
            "agy",
            "approval",
            Blocked,
            900,
            BottomLines(18),
            vec![
                any(vec![
                    contains("Run this command?"),
                    contains("Allow access to this URL?"),
                    contains("Allow calling this tool?"),
                    contains("Allow creation of this file?"),
                    contains("needs tool confirmation"),
                ]),
                regex(r"^\s*>?\s*(?:Yes, allow|No, deny)"),
            ],
        ),
        rule(
            "agy",
            "live_turn",
            Working,
            600,
            BottomLines(8),
            vec![
                regex("esc to interrupt|esc to cancel"),
                not(regex(r"^\s*>?\s*(?:Yes, allow|No, deny)")),
            ],
        ),
        rule(
            "agy",
            "prompt_idle",
            Idle,
            100,
            BottomLines(4),
            vec![
                contains("? for shortcuts"),
                not(regex("esc to interrupt|esc to cancel")),
            ],
        ),
    ]
}
