//! Every model that can be used now. Blocking: call it away from the window's thread.

use crate::run::{self, Failure};
use crate::{agents, ask, Addresses, Catalog, Maker, Model, Program, Reply, Search, Server, Tool};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const LIMIT: Duration = Duration::from_secs(8);
/// Codex prints about 600 KB, most of it its instructions for each model.
const MOST_OUTPUT: u64 = 8 * 1024 * 1024;

type Found = (Vec<Model>, Option<String>);

struct Source {
    maker: Maker,
    late: &'static str,
    answer: mpsc::Receiver<Found>,
}

fn start(
    maker: Maker,
    late: &'static str,
    work: impl FnOnce() -> Found + Send + 'static,
) -> Source {
    let (send, answer) = mpsc::channel();
    thread::spawn(move || {
        let _ = send.send(work());
    });
    Source {
        maker,
        late,
        answer,
    }
}

struct Listing {
    name: &'static str,
    maker: Maker,
    args: &'static [&'static str],
    parse: fn(&str) -> Option<Vec<Model>>,
}

fn from_program(listing: Listing, program: Option<Program>, search: &Search) -> Source {
    let Listing {
        name,
        maker,
        args,
        parse,
    } = listing;
    let home = search.home.clone();
    let late = match maker {
        Maker::Codex => "Codex did not answer in time.",
        _ => "Antigravity did not answer in time.",
    };
    start(maker, late, move || {
        let Some(program) = program else {
            return (Vec::new(), Some(format!("{name} is not installed.")));
        };
        let problem = match run::output(&program, args, &home, LIMIT, MOST_OUTPUT) {
            Ok(text) => match parse(&text) {
                Some(models) if !models.is_empty() => return (models, None),
                _ => format!("{name} listed no models."),
            },
            Err(Failure::Late) => late.to_string(),
            Err(Failure::Failed) => format!("{name} could not list its models."),
        };
        (Vec::new(), Some(problem))
    })
}

fn from_server(server: Server, late: &'static str, address: String) -> Source {
    start(Maker::Local, late, move || match ask(server, &address) {
        Reply::Running(models) => (models, None),
        Reply::NotRunning => (Vec::new(), None),
        Reply::Failed(why) => (Vec::new(), Some(why)),
    })
}

fn collect(sources: Vec<Source>, deadline: Instant) -> Catalog {
    let mut catalog = Catalog {
        models: agents::claude(),
        problems: Vec::new(),
    };
    for source in sources {
        let left = deadline.saturating_duration_since(Instant::now());
        let (models, problem) = source
            .answer
            .recv_timeout(left)
            .unwrap_or_else(|_| (Vec::new(), Some(source.late.to_string())));
        catalog.models.extend(models);
        catalog
            .problems
            .extend(problem.map(|why| (source.maker, why)));
    }
    tell_apart(&mut catalog.models);
    catalog
}

/// Two files of one local model keep their full names.
fn tell_apart(models: &mut [Model]) {
    let names: Vec<String> = models.iter().map(|model| model.name.clone()).collect();
    for model in models.iter_mut().filter(|m| m.maker == Maker::Local) {
        if names.iter().filter(|name| **name == model.name).count() > 1 {
            model.name = agents::words(&model.id);
        }
    }
}

/// Reads every source at once; one that fails or stalls leaves the others as they are.
pub fn read(search: &Search, addresses: &Addresses) -> Catalog {
    // A little over the programs' own limit, so they are stopped before the list stops waiting.
    let deadline = Instant::now() + LIMIT + Duration::from_millis(500);
    let codex = Listing {
        name: "Codex",
        maker: Maker::Codex,
        args: &["debug", "models"],
        parse: agents::codex,
    };
    let antigravity = Listing {
        name: "Antigravity",
        maker: Maker::Antigravity,
        args: &["models"],
        parse: |text| Some(agents::antigravity(text)),
    };
    let sources = vec![
        from_program(codex, (search.locate)(Tool::Codex), search),
        from_program(antigravity, (search.locate)(Tool::Agy), search),
        from_server(
            Server::LmStudio,
            "LM Studio did not answer in time.",
            addresses.of(Server::LmStudio).to_string(),
        ),
        from_server(
            Server::Ollama,
            "Ollama did not answer in time.",
            addresses.of(Server::Ollama).to_string(),
        ),
    ];
    collect(sources, deadline)
}
