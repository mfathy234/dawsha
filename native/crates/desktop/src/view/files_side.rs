//! The Files right inspector with Outline and Activity tabs.

use crate::app::{App, Msg};
use crate::files_ui::{FilesInspectorTab, FilesMsg};
use crate::theme::Palette;
use crate::ui::{self, IconSize, Look};
use iced::widget::row;
use iced::{Element, Length};

/// Draws the inspector and its hide or show control.
pub(super) fn view(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let mut controls: Vec<Element<'_, Msg>> = Vec::new();
    let mut tabs = Vec::new();
    if !app.files.inspector_hidden {
        for (tab, label) in [
            (FilesInspectorTab::Outline, "Outline"),
            (FilesInspectorTab::Activity, "Activity"),
        ] {
            tabs.push(ui::tab(
                label,
                app.files.inspector_tab == tab,
                Msg::Files(FilesMsg::InspectorSelect(tab)),
            ));
        }
        if app.files.inspector_tab == FilesInspectorTab::Outline {
            controls.push(ui::icon_btn(
                &look,
                ui::icons::REFRESH,
                "Refresh outline",
                IconSize::Sm,
                false,
                Some(Msg::Files(FilesMsg::OutlineRefresh)),
            ));
        }
    }
    controls.push(ui::icon_btn(
        &look,
        if app.files.inspector_hidden {
            ui::icons::PANEL_LEFT
        } else {
            ui::icons::PANEL_RIGHT
        },
        if app.files.inspector_hidden {
            "Show inspector"
        } else {
            "Hide inspector"
        },
        IconSize::Sm,
        false,
        Some(Msg::Files(FilesMsg::InspectorToggle)),
    ));
    let header = row![ui::tabs_fill(&look, false, tabs)]
        .push(row(controls).spacing(ui::tokens::SP1))
        .spacing(ui::tokens::SP1)
        .align_y(iced::Alignment::Center)
        .padding(iced::Padding::from([
            0.0,
            if app.files.inspector_hidden {
                0.0
            } else {
                ui::tokens::SP2
            },
        ]))
        .height(Length::Fixed(38.0));
    let narrow_hidden = app.window.width < 900.0;
    let content = if app.files.inspector_hidden || narrow_hidden {
        ui::empty_line(&look, "")
    } else if app.files.inspector_tab == FilesInspectorTab::Activity {
        activity(app, p)
    } else {
        outline(app, &look)
    };
    ui::region(p.chrome, iced::widget::column![header, content])
        .width(Length::Fixed(width(app)))
        .height(Length::Fill)
        .into()
}

/// The file's saved versions, and under them the commits that touched it.
fn activity(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let history = super::files_explorer::history(&app.files, p);
    let scm = &app.files.scm;
    let history: Element<'_, Msg> = match app.files.active_path() {
        Some(path) => iced::widget::column![
            sessions(app, &look, path),
            ui::seam(&look),
            iced::widget::container(history).height(Length::Fill),
        ]
        .into(),
        None => history,
    };
    if app.files.active_path().is_none() || scm.selected.as_deref() != app.files.active_path() {
        return history;
    }
    let Some(path) = scm.selected.clone() else {
        return history;
    };
    let mut commits = iced::widget::column![ui::menu_group(&look, "Commits")];
    if scm.history_busy {
        commits = commits.push(ui::loading(&look, "Loading commits\u{2026}"));
    } else if scm.history.is_empty() {
        commits = commits.push(ui::menu_group(&look, "No commits touch this file."));
    }
    for commit in &scm.history {
        commits = commits.push(ui::file_row(
            &look,
            ui::FileRow {
                lead: ui::tc(
                    &look,
                    ui::Role::MonoSm,
                    ui::Ink::Text3,
                    commit.short.clone(),
                )
                .into(),
                name: commit.subject.clone(),
                folder: String::new(),
                trailing: None,
                selected: scm.selected_commit.as_deref() == Some(commit.hash.as_str()),
                on_press: Msg::Files(FilesMsg::ScmCommitLoad(commit.hash.clone(), path.clone())),
                on_right_press: None,
            },
        ));
    }
    let commits =
        iced::widget::container(commits).padding(iced::Padding::from([0.0, ui::tokens::SP2]));
    let commits: Element<'_, Msg> = if scm.history.len() > 6 {
        iced::widget::container(ui::scroll(&look, commits))
            .height(Length::Fixed(220.0))
            .into()
    } else {
        commits.into()
    };
    iced::widget::column![
        iced::widget::container(history).height(Length::Fill),
        ui::seam(&look),
        commits
    ]
    .into()
}

