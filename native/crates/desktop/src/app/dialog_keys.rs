//! Keyboard rules while a dialog is open. The dialog takes the keyboard: Escape dismisses it the
//! way its Cancel does, and every other key stops here, so shortcuts and terminal input never
//! reach the screen behind the scrim.

use super::{update, Msg};
use crate::app::App;
use crate::delivery_ui::DeliveryMsg;
use crate::files_ui::{CloseChoice, DiskChoice, FilesMsg};
use crate::pr_watch_ui::PrWatchMsg;
use crate::worktree_picker::BranchMsg;
use iced::keyboard::{self, key::Named, Key};
use iced::Task;

/// Returns the task for a key while a dialog is open, or None when no dialog is open.
pub(super) fn dialog_key(app: &mut App, event: &keyboard::Event) -> Option<Task<Msg>> {
    let skips_intro = app.pip_ui.intro.is_some()
        && matches!(
            event,
            keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            }
        );
    let Some(dismiss) = dismiss_message(app) else {
        return skips_intro.then(|| update(app, Msg::Pip(super::PipMsg::IntroSkip)));
    };
    // The drawing dialog lies over the others, so their keys wait while it is open.
    let arrows = super::turns::markup_key(app, event).or_else(|| {
        super::turns::mockup_key(app, event).or_else(|| super::turns::tried_key(app, event))
    });
    if let Some(message) = arrows {
        return Some(update(app, message));
    }
    if app.drawing.open.is_some() {
        return Some(super::drawing::key(app, event));
    }
    if let keyboard::Event::KeyPressed { key, modifiers, .. } = event {
        if app.start.tour.is_some() && *key != Key::Named(Named::Escape) {
            return Some(super::start_tour::key(app, key));
        }
        if app.start.new.is_some() && *key != Key::Named(Named::Escape) {
            return Some(super::start_new::key(app, key, *modifiers));
        }
    }
    if let (true, keyboard::Event::KeyPressed { key, .. }) = (app.chat.picker.is_some(), event) {
        let arrow = match key {
            Key::Named(Named::ArrowUp) => Some(super::chat_box::BoxKey::Up),
            Key::Named(Named::ArrowDown) => Some(super::chat_box::BoxKey::Down),
            _ => None,
        };
        if let Some(arrow) = arrow {
            return Some(super::chat_box::picker_key(app, arrow));
        }
    }
    if let (true, keyboard::Event::KeyPressed { key, .. }) = (super::db::pick_open(app), event) {
        if let Some(message) = super::db::pick_key(key) {
            return Some(update(app, message));
        }
    }
    // The pane menu moves its own mark; Tab still walks its rows.
    let tab = matches!(
        event,
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Tab),
            ..
        }
    );
    if !tab {
        if let Some(task) = super::pane_menu::key(app, event) {
            return Some(task);
        }
    }
    if let Some(to) = super::focus_keys::step(event) {
        return Some(crate::ui::focus_nav::go(to));
    }
    let escape = matches!(
        event,
        keyboard::Event::KeyPressed {
            key: Key::Named(Named::Escape),
            ..
        }
    );
    Some(if escape {
        update(app, dismiss)
    } else {
        Task::none()
    })
}

impl App {
    /// Whether a dialog is in front, so Escape is for it and nothing behind it.
    pub fn dialog_open(&self) -> bool {
        dismiss_message(self).is_some()
    }
}

