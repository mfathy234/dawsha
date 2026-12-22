//! Window message and rendering tests for the live HTTP request feed.

use dawsha_desktop::app::{update, App, Layout, Msg};
use dawsha_desktop::live_requests::{is_dotnet_command, request_line, Snapshot};
use dawsha_desktop::services_ui::{Msg as ServicesMsg, Page};
use dawsha_desktop::settings::Settings;
use dawsha_services::dev_port_scan::PortsSnapshot;
use dawsha_services::dev_ports::{DevPort, ListenHost};
use iced::window;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const CHILD_FLAG: &str = "DAWSHA_TEST_LEASE_CHILD";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        match self.0.try_wait() {
            Ok(Some(_)) => {}
            Ok(None) => {
                if let Err(error) = self.0.kill() {
                    eprintln!("Could not stop the test child: {error}");
                }
                if let Err(error) = self.0.wait() {
                    eprintln!("Could not reap the test child: {error}");
                }
            }
            Err(error) => eprintln!("Could not check the test child: {error}"),
        }
    }
}

#[test]
fn lease_child_process() {
    if std::env::var_os(CHILD_FLAG).is_some() {
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[test]
fn expired_lease_stops_and_reaps_a_harmless_child() {
    let executable = std::env::current_exe().expect("test executable is available");
    let mut command = Command::new(executable);
    command
        .arg("--exact")
        .arg("lease_child_process")
        .arg("--nocapture")
        .env(CHILD_FLAG, "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let child = command.spawn().expect("harmless test child starts");
    let mut child = ChildGuard(child);
    std::thread::sleep(Duration::from_millis(150));
    assert!(child
        .0
        .try_wait()
        .expect("child status is readable")
        .is_none());

    let deadline = Instant::now() - Duration::from_millis(1);
    assert!(dawsha_desktop::live_requests::lease_expired(
        deadline,
        Instant::now()
    ));
    dawsha_desktop::live_requests::stop_child(&mut child.0).expect("expired child is stopped");
    assert!(child.0.try_wait().expect("child was reaped").is_some());
}

#[test]
fn live_http_rows_arrive_through_window_state_and_render_on_performance_page() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Services;
    app.services.page = Page::Performance;
    app.services.perf_selected = Some("701-1234".to_string());
    app.services.ports = Some(PortsSnapshot {
        at: 0,
        ports: vec![DevPort {
            run: None,
            https: false,
            port: 5010,
            pid: 701,
            name: "web".to_string(),
            command: "dotnet run".to_string(),
            started_at: Some(1234),
            host: ListenHost::Loopback,
            tab_id: None,
            noise: None,
        }],
        conflicts: Vec::new(),
    });
    let result = Snapshot {
        active: true,
        closed: false,
        output: "12:30:00.123 INFO GET /Ø§Ù„Ù…Ø³Ø§Ø±  200".to_string(),
        error: None,
    };
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::LiveRequestsLoaded {
            request_id: 0,
            key: "701-1234".to_string(),
            result: result.clone(),
        }),
    );
    assert_eq!(
        app.services
            .live_requests
            .as_ref()
            .map(|(key, data)| (key.as_str(), data)),
        Some(("701-1234", &result))
    );
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}

#[test]
fn old_live_http_result_is_ignored_after_switching_services() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Services;
    app.services.perf_selected = Some("new-2".to_string());
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::LiveRequestsLoaded {
            request_id: 0,
            key: "old-1".to_string(),
            result: Snapshot {
                active: true,
                closed: false,
                output: "old result".to_string(),
                error: None,
            },
        }),
    );
    assert!(app.services.live_requests.is_none());
}

#[test]
fn live_http_start_and_stop_are_window_actions_and_same_key_late_answers_are_ignored() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.layout = Layout::Services;
    app.services.page = Page::Performance;
    app.services.perf_selected = Some("701-1234".to_string());
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::LiveRequestsStart {
            key: "701-1234".to_string(),
            pid: 701,
            port: 5010,
            started_at: 1234,
        }),
    );
    let current = app.services.live_requests_ticket;
    assert!(app.services.live_requests_busy);
    assert!(current > 0);
    let _task = update(
        &mut app,
        Msg::Services(ServicesMsg::LiveRequestsLoaded {
            request_id: current.saturating_sub(1),
            key: "701-1234".to_string(),
            result: Snapshot {
                active: true,
                closed: false,
                output: "late row".to_string(),
                error: None,
            },
        }),
    );
    assert!(app.services.live_requests.is_none());
    let _task = update(&mut app, Msg::Services(ServicesMsg::StopLiveRequests));
    assert!(!app.services.live_requests_busy);
    let _view = dawsha_desktop::view::view(&app, window::Id::unique());
}

#[test]
fn request_line_matches_electron_validation_and_keeps_arabic_paths() {
    let line = r#"{"port":"5010","time":"12:30:00.123","request":"GET /Ø§Ù„Ù…Ø³Ø§Ø±?name=secret","status":"500"}"#;
    assert_eq!(
        request_line(line, 5010).as_deref(),
        Some("12:30:00.123 ERROR GET /Ø§Ù„Ù…Ø³Ø§Ø±  500")
    );
    assert!(request_line(line, 5011).is_none());
    assert!(request_line("not json", 5010).is_none());
    assert!(request_line(
        r#"{"port":"5010","time":"12:3:00.123","request":"GET /","status":"200"}"#,
        5010
    )
    .is_none());
}

#[test]
fn dotnet_owner_detection_accepts_runtime_and_build_paths() {
    assert!(is_dotnet_command(
        r#""C:\Program Files\dotnet\dotnet.exe" run"#
    ));
    assert!(is_dotnet_command(
        r#"C:\src\app\bin\Release\net8.0\app.exe"#
    ));
    assert!(!is_dotnet_command("node server.js"));
}

#[test]
fn the_helper_is_looked_for_where_the_packages_put_it() {
    let folder = dawsha_desktop::live_requests::helper_directory_beside(std::path::Path::new(
        r"C:\Programs\Dawsha\dawsha-native.exe",
    ))
    .expect("the program has a folder");
    let name = folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let packaging = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging");
    let installer =
        std::fs::read_to_string(packaging.join("installer.nsi")).expect("installer script");
    let zip = std::fs::read_to_string(packaging.join("build.ps1")).expect("build script");
    assert!(
        installer.contains(&format!("SetOutPath \"$INSTDIR\\{name}\"")),
        "{name}"
    );
    assert!(zip.contains(&format!("target\\release\\{name}")), "{name}");
}
