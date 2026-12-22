//! The `dawsha agent` rules, case by case as Electron's agent control tests state them.

use dawsha_desktop::agent_control::approvals::{Answer, Ask, AskKind, Broker, Decision};
use dawsha_desktop::agent_control::args::{parse_agent_args, Action, Until, PROMPT_MAX_BYTES};
use dawsha_desktop::agent_control::flows::{
    agent_ready, ready_step, ReadState, Reading, Started, StartedFlow, WaitFlow,
};
use dawsha_desktop::agent_control::folder::{check_start_folder, is_foreign_path};
use dawsha_desktop::agent_control::reply::{err, ok, render};
use dawsha_desktop::agent_control::rules::{
    can_read_without_asking, open_limit, project_for_folder, Bucket, RateLimiter, Scope,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn words(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_string()).collect()
}

fn good(args: &[&str]) -> Action {
    parse_agent_args(&words(args)).expect("accepted")
}

fn bad(args: &[&str]) -> String {
    let refused = parse_agent_args(&words(args)).expect_err("refused");
    assert_eq!(refused.code, "bad_args");
    refused.message
}

#[test]
fn reads_every_command() {
    assert_eq!(good(&["list"]), Action::List);
    assert_eq!(good(&["skill"]), Action::Skill);
    assert_eq!(
        good(&[
            "start",
            "codex",
            "--cwd",
            "api",
            "--name",
            "Tests",
            "--prompt",
            "go",
            "--no-focus"
        ]),
        Action::Start {
            agent: "codex".into(),
            cwd: Some("api".into()),
            name: Some("Tests".into()),
            prompt: Some("go".into()),
            focus: false
        }
    );
    assert_eq!(
        good(&[
            "prompt",
            "abc-1",
            "hello there",
            "--wait",
            "--timeout",
            "5000"
        ]),
        Action::Prompt {
            id: "abc-1".into(),
            text: "hello there".into(),
            wait: true,
            timeout_ms: Some(5000)
        }
    );
    assert_eq!(
        good(&["wait", "abc", "--until", "blocked", "--timeout=2000"]),
        Action::Wait {
            id: "abc".into(),
            until: Until::Blocked,
            timeout_ms: Some(2000)
        }
    );
    assert_eq!(
        good(&["read", "abc"]),
        Action::Read {
            id: "abc".into(),
            lines: 40
        }
    );
    assert_eq!(
        good(&["read", "abc", "--lines", "500"]),
        Action::Read {
            id: "abc".into(),
            lines: 500
        }
    );
    assert_eq!(good(&["close", "abc"]), Action::Close { id: "abc".into() });
    assert_eq!(
        good(&["prompt", "abc", "--wait", "--", "--help me"]),
        Action::Prompt {
            id: "abc".into(),
            text: "--help me".into(),
            wait: true,
            timeout_ms: None
        }
    );
}

#[test]
fn refuses_unknown_commands_ids_and_sizes() {
    assert!(bad(&[]).contains("needs list"));
    assert!(bad(&["nuke"]).contains("Unknown agent command"));
    assert!(bad(&["start", "bard"]).contains("Unknown agent"));
    assert!(bad(&["start"]).contains("needs an agent"));
    assert!(bad(&["start", "claude", "--sudo"]).contains("Unknown option"));
    assert!(bad(&["list", "extra"]).contains("takes no arguments"));
    assert!(bad(&["read", "abc", "--wait"]).contains("does not take --wait"));
    assert!(bad(&["start", "claude", "--cwd"]).contains("needs a value"));
    assert!(bad(&["start", "claude", "--cwd", "a", "--cwd=b"]).contains("twice"));
    let long = "x".repeat(65);
    for id in ["", "a b", "../x", "a;b", long.as_str(), "$(id)"] {
        let message = bad(&["read", id]);
        assert!(message.contains("not a session id"), "{id}: {message}");
    }
    assert!(bad(&["read"]).contains("needs a session id"));
    assert!(bad(&["close", "a", "b"]).contains("Unexpected"));
    let full = "x".repeat(PROMPT_MAX_BYTES);
    good(&["prompt", "abc", &full]);
    assert!(bad(&["prompt", "abc", &format!("{full}x")]).contains("larger than 16 KB"));
    assert!(
        bad(&["prompt", "abc", &"é".repeat(PROMPT_MAX_BYTES / 2 + 1)])
            .contains("larger than 16 KB")
    );
    assert!(bad(&["prompt", "abc", "   "]).contains("needs the text"));
    assert!(bad(&["prompt", "abc"]).contains("needs the text"));
    assert!(bad(&["prompt", "abc", "one", "two"]).contains("one pair of quotes"));
    assert!(bad(&["start", "claude", "--prompt", &format!("{full}x")]).contains("--prompt"));
    assert!(bad(&["prompt", "abc", "hi", "--timeout", "10"]).contains("between"));
    assert!(bad(&["prompt", "abc", "hi", "--timeout", "soon"]).contains("whole number"));
    assert!(bad(&["wait", "abc", "--until", "sleeping"]).contains("--until idle, blocked or done"));
    assert!(bad(&["wait", "abc"]).contains("--until"));
    assert!(bad(&["read", "abc", "--lines", "501"]).contains("between 1 and 500"));
    assert!(bad(&["read", "abc", "--lines", "0"]).contains("between 1 and 500"));
    assert!(bad(&["start", "claude", "--name", &"x".repeat(61)]).contains("--name"));
    assert!(bad(&["start", "claude", "--name", "line\nbreak"]).contains("--name"));
    assert!(bad(&["start", "claude", "--cwd", &"x".repeat(1025)]).contains("--cwd"));
    assert!(bad(&["start", "claude", "--cwd", "a\u{0}b"]).contains("--cwd"));
}

