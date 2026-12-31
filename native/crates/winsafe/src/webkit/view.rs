//! The web view itself, with what a page must not get: the context menu and dropped files.

use super::{Report, Signal};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSMenu, NSView};
use objc2_core_foundation::CGRect;
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

pub(super) struct ViewState {
    parent: Retained<NSView>,
    report: Report,
}

define_class!(
    // SAFETY: every override below keeps its superclass's signature, and there is no Drop.
    #[unsafe(super(WKWebView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DawshaPageView"]
    #[ivars = ViewState]
    pub(super) struct PageView;

    #[allow(unsafe_code)]
    impl PageView {
        #[unsafe(method(becomeFirstResponder))]
        fn become_first_responder(&self) -> bool {
            // SAFETY: the superclass's own method.
            let taken: bool = unsafe { msg_send![super(self), becomeFirstResponder] };
            if taken {
                (self.ivars().report)(Signal::Focused);
            }
            taken
        }

        #[unsafe(method(registerForDraggedTypes:))]
        fn register_for_dragged_types(&self, _types: &AnyObject) {}

        #[unsafe(method(willOpenMenu:withEvent:))]
        fn will_open_menu(&self, menu: &NSMenu, _event: &NSEvent) {
            menu.removeAllItems();
        }

        /// macOS offers a Command key to every view. The page gets it only while it has the keyboard.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            // SAFETY: the superclass's own method.
            self.holds_keyboard() && unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }

        /// A Command key comes here once the page has left it: first the edit commands, then the window's own shortcuts.
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            if !self.edited(event) {
                // SAFETY: the superclass's own method. It hands on a key that the page has already left.
                unsafe { msg_send![super(self), keyDown: event] }
            }
        }

        /// WebKit asks the views around the page whether they know a command, to learn if a key is still free. The view
        /// under the page says yes to all of them and does nothing, so only the window is asked. This is WebKit's own
        /// method; without it, Command+C and the like would be lost in the page.
        #[unsafe(method(_web_superDoCommandBySelector:))]
        fn ask_around(&self, command: Sel) {
            if let Some(window) = self.window() {
                // SAFETY: every responder has this method, and WebKit gives it a command's name.
                unsafe { msg_send![&*window, doCommandBySelector: command] }
            }
        }

        /// The window hears of the modifier keys too, or it would think Command is still held.
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            // SAFETY: the superclass's own method.
            unsafe { msg_send![super(self), flagsChanged: event] }
            self.ivars().parent.flagsChanged(event);
        }
    }
);

/// The edit command of a Command key. An app with an Edit menu gets these from it; Dawsha has none.
fn edit_command(event: &NSEvent) -> Option<Sel> {
    let flags = event.modifierFlags();
    if !flags.contains(NSEventModifierFlags::Command)
        || flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option)
    {
        return None;
    }
    let key = event.charactersIgnoringModifiers()?.to_string();
    // A layout without Latin letters gives them while Command is held.
    let latin = event.characters().map(|key| key.to_string());
    let key = if key.is_ascii() { key } else { latin? };
    let shift = flags.contains(NSEventModifierFlags::Shift);
    Some(match (key.to_ascii_lowercase().as_str(), shift) {
        ("c", false) => sel!(copy:),
        ("x", false) => sel!(cut:),
        ("v", false) => sel!(paste:),
        ("a", false) => sel!(selectAll:),
        ("z", false) => sel!(undo:),
        ("z", true) => sel!(redo:),
        _ => return None,
    })
}

impl PageView {
    #[allow(unsafe_code)]
    pub(super) fn new(
        mtm: MainThreadMarker,
        configuration: &WKWebViewConfiguration,
        parent: Retained<NSView>,
        report: Report,
    ) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewState { parent, report });
        // SAFETY: the superclass's designated initialiser with its documented arguments.
        unsafe { msg_send![super(this), initWithFrame: CGRect::ZERO, configuration: configuration] }
    }

    /// Runs the edit command of a Command key; false for any other key.
    #[allow(unsafe_code)]
    fn edited(&self, event: &NSEvent) -> bool {
        // SAFETY: these actions take the sender and return nothing.
        edit_command(event)
            .is_some_and(|command| unsafe { self.tryToPerform_with(command, Some(self)) })
    }

    /// Whether the page, or a view inside it, has the keyboard.
    pub(super) fn holds_keyboard(&self) -> bool {
        self.window()
            .and_then(|window| window.firstResponder())
            .and_then(|held| held.downcast::<NSView>().ok())
            .is_some_and(|held| held.isDescendantOf(self))
    }
}
