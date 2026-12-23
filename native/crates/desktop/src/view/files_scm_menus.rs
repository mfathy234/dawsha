//! Source control's pop-ups: the branch menu, the review actions, a new folder's and one change's.

use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ScmAction, ScmBranch, ScmMenu, ScmQuickAction, ScmUi};
use crate::theme::Palette;
use crate::ui::{self, Anchor, Ink, Lead, Look, Role};
use crate::worktree_picker::branch_name_problem;
use iced::alignment::Vertical;
use iced::widget::{column, container, row, Space};
use iced::{Element, Length, Padding};

const WIDTH: f32 = 290.0;
const ROW: f32 = 32.0;
/// Branch lists longer than this scroll.
const LIST: f32 = 272.0;
const LIST_TREES: f32 = 420.0;

#[path = "files_worktree_rows.rs"]
mod worktrees;

fn act(message: FilesMsg) -> Msg {
    Msg::Files(message)
}

/// A choice in the branch menu: the menu closes, then the message runs.
fn pick(message: FilesMsg) -> Msg {
    act(FilesMsg::MenuPick(Box::new(message)))
}

fn item<'a>(look: &Look, label: impl Into<String>, message: Option<Msg>) -> Element<'a, Msg> {
    ui::menu_item(look, Lead::None, label, None, false, message)
}

fn icon_item<'a>(
    look: &Look,
    icon: ui::icons::Icon,
    label: impl Into<String>,
    message: Option<Msg>,
) -> Element<'a, Msg> {
    ui::menu_item(look, Lead::Icon(icon), label, None, false, message)
}

/// How long ago a branch last got a commit, as the released app words it.
fn ago(stamp: u64, now: u64) -> Option<String> {
    if stamp == 0 {
        return None;
    }
    let minutes = now.saturating_sub(stamp) / 60;
    let hours = minutes / 60;
    let days = hours / 24;
    Some(match () {
        () if minutes < 1 => "just now".to_string(),
        () if minutes < 60 => format!("{minutes} min ago"),
        () if hours < 24 => format!("{hours} h ago"),
        () if days < 14 => format!("{days} d ago"),
        () if days < 60 => format!("{} w ago", days / 7),
        () if days < 730 => format!("{} mo ago", days / 30),
        () => format!("{} y ago", days / 365),
    })
}

/// A branch and how long ago it was committed to; the current one is filled and ticked.
fn branch_row<'a>(look: &Look, branch: &ScmBranch, now: u64) -> Element<'a, Msg> {
    let message = if branch.current {
        act(FilesMsg::MenusClose)
    } else {
        pick(FilesMsg::ScmQuick(ScmQuickAction::Switch(branch.clone())))
    };
    let look = *look;
    let current = branch.current;
    let name = container(ui::fit_line(
        &look,
        Role::Body,
        Ink::Text,
        format!("\u{200E}{}", branch.name),
    ))
    .width(Length::Fill)
    .clip(true);
    let mut content = row![name]
        .spacing(ui::tokens::SP2)
        .align_y(Vertical::Center);
    if let Some(words) = ago(branch.date, now) {
        content = content.push(ui::line(&look, Role::Secondary, Ink::Text3, words));
    }
    content = content.push(if current {
        ui::icon_sized(ui::icons::CHECK, ui::tokens::ICON_SM, look.p.text2)
    } else {
        Space::new()
            .width(Length::Fixed(ui::tokens::ICON_SM))
            .into()
    });
    ui::menu::menu_face(&look, content, ROW, current, message)
}

