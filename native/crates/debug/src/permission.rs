//! Turns a debugger permission failure into what the user should allow.

const MARKERS: [&str; 10] = [
    "eperm",
    "operation not permitted",
    "not permitted",
    "task_for_pid",
    "developer tools",
    "entitlement",
    "code signature",
    "taskgated",
    "ptrace",
    "permission denied",
];
const ATTACH: [&str; 2] = ["cannot attach", "could not attach"];

fn denied(message: &str) -> bool {
    let lower = message.to_lowercase();
    MARKERS.iter().any(|marker| lower.contains(marker))
        || ATTACH.iter().any(|marker| lower.contains(marker))
        || lower.contains("failed to attach")
}

/// What to allow on `platform` (`darwin`, `linux` or anything else for Windows); any other message is returned unchanged.
pub fn explain_debug_error_for(message: &str, platform: &str) -> String {
    if !denied(message) {
        return message.to_string();
    }
    match platform {
        "darwin" => "macOS did not let Dawsha attach the debugger. Open System Settings, Privacy & Security, Developer Tools, switch on Dawsha, then restart Dawsha and try again. If macOS blocked the downloaded debugger, install it again from the Run & Debug view.".to_string(),
        "linux" => "Linux did not let the debugger attach to the program. Allow it by running \"sudo sysctl -w kernel.yama.ptrace_scope=0\" (or start the program from Dawsha, not another terminal), then try again.".to_string(),
        _ => "Windows did not let the debugger attach to the program. Run the program as the same user as Dawsha, close any other debugger attached to it, then try again.".to_string(),
    }
}

/// `explain_debug_error_for` with the platform this build runs on.
pub fn explain_debug_error(message: &str) -> String {
    explain_debug_error_for(message, crate::toolchain::manifest::this_platform())
}
