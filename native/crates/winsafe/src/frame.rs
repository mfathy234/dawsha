//! Takes the title bar off a window that stays a normal Windows window. Its sides, shadow, snapping, animations and
//! system menu are still Windows' own; only the strip at the top becomes the window's to draw in.

/// The three window buttons the window draws at its top end corner, in logical pixels: the size of one of them.
/// From the end they are close, maximize and minimize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Buttons {
    pub width: u16,
    pub height: u16,
    /// How far in from the window's top and end they stand.
    pub inset: u16,
}

/// Merges the title bar of `hwnd` into the window, or gives Windows' own back with `None`. Returns whether the window
/// is without a title bar now. Call it on the thread the window belongs to.
#[cfg(windows)]
pub use windows_frame::apply;

#[cfg(not(windows))]
pub fn apply(_hwnd: isize, _buttons: Option<Buttons>) -> bool {
    false
}

/// The longest time between the two presses of a double click, as the person set it in Windows.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn double_click_time() -> std::time::Duration {
    // SAFETY: the call takes nothing and only reads a system setting.
    let ms = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
    std::time::Duration::from_millis(u64::from(ms))
}

#[cfg(target_os = "macos")]
pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::try_from_secs_f64(objc2_app_kit::NSEvent::doubleClickInterval())
        .unwrap_or(std::time::Duration::from_millis(500))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(500)
}

/// What stands under a point of the window's own area.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Zone {
    Client,
    Top,
    TopLeft,
    TopRight,
    Maximize,
}

/// The window's own area as [`zone`] needs it, in physical pixels.
#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy)]
struct Shape {
    width: i32,
    /// How thick Windows makes the edge a window is resized by.
    edge: i32,
    dpi: u32,
    maximized: bool,
}

