//! The Changes view of the editor area: the chosen file against the version on main.

use super::{letter, scm};
use crate::app::{App, Msg};
use crate::files_ui::{ImageView, ScmDiff, ScmHunk, ScmMenu, ScmUi};
use crate::theme::Palette;
use crate::ui::diff::{DiffLine, DiffMark, Extras};
use crate::ui::{self, Ink, Kind, Look, Role};
use dawsha_editor::{Span, SyntaxHighlighter};
use iced::widget::{column, container, row, Space};
use iced::{Element, Length};
use std::rc::Rc;

/// Files longer than this are shown without syntax colours.
const COLOUR_LINES: usize = 3000;

/// The chosen file's changes, when the Changes view has something to show for it.
pub(in super::super) fn changes(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let state = &app.files.scm;
    let look = Look::new(p);
    let dark = !app.settings.theme.is_light();
    let size = app.settings.font_size;
    if let Some(path) = &state.since_selected {
        let diff = state.since_diff.as_ref()?;
        return Some(text_diff(
            &look,
            path,
            diff,
            false,
            dark,
            size,
            state.side_by_side,
            None,
        ));
    }
    let path = state.selected.as_deref()?;
    if app.files.active_path().is_some_and(|active| active != path) {
        return None;
    }
    if let Some(image) = state.panel.image.as_ref().filter(|i| i.path == path) {
        let tracked = state.status.as_ref().is_some_and(|status| {
            status
                .info
                .files
                .iter()
                .any(|file| file.path == path && letter(file).0 != 'A')
        });
        return Some(picture(&look, image, tracked));
    }
    let diff = state.diff.as_ref()?;
    let extras = super::files_scm_review::extras(app, path, diff, &look);
    Some(text_diff(
        &look,
        path,
        diff,
        true,
        dark,
        size,
        state.side_by_side,
        extras,
    ))
}

fn coloured(path: &str, text: &str, dark: bool) -> (Vec<String>, Vec<Vec<Span>>) {
    let lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut spans = vec![Vec::new(); lines.len()];
    if lines.len() <= COLOUR_LINES {
        let mut highlighter = SyntaxHighlighter::new(dawsha_editor::language_for_path(path), dark);
        highlighter.update(&lines, 0);
        for (index, slot) in spans.iter_mut().enumerate() {
            *slot = highlighter.spans(index).to_vec();
        }
    }
    (lines, spans)
}

/// The new-side line numbers a hunk covers.
fn covers(hunk: &ScmHunk, line: usize) -> bool {
    let [_, _, start, count] = hunk.coordinates;
    line + 1 >= start && line < start + count.max(1)
}

