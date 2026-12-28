//! Dialogs. A destructive confirmation can only be built through [`confirm`], which names the item
//! in the message and on the button, so no screen can ask "Are you sure?" with an "OK".

use super::button::{btn, Kind};
use super::look::{Ink, Look};
use super::tokens::*;
use super::typo::{tc, Role};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{column, container, mouse_area, opaque, rich_text, row, span, stack};
use iced::{Element, Length};

/// The action a confirmation asks about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    /// Close a session or tab.
    Close,
    /// Delete a file, folder or record.
    Delete,
    /// Discard changes.
    Discard,
    /// Remove an item from a list.
    Remove,
    /// Stop a running process.
    Stop,
    /// Free a busy port.
    Free,
    /// Overwrite with new content.
    Overwrite,
    /// Restore an earlier version.
    Restore,
    /// Run a project-owned tool after the user approves it.
    Run,
    /// Empty a list of entries.
    Clear,
    /// Install a newer version of a program.
    Update,
    /// Install a program that is missing.
    Install,
    /// Put another session in a pane's place.
    Replace,
    /// End a mission for good.
    Abort,
}

impl Verb {
    /// The verb as a button word.
    pub fn word(self) -> &'static str {
        match self {
            Verb::Close => "Close",
            Verb::Delete => "Delete",
            Verb::Discard => "Discard",
            Verb::Remove => "Remove",
            Verb::Stop => "Stop",
            Verb::Free => "Free",
            Verb::Overwrite => "Overwrite",
            Verb::Restore => "Restore",
            Verb::Run => "Run",
            Verb::Clear => "Clear",
            Verb::Update => "Update",
            Verb::Install => "Install",
            Verb::Replace => "Replace",
            Verb::Abort => "Abort",
        }
    }

    /// Whether the action loses something.
    pub fn destructive(self) -> bool {
        !matches!(
            self,
            Verb::Restore | Verb::Run | Verb::Update | Verb::Install
        )
    }
}

/// Shortens `name` in the middle to at most `max` characters.
pub fn shorten(name: &str, max: usize) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= max {
        return name.to_string();
    }
    let keep = max.saturating_sub(1);
    let head = keep.div_ceil(2);
    let tail = keep - head;
    let start: String = chars[..head].iter().collect();
    let end: String = chars[chars.len() - tail..].iter().collect();
    format!("{start}…{end}")
}

/// The title of a confirmation: "Close this session?"
pub fn confirm_title(verb: Verb, kind: &str) -> String {
    format!("{} this {kind}?", verb.word())
}

/// The confirm button's label: the verb and the item's name.
pub fn confirm_label(verb: Verb, item: &str) -> String {
    // The mark keeps the closing quote after an Arabic name.
    let name = shorten(item, 28);
    let arabic = name.chars().any(|c| ('\u{590}'..='\u{8FF}').contains(&c));
    let mark = if arabic { "\u{200E}" } else { "" };
    format!("{} “{name}{mark}”", verb.word())
}

/// A confirmation dialog for one item. `consequence` follows the quoted name ("is still running. Closing it stops the agent.").
pub fn confirm<'a, M: Clone + 'a>(
    look: &Look,
    verb: Verb,
    kind: &str,
    item: &str,
    consequence: &str,
    on_confirm: M,
    on_cancel: M,
) -> Element<'a, M> {
    // The mark keeps the sentence in its own order when the name is Arabic.
    let name = format!("\u{200E}“{item}”\u{200E}");
    let message: iced::widget::text::Rich<'a, (), M> = rich_text![
        span(name)
            .font(super::fonts::ui_medium())
            .color(look.p.text),
        span(format!(" {consequence}")).color(look.p.text2),
    ]
    .size(Role::Body.metrics().0)
    .line_height(iced::widget::text::LineHeight::Absolute(
        Role::Body.metrics().1.into(),
    ));
    let confirm = btn(
        look,
        if verb.destructive() {
            Kind::Danger
        } else {
            Kind::Primary
        },
        confirm_label(verb, item),
    )
    .on_press(on_confirm);
    let cancel = btn(look, Kind::Default, "Cancel").on_press(on_cancel);
    dialog_frame(
        look,
        confirm_title(verb, kind),
        message.into(),
        vec![cancel.into(), confirm.into()],
    )
}

/// A confirmation for many items: the button says how many, the names are listed in a well.
pub fn confirm_many<'a, M: Clone + 'a>(
    look: &Look,
    verb: Verb,
    kind_plural: &str,
    names: &[String],
    on_confirm: M,
    on_cancel: M,
) -> Element<'a, M> {
    let mut list = column![].spacing(2);
    for name in names.iter().take(5) {
        list = list.push(tc(look, Role::Mono, Ink::Text, shorten(name, 60)));
    }
    if names.len() > 5 {
        list = list.push(tc(
            look,
            Role::Secondary,
            Ink::Text3,
            format!("and {} more", names.len() - 5),
        ));
    }
    let body = column![
        tc(
            look,
            Role::Body,
            Ink::Text2,
            format!("This affects {} {kind_plural}:", names.len())
        ),
        super::card::tile(look, super::card::Tile::Well, list).width(Length::Fill)
    ]
    .spacing(SP3);
    let confirm = btn(
        look,
        if verb.destructive() {
            Kind::Danger
        } else {
            Kind::Primary
        },
        format!("{} {} {kind_plural}", verb.word(), names.len()),
    )
    .on_press(on_confirm);
    let cancel = btn(look, Kind::Default, "Cancel").on_press(on_cancel);
    dialog_frame(
        look,
        format!("{} {} {kind_plural}?", verb.word(), names.len()),
        body.into(),
        vec![cancel.into(), confirm.into()],
    )
}

