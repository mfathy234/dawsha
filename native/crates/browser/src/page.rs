//! What runs over the DevTools protocol: the picker in a world of its own, pictures of the page, and the console.
//! The answers come back to our own calls, never through anything the page can write to.

use crate::windows::publish;
use crate::{clip_element, read_picked_element, BrowserEvent, PaneId, Picked, PickedElement};
use base64::Engine;
use dawsha_winsafe::webview::{call_devtools, on_devtools_event, ICoreWebView2};
use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const PICKER: &str = include_str!("picker.js");
const PICK_FAILED: &str = "Could not pick that element. Try again after the page has loaded.";
const EVENTS_PER_SECOND: u32 = 20;

/// The pick in progress: its generation, and the world its script waits in.
#[derive(Default)]
pub(crate) struct Pick {
    generation: Cell<u64>,
    world: Cell<Option<i64>>,
}

impl Pick {
    /// Makes the running pick's answer stale and takes its highlight off the page.
    pub(crate) fn cancel(&self, webview: &ICoreWebView2) {
        self.generation.set(self.generation.get().wrapping_add(1));
        if let Some(world) = self.world.take() {
            let params =
                json!({ "expression": "window.__dawshaCancelPick?.()", "contextId": world });
            // A page that has gone has no highlight left to remove.
            call(webview, "Runtime.evaluate", params, |_| {});
        }
    }
}

fn call(
    webview: &ICoreWebView2,
    method: &str,
    params: Value,
    then: impl FnOnce(Result<Value, String>) + 'static,
) {
    let then = Rc::new(Cell::new(Some(then)));
    let answer = Rc::clone(&then);
    let sent = call_devtools(
        webview,
        method,
        &params.to_string(),
        Box::new(move |json| {
            if let Some(then) = answer.take() {
                then(json.and_then(|json| {
                    serde_json::from_str(&json).map_err(|error| error.to_string())
                }));
            }
        }),
    );
    if let Err(error) = sent {
        if let Some(then) = then.take() {
            then(Err(error));
        }
    }
}

struct Job {
    id: PaneId,
    webview: ICoreWebView2,
    pick: Rc<Pick>,
    request: u64,
    generation: u64,
}

impl Job {
    fn stale(&self) -> bool {
        self.pick.generation.get() != self.generation
    }

    fn end(&self, result: Result<Option<Box<Picked>>, String>) {
        self.pick.world.set(None);
        let result = if self.stale() { Ok(None) } else { result };
        publish(self.id, BrowserEvent::Picked(self.request, result));
    }

    /// Calls the next step, ending the pick if the protocol fails or the pick was cancelled meanwhile.
    fn step(self, method: &str, params: Value, then: impl FnOnce(Job, Value) + 'static) {
        let webview = self.webview.clone();
        call(&webview, method, params, move |answer| match answer {
            Ok(answer) if !self.stale() => then(self, answer),
            _ => self.end(Err(PICK_FAILED.to_string())),
        });
    }
}

/// Runs the picker; its answer arrives as [`BrowserEvent::Picked`].
pub(crate) fn pick(id: PaneId, webview: ICoreWebView2, pick: Rc<Pick>, request: u64) {
    pick.cancel(&webview);
    let job = Job {
        id,
        webview,
        request,
        generation: pick.generation.get(),
        pick,
    };
    job.step("Page.getFrameTree", json!({}), |job, tree| {
        let frame = tree["frameTree"]["frame"]["id"].clone();
        let params = json!({ "frameId": frame, "worldName": "dawsha-picker" });
        job.step("Page.createIsolatedWorld", params, |job, world| {
            let Some(world) = world["executionContextId"].as_i64() else {
                return job.end(Err(PICK_FAILED.to_string()));
            };
            job.pick.world.set(Some(world));
            let params = json!({
                "expression": PICKER,
                "contextId": world,
                "awaitPromise": true,
                "returnByValue": true,
            });
            job.step("Runtime.evaluate", params, |job, answer| {
                if answer.get("exceptionDetails").is_some() {
                    return job.end(Err(PICK_FAILED.to_string()));
                }
                match &answer["result"]["value"] {
                    Value::Null => job.end(Ok(None)),
                    value => match read_picked_element(value) {
                        Ok(element) => picture(job, element),
                        Err(error) => job.end(Err(error)),
                    },
                }
            });
        });
    });
}

fn picture(job: Job, element: PickedElement) {
    job.step("Page.getLayoutMetrics", json!({}), move |job, metrics| {
        let view = &metrics["cssVisualViewport"];
        let size = |key: &str| view[key].as_f64().unwrap_or(0.0);
        let Some(clip) = clip_element(element.bounds, size("clientWidth"), size("clientHeight"))
        else {
            return job.end(Err(
                "That element is outside the visible page. Scroll to it and try again.".to_string(),
            ));
        };
        // The clip is measured from the top of the document, the element from the top of the view.
        let params = json!({ "format": "png", "clip": {
            "x": clip.x + size("pageX"), "y": clip.y + size("pageY"),
            "width": clip.width, "height": clip.height, "scale": 1,
        }});
        job.step(
            "Page.captureScreenshot",
            params,
            move |job, shot| match png(&shot) {
                Ok(png) => job.end(Ok(Some(Box::new(Picked { element, png })))),
                Err(error) => job.end(Err(error)),
            },
        );
    });
}

