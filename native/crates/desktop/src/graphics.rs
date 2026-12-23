//! Which graphics system draws the window. Direct3D 12 takes some 60 MB less memory than the renderer's own
//! first choice on Windows, for the same work.

const CHOICE: &str = "WGPU_BACKEND";

/// Asks for Direct3D 12, unless the person chose for themselves. Returns whether it did. The renderer reads its
/// choice only from the environment, so call this after the session supervisor has started: what is set here
/// must not reach the terminals.
pub fn prefer_light() -> bool {
    let chosen = [CHOICE, "ICED_BACKEND"]
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    let ask = cfg!(windows) && !chosen;
    if ask {
        std::env::set_var(CHOICE, "dx12");
    }
    ask
}

/// Takes the choice back once the window is open, so programs started later do not inherit it.
pub fn chosen() {
    std::env::remove_var(CHOICE);
}
