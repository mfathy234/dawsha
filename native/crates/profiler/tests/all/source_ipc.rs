//! Source resolution for profiled frames, the request layer, and the threaded trace reader.

use dawsha_profiler::ipc::{
    clean_pid, clean_text, export_dialog, export_kind, Commands, NOT_PROJECT,
};
use dawsha_profiler::model::SourceSpot;
use dawsha_profiler::service::ExportKind;
use dawsha_profiler::source::resolve_source;
use std::sync::Arc;

use crate::support::{fixtures, service_over, TempTree};

#[test]
fn a_frame_resolves_to_its_line_in_the_project_and_skips_build_folders() {
    let tree = TempTree::new("source");
    tree.write(
        "src/Shop.Api/OrdersController.cs",
        "namespace Shop.Api;\npublic class OrdersController\n{\n    // Get is documented here\n    public IActionResult Get(Guid id)\n    {\n    }\n}\n",
    );
    tree.write(
        "bin/Debug/net9.0/Copy.cs",
        "public class OrdersController { public void Get() {} }",
    );
    let spot = resolve_source(
        tree.root(),
        "Shop.Api.Controllers.OrdersController.Get(Guid)",
    )
    .expect("found");
    assert_eq!(
        spot,
        SourceSpot {
            path: "src/Shop.Api/OrdersController.cs".to_owned(),
            line: 5
        }
    );
    assert!(resolve_source(tree.root(), "Shop.Api.Controllers.Missing.Run()").is_none());
}

#[test]
fn request_text_is_cut_and_pids_are_checked() {
    let long: String = "ع".repeat(300);
    assert_eq!(clean_text(&long).chars().count(), 200);
    assert_eq!(clean_pid(Some(18420)), 18420);
    assert_eq!(clean_pid(Some(-1)), 0);
    assert_eq!(clean_pid(None), 0);
    assert_eq!(export_kind("hot"), ExportKind::Hot);
    assert_eq!(export_kind("anything"), ExportKind::Trace);
    assert_eq!(
        export_dialog("trace-1-a", ExportKind::Hot),
        ("Export hot spots", "trace-1-a.csv".to_owned())
    );
}

#[test]
fn folders_that_are_not_projects_are_refused() {
    let tree = TempTree::new("notproject");
    tree.copy_fixtures(&fixtures(), "stub");
    let service = service_over(&tree.path("stub"), &tree.path("data"));
    let project = tree.path("project").to_string_lossy().into_owned();
    let known = project.clone();
    let commands = Commands::new(service, Arc::new(move |folder: &str| folder == known));
    let other = tree.path("other").to_string_lossy().into_owned();
    assert_eq!(
        commands.processes(&other).err().as_deref(),
        Some(NOT_PROJECT)
    );
    assert!(commands.processes(&project).is_ok());
    assert!(commands.record_start(&other, 18420, "x").is_err());
    assert!(commands.resolve_source(&other, "App.Thing.Run()").is_none());
}

#[test]
fn a_closed_export_dialog_writes_nothing() {
    let tree = TempTree::new("commands");
    tree.copy_fixtures(&fixtures(), "stub");
    let service = service_over(&tree.path("stub"), &tree.path("data"));
    let commands = Commands::new(service.clone(), Arc::new(|_: &str| true));
    service.record_start(18420, "Shop.Api").expect("started");
    let opened = service.record_stop().expect("stopped");
    assert!(commands
        .export(&opened.trace.id, ExportKind::Trace, None)
        .is_err());
    assert!(!tree.path("chosen.json").exists());
    let target = tree.path("chosen.json");
    commands
        .export(&opened.trace.id, ExportKind::Trace, Some(&target))
        .expect("written");
    assert!(target.exists());
    assert!(commands.open_trace(&opened.trace.id).is_ok());
    let heap = commands.heap_take(18420, "Shop.Api").expect("snapshot");
    assert_eq!(heap.pid, 18420);
}
