//! Settings > About.

use super::{action, line, Block, Item, Keys};
use crate::app::Msg;
use crate::ui::{self, icons, Kind, Look, Role};
use iced::widget::row;

const REPOSITORY: &str = "https://github.com/mfathy234/dawsha";

fn links<'a>(look: &Look) -> Item<'a> {
    let pages = [
        ("GitHub repository", REPOSITORY.to_string()),
        ("Releases", format!("{REPOSITORY}/releases")),
        ("License (MIT)", format!("{REPOSITORY}/blob/main/LICENSE")),
    ];
    let first = Msg::OpenExternal(pages[0].1.clone());
    let mut buttons = row![].spacing(ui::tokens::SP2);
    for (label, url) in pages {
        buttons = buttons.push(ui::btn(look, Kind::Ghost, label).on_press(Msg::OpenExternal(url)));
    }
    line(look, "Links", None, buttons, Keys::press(Some(first))).icon(icons::LINK)
}

pub(super) fn blocks<'a>(look: &Look) -> Vec<Block<'a>> {
    let info = crate::app_info::app_info();
    let folder = dawsha_supervisor::paths::data_dir();
    let program = vec![
        line(
            look,
            info.name,
            None,
            ui::t(look, Role::Mono, info.version),
            Keys::default(),
        )
        .icon(icons::INFO),
        line(
            look,
            "Platform",
            None,
            ui::t(
                look,
                Role::Secondary,
                format!("{} · {}", info.platform, info.architecture),
            ),
            Keys::default(),
        )
        .icon(icons::LAPTOP),
        links(look),
    ];
    let data = vec![
        action(
            look,
            "Data folder",
            Some(folder.display().to_string()),
            "Open data folder",
            Some(Msg::OpenDataFolder),
        )
        .icon(icons::FOLDER),
        line(
            look,
            "Settings file",
            Some(folder.join("settings.json").display().to_string()),
            iced::widget::Space::new(),
            Keys::default(),
        )
        .icon(icons::FILE),
        line(
            look,
            "Usage history",
            Some(folder.join("usage-history.json").display().to_string()),
            iced::widget::Space::new(),
            Keys::default(),
        )
        .icon(icons::CHART),
    ];
    vec![
        Block::Group("Dawsha", "", program),
        Block::Group(
            "Your data",
            crate::system_words::on(
                "Everything Dawsha keeps is on this PC.",
                "Everything Dawsha keeps is on this Mac.",
            ),
            data,
        ),
    ]
}