/// The agent sessions that read or edited the file; a click shows that session.
fn sessions<'a>(app: &App, look: &Look, path: &str) -> Element<'a, Msg> {
    let mut list = iced::widget::column![ui::menu_group(look, "Agents and sessions")];
    let Some(touches) = &app.files.scm.panel.touches else {
        return list
            .push(
                iced::widget::container(ui::loading(look, "Looking at your sessions\u{2026}"))
                    .padding([ui::tokens::SP1, ui::tokens::SP2]),
            )
            .into();
    };
    let touching = touches.of(path);
    if touching.is_empty() {
        list = list.push(
            iced::widget::container(ui::tc(
                look,
                ui::Role::Secondary,
                ui::Ink::Text3,
                "No open session has read or edited this file.",
            ))
            .padding([ui::tokens::SP1, ui::tokens::SP2]),
        );
    }
    let count = |count: usize, word: &str| {
        (count > 0).then(|| format!("{count} {word}{}", if count == 1 { "" } else { "s" }))
    };
    for touch in touching {
        let meta = [
            Some(if touch.live { "Live" } else { "Closed" }.to_string()),
            count(touch.edits, "edit"),
            count(touch.reads, "read"),
            (touch.last_edit > 0).then(|| crate::app::session_timeline::clock(touch.last_edit)),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" \u{00b7} ");
        list = list.push(
            ui::list_row(look, touch.title.clone())
                .light()
                .secondary(meta)
                .on_press(Msg::Files(FilesMsg::Scm(crate::files_ui::ScmUi::Jump(
                    touch.session,
                )))),
        );
    }
    let list = iced::widget::container(list).padding(iced::Padding::from([0.0, ui::tokens::SP2]));
    if touching.len() > 3 {
        iced::widget::container(ui::scroll(look, list))
            .height(Length::Fixed(170.0))
            .into()
    } else {
        list.into()
    }
}

/// How wide the inspector is in this window.
pub(super) fn width(app: &App) -> f32 {
    if app.window.width < 900.0 {
        0.0
    } else if app.files.inspector_hidden {
        36.0
    } else if app.window.width <= 1100.0 {
        app.files.inspector_width.clamp(200.0, 220.0)
    } else {
        app.files.inspector_width.clamp(200.0, 520.0)
    }
}

fn outline(app: &App, look: &Look) -> Element<'static, Msg> {
    if app.files.outline_loading {
        return iced::widget::container(ui::loading(look, "Reading the file outline…"))
            .padding([ui::tokens::SP1, ui::tokens::SP2])
            .into();
    }
    let Some(path) = app.files.active_path().map(str::to_string) else {
        return said(look, "Open a file to see its outline.");
    };
    if app.files.outline_symbols.is_empty() {
        return said(look, "Nothing to outline in this file.");
    }
    let rows = app.files.outline_symbols.iter().map(|symbol| {
        let (mark, ink) = symbol_mark(&symbol.kind);
        let lead = row![
            iced::widget::Space::new().width(Length::Fixed(symbol.depth as f32 * 14.0)),
            iced::widget::container(ui::tc(look, ui::Role::Label, ink, mark))
                .center_x(Length::Fixed(14.0)),
        ]
        .into();
        ui::file_row(
            look,
            ui::FileRow {
                lead,
                name: symbol.name.clone(),
                folder: String::new(),
                trailing: Some(
                    ui::tc(
                        look,
                        ui::Role::Caption,
                        ui::Ink::Text3,
                        symbol.line.to_string(),
                    )
                    .into(),
                ),
                selected: false,
                on_press: Msg::Files(FilesMsg::OutlineOpen(path.clone(), symbol.line)),
                on_right_press: None,
            },
        )
    });
    ui::scroll(
        look,
        iced::widget::container(iced::widget::column(rows).width(Length::Fill))
            .padding(iced::Padding::from([0.0, ui::tokens::SP2])),
    )
}

fn symbol_mark(kind: &str) -> (&'static str, ui::Ink) {
    match kind {
        "class" | "struct" => ("C", ui::Ink::Needs),
        "function" | "method" | "constructor" => ("ƒ", ui::Ink::Accent),
        "interface" | "enum" | "type parameter" => ("T", ui::Ink::Needs),
        "constant" | "variable" => ("=", ui::Ink::Text3),
        "heading" => ("#", ui::Ink::Text3),
        _ => ("•", ui::Ink::Text3),
    }
}

/// One quiet sentence in place of the outline, in line with the rows it stands for.
fn said(look: &Look, sentence: &'static str) -> Element<'static, Msg> {
    iced::widget::container(ui::empty_line(look, sentence))
        .padding(ui::tokens::SP3)
        .into()
}
