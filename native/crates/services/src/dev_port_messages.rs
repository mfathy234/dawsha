//! The "port in use" messages a terminal prints, the wishes they leave behind, and the conflicts they still show (shared/devPorts.ts).

use crate::dev_ports::{
    DevPort, PortConflict, PortWish, CONFLICT_WINDOW_MS, MAX_OUTPUT_HINT, MAX_WISHES,
};
use crate::patterns::{
    matches, strip, ADDRESS_IN_USE_LINE_RE, ADDRESS_IN_USE_PORT_RE, CLOCK_TIME_RE, PORT_HINT_RE,
    PORT_TAKEN_PHRASE_RE, TERMINAL_ESCAPE_RE,
};

/// The last `:port` token on a line, with two to five digits and no digit after it.
fn last_port_token(line: &str) -> Option<String> {
    let bytes = line.as_bytes();
    let mut last = None;
    for (index, byte) in bytes.iter().enumerate() {
        if *byte != b':' {
            continue;
        }
        let digits = bytes[index + 1..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count();
        if (2..=5).contains(&digits) {
            last = line.get(index + 1..index + 1 + digits).map(str::to_string);
        }
    }
    last
}

/// The port a program says is already taken ("EADDRINUSE ...:5173", "Port 5173 is already in use", "address already in use :::8080"), or `None`. Clock times are ignored.
pub fn port_in_use(output: &str) -> Option<u16> {
    let without_escapes = strip(&TERMINAL_ESCAPE_RE, output);
    let text = CLOCK_TIME_RE
        .as_ref()
        .map(|re| re.replace_all(&without_escapes, " ").into_owned())
        .unwrap_or(without_escapes);
    let found = PORT_TAKEN_PHRASE_RE
        .as_ref()
        .and_then(|re| re.captures(&text))
        .map(|captures| captures[1].to_string())
        .or_else(|| {
            let line = text
                .lines()
                .find(|item| matches(&ADDRESS_IN_USE_LINE_RE, item))?;
            ADDRESS_IN_USE_PORT_RE
                .as_ref()
                .and_then(|re| re.captures(line))
                .map(|captures| captures[1].to_string())
                .or_else(|| last_port_token(line))
        })?;
    found.parse::<u16>().ok().filter(|port| *port >= 1)
}

/// True when the output is worth reading for a port: short enough and phrased like an address-in-use message.
pub fn may_report_port(output: &str) -> bool {
    output.len() <= MAX_OUTPUT_HINT && matches(&PORT_HINT_RE, output)
}

/// Adds the port a terminal tab reported as taken to the wishes, newest first, with one entry per tab and port.
pub fn note_wish(wishes: &[PortWish], tab_id: &str, output: &str, now: i64) -> Vec<PortWish> {
    if !may_report_port(output) {
        return wishes.to_vec();
    }
    let Some(port) = port_in_use(output) else {
        return wishes.to_vec();
    };
    let mut next = vec![PortWish {
        tab_id: tab_id.to_string(),
        port,
        at: now,
    }];
    next.extend(
        wishes
            .iter()
            .filter(|wish| !(wish.tab_id == tab_id && wish.port == port))
            .cloned(),
    );
    next.truncate(MAX_WISHES);
    next
}

/// The wishes that still hold: the port is listed, another tab's process (or none of Dawsha's) holds it, and the message is recent.
pub fn conflicts_of(wishes: &[PortWish], ports: &[DevPort], now: i64) -> Vec<PortConflict> {
    let mut found: Vec<PortConflict> = Vec::new();
    for wish in wishes {
        if now - wish.at > CONFLICT_WINDOW_MS {
            continue;
        }
        let holder = ports.iter().find(|port| {
            port.port == wish.port && port.tab_id.as_deref() != Some(wish.tab_id.as_str())
        });
        let own = ports.iter().any(|port| {
            port.port == wish.port && port.tab_id.as_deref() == Some(wish.tab_id.as_str())
        });
        let Some(holder) = holder else {
            continue;
        };
        if own
            || found
                .iter()
                .any(|item| item.port == wish.port && item.tab_id == wish.tab_id)
        {
            continue;
        }
        found.push(PortConflict {
            port: wish.port,
            tab_id: wish.tab_id.clone(),
            holder_pid: holder.pid,
        });
    }
    found
}