/// The find-or-create field, recent and remote branches, New branch and the repository actions.
pub(super) fn branch_menu<'a>(app: &App, look: &Look) -> (Vec<Element<'a, Msg>>, f32) {
    let scm = &app.files.scm;
    let query = scm.branch_name.trim();
    let needle = query.to_lowercase();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |passed| passed.as_secs());
    let shown: Vec<&ScmBranch> = scm
        .branches
        .iter()
        .filter(|branch| branch.name.to_lowercase().contains(&needle))
        .collect();
    let mut rows = column![].spacing(2);
    let mut count = 0;
    let trees = &app.files.workspaces.entries;
    for row in worktrees::group(app, look, &needle) {
        rows = rows.push(row);
        count += 1;
    }
    for (title, remote) in [("Recent", false), ("Remote", true)] {
        let group: Vec<_> = shown.iter().filter(|b| b.remote == remote).collect();
        if group.is_empty() {
            continue;
        }
        rows = rows.push(ui::menu_group(look, title));
        count += 1;
        for branch in group {
            rows = rows.push(branch_row(look, branch, now));
            count += 1;
        }
    }
    let exists = scm.branches.iter().any(|branch| branch.name == query);
    let mut first = shown.iter().find(|branch| !branch.current).map(|branch| {
        pick(FilesMsg::ScmQuick(ScmQuickAction::Switch(
            (*branch).clone(),
        )))
    });
    if !query.is_empty() && !exists {
        match branch_name_problem(query) {
            Some(problem) => {
                rows = rows.push(
                    container(ui::tc(
                        look,
                        Role::Secondary,
                        Ink::Danger,
                        format!("{query}: {problem}"),
                    ))
                    .padding([ui::tokens::SP1, 10.0]),
                );
            }
            None => {
                let from = scm
                    .status
                    .as_ref()
                    .and_then(|status| status.info.branch.clone())
                    .unwrap_or_else(|| "HEAD".to_string());
                let create = pick(FilesMsg::ScmQuick(ScmQuickAction::Create(
                    query.to_string(),
                )));
                first = first.or_else(|| Some(create.clone()));
                rows = rows.push(ui::menu_item(
                    look,
                    Lead::Icon(ui::icons::PLUS),
                    format!("Create branch {query}"),
                    Some(format!("from {from}")),
                    false,
                    Some(create),
                ));
            }
        }
        count += 1;
    } else if shown.is_empty() {
        let words = if scm.branches.is_empty() {
            "Loading branches\u{2026}"
        } else {
            "No branches match."
        };
        rows = rows.push(ui::menu_group(look, words));
        count += 1;
    }
    let mut field = ui::field(
        look,
        "Find or create a branch\u{2026}",
        scm.branch_name.clone(),
    )
    .id(crate::files_ui::branch_field_id())
    .height(ROW)
    .on_input(|value| act(FilesMsg::ScmBranchName(value)));
    if let Some(message) = first {
        field = field.on_submit(message);
    }
    // With worktrees listed first the list takes more of a tall window, so branches stay in sight.
    let most = if trees.len() > 1 {
        (app.window.height - 420.0).clamp(LIST, LIST_TREES)
    } else {
        LIST
    };
    let height = (count as f32 * ROW).min(most);
    let rows: Element<'a, Msg> = if count as f32 * ROW > most {
        container(ui::scroll(look, rows))
            .height(Length::Fixed(most))
            .into()
    } else {
        rows.into()
    };
    let can_pull = scm
        .status
        .as_ref()
        .is_some_and(|status| status.info.upstream.is_some());
    let field = container(field).padding(Padding {
        top: ui::tokens::SP1,
        right: ui::tokens::SP1,
        bottom: ui::tokens::SP1 + ui::tokens::SP_H,
        left: ui::tokens::SP1,
    });
    let items = vec![
        field.into(),
        rows,
        ui::menu_separator(look),
        icon_item(
            look,
            ui::icons::PLUS,
            "New branch\u{2026}",
            Some(act(FilesMsg::Scm(ScmUi::NewBranch(true)))),
        ),
        ui::menu_separator(look),
        icon_item(
            look,
            ui::icons::DOWNLOAD,
            "Pull",
            can_pull.then(|| pick(FilesMsg::ScmAction(ScmAction::Pull))),
        ),
        icon_item(
            look,
            ui::icons::COMMIT,
            "Stash changes",
            Some(pick(FilesMsg::ScmQuick(ScmQuickAction::Stash))),
        ),
        icon_item(
            look,
            ui::icons::HISTORY,
            "Apply last stash",
            Some(pick(FilesMsg::ScmQuick(ScmQuickAction::StashPop))),
        ),
        icon_item(
            look,
            ui::icons::DOWNLOAD,
            "Fetch",
            Some(pick(FilesMsg::ScmQuick(ScmQuickAction::Fetch))),
        ),
    ];
    (items, height + ROW * 7.0)
}

fn choose(message: FilesMsg) -> Msg {
    act(FilesMsg::Scm(ScmUi::Pick(Box::new(message))))
}

