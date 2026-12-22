//! A chat row's text with its files and web addresses made clickable.

use crate::app::sessions::SessionsMsg;
use crate::app::Msg;
use crate::file_links::{FileRef, LinkSegmentCache};
use crate::ui::{self, Look, Role};
use iced::Element;

#[derive(Debug, Clone)]
enum ChatLink {
    File(FileRef),
    Web(String),
}

fn web(text: &str, out: &mut Vec<(String, Option<ChatLink>)>) {
    let chars: Vec<char> = text.chars().collect();
    let part = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let mut done = 0;
    for found in crate::web_links::plain(text) {
        if found.start > done {
            out.push((part(done, found.start), None));
        }
        out.push((part(found.start, found.end), Some(ChatLink::Web(found.url))));
        done = found.end;
    }
    if done < chars.len() {
        out.push((part(done, chars.len()), None));
    }
}

/// The row as linked text, or None when it names no file and no address.
pub(super) fn linked(
    look: &Look,
    folder: Option<&str>,
    cache: &LinkSegmentCache,
    text: &str,
) -> Option<Element<'static, Msg>> {
    let files = folder.and_then(|folder| crate::file_links::cached_segments(cache, folder, text));
    let mut segments = Vec::new();
    match files {
        Some(files) => {
            for segment in files {
                match &segment.link {
                    Some(file) => {
                        segments.push((segment.text.clone(), Some(ChatLink::File(file.clone()))))
                    }
                    None => web(&segment.text, &mut segments),
                }
            }
        }
        None => web(text, &mut segments),
    }
    if segments.iter().all(|(_, link)| link.is_none()) {
        return None;
    }
    let folder = folder.unwrap_or_default().to_string();
    Some(ui::linked_text(
        look,
        Role::Body,
        segments,
        move |link| match link {
            ChatLink::File(file) => Msg::FileLinkClick(folder.clone(), file),
            ChatLink::Web(url) => Msg::Sessions(SessionsMsg::OpenLink(url)),
        },
    ))
}
