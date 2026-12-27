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
fn the_address_is_found_after_the_links_cloudflared_prints_first() {
    // The start of a real run of cloudflared 2026.12.2, with another name for the tunnel.
    let started = "INF Thank you for trying Cloudflare Tunnel. (https://www.cloudflare.com/website-terms/), use a \
        named tunnel by following: https://developers.cloudflare.com/cloudflare-one/connections/connect-apps\n\
        INF Requesting new quick Tunnel on trycloudflare.com...\n";
    assert_eq!(parse_tunnel_origin(started), None);
    let ready = format!("{started}INF |  https://quiet-tree.trycloudflare.com                |\n");
    assert_eq!(
        parse_tunnel_origin(&ready),
        Some("https://quiet-tree.trycloudflare.com".into())
    );
    let refused =
        r#"failed to request quick Tunnel: Post "https://api.trycloudflare.com/tunnel": timeout"#;
    assert_eq!(parse_tunnel_origin(refused), None);
}

#[test]
fn a_link_behind_the_email_pin_counts_as_up() {
    use dawsha_desktop::remote_health::asks_for_pin;
    let page = "https://login.trycloudflare.com/authorize?client=x";
    assert!(asks_for_pin(302, Some(page)));
    assert!(!asks_for_pin(200, Some(page)));
    assert!(!asks_for_pin(
        302,
        Some("https://login.trycloudflare.com.example.com/")
    ));
    assert!(!asks_for_pin(302, None));
}
