//! The explorer's pop-up menus: a row's menu, the project picker and the branch picker.

use crate::app::{App, Msg};
use crate::file_actions::FileAction;
use crate::files_shell::ShellMsg;
use crate::files_ui::{FilesMsg, LocationMenu, RowMenu, ScmUi};
use crate::theme::Palette;
use crate::ui::{self, Anchor, Lead, Look};
use dawsha_files::{EntryKind, PreviewKind};
use iced::Element;

#[path = "files_scm_menus.rs"]
mod files_scm_menus;

const WIDTH: f32 = 290.0;
/// The branch menu is wider: it names worktrees beside their folders.
const BRANCH_WIDTH: f32 = 340.0;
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
    if let Some(menu) = files_scm_menus::view(app, p) {
        return Some(menu);
    }
    if let Some(menu) = super::files_editor::popup(app, &Look::new(p)) {
        return Some(menu);
    }
    let mut items = Items {
        look: Look::new(p),
        items: Vec::new(),
    };
    let mut close = FilesMsg::MenusClose;
    let at = if let Some((path, at)) = &app.files.shell.tab_menu {
        tab_menu(app, path, &mut items);
        close = FilesMsg::Shell(ShellMsg::TabMenuClose);
        *at
    } else if app.files.shell.all_tabs {
        all_tabs(app, &mut items);
        close = FilesMsg::Shell(ShellMsg::TabMenuClose);
        iced::Point::new(app.window.width, 110.0)
    } else {
        let menu = app.files.row_menu.as_ref()?;
        row_menu(app, menu, &mut items);
        menu.at
    };
    let height = items.items.len() as f32 * ROW;
    let x = at.x.min(app.window.width - WIDTH - 8.0).max(8.0);
    let y = at.y.min(app.window.height - height - 8.0).max(8.0);
    let surface = ui::menu(&items.look, WIDTH, items.items);
    Some(ui::popup_layer(surface, Anchor::At(x, y), act(close)))
}

/// The menu of the project or the branch row, which hangs it under itself.
pub(super) fn location(app: &App, look: &Look, menu: LocationMenu) -> Element<'static, Msg> {
    match menu {
        LocationMenu::Project => {
            let mut items = Items {
                look: *look,
                items: Vec::new(),
            };
            project_menu(app, &mut items);
            ui::dropdown_panel(look, WIDTH, items.items)
        }
        LocationMenu::Branch => {
            ui::menu(look, BRANCH_WIDTH, files_scm_menus::branch_menu(app, look))
        }
    }
}

fn tab_menu(app: &App, path: &str, items: &mut Items<'static>) {
    let count = app.files.tabs.len();
    let index = app.files.tabs.iter().position(|tab| tab.path == path);
    let shell = |message| Some(act(FilesMsg::Shell(message)));
    let held = path.to_string();
    items.row(
        "Open to the side",
        Some("Ctrl+\\"),
        false,
        shell(ShellMsg::OpenSide(held.clone())),
    );
    items.row(
        "Close",
        Some("Ctrl+W"),
        false,
        shell(ShellMsg::TabClose(held.clone())),
    );
    items.row(
        "Close others",
        None,
        false,
        (count > 1).then(|| act(FilesMsg::Shell(ShellMsg::TabsCloseOthers(held.clone())))),
    );
    items.row(
        "Close to the right",
        None,
        false,
        index
            .is_some_and(|index| index + 1 < count)
            .then(|| act(FilesMsg::Shell(ShellMsg::TabsCloseRight(held.clone())))),
    );
    items.rule();
    let then = |message: FilesMsg| Some(act(FilesMsg::MenuPick(Box::new(message))));
    for (label, message) in [
        ("Copy path", FilesMsg::CopyPath(held.clone(), false)),
        ("Copy relative path", FilesMsg::CopyPath(held.clone(), true)),
        (
            crate::system_words::on("Reveal in File Explorer", "Reveal in Finder"),
            FilesMsg::FileAction(FileAction::Reveal, Some(held.clone())),
        ),
        (
            "Open in VS Code",
            FilesMsg::FileAction(
                FileAction::OpenVsCode {
                    line: None,
                    column: None,
                },
                Some(held.clone()),
            ),
        ),
    ] {
        items.row(label, None, false, then(message));
    }
}

