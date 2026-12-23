use dawsha_http::{fetch_oauth_token, SecretProvider};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct MemorySecrets(Arc<Mutex<BTreeMap<(String, String), String>>>);
impl SecretProvider for MemorySecrets {
    fn get(&self, scope: &str, key: &str) -> Result<Option<String>, String> {
        Ok(self
            .0
            .lock()
            .map_err(|_| "secret store unavailable")?
            .get(&(scope.into(), key.into()))
            .cloned())
    }
    fn set(&self, scope: &str, key: &str, value: &str) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "secret store unavailable")?
            .insert((scope.into(), key.into()), value.into());
        Ok(())
    }
}

#[test]
fn oauth_fetch_stores_token_without_returning_it_or_logging_it() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("local listener");
    let address = listener.local_addr().expect("local address");
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("local request");
        use std::io::{Read, Write};
        let mut request = [0; 4096];
        let _ = stream.read(&mut request);
        let body = "{\"access_token\":\"never-return-this\",\"refresh_token\":\"refresh-private\",\"expires_in\":3600}";
        let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
        stream
            .write_all(response.as_bytes())
            .expect("local response");
    });
    let store = MemorySecrets::default();
    let result = fetch_oauth_token(
        &format!("http://{address}/token"),
        &[],
        "environment",
        "access",
        &store,
    )
    .expect("token fetched");
    assert_eq!(result.expires_in_sec, Some(3600));
    assert_eq!(
        store
            .get("environment", "access")
            .expect("secret read")
            .as_deref(),
        Some("never-return-this")
    );
    assert_eq!(
        store
            .get("environment", "access_refresh_token")
            .expect("refresh read")
            .as_deref(),
        Some("refresh-private")
    );
    server.join().expect("local server thread");
}
