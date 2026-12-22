//! The explorer's pop-up menus: a row's menu, the project picker and the branch picker.

use crate::app::{App, Msg};
use crate::file_actions::FileAction;
use crate::files_ui::{FilesMsg, LocationMenu, RowMenu, ScmQuickAction};
use crate::theme::Palette;
use crate::ui::{self, Anchor, Lead, Look};
use dawsha_files::{EntryKind, PreviewKind};
use iced::Element;

const WIDTH: f32 = 290.0;
const ROW: f32 = 34.0;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

fn pick(message: FilesMsg) -> Msg {
    act(FilesMsg::MenuPick(Box::new(message)))
}

struct Items<'a> {
    look: Look,
    items: Vec<Element<'a, Msg>>,
}

impl<'a> Items<'a> {
    fn entry(&mut self, label: &str, hint: Option<&str>, message: FilesMsg) {
        self.row(label, hint, false, Some(pick(message)));
    }

    fn row(&mut self, label: &str, hint: Option<&str>, checked: bool, message: Option<Msg>) {
        self.items.push(ui::menu_item(
            &self.look,
            Lead::None,
            label.to_string(),
            hint.map(str::to_string),
            checked,
            message,
        ));
    }

    fn rule(&mut self) {
        self.items.push(ui::menu_separator(&self.look));
    }

    fn group(&mut self, label: &str) {
        self.items
            .push(ui::menu_group(&self.look, label.to_string()));
    }
}

/// The menu open over the Files screen, if any.
pub(super) fn view(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let mut items = Items {
        look: Look::new(p),
        items: Vec::new(),
    };
    let at = if let Some(menu) = &app.files.row_menu {
        row_menu(app, menu, &mut items);
        menu.at
    } else {
        match app.files.location_menu? {
            LocationMenu::Project => project_menu(app, &mut items),
            LocationMenu::Branch => branch_menu(app, &mut items),
        }
        app.files.location_at
    };
    let height = items.items.len() as f32 * ROW;
    let x = at.x.min(app.window.width - WIDTH - 8.0).max(8.0);
    let y = at.y.min(app.window.height - height - 8.0).max(8.0);
    let surface = ui::menu(&items.look, WIDTH, items.items);
    Some(ui::popup_layer(
        surface,
        Anchor::At(x, y),
        act(FilesMsg::MenusClose),
    ))
}

fn row_menu(app: &App, menu: &RowMenu, items: &mut Items<'static>) {
    let path = menu.path.clone();
    let action = |action| FilesMsg::FileAction(action, Some(path.clone()));
    if menu.folder {
        let open = app.files.open_folders.contains(&path);
        items.entry(
            if open { "Collapse" } else { "Expand" },
            Some("Enter"),
            FilesMsg::ToggleFolder(path.clone()),
        );
    } else {
        items.entry("Open", Some("Enter"), FilesMsg::OpenPinned(path.clone()));
        items.entry(
            "Open in new tab",
            Some("Ctrl+click"),
            FilesMsg::OpenPinned(path.clone()),
        );
    }
    items.rule();
    items.entry("New file…", None, FilesMsg::AskNew(EntryKind::File));
    items.entry("New folder…", None, FilesMsg::AskNew(EntryKind::Folder));
    items.entry("Rename…", Some("F2"), FilesMsg::AskRename(path.clone()));
    items.entry("Move…", None, FilesMsg::AskMove(path.clone()));
    items.rule();
    items.entry(
        "Copy path",
        Some("Shift+Alt+C"),
        FilesMsg::CopyPath(path.clone(), false),
    );
    items.entry(
        "Copy relative path",
        Some("Ctrl+Shift+Alt+C"),
        FilesMsg::CopyPath(path.clone(), true),
    );
    items.rule();
    if !menu.folder {
        items.entry(
            "Open in VS Code",
            Some("Ctrl+Enter"),
            action(FileAction::OpenVsCode {
                line: None,
                column: None,
            }),
        );
        items.entry("Open in default app", None, action(FileAction::OpenDefault));
        let kind = PreviewKind::for_path(&path);
        if kind == Some(PreviewKind::Html) {
            items.entry("Open in browser", None, action(FileAction::OpenBrowser));
        }
        if kind == Some(PreviewKind::Image) {
            items.entry(
                "Compare with main",
                None,
                FilesMsg::ImageBaseLoad(path.clone()),
            );
        }
    }
    items.entry(
        "Reveal in File Explorer",
        Some("Shift+Alt+R"),
        action(FileAction::Reveal),
    );
    if !menu.folder {
        items.entry("Show changes", None, FilesMsg::ShowChanges(path.clone()));
    }
    items.rule();
    let kind = if menu.folder {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    items.entry("Delete…", None, FilesMsg::AskDelete(path.clone(), kind));
}

fn folder_name(folder: &str) -> String {
    folder
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(folder)
        .to_string()
}

fn project_menu(app: &App, items: &mut Items<'static>) {
    let current = app.files.folder.clone().unwrap_or_default();
    let choose = |folder: &str| pick(FilesMsg::ChooseFolder(folder.to_string()));
    items.group("Projects");
    let mut projects = app.settings.recent_folders.clone();
    if !current.is_empty() && !projects.iter().any(|folder| app.files.is_folder(folder)) {
        projects.insert(0, current.clone());
    }
    for folder in projects.iter().take(8) {
        let here = app.files.is_folder(folder);
        items.row(&folder_name(folder), None, here, Some(choose(folder)));
    }
    items.group("Worktrees");
    let workspaces = &app.files.workspaces;
    if let Some(error) = &workspaces.error {
        items.row(error, None, false, None);
    } else if !workspaces.git {
        items.row("Not a Git repository.", None, false, None);
    }
    for entry in &workspaces.entries {
        let branch = if entry.detached {
            "detached"
        } else {
            entry.branch.as_str()
        };
        let message =
            (!entry.unavailable).then(|| pick(FilesMsg::WorkspaceSelect(entry.folder.clone())));
        items.row(
            &folder_name(&entry.folder),
            Some(branch),
            app.files.is_folder(&entry.folder),
            message,
        );
    }
    items.rule();
    items.entry("Copy path", None, FilesMsg::CopyPath(String::new(), false));
    items.entry(
        "Reveal in File Explorer",
        None,
        FilesMsg::FileAction(FileAction::Reveal, None),
    );
}

fn branch_menu(app: &App, items: &mut Items<'static>) {
    items.group("Branches");
    let branches: Vec<_> = app
        .files
        .scm
        .branches
        .iter()
        .filter(|branch| !branch.remote)
        .take(12)
        .collect();
    if branches.is_empty() {
        items.row("Loading branches…", None, false, None);
    }
    for branch in branches {
        let message = (!branch.current)
            .then(|| pick(FilesMsg::ScmQuick(ScmQuickAction::Switch(branch.clone()))));
        items.row(&branch.name, None, branch.current, message);
    }
    items.rule();
    items.entry("Fetch", None, FilesMsg::ScmQuick(ScmQuickAction::Fetch));
    items.entry("Stash", None, FilesMsg::ScmQuick(ScmQuickAction::Stash));
    items.entry(
        "Apply last stash",
        None,
        FilesMsg::ScmQuick(ScmQuickAction::StashPop),
    );
    items.entry(
        "New branch…",
        None,
        FilesMsg::SetMode(crate::files_ui::FilesMode::SourceControl),
    );
}
