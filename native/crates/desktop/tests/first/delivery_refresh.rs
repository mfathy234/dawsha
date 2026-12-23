//! The refresh interval of the Delivery page, and the pull request form kept with its project.

use dawsha_desktop::app::{self, App, Msg};
use dawsha_desktop::delivery_ui::DeliveryMsg;
use dawsha_desktop::settings::Settings;
use dawsha_devops::flow::ActionResult;

#[test]
fn a_created_pull_request_stays_on_screen_and_the_form_empties_only_then() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.settings.folder = Some("C:\\a".into());
    app.delivery.pr_tool.folder = "C:\\a".into();
    app.delivery.pr_tool.open = true;
    app.delivery.pr_tool.title = "Title".into();
    let created = |result| {
        Msg::Delivery(DeliveryMsg::PrCreated {
            folder: "C:\\a".into(),
            request: 0,
            result,
        })
    };
    drop(app::update(
        &mut app,
        created(ActionResult::Refused { error: "no".into() }),
    ));
    assert_eq!(app.delivery.pr_tool.title, "Title");
    drop(app::update(
        &mut app,
        created(ActionResult::Done {
            message: "Opened the pull request.".into(),
            url: Some("https://example.test/pull/1".into()),
        }),
    ));
    let tool = &app.delivery.pr_tool;
    assert!(tool.title.is_empty());
    assert_eq!(
        tool.created.as_ref().map(|(message, _)| message.as_str()),
        Some("Opened the pull request.")
    );
}

#[test]
fn a_draft_written_for_another_project_is_not_offered_or_sent() {
    let mut app = App::new(None, String::new(), Settings::default());
    app.delivery.pr_tool.folder = "C:\\a".into();
    app.delivery.pr_tool.open = true;
    app.delivery.pr_tool.title = "For A".into();
    app.delivery.pr_tool.typed = true;
    app.settings.folder = Some("C:\\b".into());
    drop(app::update(
        &mut app,
        Msg::Delivery(DeliveryMsg::OpenPrTool),
    ));
    drop(app::update(&mut app, Msg::Delivery(DeliveryMsg::CreatePr)));
    assert_eq!(app.delivery.pr_tool.folder, "C:\\a");
    assert!(!app.delivery.pr_tool.busy);
    drop(app::update(
        &mut app,
        Msg::Delivery(DeliveryMsg::DiscardPrDraft),
    ));
    assert_eq!(app.delivery.pr_tool.folder, "C:\\b");
    assert!(app.delivery.pr_tool.title.is_empty());
}
