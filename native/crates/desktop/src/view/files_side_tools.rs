//! The Files panel's Dependencies tab, and the confirmations and menus of the bottom panel.

use crate::app::files::side_tools::packages;
use crate::app::{App, Msg};
use crate::files_ui::{FilesMsg, ToolTabMsg as T};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_devops::flow::Overview;
use dawsha_devops::prflow::{merge_copy, MergeMethod};
use dawsha_services::deps_outdated::{manager_label, BumpKind};
use iced::widget::{column, container, row};
use iced::{Alignment, Element, Length};

/// Rows shown before the list asks to be narrowed.
const PACKAGE_ROWS: usize = 200;
/// The room a package row needs beside its versions to stay on one line.
const PACKAGE_REST: f32 = 380.0;
/// The widest the merge button's words may be, so that it stays inside its dialog.
const MERGE_LABEL: f32 = 270.0;
/// The width of the filter and the check button.
const DEPS_CONTROLS: f32 = 370.0;

pub(super) fn act(message: T) -> Msg {
    Msg::Files(FilesMsg::ToolTab(message))
}

pub(super) fn muted<'a>(look: &Look, words: impl Into<String>) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text3, words.into()).into()
}

/// Puts plain text and controls at the text column of the rows below them.
pub(super) fn inset<'a>(content: impl Into<Element<'a, Msg>>) -> Element<'a, Msg> {
    container(content).padding([0.0, ui::tokens::SP2]).into()
}

pub(super) fn scrolled<'a>(look: &Look, body: iced::widget::Column<'a, Msg>) -> Element<'a, Msg> {
    ui::scroll(
        look,
        container(body.spacing(ui::tokens::SP2).width(Length::Fill))
            .padding([ui::tokens::SP2, ui::tokens::SP3]),
    )
}

/// The project line with the filter and the check button, on two rows when one is too narrow.
fn deps_head<'a>(
    look: Look,
    summary: String,
    chosen: Option<BumpKind>,
    checking: bool,
    updating: bool,
) -> Element<'a, Msg> {
    iced::widget::responsive(move |size| {
        let filter = ui::segmented(
            &look,
            ui::SegStyle::Quiet,
            true,
            [
                (None, "All"),
                (Some(BumpKind::Major), "Major"),
                (Some(BumpKind::Minor), "Minor"),
                (Some(BumpKind::Patch), "Patch"),
            ]
            .into_iter()
            .map(|(kind, label)| ui::segment(label, chosen == kind, act(T::Filter(kind))))
            .collect(),
        );
        let check = ui::btn(
            &look,
            Kind::Default,
            if checking {
                "Checking\u{2026}"
            } else {
                "Check for updates"
            },
        )
        .size(ui::Size::Sm)
        .on_press_maybe((!checking && !updating).then(|| act(T::Check)));
        let words = container(ui::fit_line(
            &look,
            Role::Secondary,
            Ink::Text2,
            summary.clone(),
        ))
        .width(Length::Fill);
        let controls = row![filter, check]
            .spacing(ui::tokens::SP2)
            .align_y(Alignment::Center);
        let needed = ui::text_width(&summary, Role::Secondary, None) + DEPS_CONTROLS;
        if needed > size.width {
            column![words, controls].spacing(ui::tokens::SP2).into()
        } else {
            row![words, controls]
                .spacing(ui::tokens::SP2)
                .align_y(Alignment::Center)
                .into()
        }
    })
    .height(Length::Shrink)
    .into()
}

