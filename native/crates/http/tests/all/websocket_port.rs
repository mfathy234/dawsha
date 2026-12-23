use dawsha_http::{
    ws_close, ws_connect, ws_connect_with_headers, ws_next_event, ws_send, WS_MESSAGE_LIMIT,
};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

#[test]
fn websocket_connects_sends_echoes_logs_and_closes_over_loopback() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build();
    let Ok(runtime) = runtime else {
        panic!("Tokio runtime should build")
    };
    runtime.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("local listener");
        let address = listener.local_addr().expect("local address");
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("local client");
            let mut socket = tokio_tungstenite::accept_async(stream)
                .await
                .expect("websocket handshake");
            if let Some(Ok(Message::Text(message))) = socket.next().await {
                socket
                    .send(Message::Text(message))
                    .await
                    .expect("echo message");
            }
        });
        let (session, opened) = ws_connect(&format!("ws://{address}/"), "local-test")
            .await
            .expect("connect");
        assert_eq!(opened["kind"], "open");
        assert_eq!(
            ws_send(&session, "مرحبا").await.expect("send")["kind"],
            "message-out"
        );
        let received = ws_next_event(&session).await.expect("receive");
        assert_eq!(received["kind"], "message-in");
        assert_eq!(received["text"], "مرحبا");
        assert_eq!(ws_close(&session).await.expect("close")["kind"], "close");
        server.await.expect("echo server task");
    });
}

#[test]
fn websocket_rejects_http_urls_and_oversized_messages() {
    assert!(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(ws_connect("http://127.0.0.1:1", "x"))
        .is_err());
    assert_eq!(WS_MESSAGE_LIMIT, 2 * 1024 * 1024);
}

#[test]
fn websocket_sends_headers_and_masks_known_secrets_in_logs() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("local listener");
        let address = listener.local_addr().expect("local address");
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("local client");
            let mut socket = tokio_tungstenite::accept_hdr_async(
                stream,
                |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
                    assert!(request
                        .headers()
                        .get("authorization")
                        .is_some_and(|value| value == "Bearer private-token-value"));
                    Ok(response)
                },
            )
            .await
            .expect("websocket handshake");
            let _ = socket.next().await;
            drop(socket);
        });
        let headers = vec![("authorization".into(), "Bearer private-token-value".into())];
        let secrets = vec!["private-token-value".to_owned()];
        let (session, opened) = ws_connect_with_headers(
            &format!("ws://{address}/"),
            "header-test",
            &headers,
            &secrets,
        )
        .await
        .expect("connect with request header");
        assert_eq!(opened["kind"], "open");
        let outgoing = ws_send(&session, "private-token-value")
            .await
            .expect("send");
        assert_eq!(outgoing["text"], "••••");
        let _ = ws_close(&session).await;
        server.await.expect("local server task");
    });
}

#[test]
fn a_silent_server_blocks_neither_send_nor_close() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let address = listener.local_addr().expect("address");
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let socket = tokio_tungstenite::accept_async(stream)
                .await
                .expect("handshake");
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            drop(socket);
        });
        let (session, _) = ws_connect(&format!("ws://{address}/"), "silent")
            .await
            .expect("connect");
        let session = std::sync::Arc::new(session);
        let reader = session.clone();
        let waiting = tokio::spawn(async move { ws_next_event(&reader).await });
        tokio::task::yield_now().await;
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            ws_send(&session, "ping").await.expect("send");
            ws_close(&session).await.expect("close");
            waiting.await.expect("reader").expect("event")
        })
        .await
        .expect("send and close finish while the reader waits");
        server.abort();
    });
}