/// The top edge still resizes the window, and Windows must know where the maximize button is to offer its snap layouts.
#[cfg(any(windows, test))]
fn zone((x, y): (i32, i32), shape: Shape, buttons: Buttons) -> Zone {
    if x < 0 || y < 0 || x >= shape.width {
        return Zone::Client;
    }
    // A maximized window has no edges: its buttons reach the top of the screen.
    if !shape.maximized && y < shape.edge {
        return if x < shape.edge {
            Zone::TopLeft
        } else if x >= shape.width - shape.edge {
            Zone::TopRight
        } else {
            Zone::Top
        };
    }
    let real = |logical: u16| (f64::from(logical) * f64::from(shape.dpi) / 96.0).round() as i32;
    let (width, height) = (real(buttons.width), real(buttons.height));
    let inset = real(buttons.inset);
    let (from_end, y) = (shape.width - x - inset, y - inset);
    if (0..height).contains(&y) && from_end > width && from_end <= 2 * width {
        Zone::Maximize
    } else {
        Zone::Client
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows_frame {
    use super::{zone, Buttons, Shape, Zone};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromRect, ScreenToClient, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::Controls::WM_MOUSELEAVE;
    use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT,
        TRACKMOUSEEVENT_FLAGS,
    };
    use windows::Win32::UI::Shell::{
        DefSubclassProc, RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass, ABE_BOTTOM,
        ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETAUTOHIDEBAREX, APPBARDATA,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClientRect, GetCursorPos, GetWindowLongPtrW, IsIconic, IsZoomed, SetWindowPos,
        WindowFromPoint, GWL_STYLE, HTCLIENT, HTMAXBUTTON, HTTOP, HTTOPLEFT, HTTOPRIGHT,
        NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CYSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, WM_DPICHANGED, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
        WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WS_CAPTION,
    };

    /// Names this subclass among others the window may have.
    const ID: usize = 0xDA35;
    /// What a maximized window leaves free for a taskbar that hides itself: it slides in when the pointer gets there.
    const SPARE: i32 = 2;
    const LEFT_BUTTON: WPARAM = WPARAM(1);

    pub fn apply(hwnd: isize, buttons: Option<Buttons>) -> bool {
        let hwnd = HWND(std::ptr::with_exposed_provenance_mut(hwnd.cast_unsigned()));
        // The buttons travel as the subclass's own number, so there is nothing to share or free. 0 is Windows' bar.
        let data = buttons.map_or(0, |b| {
            usize::from(b.inset) << 32 | usize::from(b.width) << 16 | usize::from(b.height)
        });
        // SAFETY: Windows refuses a handle that is no window of this thread; a second call only replaces the number.
        // The procedure is a plain function that lives as long as the program.
        unsafe {
            if !SetWindowSubclass(hwnd, Some(procedure), ID, data).as_bool() {
                return false;
            }
            let flags = SWP_FRAMECHANGED
                | SWP_NOMOVE
                | SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_NOOWNERZORDER
                | SWP_NOACTIVATE;
            // The new frame is measured now rather than at the next resize.
            let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, flags);
        }
        buttons.is_some()
    }

    fn unpack(data: usize) -> Option<Buttons> {
        (data != 0).then_some(Buttons {
            width: (data >> 16) as u16,
            height: data as u16,
            inset: (data >> 32) as u16,
        })
    }

    /// The resize edge of a window at its own scale.
    fn edge(hwnd: HWND) -> i32 {
        // SAFETY: both calls only read numbers, 0 for a handle that is no window.
        unsafe {
            let dpi = GetDpiForWindow(hwnd);
            GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi)
        }
    }

    /// A screen point in the window's own coordinates.
    fn inside(hwnd: HWND, mut point: POINT) -> POINT {
        // SAFETY: the point is owned here; on failure it stays as it was.
        let _ = unsafe { ScreenToClient(hwnd, &mut point) };
        point
    }

    /// The point a mouse message carries: two signed halves, for screens left of or above the first.
    fn carried(lparam: LPARAM) -> POINT {
        POINT {
            x: i32::from(lparam.0 as i16),
            y: i32::from((lparam.0 >> 16) as i16),
        }
    }

    fn carrying(point: POINT) -> LPARAM {
        LPARAM(((point.y as u16 as isize) << 16) | point.x as u16 as isize)
    }

    fn zone_at(hwnd: HWND, screen: POINT, buttons: Buttons) -> Zone {
        let at = inside(hwnd, screen);
        let mut client = RECT::default();
        // SAFETY: the rectangle is owned here and the calls only read the window.
        let (dpi, maximized) = unsafe {
            if GetClientRect(hwnd, &mut client).is_err() {
                return Zone::Client;
            }
            (GetDpiForWindow(hwnd), IsZoomed(hwnd).as_bool())
        };
        let shape = Shape {
            width: client.right,
            edge: edge(hwnd),
            dpi,
            maximized,
        };
        zone((at.x, at.y), shape, buttons)
    }

    /// The zone under the pointer, unless another window covers it there.
    fn pointed(hwnd: HWND, buttons: Buttons) -> Option<Zone> {
        let mut cursor = POINT::default();
        // SAFETY: the point is owned here and the second call only looks a window up.
        let here = unsafe { GetCursorPos(&mut cursor).is_ok() && WindowFromPoint(cursor) == hwnd };
        here.then(|| zone_at(hwnd, cursor, buttons))
    }

    /// Asks to be told once the pointer leaves the window's own area, or its frame.
    fn track(hwnd: HWND, flags: TRACKMOUSEEVENT_FLAGS) {
        let mut track = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: flags,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        // SAFETY: the structure is owned here and sized as the call requires.
        let _ = unsafe { TrackMouseEvent(&mut track) };
    }

    /// Leaves room at the screen edges a self-hiding taskbar waits at.
    fn spare_taskbar(window: RECT, client: &mut RECT) {
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        // SAFETY: the structures are owned here and sized as the calls require.
        let waits = unsafe {
            let monitor = MonitorFromRect(&window, MONITOR_DEFAULTTONEAREST);
            if !GetMonitorInfoW(monitor, &mut info).as_bool() {
                return;
            }
            |side: u32| {
                let mut data = APPBARDATA {
                    cbSize: std::mem::size_of::<APPBARDATA>() as u32,
                    uEdge: side,
                    rc: info.rcMonitor,
                    ..APPBARDATA::default()
                };
                SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) != 0
            }
        };
        if waits(ABE_BOTTOM) {
            client.bottom -= SPARE;
        } else if waits(ABE_TOP) {
            client.top += SPARE;
        } else if waits(ABE_LEFT) {
            client.left += SPARE;
        } else if waits(ABE_RIGHT) {
            client.right -= SPARE;
        }
    }

    /// Handles what a window without a title bar must answer itself, and passes on the rest.
    unsafe extern "system" fn procedure(
        hwnd: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
        _id: usize,
        data: usize,
    ) -> LRESULT {
        // SAFETY: called by Windows on the window's thread with a live handle. Every pointer read below is the one the
        // documentation gives that message, valid until this returns.
        unsafe {
            let next = |message, wparam, lparam| DefSubclassProc(hwnd, message, wparam, lparam);
            let pass = || next(message, wparam, lparam);
            if message == WM_NCDESTROY {
                let _ = RemoveWindowSubclass(hwnd, Some(procedure), ID);
                return pass();
            }
            let Some(buttons) = unpack(data) else {
                return pass();
            };
            let on_maximize = wparam.0 == HTMAXBUTTON as usize;
            match message {
                WM_NCCALCSIZE if wparam.0 != 0 => {
                    let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
                    let window = (*params).rgrc[0];
                    let result = pass();
                    // Full screen has no title bar to take, and a minimized window must keep its empty size.
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
                    let captioned = style & WS_CAPTION.0 == WS_CAPTION.0;
                    if result.0 != 0 || !captioned || IsIconic(hwnd).as_bool() {
                        return result;
                    }
                    let client = &mut (*params).rgrc[0];
                    client.top = window.top;
                    if IsZoomed(hwnd).as_bool() {
                        // A maximized window hangs over the screen by its edge.
                        client.top += edge(hwnd);
                        spare_taskbar(window, client);
                    }
                    LRESULT(0)
                }
                WM_NCHITTEST => {
                    let hit = pass();
                    if hit.0 != HTCLIENT as isize {
                        return hit;
                    }
                    let hit = match zone_at(hwnd, carried(lparam), buttons) {
                        Zone::Client => HTCLIENT,
                        Zone::Top => HTTOP,
                        Zone::TopLeft => HTTOPLEFT,
                        Zone::TopRight => HTTOPRIGHT,
                        Zone::Maximize => HTMAXBUTTON,
                    };
                    LRESULT(hit as isize)
                }
                // Windows takes the maximize button for its own, so the window is told of the mouse there as if it
                // were over the window's area. The button then lights up and is pressed like any other.
                WM_NCMOUSEMOVE if on_maximize => {
                    let at = carrying(inside(hwnd, carried(lparam)));
                    next(WM_MOUSEMOVE, WPARAM(0), at);
                    track(hwnd, TME_LEAVE | TME_NONCLIENT);
                    LRESULT(0)
                }
                WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_maximize => {
                    let at = carrying(inside(hwnd, carried(lparam)));
                    next(WM_LBUTTONDOWN, LEFT_BUTTON, at)
                }
                WM_NCLBUTTONUP if on_maximize => {
                    let at = carrying(inside(hwnd, carried(lparam)));
                    next(WM_LBUTTONUP, WPARAM(0), at)
                }
                // Between the maximize button and the rest the pointer leaves only in Windows' eyes, and the word of it
                // comes after the pointer's new place. Passed on, the window would not know where the next press is.
                // Never ask to be told again here: Windows may answer at once, and so on without end.
                WM_MOUSELEAVE | WM_NCMOUSELEAVE => {
                    if matches!(pointed(hwnd, buttons), Some(Zone::Maximize | Zone::Client)) {
                        return LRESULT(0);
                    }
                    // The toolkit says nothing of a pointer that comes back to the place it last knew, as it does after
                    // the window moved along with it. So its last place becomes one outside.
                    if GetCapture().is_invalid() {
                        let outside = carrying(POINT { x: -1, y: -1 });
                        next(WM_MOUSEMOVE, WPARAM(0), outside);
                    }
                    next(WM_MOUSELEAVE, WPARAM(0), LPARAM(0))
                }
                // The toolkit asks only once to be told of a leave, and the one kept from it above was that one.
                WM_MOUSEMOVE => {
                    if GetCapture().is_invalid() {
                        track(hwnd, TME_LEAVE);
                    }
                    pass()
                }
                // The toolkit works the new size out from the inside and adds a title bar this window does not have,
                // so it would grow with every move to another screen. Windows' own suggestion is right.
                WM_DPICHANGED => {
                    let wanted = *(lparam.0 as *const RECT);
                    let result = pass();
                    if !IsZoomed(hwnd).as_bool() {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            wanted.left,
                            wanted.top,
                            wanted.right - wanted.left,
                            wanted.bottom - wanted.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    result
                }
                _ => pass(),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::core::w;
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        use windows::Win32::UI::WindowsAndMessaging::{
            AdjustWindowRectEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowRect,
            RegisterClassW, SendMessageW, ShowWindow, HTBOTTOM, HTCAPTION, HTLEFT, HTRIGHT,
            SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, WINDOW_EX_STYLE, WNDCLASSW,
            WS_OVERLAPPEDWINDOW,
        };

        const BUTTONS: Buttons = Buttons {
            width: 46,
            height: 47,
            inset: 0,
        };

        /// Answers a new scale as the toolkit does: it keeps the inside's size and adds a whole frame round it.
        unsafe extern "system" fn like_the_toolkit(
            hwnd: HWND,
            message: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            // SAFETY: called by Windows for the test's own window.
            unsafe {
                if message == WM_DPICHANGED {
                    let mut rect = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rect);
                    let _ = AdjustWindowRectEx(
                        &mut rect,
                        WS_OVERLAPPEDWINDOW,
                        false,
                        WINDOW_EX_STYLE(0),
                    );
                    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
                    let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOMOVE | SWP_NOZORDER);
                    return LRESULT(0);
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
        }

        struct Window(HWND);

        impl Window {
            fn new() -> Self {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(like_the_toolkit),
                    lpszClassName: w!("DawshaFrameTest"),
                    ..WNDCLASSW::default()
                };
                // SAFETY: the class and its procedure are this module's; registering it twice only fails.
                let hwnd = unsafe {
                    RegisterClassW(&class);
                    CreateWindowExW(
                        WINDOW_EX_STYLE(0),
                        w!("DawshaFrameTest"),
                        w!("frame"),
                        WS_OVERLAPPEDWINDOW,
                        100,
                        100,
                        800,
                        500,
                        None,
                        None,
                        None,
                        None,
                    )
                };
                Self(hwnd.expect("a window"))
            }

            fn id(&self) -> isize {
                self.0 .0 as isize
            }

            fn outer(&self) -> RECT {
                let mut rect = RECT::default();
                // SAFETY: the window is alive and the rectangle owned here.
                unsafe { GetWindowRect(self.0, &mut rect) }.expect("its place");
                rect
            }

            /// The window's own area on the screen.
            fn inner(&self) -> RECT {
                let (mut rect, mut start) = (RECT::default(), POINT::default());
                // SAFETY: as above.
                unsafe {
                    GetClientRect(self.0, &mut rect).expect("its area");
                    let _ = ClientToScreen(self.0, &mut start);
                }
                RECT {
                    left: start.x,
                    top: start.y,
                    right: start.x + rect.right,
                    bottom: start.y + rect.bottom,
                }
            }

            fn hit(&self, x: i32, y: i32) -> u32 {
                let at = carrying(POINT { x, y });
                // SAFETY: the message carries no pointer.
                unsafe { SendMessageW(self.0, WM_NCHITTEST, None, Some(at)) }.0 as u32
            }

            fn show(&self, how: windows::Win32::UI::WindowsAndMessaging::SHOW_WINDOW_CMD) {
                // SAFETY: the window is alive.
                let _ = unsafe { ShowWindow(self.0, how) };
            }
        }

        impl Drop for Window {
            fn drop(&mut self) {
                // SAFETY: made by this thread and destroyed once.
                let _ = unsafe { DestroyWindow(self.0) };
            }
        }

        #[test]
        fn the_title_bar_goes_and_comes_back_and_the_window_keeps_its_place() {
            let window = Window::new();
            let (outer, before) = (window.outer(), window.inner());
            assert!(before.top > outer.top, "Windows' own title bar");
            assert!(apply(window.id(), Some(BUTTONS)));
            let merged = window.inner();
            assert_eq!(merged.top, outer.top, "the window draws from its top");
            assert_eq!(
                (merged.left, merged.right, merged.bottom),
                (before.left, before.right, before.bottom),
                "the other sides stay Windows' own"
            );
            assert!(!apply(window.id(), None));
            assert_eq!(window.inner(), before);
            assert_eq!(window.outer(), outer);
        }

        #[test]
        fn windows_is_told_what_each_place_does() {
            let window = Window::new();
            apply(window.id(), Some(BUTTONS));
            let (outer, inner) = (window.outer(), window.inner());
            let (middle, low) = ((outer.left + outer.right) / 2, inner.top + 30);
            assert_eq!(window.hit(middle, inner.top + 1), HTTOP);
            assert_eq!(window.hit(inner.left + 1, inner.top + 1), HTTOPLEFT);
            assert_eq!(window.hit(inner.right - 1, inner.top + 1), HTTOPRIGHT);
            assert_eq!(window.hit(outer.left + 1, middle), HTLEFT);
            assert_eq!(window.hit(outer.right - 1, middle), HTRIGHT);
            assert_eq!(window.hit(middle, outer.bottom - 1), HTBOTTOM);
            assert_eq!(window.hit(middle, low), HTCLIENT, "the bar is drawn here");
            assert_eq!(window.hit(inner.right - 23, low), HTCLIENT, "close");
            assert_eq!(window.hit(inner.right - 69, low), HTMAXBUTTON);
            assert_eq!(window.hit(inner.right - 115, low), HTCLIENT, "minimize");
            apply(window.id(), None);
            assert_eq!(window.hit(middle, outer.top + 15), HTCAPTION);
        }

        #[test]
        fn a_maximized_window_starts_at_the_top_of_the_screen() {
            let window = Window::new();
            window.show(SW_SHOWMAXIMIZED);
            let plain = window.inner();
            apply(window.id(), Some(BUTTONS));
            let (outer, inner) = (window.outer(), window.inner());
            assert_eq!(inner.top, outer.top + edge(window.0), "nothing is cut off");
            assert_eq!((inner.left, inner.right), (plain.left, plain.right));
            // The top line belongs to the buttons, not to an edge.
            assert_eq!(window.hit(inner.right - 69, inner.top), HTMAXBUTTON);
            assert_eq!(window.hit(inner.left + 200, inner.top), HTCLIENT);
        }

        #[test]
        fn a_minimized_window_still_has_no_size() {
            let window = Window::new();
            window.show(SW_SHOWNOACTIVATE);
            apply(window.id(), Some(BUTTONS));
            let before = window.inner();
            window.show(SW_SHOWMINNOACTIVE);
            let small = window.inner();
            assert_eq!(small.bottom - small.top, 0);
            window.show(SW_SHOWNOACTIVATE);
            assert_eq!(window.inner(), before);
        }

        #[test]
        fn moving_between_screens_never_makes_the_window_grow() {
            let window = Window::new();
            apply(window.id(), Some(BUTTONS));
            let start = window.outer();
            // Windows keeps a window no larger than the screen, and the one the tests run on in CI is 1024 by 768.
            let large = RECT {
                right: start.left + (start.right - start.left) * 5 / 4,
                bottom: start.top + (start.bottom - start.top) * 5 / 4,
                ..start
            };
            for wanted in [large, start, large, start] {
                let at = LPARAM(std::ptr::from_ref(&wanted) as isize);
                // SAFETY: the rectangle outlives the call, which returns only when it was handled.
                unsafe { SendMessageW(window.0, WM_DPICHANGED, None, Some(at)) };
                assert_eq!(window.outer(), wanted);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUTTONS: Buttons = Buttons {
        width: 46,
        height: 40,
        inset: 0,
    };

    fn at(x: i32, y: i32, dpi: u32, maximized: bool) -> Zone {
        let scale = |n: i32| n * dpi as i32 / 96;
        let shape = Shape {
            width: scale(1000),
            edge: scale(8),
            dpi,
            maximized,
        };
        zone((scale(x), scale(y)), shape, BUTTONS)
    }

    #[test]
    fn the_maximize_button_is_found_at_every_scale() {
        for dpi in [96, 144, 192] {
            assert_eq!(at(1000 - 47, 20, dpi, false), Zone::Maximize, "{dpi}");
            assert_eq!(at(1000 - 92, 20, dpi, false), Zone::Maximize, "{dpi}");
            assert_eq!(at(1000 - 46, 20, dpi, false), Zone::Client, "close, {dpi}");
            assert_eq!(at(1000 - 93, 20, dpi, false), Zone::Client, "{dpi}");
            assert_eq!(at(1000 - 60, 40, dpi, false), Zone::Client, "under it");
        }
    }

    #[test]
    fn buttons_inside_a_frame_are_found_where_they_stand() {
        let shape = Shape {
            width: 1000,
            edge: 8,
            dpi: 96,
            maximized: false,
        };
        let framed = Buttons {
            inset: 12,
            ..BUTTONS
        };
        let zone = |x, y| zone((x, y), shape, framed);
        assert_eq!(zone(1000 - 12 - 47, 14), Zone::Maximize);
        assert_eq!(zone(1000 - 12 - 46, 14), Zone::Client);
        assert_eq!(zone(1000 - 12 - 47, 10), Zone::Client);
        assert_eq!(zone(1000 - 12 - 47, 51), Zone::Maximize);
    }

    #[test]
    fn only_a_window_that_is_not_maximized_has_a_top_edge() {
        assert_eq!(at(500, 0, 96, false), Zone::Top);
        assert_eq!(at(0, 7, 96, false), Zone::TopLeft);
        assert_eq!(at(999, 0, 96, false), Zone::TopRight);
        assert_eq!(at(500, 8, 96, false), Zone::Client);
        assert_eq!(at(500, 0, 96, true), Zone::Client);
        assert_eq!(at(1000 - 60, 0, 96, true), Zone::Maximize);
    }

    #[test]
    fn a_point_outside_belongs_to_windows() {
        for (x, y) in [(-1, 5), (5, -1), (1000, 5)] {
            assert_eq!(at(x, y, 96, true), Zone::Client);
        }
    }
}