pub(super) fn dependencies(app: &App, p: Palette) -> Element<'_, Msg> {
    let look = Look::new(p);
    let deps = &app.files.deps;
    let Some(projects) = &deps.projects else {
        return scrolled(
            &look,
            column![muted(&look, "Looking for package files\u{2026}")],
        );
    };
    let Some(project) = projects
        .iter()
        .find(|project| project.id == deps.project)
        .or_else(|| projects.first())
    else {
        let words = deps.error.clone().unwrap_or_else(|| {
            "No package.json, .NET project or requirements.txt in this project.".to_string()
        });
        return scrolled(&look, column![muted(&look, words)]);
    };
    let result = deps.results.get(&project.id);
    let manager = manager_label(project.manager);
    let summary = match result {
        _ if deps.checking => format!("{} \u{00b7} checking\u{2026}", project.label),
        None => format!(
            "{} \u{00b7} {manager} \u{00b7} not checked yet",
            project.label
        ),
        Some(checked) => {
            let count = checked.packages.len();
            let majors = checked
                .packages
                .iter()
                .filter(|package| package.change == BumpKind::Major)
                .count();
            let found = match count {
                0 => "everything is up to date".to_string(),
                1 => "1 available update".to_string(),
                count => format!("{count} available updates"),
            };
            let major = if majors > 0 {
                format!(", {majors} major")
            } else {
                String::new()
            };
            format!(
                "{} \u{00b7} {manager} \u{00b7} {found}{major}",
                project.label
            )
        }
    };
    let head = deps_head(look, summary, deps.filter, deps.checking, deps.updating);
    let mut body = column![head];
    if projects.len() > 1 {
        body = body.push(ui::segmented(
            &look,
            ui::SegStyle::Quiet,
            true,
            projects
                .iter()
                .map(|other| {
                    ui::segment(
                        other.label.clone(),
                        other.id == project.id,
                        act(T::Project(other.id.clone())),
                    )
                })
                .collect(),
        ));
    }
    if let Some(error) = &deps.error {
        body = body.push(ui::tc(&look, Role::Secondary, Ink::Danger, error.clone()));
    }
    if result.is_none() && !deps.checking && deps.error.is_none() {
        body = body.push(muted(
            &look,
            "Nothing runs until you press Check for updates.",
        ));
    }
    if let Some(checked) = result {
        let shown: Vec<_> = checked
            .packages
            .iter()
            .filter(|package| deps.filter.is_none_or(|kind| kind == package.change))
            .collect();
        if shown.is_empty() {
            body = body.push(muted(
                &look,
                if checked.packages.is_empty() {
                    "Everything is up to date."
                } else {
                    "No updates of this kind."
                },
            ));
        }
        let versions = |package: &dawsha_services::deps_outdated::OutdatedPackage| {
            format!(
                "{} \u{2192} {}",
                package.current.as_deref().unwrap_or("not installed"),
                package.latest
            )
        };
        let version_width = shown
            .iter()
            .take(PACKAGE_ROWS)
            .map(|package| ui::text_width(&versions(package), Role::MonoSm, None))
            .fold(0.0_f32, f32::max)
            .ceil()
            + ui::tokens::SP2;
        let rows: Vec<PackageRow> = shown
            .iter()
            .take(PACKAGE_ROWS)
            .map(|package| PackageRow {
                name: package.name.clone(),
                versions: versions(package),
                change: match package.change {
                    BumpKind::Major => "Major, may break",
                    BumpKind::Minor => "Minor",
                    BumpKind::Patch => "Patch",
                    BumpKind::Other => "Other",
                },
                ink: if package.change == BumpKind::Major {
                    Ink::Needs
                } else {
                    Ink::Text3
                },
                picked: deps.picked.contains(&package.name),
            })
            .collect();
        let idle = !deps.updating && !deps.checking;
        body = body.push(package_list(look, rows, version_width, idle));
        if shown.len() > PACKAGE_ROWS {
            body = body.push(muted(
                &look,
                format!(
                    "{} more. Choose a kind to narrow the list.",
                    shown.len() - PACKAGE_ROWS
                ),
            ));
        }
        if !checked.packages.is_empty() {
            let count = deps.picked.len();
            let label = match count {
                0 => "Update selected".to_string(),
                1 => "Update 1 package".to_string(),
                count => format!("Update {count} packages"),
            };
            let names: Vec<String> = deps.picked.iter().cloned().collect();
            body = body.push(
                ui::btn(&look, Kind::Primary, label)
                    .size(ui::Size::Sm)
                    .on_press_maybe(
                        (count > 0 && !deps.updating && !deps.checking).then(|| act(T::Ask(names))),
                    ),
            );
        }
    }
    if deps.updating {
        body = body.push(muted(&look, "Updating\u{2026}"));
    }
    if let Some((worked, output)) = &deps.output {
        body = body
            .push(ui::tc(
                &look,
                Role::Label,
                if *worked { Ink::Text2 } else { Ink::Danger },
                if *worked { "Updated" } else { "Update failed" },
            ))
            .push(ui::t(&look, Role::MonoSm, output.clone()));
    }
    scrolled(&look, body)
}

struct PackageRow {
    name: String,
    versions: String,
    change: &'static str,
    ink: Ink,
    picked: bool,
}