/// The shared dialog frame: title, body and end-aligned actions (secondary first, primary last).
pub fn dialog_frame<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    body: Element<'a, M>,
    actions: Vec<Element<'a, M>>,
) -> Element<'a, M> {
    dialog_frame_sized(look, title, body, actions, DIALOG)
}

/// A [`dialog_frame`] of another width, for a dialog whose rows need more room.
pub fn dialog_frame_sized<'a, M: 'a>(
    look: &Look,
    title: impl Into<String>,
    body: Element<'a, M>,
    actions: Vec<Element<'a, M>>,
    width: f32,
) -> Element<'a, M> {
    let look = *look;
    let mut buttons = row![].spacing(SP2).align_y(Vertical::Center);
    for action in actions {
        buttons = buttons.push(action);
    }
    container(
        column![
            tc(&look, Role::DialogTitle, Ink::Text, title.into()),
            body,
            container(buttons.wrap().align_x(Horizontal::Right)).align_right(Length::Fill)
        ]
        .spacing(SP3),
    )
    .width(Length::Fixed(width))
    .padding(SP6)
    .style(move |_| super::card::dialog_style(&look))
    .into()
}

/// Shows `dialog` over `base` behind a scrim; clicking the scrim sends `on_dismiss`.
pub fn modal<'a, M: Clone + 'a>(
    look: &Look,
    base: impl Into<Element<'a, M>>,
    dialog: impl Into<Element<'a, M>>,
    on_dismiss: M,
) -> Element<'a, M> {
    let scrim = look.p.scrim;
    let centred = container(super::focus::layer(opaque(dialog)))
        .center(Length::Fill)
        .align_x(Horizontal::Center);
    let layer = mouse_area(
        super::enter::enter(centred, super::motion::ARRIVE_RISE, super::motion::ARRIVE)
            .scrim(scrim),
    )
    .on_press(on_dismiss);
    // Fill the area even when `base` is empty, or the dialog would be laid out at zero size.
    stack![base.into(), opaque(layer)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// [`modal`] with the dialog's top held `top` from the window's, for a list whose height changes
/// while it is typed into.
pub fn modal_top<'a, M: Clone + 'a>(
    look: &Look,
    base: impl Into<Element<'a, M>>,
    dialog: impl Into<Element<'a, M>>,
    top: f32,
    on_dismiss: M,
) -> Element<'a, M> {
    let scrim = look.p.scrim;
    let held = container(super::focus::layer(opaque(dialog)))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(iced::Padding::ZERO.top(top))
        .align_x(Horizontal::Center);
    let layer = mouse_area(
        super::enter::enter(held, super::motion::ARRIVE_RISE, super::motion::ARRIVE).scrim(scrim),
    )
    .on_press(on_dismiss);
    stack![base.into(), opaque(layer)]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// A dialog over the whole window behind a fading scrim, rising into place. Clicks outside it
/// do nothing; the dialog's own buttons close it.
pub fn dialog_layer<'a, M: 'a>(look: &Look, dialog: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let centred = container(super::focus::layer(opaque(dialog)))
        .center(Length::Fill)
        .padding(SP4);
    opaque(
        super::enter::enter(centred, super::motion::ARRIVE_RISE, super::motion::ARRIVE)
            .scrim(look.p.scrim),
    )
}

/// [`dialog_layer`] for a window that is only looked at: a press outside it sends `on_dismiss`.
pub fn dialog_layer_closing<'a, M: Clone + 'a>(
    look: &Look,
    dialog: impl Into<Element<'a, M>>,
    on_dismiss: M,
) -> Element<'a, M> {
    let centred = container(super::focus::layer(opaque(dialog)))
        .center(Length::Fill)
        .padding(SP4);
    let layer = super::enter::enter(centred, super::motion::ARRIVE_RISE, super::motion::ARRIVE)
        .scrim(look.p.scrim);
    opaque(mouse_area(layer).on_press(on_dismiss))
}

/// A dialog body in a card of `width`, for content that is not a plain confirmation.
pub fn dialog_card<'a, M: 'a>(
    look: &Look,
    width: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fixed(width))
        .padding(SP6)
        .style(move |_| super::card::dialog_style(&look))
        .into()
}

/// [`dialog_card`] with a narrow gutter, for a list that fills it.
pub fn dialog_card_dense<'a, M: 'a>(
    look: &Look,
    width: f32,
    content: impl Into<Element<'a, M>>,
) -> Element<'a, M> {
    let look = *look;
    container(content)
        .width(Length::Fixed(width))
        .padding(SP3)
        .style(move |_| super::card::dialog_style(&look))
        .into()
}
