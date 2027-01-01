//! Answers the requests of a preview. Files are read away from the main thread and handed over on it.

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{
    NSData, NSDictionary, NSHTTPURLResponse, NSOperationQueue, NSString, NSURL,
};
use objc2_web_kit::{WKURLSchemeHandler, WKURLSchemeTask, WKWebView};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::Arc;

/// One answer: its HTTP status, headers and body.
pub struct Answer {
    /// The HTTP status.
    pub status: u16,
    /// The headers.
    pub headers: Vec<(&'static str, String)>,
    /// The bytes.
    pub body: Vec<u8>,
}

/// Answers the request for an address. Called away from the main thread.
pub type Answers = Arc<dyn Fn(&str) -> Answer + Send + Sync>;

type Task = ProtocolObject<dyn WKURLSchemeTask>;

thread_local! {
    /// The tasks WebKit still waits for. A stopped task is taken out, since answering it raises an exception.
    static TASKS: RefCell<HashMap<u64, Retained<Task>>> = RefCell::default();
    static NEXT: Cell<u64> = const { Cell::new(0) };
}

pub(super) struct SchemeState(Answers);

impl SchemeState {
    pub(super) fn new(answers: Answers) -> Self {
        Self(answers)
    }
}

#[allow(unsafe_code)]
fn finish(id: u64, answer: Answer) {
    let Some(task) = TASKS.with(|tasks| tasks.borrow_mut().remove(&id)) else {
        return;
    };
    let names: Vec<_> = answer
        .headers
        .iter()
        .map(|(name, _)| NSString::from_str(name))
        .collect();
    let values: Vec<_> = answer
        .headers
        .iter()
        .map(|(_, value)| NSString::from_str(value))
        .collect();
    let names: Vec<&NSString> = names.iter().map(|name| &**name).collect();
    let headers = NSDictionary::from_retained_objects(&names, &values);
    // SAFETY: main-thread calls on a task WebKit still waits for, in the documented order.
    unsafe {
        let url = task.request().URL().unwrap_or_else(NSURL::new);
        let Some(response) = NSHTTPURLResponse::initWithURL_statusCode_HTTPVersion_headerFields(
            NSHTTPURLResponse::alloc(),
            &url,
            isize::from(answer.status.cast_signed()),
            None,
            Some(&headers),
        ) else {
            return;
        };
        task.didReceiveResponse(&response);
        task.didReceiveData(&NSData::with_bytes(&answer.body));
        task.didFinish();
    }
}

define_class!(
    // SAFETY: NSObject asks nothing of its subclasses, and there is no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DawshaPreviewScheme"]
    #[ivars = SchemeState]
    pub(super) struct Scheme;

    // SAFETY: NSObjectProtocol asks nothing more.
    #[allow(unsafe_code)]
    unsafe impl NSObjectProtocol for Scheme {}

    // SAFETY: both methods have the documented signatures; a stopped task is never answered.
    #[allow(unsafe_code)]
    unsafe impl WKURLSchemeHandler for Scheme {
        #[unsafe(method(webView:startURLSchemeTask:))]
        fn start(&self, _view: &WKWebView, task: &Task) {
            let id = NEXT.get();
            NEXT.set(id.wrapping_add(1));
            // SAFETY: a main-thread read of a live task.
            let url = unsafe { task.request() }
                .URL()
                .and_then(|url| url.absoluteString())
                .map(|url| url.to_string())
                .unwrap_or_default();
            TASKS.with(|tasks| tasks.borrow_mut().insert(id, objc2::Message::retain(task)));
            let answers = Arc::clone(&self.ivars().0);
            std::thread::spawn(move || {
                let answer = Cell::new(Some(answers(&url)));
                let hand_over = RcBlock::new(move || {
                    if let Some(answer) = answer.take() {
                        finish(id, answer);
                    }
                });
                // SAFETY: the block owns plain data that may move between threads, and the main queue runs it once.
                unsafe { NSOperationQueue::mainQueue().addOperationWithBlock(&hand_over) };
            });
        }

        #[unsafe(method(webView:stopURLSchemeTask:))]
        fn stop(&self, _view: &WKWebView, task: &Task) {
            TASKS.with(|tasks| {
                tasks
                    .borrow_mut()
                    .retain(|_, waiting| !std::ptr::eq(&**waiting, task));
            });
        }
    }
);

impl Scheme {
    #[allow(unsafe_code)]
    pub(super) fn new(mtm: MainThreadMarker, state: SchemeState) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(state);
        // SAFETY: `init` of NSObject takes nothing and returns the object it was given.
        unsafe { msg_send![super(this), init] }
    }
}
