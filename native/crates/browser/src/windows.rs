//! WebView2 child controls. Every value in this module stays on the iced window thread.

use crate::{BrowserEvent, Operation, PaneId, WebViewControl};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use wry::raw_window_handle::HasWindowHandle;
use wry::{NewWindowResponse, PermissionResponse, WebContext, WebView, WebViewBuilder};

struct Entry {
    view: WebView,
    _context: WebContext,
}

thread_local! {
    static VIEWS: RefCell<HashMap<PaneId, Entry>> = RefCell::new(HashMap::new());
}

fn publish(
    events: &tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)>,
    id: PaneId,
    event: BrowserEvent,
) {
    if let Err(error) = events.send((id, event)) {
        eprintln!("Browser page event could not reach the desktop: {error}");
    }
}

/// Builds a sandboxed WebView2 child with its own caller-selected profile folder.
pub(super) fn create<W: HasWindowHandle>(
    id: PaneId,
    window: &W,
    profile: &Path,
    events: tokio::sync::broadcast::Sender<(PaneId, BrowserEvent)>,
) -> Result<(), String> {
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        if views.contains_key(&id) {
            return Err("The browser pane is already open.".to_string());
        }
        let mut context = WebContext::new(Some(profile.to_path_buf()));
        let navigation_events = events.clone();
        let title_events = events.clone();
        let ipc_events = events.clone();
        let popup_events = events.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut context)
            .with_url("about:blank")
            .with_visible(false)
            .with_devtools(true)
            .with_permission_handler(|_| {
                if crate::permission_allowed() {
                    PermissionResponse::Allow
                } else {
                    PermissionResponse::Deny
                }
            })
            .with_navigation_handler(move |url| {
                let allowed = crate::is_web_url(&url);
                if allowed {
                    publish(&navigation_events, id, BrowserEvent::Navigating(url));
                }
                allowed
            })
            .with_new_window_req_handler(move |url, _| {
                if crate::popup_url_allowed(&url) {
                    publish(&popup_events, id, BrowserEvent::ExternalLink(url));
                }
                NewWindowResponse::Deny
            })
            .with_download_started_handler(|_, _| false)
            .with_document_title_changed_handler(move |title| {
                publish(&title_events, id, BrowserEvent::Title(title));
            })
            .with_ipc_handler(move |request| {
                if let Some(message) = request.body().strip_prefix("dawsha-console-error:") {
                    let line: String = message.chars().take(500).collect();
                    publish(&ipc_events, id, BrowserEvent::ConsoleError(line));
                } else if let Some(message) = request.body().strip_prefix("dawsha-pick:") {
                    if let Some((request, value)) = message.split_once(':') {
                        if let Ok(request) = request.parse::<u64>() {
                            let line: String = value.chars().take(16_384).collect();
                            publish(&ipc_events, id, BrowserEvent::Picked(request, line));
                        }
                    }
                }
            })
            .with_initialization_script(CONSOLE_BRIDGE);
        let view = builder
            .build_as_child(window)
            .map_err(|error| {
                let detail = error.to_string();
                if detail.to_lowercase().contains("webview2")
                    || detail.to_lowercase().contains("runtime")
                {
                    "The WebView2 runtime is not available. Install it from https://developer.microsoft.com/microsoft-edge/webview2/.".to_string()
                } else {
                    format!("Could not start the browser: {detail}")
                }
            })?;
        views.insert(
            id,
            Entry {
                _context: context,
                view,
            },
        );
        Ok(())
    })
}

/// Applies a WebView command from the event-loop callback that owns the handle.
pub(super) fn operate(id: PaneId, operation: Operation) -> Result<Option<String>, String> {
    VIEWS.with(|views| {
        let mut views = views.borrow_mut();
        if operation == Operation::Close {
            return views
                .remove(&id)
                .map(|_| None)
                .ok_or_else(|| "The browser is not open.".to_string());
        }
        let entry = views
            .get_mut(&id)
            .ok_or_else(|| "The browser is not open.".to_string())?;
        entry.view.perform(operation)
    })
}

const CONSOLE_BRIDGE: &str = r#"(() => {
  const post = message => {
    try { window.ipc.postMessage('dawsha-console-error:' + message); } catch (_) {}
  };
  const original = console.error.bind(console);
  console.error = (...values) => {
    original(...values);
    post(values.map(String).join(' '));
  };
  window.addEventListener('error', event => post(String(event.message || 'Page script failed')));
  window.addEventListener('unhandledrejection', event => post(String(event.reason || 'Unhandled page rejection')));
})()"#;

pub(super) const PICKER_SCRIPT: &str = r#"(() => {
  const request = __REQUEST__;
  window.__dawshaPickerCancel?.();
  const overlay = document.createElement('div');
  overlay.style.cssText = 'all:initial;position:fixed;pointer-events:none;z-index:2147483647;outline:2px solid Highlight;outline-offset:-2px;background:transparent;display:none';
  document.documentElement.append(overlay);
  const compact = value => String(value || '').replace(/\s+/g, ' ').trim().slice(0, 500);
  const selector = element => {
    const tag = element.localName;
    if (element.id) return tag + '#' + CSS.escape(element.id);
    const classes = Array.from(element.classList).slice(0, 3).map(name => '.' + CSS.escape(name)).join('');
    return tag + classes;
  };
  const cleanup = () => {
    document.removeEventListener('mousemove', move, true);
    document.removeEventListener('click', click, true);
    document.removeEventListener('keydown', key, true);
    overlay.remove();
    delete window.__dawshaPickerCancel;
  };
  const finish = element => {
    cleanup();
    if (!element) { window.ipc.postMessage('dawsha-pick:' + request + ':null'); return; }
    const rect = element.getBoundingClientRect();
    const label = element.getAttribute('aria-label') || element.getAttribute('title') || element.textContent;
    const data = { tag: element.localName, id: compact(element.id), classes: Array.from(element.classList).slice(0, 20), name: compact(label), text: compact(element.textContent), selector: selector(element), bounds: { x: rect.x, y: rect.y, width: rect.width, height: rect.height } };
    window.ipc.postMessage('dawsha-pick:' + request + ':' + JSON.stringify(data));
  };
  const move = event => { if (!event.isTrusted || !(event.target instanceof Element)) return; const rect = event.target.getBoundingClientRect(); Object.assign(overlay.style, { display: 'block', left: rect.x + 'px', top: rect.y + 'px', width: rect.width + 'px', height: rect.height + 'px' }); };
  const click = event => { if (!event.isTrusted) return; event.preventDefault(); event.stopImmediatePropagation(); finish(event.target instanceof Element ? event.target : null); };
  const key = event => { if (!event.isTrusted) return; if (event.key === 'Escape') { event.preventDefault(); event.stopImmediatePropagation(); finish(null); } else if (event.key === 'Enter' && document.activeElement instanceof Element) { event.preventDefault(); event.stopImmediatePropagation(); finish(document.activeElement); } };
  window.__dawshaPickerCancel = () => finish(null);
  document.addEventListener('mousemove', move, true);
  document.addEventListener('click', click, true);
  document.addEventListener('keydown', key, true);
})()"#;

pub(super) const CANCEL_PICKER_SCRIPT: &str = "window.__dawshaPickerCancel?.()";
