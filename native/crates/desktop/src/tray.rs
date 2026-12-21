//! The notification-area (tray) icon: Show Dawsha, Mini window (a check item), Quit, and a tooltip
//! that says how many sessions are waiting for the user. A left click toggles the Mini window.

use std::cell::RefCell;

/// Something the user did with the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    ToggleMini,
    Quit,
}

/// Menu item ids; the tray reports clicks by id.
const SHOW: &str = "show";
const MINI: &str = "mini";
const QUIT: &str = "quit";
/// Edge length of the generated icon, in pixels.
pub const ICON_SIZE: u32 = 32;

/// The tooltip for `waiting` sessions that need the user.
pub fn tooltip(waiting: usize) -> String {
    match waiting {
        0 => "Dawsha".into(),
        n => format!("Dawsha, {n} waiting for you"),
    }
}

/// The menu action for a clicked item id, if it is one of ours.
pub fn action_for(id: &str) -> Option<TrayAction> {
    match id {
        SHOW => Some(TrayAction::Show),
        MINI => Some(TrayAction::ToggleMini),
        QUIT => Some(TrayAction::Quit),
        _ => None,
    }
}

/// RGBA pixels of the icon: a rounded slate-blue square with a light inner bar, `size` x `size`.
pub fn icon_pixels(size: u32) -> Vec<u8> {
    let s = f64::from(size);
    let radius = s * 0.22;
    let mut pixels = Vec::with_capacity(usize::try_from(size * size * 4).unwrap_or(0));
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            let dx = (radius - fx).max(fx - (s - radius)).max(0.0);
            let dy = (radius - fy).max(fy - (s - radius)).max(0.0);
            let inside = dx * dx + dy * dy <= radius * radius;
            let bar = fx > s * 0.3 && fx < s * 0.45 && fy > s * 0.25 && fy < s * 0.75;
            let rgba = match (inside, bar) {
                (false, _) => [0, 0, 0, 0],
                (true, true) => [235, 240, 248, 255],
                (true, false) => [76, 110, 172, 255],
            };
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

thread_local! {
    static TRAY: RefCell<Option<tray_icon::TrayIcon>> = const { RefCell::new(None) };
    static MINI_ITEM: RefCell<Option<tray_icon::menu::CheckMenuItem>> = const { RefCell::new(None) };
}

/// Puts the icon in the notification area. Call once, on the window's thread.
pub fn install() -> Result<(), String> {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    let show = MenuItem::with_id(SHOW, "Show Dawsha", true, None);
    let mini = CheckMenuItem::with_id(MINI, "Mini window", true, false, None);
    let quit = MenuItem::with_id(QUIT, "Quit", true, None);
    menu.append_items(&[&show, &mini, &PredefinedMenuItem::separator(), &quit])
        .map_err(|e| format!("Could not build the tray menu: {e}"))?;
    let icon = match crate::app_icon::rgba() {
        Some((pixels, width, height)) => tray_icon::Icon::from_rgba(pixels, width, height),
        None => tray_icon::Icon::from_rgba(icon_pixels(ICON_SIZE), ICON_SIZE, ICON_SIZE),
    }
    .map_err(|e| format!("Could not make the tray icon: {e}"))?;
    let tray = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(tooltip(0))
        .with_icon(icon)
        .build()
        .map_err(|e| format!("Could not add the tray icon: {e}"))?;
    TRAY.with(|t| *t.borrow_mut() = Some(tray));
    MINI_ITEM.with(|m| *m.borrow_mut() = Some(mini));
    Ok(())
}

/// Shows the Mini window's menu item as checked while the window is open.
pub fn set_mini_checked(open: bool) {
    MINI_ITEM.with(|m| {
        if let Some(item) = m.borrow().as_ref() {
            item.set_checked(open);
        }
    });
}

/// What the user did with the icon since the last call. A left click on the icon toggles the Mini window.
pub fn poll() -> Vec<TrayAction> {
    let mut actions = Vec::new();
    while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
        actions.extend(action_for(event.id.as_ref()));
    }
    while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
        if let tray_icon::TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } = event
        {
            actions.push(TrayAction::ToggleMini);
        }
    }
    actions
}

/// Updates the tooltip; does nothing when the icon is not installed.
pub fn set_waiting(waiting: usize) {
    TRAY.with(|t| {
        if let Some(tray) = t.borrow().as_ref() {
            let _ = tray.set_tooltip(Some(tooltip(waiting)));
        }
    });
}