fn all_tabs(app: &App, items: &mut Items<'static>) {
    items.group(&format!("{} open files", app.files.tabs.len()));
    for tab in &app.files.tabs {
        let (folder, name) = tab.path.rsplit_once('/').unwrap_or(("", &tab.path));
        let folder = ui::dialog::shorten(folder, 20);
        items.row(
            &ui::dialog::shorten(name, 24),
            (!folder.is_empty()).then_some(folder.as_str()),
            app.files.active_path() == Some(tab.path.as_str()),
            Some(act(FilesMsg::Shell(ShellMsg::ShowTab(tab.path.clone())))),
        );
    }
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
    if !menu.folder {
        items.entry(
            "Open to the side",
            Some("Ctrl+\\"),
            FilesMsg::Shell(ShellMsg::OpenSide(path.clone())),
        );
        items.entry(
            "Copy as @mention",
            None,
            FilesMsg::Shell(ShellMsg::CopyMention(path.clone())),
        );
        items.entry(
            "New session with this file…",
            None,
            FilesMsg::Shell(ShellMsg::NewSessionWith(path.clone())),
        );
    }
    let marked = app.files.shell.marked.len();
    if marked > 1 && app.files.shell.marked.contains(&path) {
        items.entry(
            &format!("Delete {marked} items…"),
            Some(crate::system_words::on("Del", "Ctrl+Delete")),
            FilesMsg::Shell(ShellMsg::AskDeleteMarked),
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
                FilesMsg::Scm(ScmUi::ImageCompare(path.clone())),
            );
        }
    }
    items.entry(
        crate::system_words::on("Reveal in File Explorer", "Reveal in Finder"),
        Some("Shift+Alt+R"),
        action(FileAction::Reveal),
    );
    if !menu.folder {
        items.entry("Show changes", None, FilesMsg::ShowChanges(path.clone()));
    }
    let untracked = format!("{path}/");
    if menu.folder
        && app
            .files
            .scm
            .untracked_folders
            .iter()
            .any(|folder| folder.path == untracked)
    {
        items.entry(
            "Add to .gitignore",
            None,
            FilesMsg::ScmIgnoreFolder(path.clone()),
        );
    }
    items.rule();
    let kind = if menu.folder {
        EntryKind::Folder
    } else {
        EntryKind::File
    };
    items.entry("Delete…", None, FilesMsg::AskDelete(path.clone(), kind));
}

use super::files_explorer::folder_name;

fn project_menu(app: &App, items: &mut Items<'static>) {
    let current = app.files.folder.clone().unwrap_or_default();
    let choose = |folder: &str| pick(FilesMsg::ChooseFolder(folder.to_string()));
    items.group("Projects");
    let mut projects = app.settings.project_folders();
    if !current.is_empty() && !projects.iter().any(|folder| app.files.is_folder(folder)) {
        projects.insert(0, current.clone());
    }
    for folder in &projects {
        let here = app.files.is_folder(folder);
        let name = crate::cli::project_name(app, folder);
        items.row(&name, None, here, Some(choose(folder)));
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
    if !app.files.shell.linked.is_empty() {
        items.group("Linked repos");
        for repo in &app.files.shell.linked {
            let note = (!repo.known).then_some("Not a project in Dawsha");
            let open = repo
                .known
                .then(|| pick(FilesMsg::Shell(ShellMsg::OpenLinked(repo.folder.clone()))));
            items.row(&repo.name, note, false, open);
        }
    }
    items.rule();
    items.entry("Copy path", None, FilesMsg::CopyPath(String::new(), false));
    items.entry(
        crate::system_words::on("Reveal in File Explorer", "Reveal in Finder"),
        None,
        FilesMsg::FileAction(FileAction::Reveal, None),
    );
}
