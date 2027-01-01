//! Notifications, Windows start-with-Windows settings, limit warnings and app info for Dawsha.
//! Showing toasts and windows is the window's job; this crate decides what is shown, when, and what is stored.

mod app_info;
pub mod away;
mod desktop_settings;
pub mod installed_apps;
pub mod launch_agent;
mod limit_messages;
mod limit_warnings;
mod login_item;
mod notification_history;
mod notification_request;
mod notify_text;
mod startup_registry;
pub mod time_format;
mod user_path;

pub use app_info::{
    app_info, claude_command, codex_command, home_dir, process_env, shell_command, AppInfo,
    AppInfoInput, Env,
};
pub use desktop_settings::{
    close_action, login_item_args, sanitize_desktop_settings, start_hidden, CloseAction,
    CloseBehavior, DesktopSettings,
};
pub use limit_messages::{
    desktop_warning_text, format_percent, format_reset_in, ring_window_name, warning_detail,
    warning_title,
};
pub use limit_warnings::{
    detect_limit_warnings, limit_readings, limits_stale, newest_limits, plan_limit_warnings,
    sanitize_warned_windows, select_claude_limits, window_id, AgentLimitEntry, AgentLimitStore,
    LimitDelivery, LimitReading, LimitWarningPlan, LimitWarningSettings, RateLimitWindow,
    WarnedWindow, WarnedWindows, WarningResult, CHECK_INTERVAL_MS, DANGER_AT, DESKTOP_TITLE,
    LIMITS_STALE_MS, RESET_JUMP_MS, WARN_AT,
};
pub use login_item::{
    login_item_supported, read_login_item, reconcile_login_item, set_login_item, startup_command,
    LoginItemState, LOGIN_ITEM_NAME,
};
pub use notification_history::{load_notifications, sanitize_notifications, save_notifications};
pub use notification_request::{
    can_answer_notification, clean_notify_request, encode_uri_component, find_activation_argument,
    notification_actions, parse_notification_activation, should_flash, CleanNotifyRequest,
    NotificationAction, NotificationActivation, NotificationAnswer, NotificationPermission,
    NotificationRequests, PermissionPromptTracker, ACTION_SCHEME,
};
pub use notify_text::{
    agent_label, asking_line, notify_attribution, notify_text, reply_snippet, toast_shows_whole,
    toast_xml, NotificationText, PermissionDetail, ToastContent,
};
#[cfg(windows)]
pub use startup_registry::WindowsRegistry;
pub use startup_registry::{StartupRegistry, APPROVAL_KEY, RUN_KEY};
#[cfg(windows)]
pub use user_path::WindowsUserPath;
pub use user_path::{path_has, path_with, path_without, set_on_path, UserPath};
