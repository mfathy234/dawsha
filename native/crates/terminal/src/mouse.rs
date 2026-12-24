//! Mouse reports: what a program that asked for the mouse is told about presses, movement and the wheel.

use alacritty_terminal::term::TermMode;
use dawsha_core::message::{MouseInput, MouseKind, MouseMode};

/// The most lines one report of the wheel moves.
const MOST_NOTCHES: i32 = 20;

/// How much of the mouse the program reads now.
pub fn mode_of(mode: TermMode) -> MouseMode {
    if mode.contains(TermMode::MOUSE_MOTION) {
        MouseMode::Motion
    } else if mode.contains(TermMode::MOUSE_DRAG) {
        MouseMode::Drag
    } else if mode.contains(TermMode::MOUSE_REPORT_CLICK) {
        MouseMode::Clicks
    } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
        MouseMode::WheelKeys
    } else {
        MouseMode::Off
    }
}

/// The bytes for `input`; empty when the program did not ask for it.
pub fn report(mode: TermMode, input: &MouseInput) -> Vec<u8> {
    let reads = mode_of(mode);
    let modifiers = input.modifiers & 0b1_1100;
    match input.kind {
        MouseKind::Wheel(turn) => {
            let count = turn.clamp(-MOST_NOTCHES, MOST_NOTCHES);
            let up = count > 0;
            let one = match reads {
                MouseMode::Off => return Vec::new(),
                MouseMode::WheelKeys => {
                    let lead = if mode.contains(TermMode::APP_CURSOR) {
                        b'O'
                    } else {
                        b'['
                    };
                    let key = [0x1b, lead, if up { b'A' } else { b'B' }];
                    // Three lines for a notch, as in the history.
                    key.repeat(3)
                }
                _ => at(mode, input, if up { 64 } else { 65 } + modifiers, true),
            };
            one.repeat(count.unsigned_abs() as usize)
        }
        _ if reads < MouseMode::Clicks => Vec::new(),
        MouseKind::Press => at(mode, input, modifiers, true),
        MouseKind::Release => at(mode, input, modifiers, false),
        MouseKind::Drag if reads >= MouseMode::Drag => at(mode, input, 32 + modifiers, true),
        MouseKind::Move if reads == MouseMode::Motion => at(mode, input, 35 + modifiers, true),
        MouseKind::Drag | MouseKind::Move => Vec::new(),
    }
}

/// One report in the form the program reads. The old form ends at column and row 223.
fn at(mode: TermMode, input: &MouseInput, code: u8, down: bool) -> Vec<u8> {
    let (col, row) = (u32::from(input.col) + 1, u32::from(input.row) + 1);
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if down { 'M' } else { 'm' };
        return format!("\x1b[<{code};{col};{row}{end}").into_bytes();
    }
    let (Ok(col), Ok(row)) = (u8::try_from(col + 32), u8::try_from(row + 32)) else {
        return Vec::new();
    };
    let code = if down { code } else { code | 3 };
    vec![0x1b, b'[', b'M', code + 32, col, row]
}