/// One line for each package; in a narrow panel its versions and kind go under the name.
fn package_list<'a>(
    look: Look,
    rows: Vec<PackageRow>,
    version_width: f32,
    idle: bool,
) -> Element<'a, Msg> {
    iced::widget::responsive(move |size| {
        let narrow = size.width < version_width + PACKAGE_REST;
        let mut list = column![].spacing(2);
        for package in &rows {
            let name = package.name.clone();
            let ticked = name.clone();
            let check = ui::check(&look, "", package.picked, move |_| {
                act(T::Pick(ticked.clone()))
            });
            let words = ui::fit_line(&look, Role::Body, Ink::Text, name.clone());
            let versions = ui::tc(&look, Role::MonoSm, Ink::Text2, package.versions.clone())
                .wrapping(iced::widget::text::Wrapping::None);
            let change = ui::tc(&look, Role::Caption, package.ink, package.change);
            let update = ui::btn(&look, Kind::Ghost, "Update")
                .size(ui::Size::Sm)
                .on_press_maybe(idle.then(|| act(T::Ask(vec![name]))));
            let line = if narrow {
                let under = row![versions, change]
                    .spacing(ui::tokens::SP2)
                    .align_y(Alignment::Center);
                row![
                    check,
                    column![words, under].width(Length::Fill),
                    Element::from(update)
                ]
            } else {
                row![
                    check,
                    container(words).width(Length::Fill),
                    container(versions).width(Length::Fixed(version_width)),
                    container(change).width(Length::Fixed(110.0)),
                    Element::from(update),
                ]
            };
            list = list.push(line.spacing(ui::tokens::SP2).align_y(Alignment::Center));
        }
        list.into()
    })
    .height(Length::Shrink)
    .into()
}

/// The update or merge confirmation, or the list of sessions the feedback can go to.
pub(super) fn with_dialogs<'a>(
    app: &'a App,
    look: &Look,
    screen: Element<'a, Msg>,
) -> Element<'a, Msg> {
    let deps = &app.files.deps;
    let ask = deps.ask.as_ref().and_then(|names| {
        let project = deps
            .projects
            .as_ref()?
            .iter()
            .find(|project| project.id == deps.project)?;
        crate::services_ui::update_ask(project, &packages(app, names))
    });
    if let Some(crate::services_ui::Ask::UpdatePackages {
        title,
        body,
        confirm,
        ..
    }) = ask
    {
        return ui::modal(
            look,
            screen,
            ui::dialog_frame(
                look,
                title,
                ui::t(look, Role::Body, body).into(),
                vec![
                    ui::btn(look, Kind::Default, "Cancel")
                        .on_press(act(T::Confirm(false)))
                        .into(),
                    ui::btn(look, Kind::Primary, confirm)
                        .on_press(act(T::Confirm(true)))
                        .into(),
                ],
            ),
            act(T::Confirm(false)),
        );
    }
    let pr = &app.files.pr;
    if let (true, Some(Overview::Ready { pr: Some(info), .. })) = (pr.confirm_merge, &pr.overview) {
        let copy = merge_copy(
            info.number,
            &info.title,
            &info.base,
            pr.method.unwrap_or(MergeMethod::Squash),
        );
        return ui::modal(
            look,
            screen,
            ui::dialog_frame(
                look,
                copy.title,
                ui::t(look, Role::Body, copy.body).into(),
                vec![
                    ui::btn(look, Kind::Default, "Cancel")
                        .on_press(act(T::MergeConfirm(false)))
                        .into(),
                    ui::btn(
                        look,
                        Kind::Danger,
                        // The message above has the whole title; the button keeps the number and its start.
                        ui::fit_width(&copy.confirm_label, MERGE_LABEL, Role::Label, None),
                    )
                    .on_press(act(T::MergeConfirm(true)))
                    .into(),
                ],
            ),
            act(T::MergeConfirm(false)),
        );
    }
    if let Some((at, hidden)) = &app.files.tabs_menu {
        let items: Vec<_> = hidden
            .iter()
            .map(|tab| {
                ui::menu_item(
                    look,
                    ui::Lead::None,
                    super::files_bottom_panel::panel_name(*tab).to_string(),
                    None,
                    false,
                    Some(Msg::Files(FilesMsg::BottomPanelSelect(*tab))),
                )
            })
            .collect();
        let height = items.len() as f32 * 34.0 + 12.0;
        let x = at.x.min(app.window.width - 208.0).max(8.0);
        let y = (at.y - height - 8.0).max(8.0);
        return iced::widget::stack![
            screen,
            ui::popup_layer(
                ui::menu(look, 200.0, items),
                ui::Anchor::At(x, y),
                act(T::TabsMenu(Vec::new()))
            )
        ]
        .into();
    }
    if let Some(at) = app.files.pr_send_menu {
        let mut items = vec![ui::menu_group(look, "Send to session")];
        for session in crate::app::files::review::live_sessions(app) {
            items.push(ui::menu_item(
                look,
                ui::Lead::None,
                session.title,
                None,
                false,
                Some(act(T::Send(Some(session.session)))),
            ));
        }
        let height = items.len() as f32 * 34.0;
        let x = at.x.min(app.window.width - 298.0).max(8.0);
        let y = at.y.min(app.window.height - height - 8.0).max(8.0);
        return iced::widget::stack![
            screen,
            ui::popup_layer(
                ui::menu(look, 290.0, items),
                ui::Anchor::At(x, y),
                act(T::SendMenu(false))
            )
        ]
        .into();
    }
    screen
}
