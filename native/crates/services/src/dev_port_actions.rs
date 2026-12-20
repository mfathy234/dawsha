//! What the port list shows and what Dawsha may stop: the uptime text, the browser address, the visible rows, and the stop rules and dialog wording (shared/devPorts.ts).

use crate::dev_ports::{DevPort, ListenHost, PortNoise, StopConfirmation, LAST_REGISTERED_PORT};

/// "1h 12m", "3d 4h", "45s": the two largest units of an uptime.
pub fn format_uptime(ms: i64) -> String {
    let seconds = (ms / 1000).max(0);
    if seconds < 60 {
        return format!("{seconds}s");
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{minutes}m");
    }
    let hours = minutes / 60;
    if hours < 24 {
        return format!("{hours}h {}m", minutes % 60);
    }
    format!("{}d {}h", hours / 24, hours % 24)
}

/// The address a browser opens for a dev port.
pub fn port_url(port: &DevPort) -> String {
    format!(
        "http{}://localhost:{}",
        if port.https { "s" } else { "" },
        port.port
    )
}

/// The ports the owner sees: everything, or without the noise unless they chose to see it.
pub fn visible_ports(ports: &[DevPort], show_all: bool) -> Vec<&DevPort> {
    ports
        .iter()
        .filter(|port| {
            show_all
                || port.noise.is_none()
                || (port.run.is_some()
                    && port.port > LAST_REGISTERED_PORT
                    && port.host != ListenHost::Other)
        })
        .collect()
}

/// True when the views may offer Stop: not a system service and not Dawsha's own process.
pub fn can_offer_stop(noise: Option<PortNoise>, pid: u32) -> bool {
    noise != Some(PortNoise::Dawsha) && noise != Some(PortNoise::System) && pid > 4
}

/// True when Dawsha may stop this port's process: it is offerable, not Dawsha itself and not one of the protected pids.
pub fn stoppable(port: &DevPort, self_pid: u32, protected: &[u32]) -> bool {
    can_offer_stop(port.noise, port.pid) && port.pid != self_pid && !protected.contains(&port.pid)
}

/// The dialog text for stopping a port's process. The owner is the session that started it, or `None` when Dawsha did not start it.
pub fn stop_confirmation(port: &DevPort, owner: Option<&str>) -> StopConfirmation {
    let body = match owner {
        Some(owner) => format!(
            "This ends {} (PID {}), started by {owner}, and anything it started. Anything it has not saved is lost.",
            port.name, port.pid
        ),
        None => format!(
            "Dawsha did not start this process. Stopping it ends {} (PID {}) and anything it started, for everything that uses port {}.",
            port.name, port.pid, port.port
        ),
    };
    StopConfirmation {
        title: format!("Stop {} on port {}?", port.name, port.port),
        body,
        confirm_label: format!("Stop {} on :{}", port.name, port.port),
    }
}