/// The pop-up Source control has open, if any.
pub(super) fn view(app: &App, p: Palette) -> Option<Element<'static, Msg>> {
    let (menu, at) = app.files.scm.panel.menu.as_ref()?;
    let look = Look::new(p);
    let items: Vec<Element<'static, Msg>> = match menu {
        ScmMenu::More(path) => more(app, &look, path.as_deref()),
        ScmMenu::Folder(folder) => vec![ui::menu_item(
            &look,
            Lead::None,
            "Add to .gitignore",
            None,
            false,
            Some(choose(FilesMsg::ScmIgnoreFolder(
                folder.trim_end_matches('/').to_string(),
            ))),
        )],
        ScmMenu::Hunk(path, index) => hunk(app, &look, path, *index)?,
        ScmMenu::Send => send(app, &look),
    };
    let height = items.len() as f32 * ROW;
    let x = at.x.min(app.window.width - WIDTH - 8.0).max(8.0);
    let y = at.y.min(app.window.height - height - 8.0).max(8.0);
    Some(ui::popup_layer(
        ui::menu(&look, WIDTH, items),
        Anchor::At(x, y),
        act(FilesMsg::Scm(ScmUi::MenuClose)),
    ))
}

fn more(app: &App, look: &Look, path: Option<&str>) -> Vec<Element<'static, Msg>> {
    let status = app.files.scm.status.as_ref();
    let file = path.and_then(|path| {
        status.and_then(|status| status.info.files.iter().find(|file| file.path == path))
    });
    let mut items = vec![
        item(
            look,
            "Callers not updated\u{2026}",
            app.files
                .stale_callers_request
                .is_none()
                .then(|| pick(FilesMsg::StaleCallersRun)),
        ),
        ui::menu_separator(look),
    ];
    if let Some(file) = file {
        let name = dawsha_files::name_of(&file.path).to_string();
        let action = |action| Some(choose(FilesMsg::ScmAction(action)));
        if file.untracked || file.worktree != '.' {
            items.push(item(
                look,
                format!("Stage {name}"),
                action(ScmAction::Stage(file.path.clone())),
            ));
        }
        if !file.untracked && file.index != '.' {
            items.push(item(
                look,
                format!("Unstage {name}"),
                action(ScmAction::Unstage(file.path.clone())),
            ));
        }
        items.push(item(
            look,
            format!("Discard {name}\u{2026}"),
            action(ScmAction::Discard(file.path.clone())),
        ));
        items.push(ui::menu_separator(look));
    }
    let any = status.is_some_and(|status| !status.info.files.is_empty());
    let can_push =
        status.is_some_and(|status| status.info.upstream.is_some() && status.info.ahead > 0);
    for (label, action, enabled) in [
        ("Stage all", ScmAction::StageAll, any),
        ("Unstage all", ScmAction::UnstageAll, any),
        ("Push", ScmAction::Push, can_push),
    ] {
        items.push(item(
            look,
            label,
            enabled.then(|| choose(FilesMsg::ScmAction(action))),
        ));
    }
    items
}

fn send(app: &App, look: &Look) -> Vec<Element<'static, Msg>> {
    let mut items = vec![ui::menu_group(look, "Send to session")];
    for session in crate::app::files::review::live_sessions(app) {
        items.push(item(
            look,
            session.title,
            Some(act(FilesMsg::Scm(ScmUi::Send(Some(session.session))))),
        ));
    }
    items
}

fn hunk(app: &App, look: &Look, path: &str, index: usize) -> Option<Vec<Element<'static, Msg>>> {
    let [_, _, start, count] = app.files.scm.diff.as_ref()?.hunks.get(index)?.coordinates;
    let span = if count > 1 {
        format!("lines {start}-{}", start + count - 1)
    } else {
        format!("line {start}")
    };
    let saved = !app
        .files
        .editors
        .get(path)
        .is_some_and(crate::app::files::editor::EditorDocument::is_dirty);
    let row = |label: &'static str, stage: bool| {
        ui::menu_item(
            look,
            Lead::None,
            label,
            (!saved).then(|| "Save the file first".to_string()),
            false,
            saved.then(|| choose(FilesMsg::ScmHunkAction(path.to_string(), index, stage))),
        )
    };
    Some(vec![
        ui::menu_group(look, format!("Change at {span}")),
        row("Stage this change", true),
        row("Discard this change\u{2026}", false),
    ])
}
