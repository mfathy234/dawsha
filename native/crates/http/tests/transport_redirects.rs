use dawsha_http::{send_http, send_http_cancellable};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::AtomicBool;

#[test]
fn redirects_apply_post_method_rules_and_enforce_the_count() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let address = listener.local_addr().expect("listener address");
    let server = std::thread::spawn(move || {
        for _ in 0..5 {
            let (mut stream, _) = listener.accept().expect("request accepted");
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                let count = stream.read(&mut chunk).expect("request read");
                if count == 0 {
                    break;
                }
                request.extend_from_slice(&chunk[..count]);
                let text = String::from_utf8_lossy(&request);
                if let Some(end) = text.find("\r\n\r\n") {
                    let body_length = text[..end]
                        .lines()
                        .find_map(|header| {
                            header
                                .strip_prefix("content-length:")
                                .or_else(|| header.strip_prefix("Content-Length:"))
                                .and_then(|value| value.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if request.len() >= end + 4 + body_length {
                        break;
                    }
                }
            }
            let line = String::from_utf8_lossy(&request)
                .lines()
                .next()
                .unwrap_or("")
                .to_owned();
            let (status, location) = if line.starts_with("POST /post302") {
                (302, "/end302")
            } else if line.starts_with("POST /post307") {
                (307, "/end307")
            } else if line.starts_with("POST /limit") {
                (302, "/limit-again")
            } else {
                (200, "")
            };
            if status == 200 {
                stream
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                    )
                    .expect("response written");
            } else {
                stream.write_all(format!("HTTP/1.1 {status} Redirect\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes()).expect("redirect written");
            }
        }
    });
    let make_request = |path: &str, max_redirects: usize| serde_json::json!({"method":"POST","url":format!("http://{address}{path}"),"headers":[],"params":[],"body":{"type":"raw","text":"payload"},"auth":{"type":"none"},"settings":{"followRedirects":true,"maxRedirects":max_redirects}});

    let post_302 = send_http(&make_request("/post302", 2), 1024, None).expect("302 response");
    assert_eq!(post_302["sent"]["method"], "GET");
    let post_307 = send_http(&make_request("/post307", 2), 1024, None).expect("307 response");
    assert_eq!(post_307["sent"]["method"], "POST");
    let over_limit = send_http(&make_request("/limit", 0), 1024, None);
    assert!(over_limit.is_err());
    server.join().expect("server thread");
}

#[test]
fn a_pre_cancelled_request_does_not_open_a_connection() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let address = listener.local_addr().expect("listener address");
    listener
        .set_nonblocking(true)
        .expect("nonblocking listener");
    let request = serde_json::json!({"method":"GET","url":format!("http://{address}/"),"headers":[],"params":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{}});
    let cancelled = AtomicBool::new(true);
    let result = send_http_cancellable(&request, 1024, None, Some(&cancelled));
    assert!(result.is_err());
    assert!(listener.accept().is_err());
}

#[test]
fn deflate_response_is_decompressed_before_returning_text() {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder
        .write_all("مرحبا".as_bytes())
        .expect("deflate input");
    let compressed = encoder.finish().expect("compressed output");
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let address = listener.local_addr().expect("listener address");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("request accepted");
        let mut request = [0u8; 1024];
        let _ = stream.read(&mut request);
        write!(stream, "HTTP/1.1 200 OK\r\nContent-Encoding: deflate\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", compressed.len()).expect("response headers");
        stream.write_all(&compressed).expect("compressed response");
    });
    let request = serde_json::json!({"method":"GET","url":format!("http://{address}/"),"headers":[],"params":[],"body":{"type":"none"},"auth":{"type":"none"},"settings":{}});
    let response = send_http(&request, 1024, None).expect("request succeeds");
    assert_eq!(response["bodyText"], "مرحبا");
    server.join().expect("server thread");
}
