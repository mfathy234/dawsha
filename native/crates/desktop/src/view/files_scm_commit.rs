//! One commit's details: who and when, the files it changed, and the diff of the one picked.

use super::{commit_date, scm};
use crate::app::files::history::{CommitFileChange, FileCommitDetails};
use crate::app::Msg;
use crate::files_ui::ScmUi;
use crate::ui::diff::{DiffLine, DiffMark};
use crate::ui::{self, IconSize, Ink, Kind, Look, Role};
use iced::widget::{column, container, row};
use iced::{Element, Length};

const WIDTH: f32 = 920.0;
const LIST_WIDTH: f32 = 250.0;
const SUMMARY_HEIGHT: f32 = 150.0;
const BODY_HEIGHT: f32 = 380.0;
const MOST_ROWS: usize = 4000;

type Panel = crate::files_ui::ScmPanel;

fn list(items: &[String]) -> String {
    if items.is_empty() {
        "None".to_string()
    } else {
        items.join(", ")
    }
}

fn term<'a>(look: &Look, label: &'static str, value: String) -> Element<'a, Msg> {
    row![
        container(ui::tc(look, Role::Secondary, Ink::Text3, label)).width(Length::Fixed(72.0)),
        container(ui::tc(look, Role::Secondary, Ink::Text, value)).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn summary(look: &Look, detail: &FileCommitDetails) -> Element<'static, Msg> {
    let mut info = column![term(look, "Author", detail.author.clone())].spacing(ui::tokens::SP1);
    if let Some((committer, at)) = &detail.committer {
        let value = format!("{committer} \u{00b7} {}", commit_date(*at));
        info = info.push(term(look, "Committer", value));
    }
    info = info
        .push(term(look, "Date", commit_date(detail.authored_at)))
        .push(term(look, "Parents", list(&detail.parents)))
        .push(term(look, "Branch", list(&detail.branches)))
        .push(term(look, "Refs", list(&detail.refs)))
        .push(
            row![
                container(ui::tc(look, Role::Secondary, Ink::Text3, "Hash"))
                    .width(Length::Fixed(72.0)),
                container(ui::line(look, Role::MonoSm, Ink::Text, detail.hash.clone()))
                    .width(Length::Fill)
                    .clip(true),
                ui::btn(look, Kind::Default, "Copy")
                    .size(ui::Size::Sm)
                    .on_press(scm(ScmUi::Copy(detail.hash.clone()))),
            ]
            .spacing(ui::tokens::SP2)
            .align_y(iced::Alignment::Center),
        );
    column![
        info,
        ui::tc(look, Role::Body, Ink::Text, detail.message.clone())
    ]
    .spacing(ui::tokens::SP2)
    .into()
}

fn counts(file: &CommitFileChange) -> String {
    match (file.added, file.removed) {
        (Some(added), Some(removed)) => format!("+{added} \u{2212}{removed}"),
        _ => "binary".to_string(),
    }
}

fn files<'a>(look: &Look, detail: &FileCommitDetails) -> Element<'a, Msg> {
    let total = format!(
        "{} {} \u{00b7} +{} \u{2212}{}",
        detail.files_changed,
        if detail.files_changed == 1 {
            "file"
        } else {
            "files"
        },
        detail.added,
        detail.removed
    );
    let mut rows = column![].spacing(2);
    for file in &detail.files {
        let (folder, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        let ink = match file.status {
            'A' => Ink::Done,
            'D' => Ink::Danger,
            _ => Ink::Text2,
        };
        rows = rows.push(ui::file_row(
            look,
            ui::FileRow {
                lead: ui::tc(look, Role::MonoSm, ink, file.status.to_string()).into(),
                name: name.to_string(),
                folder: folder.to_string(),
                trailing: Some(ui::tc(look, Role::MonoSm, Ink::Text3, counts(file)).into()),
                selected: file.path == detail.shown,
                on_press: scm(ScmUi::CommitShow(file.path.clone())),
                on_right_press: None,
            },
        ));
    }
    column![
        ui::tc(look, Role::Secondary, Ink::Text3, total),
        ui::scroll(look, rows)
    ]
    .spacing(ui::tokens::SP1)
    .into()
}

/// The rows of a unified diff: the line, and its number in the old and the new version.
fn parse(diff: &str) -> Vec<(DiffMark, Option<usize>, Option<usize>, String)> {
    let start = |part: Option<&str>| {
        part.and_then(|part| part.get(1..))
            .and_then(|part| part.split(',').next())
            .and_then(|number| number.parse::<usize>().ok())
    };
    let mut rows = Vec::new();
    let (mut old, mut new, mut inside) = (0, 0, false);
    for line in diff.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            let mut parts = header.split(' ');
            if let (Some(from), Some(to)) = (start(parts.next()), start(parts.next())) {
                (old, new, inside) = (from, to, true);
            }
            continue;
        }
        if !inside {
            continue;
        }
        let text = line.get(1..).unwrap_or_default().to_string();
        match line.as_bytes().first() {
            Some(b'+') => {
                rows.push((DiffMark::Added, None, Some(new), text));
                new += 1;
            }
            Some(b'-') => {
                rows.push((DiffMark::Removed, Some(old), None, text));
                old += 1;
            }
            Some(b' ') => {
                rows.push((DiffMark::Same, Some(old), Some(new), text));
                old += 1;
                new += 1;
            }
            Some(b'\\') => {}
            _ => inside = false,
        }
    }
    rows
}

fn drawn(mark: DiffMark, number: Option<usize>, text: String) -> DiffLine {
    DiffLine {
        number,
        text,
        spans: Vec::new(),
        mark,
        hunk: None,
    }
}

type Pair = (Option<usize>, Option<DiffLine>, Option<DiffLine>);

