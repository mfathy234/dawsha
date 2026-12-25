//! The loopback server: routes, the host and origin gate, rate limits and the embedded page.

use crate::api;
use crate::api_control;
use crate::streams;
use crate::{Device, RemoteAuth, RemoteState};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::json;
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::watch;

const COOKIE: &str = "dawsha_remote";
const MAX_BODY: usize = 16 * 1024;
const IMMUTABLE: &str = "public, max-age=31536000, immutable";
const SCRIPT: &str = "text/javascript; charset=utf-8";

type Rates = HashMap<(String, &'static str), (Instant, u16)>;

#[derive(Clone)]
pub(crate) struct Context {
    pub(crate) auth: RemoteAuth,
    pub(crate) state: Arc<dyn RemoteState>,
    pub(crate) host: watch::Receiver<Option<String>>,
    pub(crate) stopped: watch::Receiver<bool>,
    pub(crate) outputs: Arc<AtomicUsize>,
    pub(crate) approvals: Arc<AtomicUsize>,
    rates: Arc<Mutex<Rates>>,
}

impl Context {
    /// The device and token of a request that carries a live pairing cookie.
    pub(crate) fn authorized(&self, headers: &HeaderMap) -> Result<(String, Device), Response> {
        cookie(headers)
            .and_then(|token| {
                let device = self.auth.authorize(&token)?;
                Some((token, device))
            })
            .ok_or_else(|| {
                error(
                    StatusCode::UNAUTHORIZED,
                    "Pair this browser with Dawsha to continue.",
                )
            })
    }

    /// Counts one operation of one device against its limit per minute.
    pub(crate) fn rate(
        &self,
        device: &str,
        operation: &'static str,
        limit: u16,
    ) -> Result<(), Response> {
        let now = Instant::now();
        let allowed = self.rates.lock().is_ok_and(|mut rates| {
            let entry = rates
                .entry((device.to_owned(), operation))
                .or_insert((now, 0));
            if now.duration_since(entry.0) >= Duration::from_secs(60) {
                *entry = (now, 0);
            }
            let allowed = entry.1 < limit;
            if allowed {
                entry.1 += 1;
            }
            allowed
        });
        if allowed {
            Ok(())
        } else {
            Err(error(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many requests. Try again shortly.",
            ))
        }
    }

    /// Runs a call into the window on a thread that may block.
    pub(crate) async fn call<T: Send + 'static>(
        &self,
        run: impl FnOnce(&dyn RemoteState) -> T + Send + 'static,
    ) -> Result<T, Response> {
        let state = self.state.clone();
        tokio::task::spawn_blocking(move || run(state.as_ref()))
            .await
            .map_err(|_| {
                error(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "The Dawsha window is unavailable.",
                )
            })
    }
}

/// Running loopback server and its bound address.
pub struct RemoteServer {
    /// The address clients can connect to on this machine.
    pub address: SocketAddr,
    host: watch::Sender<Option<String>>,
    stop: watch::Sender<bool>,
}

impl RemoteServer {
    /// Starts a server on a loopback address. It answers 503 until a tunnel origin is set.
    pub async fn start(
        address: SocketAddr,
        auth: RemoteAuth,
        state: Arc<dyn RemoteState>,
    ) -> Result<Self, String> {
        if !address.ip().is_loopback() {
            return Err("Remote access can only bind to a loopback address.".to_owned());
        }
        let listener = TcpListener::bind(address).await.map_err(|error| {
            if error.kind() == std::io::ErrorKind::AddrInUse {
                "The remote access port is already in use. Close the other server or choose another port."
                    .to_owned()
            } else {
                "The remote access server could not start.".to_owned()
            }
        })?;
        let bound = listener
            .local_addr()
            .map_err(|_| "The remote access address is unavailable.".to_owned())?;
        let (host, host_changes) = watch::channel(None);
        let (stop, stopped) = watch::channel(false);
        let context = Context {
            auth,
            state,
            host: host_changes,
            stopped: stopped.clone(),
            outputs: Arc::default(),
            approvals: Arc::default(),
            rates: Arc::default(),
        };
        let app = router(context);
        let mut shutdown = stopped;
        tokio::spawn(async move {
            let _ = axum::serve(listener, app)
                .with_graceful_shutdown(async move {
                    let _ = shutdown.wait_for(|stop| *stop).await;
                })
                .await;
        });
        Ok(Self {
            address: bound,
            host,
            stop,
        })
    }

