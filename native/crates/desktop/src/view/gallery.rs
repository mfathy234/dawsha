//! The design system gallery: every component in every state, for checking the design and for screenshots.

use crate::app::{Layout, Msg};
use crate::theme::Palette;
use crate::ui::{
    self, icons, BarSize, ChipSize, IconSize, Kind, Lead, Level, Look, Role, SegStyle, Severity,
    Size, Tile, Tone, Verb,
};
use iced::widget::{column, row};
use iced::{Element, Length};

fn noop() -> Msg {
    Msg::SetLayout(Layout::Gallery)
}

fn noop_text(_: String) -> Msg {
    noop()
}

fn noop_bool(_: bool) -> Msg {
    noop()
}

pub(super) fn gallery_view(p: Palette) -> Element<'static, Msg> {
    let look = Look::new(p);
    let l = &look;
    let buttons = row![
        ui::btn(l, Kind::Primary, "Save command").on_press(noop()),
        ui::btn(l, Kind::Default, "Choose folder…")
            .icon(icons::FOLDER)
            .on_press(noop()),
        ui::btn(l, Kind::Ghost, "Refresh")
            .icon(icons::REFRESH)
            .on_press(noop()),
        ui::btn(l, Kind::Danger, "Delete “orders.ts”").on_press(noop()),
        ui::btn(l, Kind::DangerQuiet, "Discard…").on_press(noop()),
        ui::btn::<Msg>(l, Kind::Default, "Disabled"),
        ui::btn(l, Kind::Default, "Search")
            .hint("Ctrl K")
            .size(Size::Sm)
            .on_press(noop()),
        ui::icon_btn(
            l,
            icons::SEARCH,
            "Search",
            IconSize::Md,
            false,
            Some(noop())
        ),
        ui::icon_btn(l, icons::PIN, "Pinned", IconSize::Md, true, Some(noop())),
        ui::split(
            l,
            Kind::Primary,
            Size::Lg,
            "New session",
            None,
            false,
            noop(),
            noop()
        ),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .wrap();
    let chips = row![
        ui::chip(l, Tone::Neutral, "Neutral"),
        ui::chip(l, Tone::Muted, "Idle"),
        ui::chip(l, Tone::Working, "Working · 2 agents").icon(icons::BOLT),
        ui::chip(l, Tone::Needs, "Needs you"),
        ui::chip(l, Tone::Done, "Done"),
        ui::chip(l, Tone::Error, "Exited"),
        ui::chip(l, Tone::Neutral, "main")
            .mono()
            .icon(icons::BRANCH),
        ui::chip(l, Tone::Needs, "0 need you")
            .dot()
            .size(ChipSize::Lg),
        ui::chip(l, Tone::Accent, "1 working")
            .dot()
            .size(ChipSize::Lg),
        ui::chip(l, Tone::Muted, "small").size(ChipSize::Sm),
        ui::counter(l, Tone::Neutral, "3"),
    ]
    .spacing(8)
    .align_y(iced::Alignment::Center)
    .wrap();
    let bars = column![
        ui::bar(l, Some(0.62), BarSize::Md, Level::Normal, false),
        ui::bar(l, Some(0.86), BarSize::Lg, Level::High, false),
        ui::bar(l, Some(1.0), BarSize::Sm, Level::Full, false),
        ui::bar(l, None, BarSize::Md, Level::Normal, false),
        ui::bar(l, Some(0.0), BarSize::Md, Level::Normal, false),
    ]
    .spacing(12)
    .width(Length::Fixed(360.0));
    let controls = row![
        ui::segmented(
            l,
            SegStyle::Accent,
            false,
            vec![
                ui::segment("Grid", true, noop()),
                ui::segment("Board", false, noop()),
                ui::segment("Side panel", false, noop())
            ]
        ),
        ui::segmented(
            l,
            SegStyle::Quiet,
            true,
            vec![
                ui::segment("Terminal", true, noop()),
                ui::segment("Chat", false, noop())
            ]
        ),
        ui::toggle(l, true, noop_bool),
        ui::toggle(l, false, noop_bool),
        ui::check(l, "Also delete the worktree folder", true, noop_bool),
    ]
    .spacing(16)
    .align_y(iced::Alignment::Center)
    .wrap();
    let fields = row![
        ui::field(l, "Find a session", "")
            .search()
            .on_input(noop_text)
            .width(Length::Fixed(260.0)),
        ui::field(l, "npm run dev", "")
            .label("Run command")
            .help("Runs in the project folder.")
            .on_input(noop_text)
            .width(Length::Fixed(260.0)),
        ui::field(l, "", "8080x")
            .label("Port")
            .error(Some("Use a number from 1 to 65535.".into()))
            .on_input(noop_text)
            .width(Length::Fixed(200.0)),
    ]
    .spacing(16);
    let rows = column![
        ui::group_header(l, "Projects", vec![ui::counter(l, Tone::Neutral, "2")]),
        ui::list_row(l, "Refactor totals module")
            .lead(Lead::Icon(icons::TERMINAL))
            .secondary("acme-web · 2 agents")
            .trailing(ui::chip(l, Tone::Working, "Working"))
            .selected(true)
            .raised_selection()
            .on_press(noop()),
        ui::list_row(l, "Add invoice CSV export")
            .lead(Lead::Well(icons::FILE))
            .meta("12:07")
            .trailing(ui::chip(l, Tone::Muted, "Idle"))
            .on_press(noop()),
        ui::list_row(l, "docs-site")
            .light()
            .lead(Lead::Icon(icons::FOLDER))
            .on_press(noop()),
    ]
    .spacing(2)
    .width(Length::Fixed(380.0));
    let cards = row![
        ui::anchor(
            l,
            column![
                row![
                    ui::t(l, Role::Display, "Good afternoon").color(look.anchor_ink),
                    ui::chip(l, Tone::OnDark, "1 working").dot()
                ]
                .spacing(10)
                .align_y(iced::Alignment::Center),
                ui::tile(
                    l,
                    Tile::Anchor,
                    column![
                        row![
                            ui::tc(l, Role::MetricXl, ui::Ink::Anchor, "1"),
                            ui::tc(l, Role::Body, ui::Ink::AnchorMuted, "/ 2 done today")
                        ]
                        .spacing(6)
                        .align_y(iced::Alignment::End),
                        ui::bar(l, Some(0.62), BarSize::Hero, Level::Normal, true),
                        ui::tc(
                            l,
                            Role::Secondary,
                            ui::Ink::AnchorMuted,
                            "Claude Code 5h · 62% · resets 13:47"
                        ),
                    ]
                    .spacing(10)
                )
                .width(Length::Fill),
                row![
                    ui::btn(l, Kind::Inverse, "Go to what needs you").on_press(noop()),
                    ui::btn(l, Kind::OnAnchor, "Customize").on_press(noop())
                ]
                .spacing(8),
            ]
            .spacing(16)
        )
        .width(Length::FillPortion(7)),
        ui::card_headed(
            l,
            "Needs you",
            vec![ui::btn(l, Kind::Ghost, "Inbox")
                .size(Size::Sm)
                .on_press(noop())
                .into()],
            ui::empty_line(l, "Nothing needs you right now.")
        )
        .width(Length::FillPortion(5)),
    ]
    .spacing(16);
    let states = row![
        ui::card(
            l,
            ui::empty(
                l,
                "No run commands yet",
                "Add the command that starts this project, and it will run here.",
                vec![ui::btn(l, Kind::Primary, "Add command")
                    .on_press(noop())
                    .into()]
            )
        )
        .width(Length::Fill),
        ui::card(
            l,
            ui::error_block(
                l,
                "Couldn't load the solution",
                "The build tools did not answer.",
                Some("dotnet: exit code 1".into()),
                vec![ui::btn(l, Kind::Default, "Try again")
                    .on_press(noop())
                    .into()]
            )
        )
        .width(Length::Fill),
    ]
    .spacing(16);
    let callouts = column![
        ui::callout(
            l,
            Severity::Warning,
            "Folder not found: <demo>/acme-web. Choose its new location to resume this session.",
            Some(
                ui::btn(l, Kind::Default, "Choose…")
                    .size(Size::Sm)
                    .on_press(noop())
                    .into()
            )
        ),
        ui::callout(
            l,
            Severity::Error,
            "The worktree setup failed; the agent did not start.",
            None
        ),
        ui::loading(l, "Loading the solution"),
    ]
    .spacing(10);
    let dialog = ui::confirm(
        l,
        Verb::Close,
        "session",
        "Refactor totals module",
        "is still running. Closing it stops the agent; unsaved terminal output is lost.",
        noop(),
        noop(),
    );
    let tabs = ui::tabs(
        l,
        true,
        vec![
            ui::tab("orders.ts", true, noop()),
            ui::tab("README.md", false, noop()),
            ui::tab("report.py", false, noop()),
        ],
    );
    let mut icon_row = row![].spacing(10);
    for (_, icon) in icons::ALL {
        icon_row = icon_row.push(ui::icon_ink(l, *icon, 18.0, ui::Ink::Text2));
    }
    let settings = ui::panel(
        l,
        vec![
            ui::setting_row(
                l,
                "Pip",
                Some("Show the companion over the terminals.".into()),
                ui::toggle(l, true, noop_bool),
            ),
            ui::setting_row(
                l,
                "Terminal font size",
                None,
                ui::segmented(
                    l,
                    SegStyle::Accent,
                    true,
                    vec![
                        ui::segment("12", false, noop()),
                        ui::segment("13", true, noop()),
                        ui::segment("14", false, noop()),
                    ],
                ),
            ),
        ],
    );
    let menu = ui::menu(
        l,
        240.0,
        vec![
            ui::menu_item(
                l,
                Lead::Icon(icons::TERMINAL),
                "Claude Code",
                Some("Ctrl 1".into()),
                true,
                Some(noop()),
            ),
            ui::menu_separator(l),
            ui::menu_item(
                l,
                Lead::Icon(icons::FOLDER),
                "Open folder",
                None,
                false,
                Some(noop()),
            ),
        ],
    );
    let overlays = row![
        ui::select_button(l, "Geist", false, noop()),
        menu,
        ui::card_headed(
            l,
            "A card inside a card",
            vec![],
            ui::card(l, ui::empty_line(l, "No edge and no second fill."))
        )
        .width(Length::Fill),
    ]
    .spacing(16);
    let body = column![
        ui::t(l, Role::PageTitle, "Design system"),
        ui::section(l, "Buttons", None, buttons),
        ui::section(l, "Chips", None, chips),
        ui::section(
            l,
            "Striped bars",
            Some("62%, 86% (high), full, no reading, zero.".into()),
            bars
        ),
        ui::section(l, "Controls", None, controls),
        ui::section(l, "Fields", None, fields),
        ui::section(l, "List rows", None, rows),
        ui::section(l, "Tabs", None, tabs),
        ui::section(l, "Cards", None, cards),
        ui::section(l, "Settings panel", None, settings),
        ui::section(l, "Pickers, menus and nesting", None, overlays),
        ui::section(l, "Empty and error", None, states),
        ui::section(l, "Callouts", None, callouts),
        ui::section(l, "Confirm dialog", None, dialog),
        ui::section(l, "Icons", None, icon_row.wrap()),
    ]
    .spacing(24);
    ui::page(l, body)
}