/// Removed lines stand beside the added lines that replace them.
fn paired(rows: Vec<(DiffMark, Option<usize>, Option<usize>, String)>) -> Vec<Pair> {
    let mut pairs: Vec<Pair> = Vec::new();
    let mut open: Option<usize> = None;
    for (mark, old, new, text) in rows {
        match mark {
            DiffMark::Same => {
                open = None;
                let left = drawn(mark, old, text.clone());
                pairs.push((None, Some(left), Some(drawn(mark, new, text))));
            }
            DiffMark::Removed => {
                open = open.or(Some(pairs.len()));
                pairs.push((None, Some(drawn(mark, old, text)), None));
            }
            DiffMark::Added => {
                let line = drawn(mark, new, text);
                match open.and_then(|at| pairs.get_mut(at).filter(|pair| pair.2.is_none())) {
                    Some(pair) => {
                        pair.2 = Some(line);
                        open = open.map(|at| at + 1);
                    }
                    None => {
                        open = None;
                        pairs.push((None, None, Some(line)));
                    }
                }
            }
        }
    }
    pairs
}

fn note<'a>(look: &Look, text: &str) -> Element<'a, Msg> {
    ui::tc(look, Role::Secondary, Ink::Text3, text.to_string()).into()
}

fn file_view<'a>(look: &Look, detail: &FileCommitDetails, panel: &Panel) -> Element<'a, Msg> {
    let status = detail
        .files
        .iter()
        .find(|file| file.path == detail.shown)
        .map_or('M', |file| file.status);
    let one_column = panel.commit_inline || status != 'M';
    let mut bar = row![container(ui::line(
        look,
        Role::Label,
        Ink::Text,
        format!("\u{200E}{}", detail.shown)
    ))
    .width(Length::Fill)
    .clip(true)]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if status == 'M' {
        bar = bar.push(ui::segmented(
            look,
            ui::SegStyle::Quiet,
            true,
            vec![
                ui::segment(
                    "Inline",
                    panel.commit_inline,
                    scm(ScmUi::CommitInline(true)),
                ),
                ui::segment(
                    "Side by side",
                    !panel.commit_inline,
                    scm(ScmUi::CommitInline(false)),
                ),
            ],
        ));
    }
    let mut rows = parse(&detail.diff);
    let cut = !panel.commit_full && rows.len() > MOST_ROWS;
    if !panel.commit_full {
        rows.truncate(MOST_ROWS);
    }
    let shortened = detail.truncated || cut;
    if shortened {
        bar = bar.push(
            ui::btn(look, Kind::Ghost, "Show full diff")
                .size(ui::Size::Sm)
                .on_press(scm(ScmUi::CommitFull)),
        );
    }
    bar = bar.push(
        ui::btn(
            look,
            Kind::Default,
            if panel.commit_text {
                "Show the diff"
            } else {
                "Open file at this commit"
            },
        )
        .size(ui::Size::Sm)
        .on_press_maybe(detail.text.is_some().then(|| scm(ScmUi::CommitText))),
    );
    let dark = look.p.bg.r + look.p.bg.g + look.p.bg.b < 1.5;
    let size = Role::MonoSm.metrics().0;
    let text = detail.text.as_ref().filter(|_| panel.commit_text);
    let body: Element<'a, Msg> = if let Some(text) = text {
        ui::scroll(look, ui::tc(look, Role::MonoSm, Ink::Text, text.clone())).into()
    } else if detail.binary {
        note(look, "Binary file; no text diff is available.")
    } else if rows.is_empty() {
        // Loading and errors are held in place of the diff.
        let held = detail.diff.lines().next().unwrap_or_default();
        note(
            look,
            if held.is_empty() || held.starts_with("diff --git") {
                "No line changes."
            } else {
                held
            },
        )
    } else if one_column {
        let lines = rows
            .into_iter()
            .map(|(mark, old, new, text)| drawn(mark, new.or(old), text))
            .collect();
        ui::diff::inline(look, dark, size, lines, None, None)
    } else {
        ui::diff::side_by_side(look, dark, size, paired(rows), None, None)
    };
    let mut view = column![bar, container(body).height(Length::Fill)].spacing(ui::tokens::SP2);
    if shortened {
        view = view.push(ui::tc(
            look,
            Role::Caption,
            Ink::Text3,
            "This diff is shortened to keep the view responsive.",
        ));
    }
    view.into()
}

pub(super) fn details_dialog(
    look: &Look,
    detail: &FileCommitDetails,
    panel: &Panel,
) -> Element<'static, Msg> {
    let subject = detail.message.lines().next().unwrap_or("Commit");
    let head = row![
        ui::btn(look, Kind::Ghost, "Activity")
            .icon(ui::icons::CHEVRON_LEFT)
            .size(ui::Size::Sm)
            .on_press(scm(ScmUi::DetailClose)),
        container(ui::line(
            look,
            Role::CardTitle,
            Ink::Text,
            subject.to_string()
        ))
        .width(Length::Fill)
        .clip(true),
        ui::icon_btn(
            look,
            ui::icons::CLOSE_SMALL,
            "Close",
            IconSize::Sm,
            false,
            Some(scm(ScmUi::DetailClose)),
        ),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    let changed = row![
        container(files(look, detail)).width(Length::Fixed(LIST_WIDTH)),
        ui::seam_v(look),
        container(file_view(look, detail, panel)).width(Length::Fill),
    ]
    .spacing(ui::tokens::SP3);
    let body = column![
        head,
        container(ui::scroll(look, summary(look, detail))).height(Length::Fixed(SUMMARY_HEIGHT)),
        ui::seam(look),
        container(changed).height(Length::Fixed(BODY_HEIGHT)),
    ]
    .spacing(ui::tokens::SP3);
    ui::dialog_card(look, WIDTH, body)
}