fn png(answer: &Value) -> Result<Vec<u8>, String> {
    answer["data"]
        .as_str()
        .and_then(|data| base64::engine::general_purpose::STANDARD.decode(data).ok())
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| "The page has nothing to capture yet.".to_string())
}

/// Takes a picture of the visible page; it arrives as [`BrowserEvent::Captured`].
pub(crate) fn screenshot(id: PaneId, webview: &ICoreWebView2, request: u64) {
    call(
        webview,
        "Page.captureScreenshot",
        json!({ "format": "png" }),
        move |answer| {
            let result = answer
                .map_err(|_| "The page has nothing to capture yet.".to_string())
                .and_then(|answer| png(&answer));
            publish(id, BrowserEvent::Captured(request, result));
        },
    );
}

fn argument(value: &Value) -> String {
    match &value["value"] {
        Value::String(text) => text.clone(),
        Value::Null => value["unserializableValue"]
            .as_str()
            .or_else(|| value["description"].as_str())
            .or_else(|| value["subtype"].as_str())
            .or_else(|| value["type"].as_str())
            .unwrap_or_default()
            .to_string(),
        other => other.to_string(),
    }
}

fn located(message: &str, url: Option<&str>, line: Option<u64>) -> String {
    format!(
        "{message} ({}:{})",
        url.filter(|url| !url.is_empty()).unwrap_or("page"),
        line.unwrap_or(0)
    )
}

/// The protocol counts lines from zero.
fn line_of(frame: &Value) -> Option<u64> {
    frame["lineNumber"]
        .as_u64()
        .map(|line| line.saturating_add(1))
}

fn console_line(event: &str, params: &Value) -> Option<String> {
    match event {
        "Runtime.consoleAPICalled" => {
            if !matches!(params["type"].as_str(), Some("error" | "assert")) {
                return None;
            }
            let message = params["args"]
                .as_array()?
                .iter()
                .map(argument)
                .collect::<Vec<_>>()
                .join(" ");
            let frame = &params["stackTrace"]["callFrames"][0];
            Some(located(&message, frame["url"].as_str(), line_of(frame)))
        }
        "Runtime.exceptionThrown" => {
            let details = &params["exceptionDetails"];
            let message = details["exception"]["description"]
                .as_str()
                .and_then(|text| text.lines().next())
                .map(|text| format!("Uncaught {text}"))
                .or_else(|| details["text"].as_str().map(str::to_string))?;
            Some(located(&message, details["url"].as_str(), line_of(details)))
        }
        _ => {
            let entry = &params["entry"];
            if entry["level"].as_str() != Some("error") {
                return None;
            }
            Some(located(
                entry["text"].as_str()?,
                entry["url"].as_str(),
                line_of(entry),
            ))
        }
    }
}

/// Lets at most a handful of lines a second through, so a page that logs in a loop cannot flood the window.
fn allowed(rate: &RefCell<(Instant, u32)>) -> bool {
    let mut rate = rate.borrow_mut();
    if rate.0.elapsed() >= Duration::from_secs(1) {
        *rate = (Instant::now(), 0);
    }
    rate.1 = rate.1.saturating_add(1);
    rate.1 <= EVENTS_PER_SECOND
}

/// Reports the page's console errors, read by the engine, so nothing is added to the page.
pub(crate) fn watch_console(id: PaneId, webview: &ICoreWebView2) -> Result<(), String> {
    let rate = Rc::new(RefCell::new((Instant::now(), 0)));
    for event in [
        "Runtime.consoleAPICalled",
        "Runtime.exceptionThrown",
        "Log.entryAdded",
    ] {
        let rate = Rc::clone(&rate);
        on_devtools_event(
            webview,
            event,
            Box::new(move |json| {
                let line = serde_json::from_str(&json)
                    .ok()
                    .and_then(|params| console_line(event, &params));
                if let Some(line) = line.filter(|_| allowed(&rate)) {
                    let line = line.chars().take(500).collect();
                    publish(id, BrowserEvent::ConsoleError(line));
                }
            }),
        )?;
    }
    for method in ["Page.enable", "Runtime.enable", "Log.enable"] {
        let done = move |answer: Result<String, String>| {
            if answer.is_err() {
                let line = "Console errors cannot be read from this page.".to_string();
                publish(id, BrowserEvent::ConsoleError(line));
            }
        };
        call_devtools(webview, method, "{}", Box::new(done))?;
    }
    Ok(())
}
