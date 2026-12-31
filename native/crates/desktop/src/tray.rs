//! The notification-area (tray) icon: Show Dawsha, Mini window (a check item), Quit, and a tooltip
//! that says how many sessions are waiting for the user. A left click toggles the Mini window.

use crate::companion_prefs::{Coat, Who};
use crate::pane::Pane;
use crate::settings::Accent;
use crate::ui::pip_pixel;
use dawsha_status::rules::RuleState;
use std::cell::RefCell;

/// Something the user did with the tray icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    ToggleMini,
    Quit,
}

/// Pip's face and badge while the app is in the notification area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipState {
    /// At least one session is waiting for the user.
    Needs,
    /// A session is working and none is waiting.
    Working,
    /// No session needs attention or is working.
    Quiet,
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
    static PIP_KEY: RefCell<Option<(Option<PipState>, Accent, Who)>> = const { RefCell::new(None) };
}

/// The Pip state implied by the window's live panes, or `None` when the companion is off.
pub fn pip_state(panes: &[Pane], companion: bool) -> Option<PipState> {
    if !companion {
        return None;
    }
    let needs = panes
        .iter()
        .any(|pane| !pane.ended() && pane.activity == Some(RuleState::Blocked));
    if needs {
        return Some(PipState::Needs);
    }
    let working = panes
        .iter()
        .any(|pane| !pane.ended() && pane.activity == Some(RuleState::Working));
    Some(if working {
        PipState::Working
    } else {
        PipState::Quiet
    })
}

