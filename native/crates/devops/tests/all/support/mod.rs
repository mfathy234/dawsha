//! Fakes for the command runner and the watch host. No test here runs a real gh, az or git.

use dawsha_devops::transport::{CliCall, CliReply, CliRunner, HttpReply, HttpRequest, HttpSend};
use serde_json::Value;
use std::cell::RefCell;

pub const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

pub fn ok(stdout: &str) -> CliReply {
    CliReply {
        ok: true,
        missing: false,
        stdout: stdout.into(),
        message: String::new(),
    }
}

pub fn bad(message: &str) -> CliReply {
    CliReply {
        ok: false,
        missing: false,
        stdout: String::new(),
        message: message.into(),
    }
}

pub fn strings(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

type Reply = Box<dyn Fn(&str, &[String]) -> CliReply>;

/// A runner that records every call and answers with a closure chosen by the test.
pub struct FakeCli {
    reply: Reply,
    pub calls: RefCell<Vec<(String, Vec<String>)>>,
    pub envs: RefCell<Vec<Vec<(String, String)>>>,
    pub stdins: RefCell<Vec<Option<String>>>,
}

impl FakeCli {
    pub fn new(reply: impl Fn(&str, &[String]) -> CliReply + 'static) -> Self {
        Self {
            reply: Box::new(reply),
            calls: RefCell::new(Vec::new()),
            envs: RefCell::new(Vec::new()),
            stdins: RefCell::new(Vec::new()),
        }
    }

    pub fn args_of(&self, index: usize) -> Vec<String> {
        self.calls.borrow()[index].1.clone()
    }
}

impl CliRunner for FakeCli {
    fn run(&self, call: &CliCall<'_>) -> CliReply {
        self.calls
            .borrow_mut()
            .push((call.program.to_owned(), call.args.to_vec()));
        self.envs.borrow_mut().push(call.env.to_vec());
        self.stdins.borrow_mut().push(call.stdin.map(str::to_owned));
        (self.reply)(call.program, call.args)
    }
}

type Handler = Box<dyn Fn(&HttpRequest) -> HttpReply>;

/// An HTTP sender that records every request and answers with a closure chosen by the test.
pub struct FakeHttp {
    handler: Handler,
    pub requests: RefCell<Vec<HttpRequest>>,
}

impl FakeHttp {
    pub fn new(handler: impl Fn(&HttpRequest) -> HttpReply + 'static) -> Self {
        Self {
            handler: Box::new(handler),
            requests: RefCell::new(Vec::new()),
        }
    }
}

impl HttpSend for FakeHttp {
    fn send(&self, request: HttpRequest) -> Result<HttpReply, String> {
        self.requests.borrow_mut().push(request.clone());
        Ok((self.handler)(&request))
    }
}

pub fn json_reply(status: u16, value: Value) -> HttpReply {
    HttpReply {
        status,
        body: value.to_string(),
    }
}

/// The path of a URL without its scheme, host or query, still percent-encoded.
pub fn path_of(url: &str) -> String {
    let after_host = url.split_once("://").map_or(url, |(_, rest)| rest);
    let path = after_host.split_once('/').map_or("", |(_, rest)| rest);
    let path = path.split_once('?').map_or(path, |(before, _)| before);
    format!("/{path}")
}

/// The last path segment of a URL, which the fakes route on.
pub fn endpoint_of(url: &str) -> String {
    path_of(url).rsplit('/').next().unwrap_or("").to_owned()
}

/// One decoded query parameter of a URL.
pub fn query_param(url: &str, key: &str) -> Option<String> {
    let query = url.split_once('?')?.1;
    query.split('&').find_map(|pair| {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        (name == key).then(|| percent_decode(value))
    })
}

pub fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let hex = bytes
            .get(index + 1..index + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok());
        match (
            bytes[index],
            hex.and_then(|text| u8::from_str_radix(text, 16).ok()),
        ) {
            (b'%', Some(byte)) => {
                out.push(byte);
                index += 3;
            }
            _ => {
                out.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The JSON body of a request.
pub fn body_json(request: &HttpRequest) -> Value {
    serde_json::from_str(request.body.as_deref().unwrap_or("null")).unwrap_or(Value::Null)
}

/// One program run as a fake saw it.
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub struct Recorded {
    pub program: String,
    pub args: Vec<String>,
    pub stdin: Option<String>,
    pub env: Vec<(String, String)>,
    pub cwd: String,
}

type CallHandler = Box<dyn Fn(&CliCall<'_>) -> CliReply>;

/// A runner that sees the whole call, stdin included, and records it.
pub struct ScriptedCli {
    handler: CallHandler,
    pub calls: RefCell<Vec<Recorded>>,
}

impl ScriptedCli {
    pub fn new(handler: impl Fn(&CliCall<'_>) -> CliReply + 'static) -> Self {
        Self {
            handler: Box::new(handler),
            calls: RefCell::new(Vec::new()),
        }
    }

    pub fn programs_run(&self) -> usize {
        self.calls.borrow().len()
    }
}

impl CliRunner for ScriptedCli {
    fn run(&self, call: &CliCall<'_>) -> CliReply {
        self.calls.borrow_mut().push(Recorded {
            program: call.program.to_owned(),
            args: call.args.to_vec(),
            stdin: call.stdin.map(str::to_owned),
            env: call.env.to_vec(),
            cwd: call.cwd.to_owned(),
        });
        (self.handler)(call)
    }
}

/// The JSON of a stdin body parsed, or null when there is none.
pub fn stdin_json(recorded: &Recorded) -> Value {
    serde_json::from_str(recorded.stdin.as_deref().unwrap_or("null")).unwrap_or(Value::Null)
}

/// Whether an argument vector holds this exact argument.
pub fn has_arg(args: &[String], needle: &str) -> bool {
    args.iter().any(|arg| arg == needle)
}

/// Whether an argument vector holds an argument containing this text.
pub fn arg_contains(args: &[String], needle: &str) -> bool {
    args.iter().any(|arg| arg.contains(needle))
}

/// Process id plus a counter: tests in this one program run side by side.
pub fn unique() -> String {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}-{next}", std::process::id())
}
