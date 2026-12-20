//! Fakes for the command runner and the watch host. No test here runs a real gh, az or git.

#![allow(dead_code)]

use dawsha_devops::transport::{CliCall, CliReply, CliRunner};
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
}

impl FakeCli {
    pub fn new(reply: impl Fn(&str, &[String]) -> CliReply + 'static) -> Self {
        Self {
            reply: Box::new(reply),
            calls: RefCell::new(Vec::new()),
            envs: RefCell::new(Vec::new()),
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
        (self.reply)(call.program, call.args)
    }
}