    /// Sets the only tunnel the server answers to, both its host and its origin; None closes it.
    pub fn set_tunnel_origin(&self, origin: Option<&str>) {
        let host = origin
            .and_then(|origin| origin.strip_prefix("https://"))
            .filter(|host| !host.is_empty())
            .map(str::to_ascii_lowercase);
        self.host.send_if_modified(|current| {
            let changed = *current != host;
            *current = host;
            changed
        });
    }

    /// Stops accepting requests and ends every open socket.
    pub fn stop(&mut self) {
        let _ = self.stop.send(true);
    }
}

impl Drop for RemoteServer {
    fn drop(&mut self) {
        self.stop();
    }
}

fn router(context: Context) -> Router {
    Router::new()
        .route("/dawsha", get(redirect))
        .route("/dawsha/", get(page))
        .route("/dawsha/sw.js", get(service_worker))
        .route("/dawsha/assets/remote-p7Zz5caD.js", get(remote_js))
        .route("/dawsha/assets/remoteChat-CABy6T2u.js", get(chat_js))
        .route("/dawsha/assets/remotePairing-Or8lZu0T.js", get(pairing_js))
        .route("/dawsha/assets/remote-C5QVmHdM.css", get(remote_css))
        .route("/dawsha/orchestrator.js", get(orchestrator_js))
        .route("/dawsha/orchestrator.css", get(orchestrator_css))
        .route("/dawsha/api/health", get(health))
        .route(
            "/dawsha/api/orchestrator",
            get(api_control::orchestrator).post(api_control::orchestrator_do),
        )
        .route("/dawsha/api/pair", post(api::pair))
        .route("/dawsha/api/logout", post(api::logout))
        .route("/dawsha/api/state", get(api::snapshot))
        .route("/dawsha/api/chat", get(api::read_chat))
        .route("/dawsha/api/chat/send", post(api::send_chat))
        .route("/dawsha/api/terminal/input", post(api_control::input))
        .route("/dawsha/api/terminal/resize", post(api_control::resize))
        .route("/dawsha/api/session", post(api_control::start))
        .route("/dawsha/api/session/stop", post(api_control::stop))
        .route("/dawsha/api/approvals", get(api_control::approvals))
        .route("/dawsha/api/approvals/answer", post(api_control::answer))
        .route("/dawsha/api/terminal/output", get(streams::output))
        .route("/dawsha/api/approvals/stream", get(streams::approvals))
        .fallback(not_found)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn_with_state(context.clone(), gate))
        .with_state(context)
}

/// Refuses every request that is not addressed to the current tunnel from its own page.
async fn gate(State(context): State<Context>, request: Request, next: Next) -> Response {
    let host = context.host.borrow().clone();
    match refusal(host.as_deref(), request.method(), request.headers()) {
        Some(refusal) => refusal,
        None => next.run(request).await,
    }
}

fn refusal(host: Option<&str>, method: &Method, headers: &HeaderMap) -> Option<Response> {
    let Some(host) = host else {
        return Some(error(
            StatusCode::SERVICE_UNAVAILABLE,
            "Cloudflare Quick Tunnel is not ready.",
        ));
    };
    let text = |value: &HeaderValue| value.to_str().ok().map(str::to_ascii_lowercase);
    let named = headers.get(header::HOST).and_then(text);
    if named.is_none_or(|named| named != host && named != format!("{host}:443")) {
        return Some(error(StatusCode::FORBIDDEN, "This host is not allowed."));
    }
    match headers.get(header::ORIGIN) {
        Some(origin) if origin.to_str().ok() != Some(format!("https://{host}").as_str()) => {
            Some(error(StatusCode::FORBIDDEN, "This origin is not allowed."))
        }
        None if method != Method::GET => Some(error(
            StatusCode::FORBIDDEN,
            "A same-origin request is required.",
        )),
        _ => None,
    }
}