/// The 32 by 32 RGBA tray face, with state eyes and an attention badge.
pub fn pip_icon_pixels(state: PipState, accent: Accent) -> Vec<u8> {
    let body = [52, 211, 153];
    let ear = match accent {
        Accent::Emerald => [31, 158, 116],
        Accent::Ember => [255, 159, 114],
    };
    let ink = [16, 20, 26];
    let mut pixels = Vec::with_capacity(ICON_SIZE as usize * ICON_SIZE as usize * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            let mut colour = None;
            if ellipse_contains(px, py, 6.5, 12.0, 4.6, 8.0)
                || ellipse_contains(px, py, 25.5, 12.0, 4.6, 8.0)
            {
                colour = Some(ear);
            }
            if ellipse_contains(px, py, 16.0, 19.0, 13.5, 11.5) {
                colour = Some(body);
            }
            for eye in [10.5, 21.5] {
                if ellipse_contains(px, py, eye, 18.0, 2.2, 3.4) {
                    colour = Some(ink);
                }
            }
            if ellipse_contains(px, py, 16.0, 23.4, 2.2, 1.5) {
                colour = Some(ink);
            }
            badge_over(&mut colour, state, px, py, ink);
            let rgba = colour.map_or([0, 0, 0, 0], |rgb| [rgb[0], rgb[1], rgb[2], 255]);
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

fn ellipse_contains(x: f64, y: f64, cx: f64, cy: f64, rx: f64, ry: f64) -> bool {
    ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2) <= 1.0
}

/// Puts the icon in the notification area. Call once, on the window's thread.
pub fn install() -> Result<(), String> {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    let show = MenuItem::with_id(SHOW, "Show Dawsha", true, None);
    let mini = CheckMenuItem::with_id(MINI, "Mini window", true, false, None);
    let quit = MenuItem::with_id(QUIT, "Quit", true, None);
    menu.append_items(&[&show, &mini, &PredefinedMenuItem::separator(), &quit])
        .map_err(|e| {
            format!(
                "Could not build the {} menu: {e}",
                crate::system_words::on("tray", "menu bar")
            )
        })?;
    let icon = match crate::app_icon::rgba() {
        Some((pixels, width, height)) => tray_icon::Icon::from_rgba(pixels, width, height),
        None => tray_icon::Icon::from_rgba(icon_pixels(ICON_SIZE), ICON_SIZE, ICON_SIZE),
    }
    .map_err(|e| {
        format!(
            "Could not make the {} icon: {e}",
            crate::system_words::on("tray", "menu bar")
        )
    })?;
    let tray = tray_icon::TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(tooltip(0))
        .with_icon(icon)
        .build()
        .map_err(|e| {
            format!(
                "Could not add the {} icon: {e}",
                crate::system_words::on("tray", "menu bar")
            )
        })?;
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

/// Mar3y's face: white with a soft edge, pink ears, one green eye and one blue.
pub fn mar3y_icon_pixels(state: PipState) -> Vec<u8> {
    let (fur, edge, pink) = ([250, 247, 241], [150, 138, 122], [243, 180, 180]);
    let ink = [58, 48, 52];
    let mut pixels = Vec::with_capacity(ICON_SIZE as usize * ICON_SIZE as usize * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            let across = 16.0 - (px - 16.0).abs();
            let mut colour = None;
            // An ear within its edge, both widening down into the head.
            let ear = |top: f64, inset: f64| {
                let down = (py - top) / (16.0 - top);
                (top..16.0).contains(&py)
                    && across >= 4.5 - 2.0 * down + inset
                    && across <= 5.5 + 9.0 * down - inset
            };
            if ear(2.0, 0.0) || ellipse_contains(px, py, 16.0, 19.5, 13.8, 11.8) {
                colour = Some(edge);
            }
            if ear(4.5, 0.9) {
                colour = Some(pink);
            }
            if ellipse_contains(px, py, 16.0, 19.5, 12.6, 10.6) {
                colour = Some(fur);
            }
            if ellipse_contains(across, py, 10.6, 18.6, 3.4, 3.8) {
                colour = Some(if px < 16.0 {
                    [140, 156, 50]
                } else {
                    [60, 146, 216]
                });
            }
            if ellipse_contains(across, py, 10.8, 18.6, 1.4, 2.6) {
                colour = Some(ink);
            }
            if ellipse_contains(px, py, 16.0, 23.4, 1.8, 1.3) {
                colour = Some([238, 130, 130]);
            }
            badge_over(&mut colour, state, px, py, ink);
            let rgba = colour.map_or([0, 0, 0, 0], |rgb| [rgb[0], rgb[1], rgb[2], 255]);
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

/// The same icon as [`pip_icon_pixels`] with Mishmish's face: pointed ears, apricot fur and whiskers.
pub fn cat_icon_pixels(state: PipState, accent: Accent) -> Vec<u8> {
    let body = [251, 178, 107];
    let ear = match accent {
        Accent::Emerald => [217, 117, 43],
        Accent::Ember => [255, 138, 76],
    };
    let muzzle = [255, 228, 204];
    let ink = [58, 28, 11];
    let mut pixels = Vec::with_capacity(ICON_SIZE as usize * ICON_SIZE as usize * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            // The left and the right half mirror each other.
            let across = 16.0 - (px - 16.0).abs();
            let mut colour = None;
            // A pointed ear: from its tip the two sides widen down into the head.
            if (3.0..16.0).contains(&py) {
                let down = (py - 3.0) / 13.0;
                if across >= 4.5 - 2.0 * down && across <= 5.5 + 9.0 * down {
                    colour = Some(ear);
                }
            }
            if ellipse_contains(px, py, 16.0, 19.5, 12.5, 11.0)
                || ((1.0..=6.0).contains(&across) && (py - 23.0).abs() <= (across - 1.0) * 0.5)
            {
                colour = Some(body);
            }
            if ellipse_contains(across, py, 13.4, 23.8, 3.4, 2.6) {
                colour = Some(muzzle);
            }
            if ellipse_contains(across, py, 10.8, 18.0, 2.2, 3.2) {
                colour = Some(ink);
            }
            if ellipse_contains(px, py, 16.0, 22.4, 1.8, 1.3) {
                colour = Some(ink);
            }
            if across < 6.5 && ((py - 22.5).abs() < 0.6 || (py - 25.5).abs() < 0.6) {
                colour = Some(ear);
            }
            badge_over(&mut colour, state, px, py, ink);
            let rgba = colour.map_or([0, 0, 0, 0], |rgb| [rgb[0], rgb[1], rgb[2], 255]);
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

/// A person's icon: a round head in its hood, hat, hair or shell, with a face in the middle and two eyes.
pub fn person_icon_pixels(
    state: PipState,
    around: [u8; 3],
    face: [u8; 3],
    eye: [u8; 3],
) -> Vec<u8> {
    let dark = [16, 20, 26];
    let mut pixels = Vec::with_capacity(ICON_SIZE as usize * ICON_SIZE as usize * 4);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let px = f64::from(x) + 0.5;
            let py = f64::from(y) + 0.5;
            let mut colour = None;
            if ellipse_contains(px, py, 16.0, 17.0, 14.0, 13.5) {
                colour = Some(around);
            }
            if ellipse_contains(px, py, 16.0, 19.5, 10.5, 9.0) {
                colour = Some(face);
            }
            for x in [11.5, 20.5] {
                if ellipse_contains(px, py, x, 19.0, 2.1, 3.0) {
                    colour = Some(eye);
                }
            }
            badge_over(&mut colour, state, px, py, dark);
            let rgba = colour.map_or([0, 0, 0, 0], |rgb| [rgb[0], rgb[1], rgb[2], 255]);
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

/// A pixel mascot's icon: its idle grid at two pixels to the cell, in the middle.
pub fn mascot_icon_pixels(state: PipState, who: Who) -> Vec<u8> {
    let grid = pip_pixel::resting(who, Coat::of(who)[0]);
    let cells = || {
        (0..pip_pixel::ROWS)
            .flat_map(|row| (0..pip_pixel::COLS).map(move |col| (col, row)))
            .filter(|&(col, row)| grid.0[row][col].is_some())
    };
    let span = |along: fn((usize, usize)) -> usize| {
        let low = cells().map(along).min().unwrap_or(0);
        let high = cells().map(along).max().unwrap_or(0);
        (low + high + 1) as i32 - ICON_SIZE as i32 / 2
    };
    let (left, top) = (span(|cell| cell.0) / 2, span(|cell| cell.1) / 2);
    let mut pixels = Vec::with_capacity(ICON_SIZE as usize * ICON_SIZE as usize * 4);
    for y in 0..ICON_SIZE as i32 {
        for x in 0..ICON_SIZE as i32 {
            let (col, row) = (x.div_euclid(2) + left, y.div_euclid(2) + top);
            let mut colour = usize::try_from(row)
                .ok()
                .zip(usize::try_from(col).ok())
                .and_then(|(row, col)| *grid.0.get(row)?.get(col)?)
                .map(|cell| {
                    let [r, g, b, _] = cell.into_rgba8();
                    [r, g, b]
                });
            let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
            badge_over(&mut colour, state, px, py, [16, 20, 26]);
            let rgba = colour.map_or([0, 0, 0, 0], |rgb| [rgb[0], rgb[1], rgb[2], 255]);
            pixels.extend_from_slice(&rgba);
        }
    }
    pixels
}

/// The dot at the top right that says a session needs the person, or works.
fn badge_over(colour: &mut Option<[u8; 3]>, state: PipState, px: f64, py: f64, ink: [u8; 3]) {
    let badge = match state {
        PipState::Needs => [245, 165, 36],
        PipState::Working => [52, 211, 153],
        PipState::Quiet => return,
    };
    if ellipse_contains(px, py, 25.0, 7.0, 7.0, 7.0) {
        *colour = Some(ink);
    }
    if ellipse_contains(px, py, 25.0, 7.0, 5.2, 5.2) {
        *colour = Some(badge);
    }
}

/// Sets the companion's tray face while the app runs, or restores the Dawsha app icon when it is off.
pub fn set_pip(state: Option<PipState>, accent: Accent, who: Who) {
    let changed = PIP_KEY.with(|key| {
        let next = (state, accent, who);
        let changed = *key.borrow() != Some(next);
        if changed {
            *key.borrow_mut() = Some(next);
        }
        changed
    });
    if !changed {
        return;
    }
    let pixels = state.map_or_else(crate::app_icon::rgba, |state| {
        let pixels = match who {
            Who::Pip => pip_icon_pixels(state, accent),
            Who::Mishmish => cat_icon_pixels(state, accent),
            Who::Nilo => person_icon_pixels(state, [244, 114, 143], [255, 217, 187], [46, 20, 32]),
            Who::Pim => person_icon_pixels(state, [246, 182, 61], [255, 217, 187], [53, 32, 10]),
            Who::Fen => person_icon_pixels(state, [47, 111, 104], [255, 217, 187], [18, 38, 26]),
            Who::Dot => person_icon_pixels(state, [37, 99, 235], [30, 41, 59], [125, 211, 252]),
            Who::Mar3y => mar3y_icon_pixels(state),
            Who::Claude | Who::Codex | Who::Antigravity => mascot_icon_pixels(state, who),
        };
        Some((pixels, ICON_SIZE, ICON_SIZE))
    });
    let Some((pixels, width, height)) = pixels else {
        return;
    };
    let Ok(icon) = tray_icon::Icon::from_rgba(pixels, width, height) else {
        return;
    };
    TRAY.with(|tray| {
        if let Some(tray) = tray.borrow().as_ref() {
            let _ = tray.set_icon(Some(icon));
        }
    });
}
