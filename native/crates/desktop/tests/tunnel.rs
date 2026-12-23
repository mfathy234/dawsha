//! Tests the remote tunnel boundary without launching cloudflared.

use dawsha_desktop::tunnel::{parse_tunnel_origin, Tunnel};

#[derive(Default)]
struct FakeTunnel {
    started_on: Option<u16>,
    stopped: bool,
    running: bool,
}

impl Tunnel for FakeTunnel {
    fn start(&mut self, port: u16) -> Result<String, String> {
        self.started_on = Some(port);
        self.running = true;
        Ok("https://example.trycloudflare.com".into())
    }

    fn stop(&mut self) -> Result<(), String> {
        self.stopped = true;
        self.running = false;
        Ok(())
    }

    fn is_running(&mut self) -> bool {
        self.running
    }
}

#[test]
fn fake_tunnel_owns_only_the_requested_remote_port_lifecycle() {
    let mut tunnel = FakeTunnel::default();
    assert_eq!(
        tunnel.start(47_831),
        Ok("https://example.trycloudflare.com".into())
    );
    assert_eq!(tunnel.started_on, Some(47_831));
    assert!(tunnel.is_running());
    assert_eq!(tunnel.stop(), Ok(()));
    assert!(tunnel.stopped);
    assert!(!tunnel.is_running());
}

#[test]
fn tunnel_output_parser_accepts_only_quick_tunnel_https_hosts() {
    assert_eq!(
        parse_tunnel_origin("INF https://Quiet-Tree.trycloudflare.com connection ready"),
        Some("https://quiet-tree.trycloudflare.com".into())
    );
    assert_eq!(
        parse_tunnel_origin("http://example.trycloudflare.com"),
        None
    );
    assert_eq!(parse_tunnel_origin("https://example.invalid"), None);
    assert_eq!(parse_tunnel_origin("starting without an address"), None);
    assert_eq!(
        dawsha_desktop::tunnel::tunnel_hostname("https://quiet-tree.trycloudflare.com"),
        Some("quiet-tree.trycloudflare.com".into())
    );
    assert_eq!(
        dawsha_desktop::tunnel::tunnel_hostname("https://example.invalid"),
        None
    );
}

#[test]
fn automatic_reconnect_uses_the_electron_delay_schedule_and_stops_after_five_attempts() {
    use std::time::Duration;
    assert_eq!(
        (0..5)
            .map(dawsha_desktop::remote_service::tunnel_retry_delay)
            .collect::<Vec<_>>(),
        vec![
            Some(Duration::ZERO),
            Some(Duration::from_secs(5)),
            Some(Duration::from_secs(15)),
            Some(Duration::from_secs(45)),
            Some(Duration::from_secs(120)),
        ]
    );
    assert_eq!(dawsha_desktop::remote_service::tunnel_retry_delay(5), None);
}
