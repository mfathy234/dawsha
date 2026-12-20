//! The top bar: folder, resume, launchers, layout switch, status note, settings and the panel toggle.

use crate::app::{App, Layout, Msg, LAUNCHERS};
use crate::theme::{Palette, TOP_BAR};
use crate::updates::{pill_label, show_pill, UpdateStatus};
use iced::widget::{button, container, row, text, Space};
use iced::{Background, Border, Element, Length, Padding};

use super::widgets::{bold, control, mark_view, segment};

pub(super) fn top_bar(app: &App, p: Palette) -> Element<'_, Msg> {
    let theme = app.settings.theme;
    let mut bar = row![text("Dawsha").size(14).font(bold()).color(p.text)]
        .spacing(8)
        .padding(Padding::from([0.0, 12.0]))
        .height(Length::Fixed(TOP_BAR))
        .align_y(iced::Alignment::Center);
    bar = bar.push(Space::new().width(Length::Fixed(8.0)));
    let folder = app
        .settings
        .folder
        .as_deref()
        .map_or("Home folder".to_string(), crate::recent::label);
    bar = bar.push(
        button(
            row![
                text("Folder").size(12).color(p.text3),
                text(folder).size(13),
                text("▾").size(11).color(p.text3)
            ]
            .spacing(6),
        )
        .padding(Padding::from([4.0, 11.0]))
        .style(move |_, status| control(p, status, app.show_folders))
        .on_press(Msg::ToggleFolders),
    );
    bar = bar.push(
        button(text("Resume").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, app.show_resume))
            .on_press_maybe(app.link.as_ref().map(|_| Msg::ToggleResume)),
    );
    for (i, (kind, _, _)) in LAUNCHERS.iter().enumerate() {
        let label = row![mark_view(*kind, theme), text(kind.label()).size(13)]
            .spacing(7)
            .align_y(iced::Alignment::Center);
        bar = bar.push(
            button(label)
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, false))
                .on_press_maybe(app.link.as_ref().map(|_| Msg::Start(i))),
        );
    }
    bar = bar.push(
        button(text("In a new worktree").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, app.worktree_launch))
            .on_press(Msg::ToggleWorktreeLaunch),
    );
    bar = bar.push(Space::new().width(Length::Fill));
    bar = bar.push(segment(
        "Home",
        app.layout == Layout::Home,
        Msg::SetLayout(Layout::Home),
        p,
    ));
    bar = bar.push(segment(
        "Grid",
        app.layout == Layout::Grid,
        Msg::SetLayout(Layout::Grid),
        p,
    ));
    bar = bar.push(segment(
        "Focus",
        app.layout == Layout::Focus,
        Msg::SetLayout(Layout::Focus),
        p,
    ));
    bar = bar.push(segment(
        "Chat",
        app.layout == Layout::Chat,
        Msg::SetLayout(Layout::Chat),
        p,
    ));
    bar = bar.push(segment(
        "Missions",
        app.layout == Layout::Missions,
        Msg::SetLayout(Layout::Missions),
        p,
    ));
    bar = bar.push(segment(
        "Services",
        app.layout == Layout::Services,
        Msg::SetLayout(Layout::Services),
        p,
    ));
    bar = bar.push(segment(
        "Delivery",
        app.layout == Layout::Delivery,
        Msg::SetLayout(Layout::Delivery),
        p,
    ));
    bar = bar.push(Space::new().width(Length::Fixed(8.0)));
    if !app.status.is_empty() {
        let note = row![
            text(app.status.clone())
                .size(12)
                .color(p.err)
                .wrapping(iced::widget::text::Wrapping::None),
            button(text("×").size(13).color(p.err))
                .padding(Padding::from([0.0, 6.0]))
                .style(|_, _| button::Style::default())
                .on_press(Msg::DismissStatus),
        ]
        .spacing(4)
        .align_y(iced::Alignment::Center);
        bar = bar.push(container(note).max_width(520.0).clip(true));
    }
    if show_pill(&app.update) {
        let action = matches!(app.update.status, UpdateStatus::Ready | UpdateStatus::Error)
            .then_some(Msg::UpdatePressed);
        bar = bar.push(
            button(text(pill_label(&app.update)).size(13))
                .padding(Padding::from([4.0, 11.0]))
                .style(move |_, status| control(p, status, false))
                .on_press_maybe(action),
        );
    }
    bar = bar.push(
        button(text("Panel").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, app.panel.open))
            .on_press(Msg::TogglePanel),
    );
    bar = bar.push(
        button(text("Settings").size(13))
            .padding(Padding::from([4.0, 11.0]))
            .style(move |_, status| control(p, status, app.show_settings))
            .on_press(Msg::ToggleSettings),
    );
    container(bar)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(p.chrome)),
            border: Border {
                color: p.line,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}