/// The message that cancels the open dialog, or None when no dialog is open.
pub(super) fn dismiss_message(app: &App) -> Option<Msg> {
    if app.drawing.open.is_some() {
        return Some(Msg::Drawing(super::drawing::DrawingMsg::Cancel));
    }
    if app.drawing.removing.is_some() {
        return Some(Msg::Drawing(super::drawing::DrawingMsg::KeepDrawing));
    }
    use super::start_flow::StartMsg;
    if app.releases.ask.is_some() || app.releases.forget.is_some() {
        return Some(Msg::Releases(crate::release_ui::ReleaseMsg::Cancel));
    }
    // A question about a delete stands over the fact form, and both over everything else.
    if app.knowledge.ask.is_some() {
        return Some(Msg::Knowledge(super::knowledge::KnowledgeMsg::CancelAsk));
    }
    if app.knowledge.form.is_some() {
        return Some(Msg::Knowledge(super::knowledge::KnowledgeMsg::FormCancel));
    }
    if let Some(message) = super::notebook::diagrams::dismiss(app) {
        return Some(message);
    }
    if let Some(message) = super::limit_switch::dismiss(app) {
        return Some(message);
    }
    if let Some(message) = app.orch.dismiss() {
        return Some(Msg::OrchUi(message));
    }
    if let Some(message) = super::factory::dismiss(app) {
        return Some(message);
    }
    if app.data_import.is_some() {
        let close = crate::data_import::ImportMsg::Close;
        return Some(Msg::DataImport(Box::new(close)));
    }
    if app.start.tour.is_some() {
        let close = super::start_tour::TourMsg::Close;
        return Some(Msg::StartUi(StartMsg::Tour(close)));
    }
    if app.start.new.is_some() {
        let close = super::start_new::NewMsg::Close;
        return Some(Msg::StartUi(StartMsg::New(close)));
    }
    if app.start.chat.is_some() {
        let cancel = super::start_chat::ChatMsg::Cancel;
        return Some(Msg::StartUi(StartMsg::Chat(cancel)));
    }
    if app.panel.session.ui.plan.is_some() {
        return Some(Msg::InChat(crate::panel::InChatMsg::ClosePlan));
    }
    if app.pip_ui.menu.is_some() {
        return Some(Msg::Pip(super::PipMsg::CloseMenu));
    }
    if app.settings_screen.typed.ask.is_some() {
        return Some(Msg::SettingsScreen(
            super::settings_screen::SettingsMsg::More(super::settings_typed::MoreMsg::CancelLimit),
        ));
    }
    if app.settings_screen.typed.guide.is_some() && app.agent_update.ask.is_none() {
        return Some(Msg::SettingsScreen(
            super::settings_screen::SettingsMsg::More(super::settings_typed::MoreMsg::Guide(None)),
        ));
    }
    if app.show_settings {
        if app.panel.mcp.confirm_remove.is_some() {
            return Some(Msg::CancelRemoveMcp);
        }
        if app.panel.mcp.form.is_some() {
            return Some(Msg::CloseMcpForm);
        }
        if app.connected_accounts.remove_account.is_some() {
            return Some(Msg::ConnectedAccounts(
                crate::connected_accounts_ui::ConnectedAccountsMsg::CancelRemove,
            ));
        }
        if app.instructions.confirm_overwrite {
            return Some(Msg::CancelOverwriteInstruction);
        }
        if app.instructions.confirm_discard {
            return Some(Msg::CancelDiscardInstruction);
        }
    }
    if app.when_done.dialog.is_some() {
        return Some(Msg::WhenDone(super::when_done::RuleMsg::Cancel));
    }
    if app.keyboard.settings.restore_ask {
        return Some(Msg::Commands(super::palette::CommandMsg::CancelRestore));
    }
    if app.show_settings {
        if app.settings_screen.reset_ask {
            let cancel = super::settings_screen::SettingsMsg::CancelReset;
            return Some(Msg::SettingsScreen(cancel));
        }
        if app.remote_remove_device.is_some() {
            return Some(Msg::CancelRemoveRemoteDevice);
        }
        if app.remote_confirm_permission.is_some()
            || app.remote_confirm_config
            || app.remote_install.asking
        {
            return Some(Msg::Remote(super::RemoteUiMsg::CancelAsk));
        }
    }
    if app.day_play.ask_delete {
        return Some(Msg::Day(super::day::DayMsg::Keep));
    }
    if app.highlights.ask.is_some() {
        return Some(Msg::Highlight(super::highlights::HighlightMsg::Cancel));
    }
    if app.chat.view.delete_comment.is_some() {
        use super::chat_view::{comments::CommentMsg, ChatViewMsg};
        let keep = CommentMsg::DeleteAnswer(false);
        return Some(Msg::ChatView(ChatViewMsg::Comment(keep)));
    }
    if app.chat.view.summary.is_some() {
        return Some(Msg::ChatView(super::chat_view::ChatViewMsg::SummaryClose));
    }
    if app.chat.view.large_diagram.is_some() {
        return Some(Msg::ChatView(super::chat_view::ChatViewMsg::DiagramClose));
    }
    if app.day_play.open {
        return Some(Msg::Day(super::day::DayMsg::Close));
    }
    if app.whats_new.is_some() {
        return Some(Msg::WhatsNew(None));
    }
    if app.clash.open.is_some() {
        return Some(Msg::Clash(super::clash::ClashMsg::Close));
    }
    if app.lantern_offer.is_some() {
        return Some(Msg::LanternOffer(super::lantern_offer::OfferMsg::Dismiss));
    }
    if app.preset_dialog.is_some() {
        return Some(Msg::Preset(super::presets::PresetMsg::Cancel));
    }
    if app.saved_dialog.is_some() {
        return Some(Msg::Saved(super::saved_prompts::SavedMsg::Cancel));
    }
    if app.notebook.asking.is_some() {
        return Some(Msg::Notebook(super::notebook::NotebookMsg::KeepIt));
    }
    if app.layout == super::Layout::Usage
        && (app.pages.usage.asking || app.pages.usage.cost.typing.is_some())
    {
        return Some(Msg::Page(super::pages::PageMsg::Usage(
            super::pages::UsageMsg::CancelExport,
        )));
    }
    if app.layout == super::Layout::Projects {
        if app.pages.projects.menu.is_some() {
            return Some(Msg::Page(super::pages::PageMsg::Projects(
                super::pages::ProjectsMsg::Menu(None),
            )));
        }
        if app.pages.tasks.asking.is_some() || app.pages.tasks.deleting.is_some() {
            return Some(Msg::Page(super::pages::PageMsg::Tasks(
                super::pages::TasksMsg::Cancel,
            )));
        }
        if app.instructions.confirm_overwrite {
            return Some(Msg::CancelOverwriteInstruction);
        }
        if app.instructions.confirm_discard {
            return Some(Msg::CancelDiscardInstruction);
        }
    }
    if app.keyboard.sheet.is_some() {
        return Some(Msg::Commands(super::palette::CommandMsg::CloseSheet));
    }
    if app.layouts.dialog.is_some() {
        return Some(Msg::Layouts(super::layouts::LayoutMsg::Close));
    }
    if app.agent_update.ask.is_some() {
        return Some(Msg::AgentUpdate(
            super::agent_update::AgentUpdateMsg::Cancel,
        ));
    }
    if app.show_limits {
        return Some(Msg::ToggleLimits);
    }
    if app.home.board.ask.is_some() {
        return Some(Msg::HomeBoard(super::HomeBoardMsg::CancelAsk));
    }
    if app.home.board.pip_dialog.is_some() {
        return Some(Msg::HomeBoard(super::HomeBoardMsg::ClosePip));
    }
    if app.automation_dialog_open() {
        return Some(Msg::Automation(super::automation::AutomationMsg::Dismiss));
    }
    let files = &app.files;
    if let Some(merge) = &app.merge {
        let close = match merge.removing {
            Some(_) => super::merge_back::MergeMsg::RemoveCancel,
            None => super::merge_back::MergeMsg::Close,
        };
        return Some(Msg::Merge(close));
    }
    if app.compare.ask.is_some() {
        return Some(Msg::Compare(super::compare::CompareMsg::CancelAsk));
    }
    if app.compare.dialog.is_some() {
        return Some(Msg::Compare(super::compare::CompareMsg::Cancel));
    }
    if app.delivery.guide.pick.is_some() {
        let close = super::delivery_guide::GuideMsg::ClosePick;
        return Some(Msg::Delivery(crate::delivery_ui::DeliveryMsg::Guide(close)));
    }
    if app.races.cleanup.is_some() {
        return Some(Msg::Race(super::race::RaceMsg::CancelRemove));
    }
    if app.races.compare.is_some() {
        return Some(Msg::Race(super::race::RaceMsg::CloseCompare));
    }
    if super::db::pick_open(app) {
        return Some(Msg::Databases(super::db::DbMsg::Menu(None)));
    }
    if app.chat_shown() {
        if app.chat.picker.is_some() {
            return Some(Msg::Compose(super::ComposeMsg::Menu(None)));
        }
        if app.chat.compose.clearing.is_some() {
            return Some(Msg::Compose(super::ComposeMsg::CancelClear));
        }
        if app.chat.compose.viewing.is_some() {
            return Some(Msg::Compose(super::ComposeMsg::View(None)));
        }
        if app.chat.compose.preview.is_some() {
            return Some(Msg::Compose(super::ComposeMsg::ClosePreview));
        }
    }
    if app.turns.tries.removing.is_some() {
        let cancel = super::turns::TriedMsg::RemoveCancel;
        return Some(Msg::Turn(super::turns::TurnMsg::Tried(cancel)));
    }
    if let Some(message) = super::turns::markup_escape(app) {
        return Some(message);
    }
    if let Some(message) = super::turns::mockup_escape(app) {
        return Some(message);
    }
    if app.turns.tries.opened().is_some() {
        // A picture that fills the window goes back into its dialog first.
        let close = if app.turns.tries.full.is_some() {
            super::turns::TriedMsg::Full(None)
        } else {
            super::turns::TriedMsg::Open(None)
        };
        return Some(Msg::Turn(super::turns::TurnMsg::Tried(close)));
    }
    let rewind = &app.turns.rewind;
    let rewind_close = if rewind.ask.is_some() {
        Some(super::turns::RewindMsg::Cancel)
    } else if rewind.try_again.is_some() {
        Some(super::turns::RewindMsg::TryCancel)
    } else {
        (rewind.edit.is_some() && app.chat_shown()).then_some(super::turns::RewindMsg::EditCancel)
    };
    if let Some(close) = rewind_close {
        return Some(Msg::Turn(super::turns::TurnMsg::Rewind(close)));
    }
    if app.show_settings && app.panel.accounts.account_menu.is_some() {
        return Some(Msg::AccountMenu(None));
    }
    if files.scm.conflict.is_some() {
        return Some(Msg::Files(FilesMsg::ScmCancelConflict));
    }
    if files.scm.discard.is_some() || files.scm.discard_many.is_some() {
        return Some(Msg::Files(FilesMsg::ScmDiscardConfirm(false)));
    }
    if files.disk_dialog.is_some() {
        return Some(Msg::Files(FilesMsg::DiskChoice(DiskChoice::Cancel)));
    }
    if files.close_confirmation.is_some() {
        return Some(Msg::Files(FilesMsg::CloseChoice(CloseChoice::Cancel)));
    }
    if files.dialog.is_some() {
        return Some(Msg::Files(FilesMsg::DialogCancel));
    }
    if app.sidebar.menu.is_some()
        || app.sidebar.rename.is_some()
        || app.sidebar.remove.is_some()
        || app.sidebar.care.renaming.is_some()
        || app.sidebar.care.dialog.is_some()
        || app.sidebar.project_care.dialog.is_some()
        || app.sidebar.broadcast.dialog.is_some()
        || app.panel.session.ui.menu.is_some()
        || app.panel.session.ui.next.is_some()
        || app.panel.usage.replace.is_some()
    {
        return Some(Msg::Sidebar(super::sidebar::SidebarMsg::Cancel));
    }
    if app.tabs.closing.is_some() {
        return Some(Msg::Tabs(super::tabs::TabsMsg::KeepPane));
    }
    if app.confirm_close.is_some() {
        return Some(Msg::CancelClose);
    }
    if app.confirm_bridge.is_some() {
        return Some(Msg::CancelBridge);
    }
    if app.own.moving.is_some() {
        return Some(Msg::Own(super::own_account::OwnMsg::Cancel));
    }
    if app.panel.accounts.confirm.is_some() {
        return Some(Msg::CancelAccount);
    }
    if app.panel.skills.confirm_remove {
        return Some(Msg::CancelRemoveSkill);
    }
    if !app.panel.skills.replace.is_empty() {
        return Some(Msg::CancelReplaceSkill);
    }
    if app.panel.recordings.confirm.is_some() {
        return Some(Msg::CancelDeleteRecording);
    }
    if app.update_confirm && app.update.version.is_some() {
        return Some(Msg::CancelRestartUpdate);
    }
    if app.update_back_confirm {
        return Some(Msg::CancelGoBack);
    }
    if app.control.asking_on {
        return Some(Msg::Agent(super::AgentMsg::CancelTurnOn));
    }
    if app.missions.ask.is_some() {
        return Some(Msg::CancelMissionAsk);
    }
    if app.pr_watch.ask.is_some() {
        return Some(Msg::PrWatch(PrWatchMsg::CancelAsk));
    }
    if app.layout == super::Layout::Tools && app.tools.cleanup.ask.is_some() {
        let cancel = super::tools::cleanup::CleanupMsg::Cancel;
        return Some(Msg::Tools(super::tools::ToolsMsg::Cleanup(cancel)));
    }
    if app.delivery.ask.is_some() {
        return Some(Msg::Delivery(DeliveryMsg::CancelAsk));
    }
    if app.branch_picker.is_some() {
        return Some(Msg::BranchPicker(BranchMsg::Cancel));
    }
    if let Some(message) = super::db::dismiss(app) {
        return Some(message);
    }
    if app.http.mocks.delete.is_some() || app.http.mocks.remove_route.is_some() {
        return Some(Msg::Http(super::http::HttpMsg::Mock(
            super::http::mocks::MockMsg::Cancel,
        )));
    }
    if app.http.save_as.is_some() {
        return Some(Msg::Http(super::http::HttpMsg::Tree(
            super::http::tree_ops::TreeMsg::SaveCancel,
        )));
    }
    if app.http.delete_request.is_some() {
        return Some(Msg::Http(super::http::HttpMsg::CancelDelete));
    }
    if app.tools.crypto_delete_pending.is_some() {
        return Some(Msg::Tools(super::tools::ToolsMsg::ConfirmDeleteKey(false)));
    }
    if app.services.ask.is_some() {
        return Some(Msg::Services(crate::services_ui::Msg::Cancel));
    }
    None
}