#[test]
fn replies_are_json_unless_a_person_reads_them() {
    let list = ok(json!([
        {"id":"1","name":"Platforms","agent":"claude","state":"working","cwd":"/w","openedBy":null,"self":true},
        {"id":"2","name":"Billing","agent":"codex","state":"idle","cwd":"/w/api","openedBy":{"id":"1","name":"Claude (Platforms)","agent":"claude"}}
    ]));
    let printed: Value = serde_json::from_str(&render(Some("list"), &list, false)).expect("json");
    assert_eq!(printed, list);
    let text = render(Some("list"), &list, true);
    let head = text.lines().next().unwrap_or_default();
    assert!(head.starts_with("ID") && head.contains("OPENED BY") && head.ends_with("CWD"));
    assert!(text.contains("1 (you)") && text.contains("claude 1"));
    assert_eq!(
        render(
            Some("prompt"),
            &err("agent_prompt_stalled", "did not start"),
            true
        ),
        "error agent_prompt_stalled: did not start"
    );
    assert_eq!(
        render(Some("read"), &ok(json!({"text":"line"})), true),
        "line"
    );
    assert_eq!(
        render(Some("wait"), &ok(json!({"state":"idle"})), true),
        "State: idle"
    );
    assert_eq!(
        render(Some("prompt"), &ok(json!({"state":"working"})), true),
        "Sent. State: working"
    );
    assert_eq!(
        render(Some("start"), &ok(json!({"id":"9"})), true),
        "Started pane 9"
    );
    assert_eq!(
        render(Some("close"), &ok(json!({"id":"9"})), true),
        "Closed pane 9"
    );
    assert_eq!(render(Some("list"), &ok(json!([])), true), "No sessions.");
}

#[test]
fn limits_panes_depth_and_rates() {
    let pane = |id: &str, by: Option<&str>| (id.to_string(), by.map(str::to_string));
    let two = [pane("a", None), pane("b", Some("a")), pane("c", Some("b"))];
    assert_eq!(open_limit(&two, "a"), None);
    assert_eq!(open_limit(&two, "b"), None);
    assert_eq!(open_limit(&two, "c").map(|r| r.code), Some("agent_depth"));
    let mut many = vec![pane("a", None)];
    many.extend((0..8).map(|n| pane(&format!("o{n}"), Some("a"))));
    assert_eq!(open_limit(&many, "a").map(|r| r.code), Some("agent_limit"));

    let mut limiter = RateLimiter::default();
    let start = Instant::now();
    for _ in 0..5 {
        assert_eq!(limiter.take("a", Bucket::Start, start), Ok(()));
    }
    let retry = limiter.take("a", Bucket::Start, start).expect_err("sixth");
    assert_eq!(retry, Duration::from_secs(60));
    assert_eq!(limiter.take("b", Bucket::Start, start), Ok(()));
    assert_eq!(
        limiter.take("a", Bucket::Start, start + Duration::from_secs(61)),
        Ok(())
    );
    for _ in 0..30 {
        assert_eq!(limiter.take("a", Bucket::Prompt, start), Ok(()));
    }
    assert!(limiter.take("a", Bucket::Prompt, start).is_err());
    limiter.forget("a");
    assert_eq!(limiter.take("a", Bucket::Prompt, start), Ok(()));
}

