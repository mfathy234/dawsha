//! Settings > Terminal: the shell and how terminal text reads.

use super::behaviour;
use super::{choice, line, toggle, Block, Keys};
use crate::app::settings_screen::SettingsMsg;
use crate::app::{App, Msg};
use crate::settings_terminal::RowSpace;
use crate::ui::{self, icons, Look, Role};

fn send(message: SettingsMsg) -> Msg {
    Msg::SettingsScreen(message)
}

pub(super) fn blocks<'a>(app: &App, look: &Look) -> Vec<Block<'a>> {
    let text = &app.settings.terminal_text;
    let shell = app.settings.shell.clone().unwrap_or_else(|| {
        crate::system_words::on("PowerShell (default)", "Your login shell (default)").into()
    });
    let spacing = RowSpace::ALL
        .map(|rows| {
            let pick = send(SettingsMsg::TerminalRows(rows));
            (rows.name(), text.rows == rows, pick)
        })
        .to_vec();
    let reading = vec![
        choice(
            look,
            "Spacing",
            Some("The room between terminal rows, in every theme.".into()),
            spacing,
            true,
        )
        .icon(icons::ROWS),
        toggle(
            look,
            "Limit line length",
            Some("In full screen the terminal stays at 120 columns, so long lines stay easy to read.".into()),
            text.limit_line_length,
            Some(send(SettingsMsg::LimitLines(!text.limit_line_length))),
        ).icon(icons::SWAP),
        toggle(
            look,
            "Reading view",
            Some(crate::shortcuts::shown("Opens when you scroll far back and folds long output into one row per command. Ctrl+Alt+Shift+R opens it from the keyboard; Ctrl+Alt+R opens the session summary.")),
            text.reading_on_scroll,
            Some(send(SettingsMsg::ReadingOnScroll(!text.reading_on_scroll))),
        ).icon(icons::READING),
        toggle(
            look,
            "Show images in the terminal",
            Some("Inline images, up to 32 MB per terminal.".into()),
            text.images,
            Some(send(SettingsMsg::Images(!text.images))),
        ).icon(icons::EYE),
        toggle(
            look,
            "Font ligatures",
            Some("Join programming symbols in fonts that support it.".into()),
            text.ligatures,
            Some(send(SettingsMsg::Ligatures(!text.ligatures))),
        ).icon(icons::CODE),
    ];
    vec![
        Block::Group(
            "Shell",
            "",
            vec![
                line(
                    look,
                    "Shell",
                    None,
                    ui::t(look, Role::Secondary, shell),
                    Keys::default(),
                )
                .icon(icons::TERMINAL),
                behaviour::drawer_height(app, look),
            ],
        ),
        Block::Group(
            "Reading",
            "How output is shown. Font and size are in Appearance.",
            reading,
        ),
    ]
}