fn asset(
    context: &Context,
    body: &'static [u8],
    content_type: &'static str,
    cache: &'static str,
) -> Response {
    let host = context.host.borrow().clone().unwrap_or_default();
    let mut response = body.into_response();
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    if let Ok(policy) = HeaderValue::from_str(&format!("default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; connect-src 'self' wss://{host}; img-src 'self' data:; font-src 'self'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'")) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    harden(headers);
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

fn harden(headers: &mut HeaderMap) {
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
}

async fn redirect() -> Response {
    (
        StatusCode::PERMANENT_REDIRECT,
        [
            (header::LOCATION, "/dawsha/"),
            (header::CACHE_CONTROL, "no-store"),
        ],
    )
        .into_response()
}

async fn page(State(context): State<Context>) -> Response {
    let body = include_bytes!("../client/remote.html");
    asset(&context, body, "text/html; charset=utf-8", "no-store")
}

async fn service_worker(State(context): State<Context>) -> Response {
    let body = include_bytes!("../assets/remote-sw.js");
    let mut response = asset(&context, body, SCRIPT, "no-cache");
    let headers = response.headers_mut();
    headers.insert(
        "service-worker-allowed",
        HeaderValue::from_static("/dawsha/"),
    );
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; connect-src 'self'"),
    );
    response
}

async fn remote_js(State(context): State<Context>) -> Response {
    let body = include_bytes!("../client/assets/remote-p7Zz5caD.js");
    asset(&context, body, SCRIPT, IMMUTABLE)
}

async fn chat_js(State(context): State<Context>) -> Response {
    let body = include_bytes!("../client/assets/remoteChat-CABy6T2u.js");
    asset(&context, body, SCRIPT, IMMUTABLE)
}

async fn pairing_js(State(context): State<Context>) -> Response {
    let body = include_bytes!("../client/assets/remotePairing-Or8lZu0T.js");
    asset(&context, body, SCRIPT, IMMUTABLE)
}

async fn remote_css(State(context): State<Context>) -> Response {
    let body = include_bytes!("../client/assets/remote-C5QVmHdM.css");
    asset(&context, body, "text/css; charset=utf-8", IMMUTABLE)
}

async fn orchestrator_js(State(context): State<Context>) -> Response {
    let body = include_bytes!("../assets/remote-orchestrator.js");
    asset(&context, body, SCRIPT, "no-cache")
}

async fn orchestrator_css(State(context): State<Context>) -> Response {
    let body = include_bytes!("../assets/remote-orchestrator.css");
    asset(&context, body, "text/css; charset=utf-8", "no-cache")
}

async fn health() -> Response {
    reply(json!({"ok":true,"app":"dawsha"}))
}

async fn not_found() -> Response {
    error(StatusCode::NOT_FOUND, "Not found.")
}

fn cookie(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::COOKIE)?
        .to_str()
        .ok()?
        .split(';')
        .find_map(|part| {
            let (name, value) = part.trim().split_once('=')?;
            (name == COOKIE).then(|| value.to_owned())
        })
}

/// A JSON answer that browsers neither cache nor sniff.
pub(crate) fn reply(value: serde_json::Value) -> Response {
    let mut response = Json(value).into_response();
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    harden(headers);
    response
}

pub(crate) fn error(status: StatusCode, message: &str) -> Response {
    let mut response = reply(json!({"error":message}));
    *response.status_mut() = status;
    response
}