#[test]
fn reading_and_project_scope() {
    let scope = |id: &str, project: Option<&str>, by: Option<&str>| Scope {
        id: id.into(),
        project: project.map(str::to_string),
        opened_by: by.map(str::to_string),
    };
    let caller = scope("a", Some("p1"), None);
    assert!(can_read_without_asking(
        &caller,
        &scope("b", Some("p2"), Some("a"))
    ));
    assert!(can_read_without_asking(
        &caller,
        &scope("c", Some("p1"), None)
    ));
    assert!(!can_read_without_asking(
        &caller,
        &scope("d", Some("p2"), None)
    ));
    assert!(!can_read_without_asking(
        &scope("a", None, None),
        &scope("e", None, None)
    ));

    let projects = words(&["C:\\Work", "C:\\Work\\api", "C:\\Other"]);
    assert_eq!(
        project_for_folder(&projects, "c:/work/api/src"),
        Some("C:\\Work\\api")
    );
    assert_eq!(
        project_for_folder(&projects, "C:\\Work\\web"),
        Some("C:\\Work")
    );
    assert_eq!(project_for_folder(&projects, "C:\\Workshop"), None);
}

fn plain(path: &std::path::Path) -> String {
    let real = std::fs::canonicalize(path).expect("canonical");
    let text = real.to_string_lossy().into_owned();
    text.strip_prefix(r"\\?\")
        .map(str::to_string)
        .unwrap_or(text)
}

#[test]
fn a_started_agent_stays_in_the_callers_folder_or_a_project() {
    let root = std::env::temp_dir().join(format!("dawsha-agent-folder-{}", std::process::id()));
    let work: PathBuf = root.join("work space");
    let project = root.join("project");
    let outside = root.join("outside");
    for dir in [work.join("api"), project.join("src"), outside.clone()] {
        std::fs::create_dir_all(dir).expect("folder");
    }
    std::fs::write(root.join("file.txt"), "x").expect("file");
    let work_text = plain(&work);
    let projects = vec![plain(&project)];
    let check = |requested: Option<&str>, known: &[String]| {
        check_start_folder(requested, &work_text, &work_text, known)
    };
    assert_eq!(check(None, &[]), Ok(work_text.clone()));
    assert_eq!(check(Some("api"), &[]), Ok(plain(&work.join("api"))));
    let inside = plain(&project.join("src"));
    assert_eq!(check(Some(&inside), &projects), Ok(inside.clone()));
    for refused in [
        plain(&project),
        "..".into(),
        "../outside".into(),
        "api/../../outside".into(),
        "missing".into(),
        "../file.txt".into(),
    ] {
        assert!(check(Some(&refused), &[]).is_err(), "{refused}");
    }
    assert!(check(Some("../outside"), &projects).is_err());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_wait_ends_on_the_state_a_block_an_exit_or_time() {
    let start = Instant::now();
    let at = |ms| start + Duration::from_millis(ms);
    let blocked = WaitFlow::new(Until::Blocked, None, start);
    assert_eq!(blocked.step(ReadState::Working, at(0)), None);
    assert_eq!(
        blocked.step(ReadState::Needs, at(10)),
        Some(ok(json!({"state":"needs"})))
    );
    let done = WaitFlow::new(Until::Done, None, start);
    assert_eq!(
        done.step(ReadState::Done, at(0)),
        Some(ok(json!({"state":"done"})))
    );
    let idle = WaitFlow::new(Until::Idle, Some(2000), start);
    assert_eq!(
        idle.step(ReadState::Needs, at(0)),
        Some(ok(json!({"state":"needs"})))
    );
    assert_eq!(idle.step(ReadState::Working, at(1999)), None);
    let late = idle.step(ReadState::Working, at(2000)).expect("timeout");
    assert_eq!(late["error"]["code"], "timeout");
    assert!(late["error"]["message"]
        .as_str()
        .is_some_and(|m| m.contains("working")));
    assert_eq!(
        idle.step(ReadState::Exited, at(0)).expect("exit")["error"]["code"],
        "agent_exited"
    );
    assert_eq!(
        idle.step(ReadState::Gone, at(0)).expect("gone")["error"]["code"],
        "not_found"
    );
}

#[test]
fn a_prompt_has_five_seconds_to_start() {
    let start = Instant::now();
    let flow = StartedFlow::new(start);
    assert_eq!(flow.step(ReadState::Idle, start), None);
    assert_eq!(
        flow.step(ReadState::Working, start),
        Some(Started::Yes(ReadState::Working))
    );
    assert_eq!(
        flow.step(ReadState::Needs, start),
        Some(Started::Yes(ReadState::Needs))
    );
    let failed = |state, after| match flow.step(state, start + Duration::from_millis(after)) {
        Some(Started::No(envelope)) => envelope["error"]["code"].clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(failed(ReadState::Idle, 5000), "agent_prompt_stalled");
    assert_eq!(failed(ReadState::Exited, 0), "agent_exited");
    assert_eq!(failed(ReadState::Gone, 0), "not_found");
}

#[test]
fn a_new_agent_is_ready_once_its_input_box_shows() {
    let start = Instant::now();
    let end = start + Duration::from_secs(30);
    let at = |state, tail: &str, running, prompt, now| {
        ready_step(
            "7",
            &Reading {
                state,
                tail: tail.into(),
                running,
            },
            prompt,
            end,
            now,
        )
    };
    let shown = "> \n  ? for shortcuts";
    assert!(agent_ready(shown));
    assert!(!agent_ready("> 1. Yes\n  2. No"));
    assert_eq!(at(ReadState::Idle, "Starting…", true, false, start), None);
    assert_eq!(
        at(ReadState::Idle, shown, true, false, start),
        Some(ok(json!({"id":"7"})))
    );
    assert_eq!(
        at(ReadState::Working, "thinking", true, true, start),
        Some(ok(json!({"id":"7"})))
    );
    let trust = at(
        ReadState::Needs,
        "Do you trust this folder?",
        true,
        false,
        start,
    )
    .expect("blocked");
    assert!(trust["error"]["message"]
        .as_str()
        .is_some_and(|m| m.contains("blocked at startup")));
    assert_eq!(
        at(ReadState::Exited, "", false, false, start).expect("exit")["error"]["code"],
        "agent_not_ready"
    );
    assert_eq!(at(ReadState::Idle, shown, false, false, start), None);
    assert_eq!(
        at(ReadState::Idle, "Starting…", true, false, end).expect("slow")["error"]["code"],
        "agent_not_ready"
    );
}

fn question(kind: AskKind, caller: &str, target: Option<&str>) -> Ask {
    Ask {
        kind,
        caller: caller.into(),
        caller_label: "Claude Code (api)".into(),
        target: target.map(str::to_string),
        target_label: "Codex (web)".into(),
        target_agent: "codex".into(),
        folder: None,
        text: Some("run the tests".into()),
    }
}

#[test]
fn approvals_wait_time_out_and_remember_always_for_one_pair() {
    let start = Instant::now();
    let mut broker = Broker::default();
    let Answer::Pending(first) = broker.ask(question(AskKind::Prompt, "1", Some("2")), start)
    else {
        panic!("asks");
    };
    assert_eq!(broker.take(first), None);
    assert_eq!(broker.pending().len(), 1);
    broker.decide(first, Decision::Always);
    assert_eq!(broker.take(first), Some(Decision::Always));
    assert_eq!(
        broker.ask(question(AskKind::Prompt, "1", Some("2")), start),
        Answer::Always
    );
    let Answer::Pending(other) = broker.ask(question(AskKind::Prompt, "1", Some("3")), start)
    else {
        panic!("another target asks again");
    };
    broker.expire(start + Duration::from_secs(119));
    assert_eq!(broker.take(other), None);
    broker.expire(start + Duration::from_secs(120));
    assert_eq!(broker.take(other), Some(Decision::Timeout));
    broker.decide(other, Decision::Once);
    assert_eq!(
        broker.take(other),
        None,
        "a settled request ignores a second answer"
    );

    let Answer::Pending(closing) = broker.ask(question(AskKind::Read, "1", Some("4")), start)
    else {
        panic!("asks");
    };
    broker.cancel_for("4");
    assert_eq!(broker.take(closing), Some(Decision::Deny));
    broker.reset();
    assert!(matches!(
        broker.ask(question(AskKind::Prompt, "1", Some("2")), start),
        Answer::Pending(_)
    ));
}

#[test]
fn a_network_or_device_path_is_foreign_unless_a_trusted_folder_holds_it() {
    let trusted = [r"\\server\work\shop", r"C:\mine"];
    let foreign = [
        r"\\host\share",
        "//host/share",
        r"\/host\share",
        r"\\?\UNC\host\share",
        r"\\.\pipe\x",
        r"\??\C:\x",
        r"\\?\C:\mine",
        r"\\server\work\shop2",
        r"\\server\work\shop\..\secret",
    ];
    for path in foreign {
        assert!(is_foreign_path(path, &trusted), "{path}");
    }
    let fine = [
        r"C:\anything",
        r"relative\folder",
        r"\\server\work\shop",
        "//SERVER/work/shop/src",
    ];
    for path in fine {
        assert!(!is_foreign_path(path, &trusted), "{path}");
    }
}

#[test]
fn a_start_folder_given_as_a_device_path_is_refused_before_it_is_looked_at() {
    let folder = std::env::temp_dir().join(format!("dawsha-device-start-{}", std::process::id()));
    std::fs::create_dir_all(&folder).expect("folder");
    let home = folder.to_string_lossy().into_owned();
    let device = format!(r"\\?\{home}");
    let refused = check_start_folder(Some(&device), &home, &home, &[]);
    assert!(
        refused.as_ref().is_err_and(|why| why.contains("network")),
        "{refused:?}"
    );
    let joined = check_start_folder(Some("sub"), r"\\.\nowhere", &home, &[]);
    assert!(
        joined.as_ref().is_err_and(|why| why.contains("network")),
        "{joined:?}"
    );
}
