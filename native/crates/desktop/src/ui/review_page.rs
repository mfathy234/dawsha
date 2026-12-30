//! The frame of the review page: the title and byline, the changed file rows and the shape shown while it loads.

use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{fit_width, line, Role};
use iced::alignment::Vertical;
use iced::widget::text::{LineHeight, Span as TextSpan, Wrapping};
use iced::widget::{column, container, responsive, rich_text, row, Space};
use iced::{Background, Border, Color, Element, Length, Padding, Pixels};

const LINE: f32 = 20.0;

/// `text` cut from the front with "…" so that its end shows.
fn fit_end(text: &str, width: f32, role: Role) -> String {
    let reversed: String = text.chars().rev().collect();
    fit_width(&reversed, width, role, None)
        .chars()
        .rev()
        .collect()
}

/// A changed file: its name with the comment and line counts, and its folder under it.
pub fn review_file_row<'a, M: Clone + 'a>(
    look: &Look,
    path: &str,
    comments: usize,
    added: usize,
    removed: usize,
    selected: bool,
    press: M,
) -> Element<'a, M> {
    let look = *look;
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let mut head = row![super::fill_line(
        &look,
        Role::Body,
        Ink::Text,
        name.to_string()
    )]
    .spacing(6)
    .align_y(Vertical::Center);
    if comments > 0 {
        let words = if comments == 1 {
            "1 comment".to_string()
        } else {
            format!("{comments} comments")
        };
        head = head.push(line(&look, Role::Secondary, Ink::Text2, words));
    }
    if added > 0 {
        head = head.push(line(&look, Role::MonoSm, Ink::Accent, format!("+{added}")));
    }
    if removed > 0 {
        head = head.push(line(
            &look,
            Role::MonoSm,
            Ink::Danger,
            format!("−{removed}"),
        ));
    }
    let mut content = column![head];
    if !folder.is_empty() {
        let folder = folder.to_string();
        content = content.push(
            responsive(move |size| {
                line(
                    &look,
                    Role::Secondary,
                    Ink::Text3,
                    fit_end(&folder, size.width, Role::Secondary),
                )
                .into()
            })
            .height(Length::Fixed(16.0)),
        );
    }
    super::press::press(content)
        .width(Length::Fill)
        .padding(Padding::from([6.0, SP2]))
        .on_press(press)
        .style(move |_, status| iced::widget::button::Style {
            background: (selected || status == iced::widget::button::Status::Hovered)
                .then_some(Background::Color(look.hover)),
            text_color: look.p.text,
            border: Border {
                radius: R_CONTROL.into(),
                ..Border::default()
            },
            ..iced::widget::button::Style::default()
        })
        .into()
}

/// "who wants to merge branch into target", the branches in mono.
pub fn merge_line<'a, M: 'a>(
    look: &Look,
    author: &str,
    branch: &str,
    target: &str,
    place: &str,
) -> Element<'a, M> {
    let mono = |text: &str| {
        TextSpan::<'a, ()>::new(text.to_string())
            .font(super::fonts::mono())
            .size(12.0)
            .color(look.p.text)
    };
    let words = |text: String, color: Color| TextSpan::<'a, ()>::new(text).color(color);
    rich_text![
        words(format!("{author} wants to merge "), look.p.text2),
        mono(branch),
        words(" into ".to_string(), look.p.text2),
        mono(target),
        words(format!(" · {place}"), look.p.text3),
    ]
    .size(super::fonts::penned(13.0))
    .line_height(LineHeight::Absolute(Pixels(LINE)))
    .font(super::fonts::ui())
    .width(Length::Fill)
    .into()
}

/// The pull request's title over its page.
pub fn review_title<'a, M: 'a>(look: &Look, title: &str) -> Element<'a, M> {
    let look = *look;
    let title = title.to_string();
    responsive(move |size| {
        let shown = fit_width(&title, size.width, Role::PageTitle, None);
        iced::widget::text(shown)
            .size(18.0)
            .line_height(LineHeight::Absolute(Pixels(24.0)))
            .font(super::fonts::ui_medium())
            .color(look.p.text)
            .wrapping(Wrapping::None)
            .into()
    })
    .height(Length::Fixed(24.0))
    .into()
}

fn bar<'a, M: 'a>(look: &Look, percent: u16, height: f32) -> Element<'a, M> {
    row![
        container(super::skeleton(look, Length::Fill, height)).width(Length::FillPortion(percent)),
        Space::new().width(Length::FillPortion(100 - percent.min(99))),
    ]
    .into()
}

/// The page's shape in grey while the pull request is read.
pub fn review_skeleton<'a, M: 'a>(look: &Look) -> Element<'a, M> {
    let head = column![
        bar(look, 46, 18.0),
        bar(look, 34, 12.0),
        bar(look, 52, 12.0)
    ]
    .spacing(10)
    .padding(Padding::from([SP3, SP6]));
    let mut files = column![bar(look, 50, 12.0)].spacing(SP4);
    for percent in [72, 58, 80, 64, 70, 52] {
        files = files.push(bar(look, percent, 12.0));
    }
    let mut code = column![].spacing(10);
    for percent in [38, 62, 54, 71, 30, 66, 48, 58, 24, 69, 44, 52, 35, 60] {
        code = code.push(bar(look, percent, 12.0));
    }
    column![
        head,
        super::seam(look),
        row![
            container(files).width(Length::Fixed(260.0)).padding(SP3),
            super::seam_v(look),
            container(code)
                .width(Length::Fill)
                .padding(Padding::from([SP4, SP6])),
        ]
        .height(Length::Fill),
    ]
    .into()
}