fn text_diff<'a>(
    look: &Look,
    path: &str,
    diff: &ScmDiff,
    actions: bool,
    dark: bool,
    size: f32,
    split: bool,
    extras: Extras<Msg>,
) -> Element<'a, Msg> {
    let (old, old_spans) = coloured(path, &diff.base, dark);
    let (new, new_spans) = coloured(path, &diff.current, dark);
    let line = |lines: &[String], spans: &[Vec<Span>], at: usize, mark| DiffLine {
        number: Some(at + 1),
        text: lines.get(at).cloned().unwrap_or_default(),
        spans: spans.get(at).cloned().unwrap_or_default(),
        mark,
        hunk: None,
    };
    let owned = path.to_string();
    let on_hunk: Option<Rc<dyn Fn(usize) -> Msg>> = Some(Rc::new(move |index| {
        scm(ScmUi::Menu(ScmMenu::Hunk(owned.clone(), index)))
    }));
    let mut taken = vec![false; diff.hunks.len()];
    // The first changed row of each hunk carries the hunk's button.
    let mut claim = |at: usize| -> Option<usize> {
        let index = diff.hunks.iter().position(|hunk| covers(hunk, at))?;
        let seen = taken.get_mut(index)?;
        (actions && !std::mem::replace(seen, true)).then_some(index)
    };
    if split {
        let mut next_new = 0;
        let rows = dawsha_editor::side_by_side(&diff.base, &diff.current)
            .into_iter()
            .map(|pair| {
                let same = pair.change == dawsha_editor::LineChange::Same;
                let mark = |changed| if same { DiffMark::Same } else { changed };
                let left = pair
                    .left
                    .map(|(at, _)| line(&old, &old_spans, at, mark(DiffMark::Removed)));
                let mut right = pair
                    .right
                    .map(|(at, _)| (at, line(&new, &new_spans, at, mark(DiffMark::Added))));
                let hunk = (!same)
                    .then(|| claim(right.as_ref().map_or(next_new, |(at, _)| *at)))
                    .flatten();
                if let Some((at, _)) = &right {
                    next_new = at + 1;
                }
                (hunk, left, right.take().map(|(_, line)| line))
            })
            .collect();
        return ui::diff::side_by_side(look, dark, size, rows, on_hunk, extras);
    }
    let mut lines = Vec::new();
    let mut next_new = 0;
    for part in dawsha_editor::inline_diff(&diff.base, &diff.current) {
        let mut drawn = match (part.change, part.other_index, part.base_index) {
            (dawsha_editor::LineChange::Same, Some(at), _) => {
                line(&new, &new_spans, at, DiffMark::Same)
            }
            (dawsha_editor::LineChange::Removed, _, Some(at)) => {
                let mut removed = line(&old, &old_spans, at, DiffMark::Removed);
                removed.number = None;
                removed
            }
            (_, Some(at), _) => line(&new, &new_spans, at, DiffMark::Added),
            _ => continue,
        };
        if drawn.mark != DiffMark::Same {
            drawn.hunk = claim(part.other_index.unwrap_or(next_new));
        }
        if let Some(at) = part.other_index {
            next_new = at + 1;
        }
        lines.push(drawn);
    }
    ui::diff::inline(look, dark, size, lines, on_hunk, extras)
}

/// A changed image, alone or split against the version on main.
fn picture<'a>(look: &Look, image: &ImageView, tracked: bool) -> Element<'a, Msg> {
    if let Some(error) = &image.error {
        return ui::error_block(
            look,
            "Couldn't show this image.",
            error.clone(),
            None,
            Vec::new(),
        );
    }
    let Some(now) = image.now.clone() else {
        return ui::loading(look, "Loading the image\u{2026}");
    };
    let comparing = image.comparing && image.base.is_some();
    let note = format!(
        "{} \u{00b7} {} KB",
        image.path,
        (image.size.saturating_add(512) / 1024).max(1)
    );
    let mut bar = row![container(ui::line(look, Role::Secondary, Ink::Text3, note))
        .width(Length::Fill)
        .clip(true)]
    .spacing(ui::tokens::SP3)
    .align_y(iced::Alignment::Center);
    if tracked && image.base.is_some() {
        bar = bar.push(
            ui::btn(
                look,
                Kind::Default,
                if comparing {
                    "Back to the image"
                } else {
                    "Compare with main"
                },
            )
            .size(ui::Size::Sm)
            .on_press(scm(ScmUi::ImageToggle)),
        );
    }
    let mut body = column![container(bar).padding([ui::tokens::SP2, ui::tokens::SP4])];
    match image.base.clone().filter(|_| comparing) {
        Some(base) => {
            let tags = row![
                ui::tc(look, Role::Caption, Ink::Text2, "Main"),
                Space::new().width(Length::Fill),
                ui::tc(look, Role::Caption, Ink::Text2, "Now"),
            ];
            body = body.push(
                column![
                    tags,
                    ui::wipe::wipe(base, now, image.split, look.p.text),
                    ui::slider(
                        look,
                        0..=100,
                        image.split,
                        "%",
                        |split| scm(ScmUi::ImageSplit(split)),
                        scm(ScmUi::ImageSplit(image.split)),
                    ),
                ]
                .spacing(ui::tokens::SP2)
                .padding(ui::tokens::SP4)
                .align_x(iced::Alignment::Center),
            );
        }
        None => {
            body = body.push(
                container(ui::image_full_handle(now, 2000.0))
                    .center_x(Length::Fill)
                    .center_y(Length::Fill)
                    .padding(ui::tokens::SP4),
            );
        }
    }
    body.height(Length::Fill).into()
}
