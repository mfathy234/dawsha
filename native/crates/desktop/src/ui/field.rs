//! Text fields, search fields, toggles and checkboxes.

use super::icons;
use super::look::{alpha, Ink, Look};
use super::tokens::*;
use super::typo::{t, tc, Role};
use iced::alignment::Vertical;
use iced::widget::{checkbox, column, container, stack, text_editor, text_input, Id};
use iced::{Background, Border, Element, Length, Padding};

/// A text field. Build with [`field`], then convert into an element.
pub struct Field<'a, M> {
    look: Look,
    placeholder: String,
    value: String,
    on_input: Option<Box<dyn Fn(String) -> M + 'a>>,
    on_paste: Option<Box<dyn Fn(String) -> M + 'a>>,
    on_submit: Option<M>,
    search: bool,
    bare: bool,
    seamless: bool,
    mono: bool,
    compact: bool,
    secure: bool,
    label: Option<String>,
    help: Option<String>,
    error: Option<String>,
    id: Option<Id>,
    width: Length,
    height: Option<f32>,
    on_pane: bool,
    on_card: bool,
}

/// A field showing `value`, with `placeholder` when empty. Labels are never placeholders: add one with [`Field::label`].
pub fn field<'a, M>(
    look: &Look,
    placeholder: impl Into<String>,
    value: impl Into<String>,
) -> Field<'a, M> {
    Field {
        look: *look,
        placeholder: placeholder.into(),
        value: value.into(),
        on_input: None,
        on_paste: None,
        on_submit: None,
        search: false,
        bare: false,
        seamless: false,
        mono: false,
        compact: false,
        secure: false,
        label: None,
        help: None,
        error: None,
        id: None,
        width: Length::Fill,
        height: None,
        on_pane: false,
        on_card: false,
    }
}

impl<'a, M: Clone + 'a> Field<'a, M> {
    /// Called with the new text on every edit; without it the field is read-only.
    pub fn on_input(mut self, f: impl Fn(String) -> M + 'a) -> Self {
        self.on_input = Some(Box::new(f));
        self
    }
    /// Called with the complete field value after text is pasted.
    pub fn on_paste(mut self, f: impl Fn(String) -> M + 'a) -> Self {
        self.on_paste = Some(Box::new(f));
        self
    }
    /// Sent when Enter is pressed.
    pub fn on_submit(mut self, message: M) -> Self {
        self.on_submit = Some(message);
        self
    }
    /// The round search or filter look, with a leading search icon.
    pub fn search(mut self) -> Self {
        self.search = true;
        self
    }
    /// A borderless well, for a field inside a card; the focus ring stays.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }
    /// No surface of its own, for the one field of a card that already looks like a field.
    pub fn seamless(mut self) -> Self {
        self.seamless = true;
        self
    }
    /// Mono text: paths, commands and patterns.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    /// The 28 px toolbar size.
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    /// Hides the text (passwords and tokens).
    pub fn secure(mut self) -> Self {
        self.secure = true;
        self
    }
    /// A label above the field.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
    /// Help text below the field.
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
    /// Marks the field invalid with a message saying what to fix.
    pub fn error(mut self, error: Option<String>) -> Self {
        self.error = error;
        self
    }
    /// The widget id, for focusing the field.
    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }
    /// A height of its own, in pixels.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    /// The pane colour behind the text, for a field standing inside a well-coloured card.
    pub fn on_pane(mut self) -> Self {
        self.on_pane = true;
        self
    }
    /// A soft fill and no edge, for a field standing inside a row card; the focus ring stays.
    pub fn on_card(mut self) -> Self {
        self.on_card = true;
        self.bare = true;
        self
    }
    /// Sets the width (fields fill their row by default).
    pub fn width(mut self, width: Length) -> Self {
        self.width = width;
        self
    }
}

impl<'a, M: Clone + 'a> From<Field<'a, M>> for Element<'a, M> {
    fn from(f: Field<'a, M>) -> Self {
        let look = f.look;
        let invalid = f.error.is_some();
        let search = f.search;
        let height = f.height.unwrap_or(if f.compact { H_MD } else { H_XL });
        let on_pane = f.on_pane;
        let on_card = f.on_card;
        let bare = f.bare;
        let seamless = f.seamless;
        let (size, line_px, font) = if f.mono {
            Role::Mono.metrics()
        } else {
            Role::Body.metrics()
        };
        let left = if search { 36.0 } else { SP3 };
        let vertical = ((height - line_px) / 2.0).max(0.0);
        let mut input = text_input(&f.placeholder, &f.value)
            .size(size)
            .font(font)
            .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
            .secure(f.secure)
            .padding(Padding {
                top: vertical,
                bottom: vertical,
                left,
                right: if search { 14.0 } else { SP3 },
            })
            .width(Length::Fill)
            .style(move |_, status| {
                let mut style = input_style(&look, status, search, invalid);
                if on_pane {
                    style.background = Background::Color(look.p.surface);
                }
                if on_card {
                    style.background = Background::Color(super::select::card_fill(&look));
                }
                if bare && !matches!(status, text_input::Status::Focused { .. }) {
                    style.border.width = 0.0;
                    style.border.radius = R_CONTROL.into();
                }
                if seamless {
                    style.background = Background::Color(iced::Color::TRANSPARENT);
                    style.border.width = 0.0;
                }
                style
            });
        if let Some(on_input) = f.on_input {
            input = input.on_input(on_input);
        }
        if let Some(on_paste) = f.on_paste {
            input = input.on_paste(on_paste);
        }
        if let Some(message) = f.on_submit {
            input = input.on_submit(message);
        }
        if let Some(id) = f.id {
            input = input.id(id);
        }
        let boxed: Element<'a, M> = if search {
            let glyph = container(super::icon_sized(icons::SEARCH, ICON_MD, look.p.text3))
                .padding(Padding {
                    left: 14.0,
                    ..Padding::ZERO
                })
                .height(Length::Fixed(height))
                .align_y(Vertical::Center);
            stack![input, glyph].into()
        } else {
            input.into()
        };
        let mut col = column![].spacing(6).width(f.width);
        if let Some(label) = f.label {
            col = col.push(t(&look, Role::Label, label));
        }
        col = col.push(container(boxed).height(Length::Fixed(height)));
        if let Some(error) = f.error {
            col = col.push(tc(&look, Role::Secondary, Ink::Danger, error));
        } else if let Some(help) = f.help {
            col = col.push(t(&look, Role::Secondary, help));
        }
        col.into()
    }
}

/// The well, edge and focus ring of a text field.
pub fn input_style(
    look: &Look,
    status: text_input::Status,
    search: bool,
    invalid: bool,
) -> text_input::Style {
    let p = look.p;
    let (edge, width) = match status {
        _ if invalid => (p.err, 2.0),
        text_input::Status::Focused { .. } if look.sharp() => {
            (look.accent_ink, look.edge().1.max(2.0))
        }
        text_input::Status::Focused { .. } if look.paper() => (look.accent_ink, 1.5),
        text_input::Status::Focused { .. } => (look.field_focus, 1.0),
        _ if look.sharp() => look.edge(),
        text_input::Status::Hovered => (alpha(p.text, 28.0), 1.0),
        _ if look.paper() => look.edge(),
        _ => (look.field_ring, 1.0),
    };
    let disabled = status == text_input::Status::Disabled;
    text_input::Style {
        background: Background::Color(if disabled {
            alpha(p.well, 55.0)
        } else {
            p.well
        }),
        border: Border {
            color: edge,
            width,
            radius: look.corners(if search { R_PILL } else { R_TILE }),
        },
        icon: p.text3,
        placeholder: p.text3,
        value: if disabled {
            alpha(p.text, 55.0)
        } else {
            p.text
        },
        selection: alpha(p.accent, 35.0),
    }
}

/// An on/off switch: the thumb slides and the track colour eases.
pub fn toggle<'a, M: 'a>(
    look: &Look,
    on: bool,
    on_toggle: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    super::switch::switch(look, on, on_toggle).into()
}

/// An on/off switch that is disabled when its callback is absent.
pub fn toggle_maybe<'a, M: 'a>(
    look: &Look,
    on: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> M + 'a>>,
) -> Element<'a, M> {
    super::switch::switch_maybe(look, on, on_toggle).into()
}

/// A checkbox with its label to the right.
pub fn check<'a, M: 'a>(
    look: &Look,
    label: impl Into<String>,
    checked: bool,
    on_toggle: impl Fn(bool) -> M + 'a,
) -> Element<'a, M> {
    check_maybe(look, label, checked, Some(Box::new(on_toggle)))
}

/// A checkbox that is disabled when `on_toggle` is absent.
pub fn check_maybe<'a, M: 'a>(
    look: &Look,
    label: impl Into<String>,
    checked: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> M + 'a>>,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = Role::Body.metrics();
    let toggle: Option<std::rc::Rc<dyn Fn(bool) -> M + 'a>> = on_toggle.map(std::rc::Rc::from);
    let by_key = toggle.clone();
    let mark = checkbox(checked)
        .label(label.into())
        .on_toggle_maybe(toggle.map(|toggle| move |on| toggle(on)))
        .size(if look.pixel() { 18.0 } else { 14.0 })
        .spacing(SP2)
        .text_size(size)
        .text_line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .font(font)
        .style(move |_, status| {
            let checked = matches!(
                status,
                checkbox::Status::Active { is_checked: true }
                    | checkbox::Status::Hovered { is_checked: true }
                    | checkbox::Status::Disabled { is_checked: true }
            );
            checkbox::Style {
                // On Notebook a tick is a stroke of the pen in an open box.
                background: Background::Color(if checked && !look.paper() {
                    look.p.accent
                } else {
                    look.p.surface
                }),
                icon_color: if look.paper() {
                    look.accent_ink
                } else {
                    look.p.on_accent
                },
                border: Border {
                    color: match look.outline {
                        Some(pen) => pen,
                        None if checked => look.p.accent,
                        None => look.line_strong,
                    },
                    width: if look.pixel() { look.edge().1 } else { 1.0 },
                    radius: if look.sharp() { 0.0 } else { R_MICRO }.into(),
                },
                text_color: Some(look.p.text),
            }
        });
    let stop = super::focus::stop(mark).radius(4.0);
    match by_key {
        Some(toggle) => stop.press(move || vec![toggle(!checked)]).into(),
        None => stop.into(),
    }
}

/// A multi-line code editor in a recessed well, `height` pixels tall, in the mono font.
pub fn code_editor<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
) -> Element<'a, M> {
    editor(look, content, None, on_action, height, Role::Mono)
}

/// [`code_editor`] with an id, so the keyboard can be put in it.
pub fn code_editor_with_id<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    id: &'static str,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = Role::Mono.metrics();
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .id(iced::widget::Id::new(id))
        .on_action(on_action)
        .font(font)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .height(Length::Fixed(height))
        .padding(Padding::from([10.0, SP3]))
        .style(move |_, status| area_style(&look, status))
        .into()
}

/// The same well for words rather than code, in the interface font.
pub fn text_box<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
) -> Element<'a, M> {
    editor(look, content, None, on_action, height, Role::Body)
}

/// A `text_box` with a placeholder shown only while it is empty.
pub fn text_box_hinted<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    placeholder: &'a str,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
) -> Element<'a, M> {
    editor(
        look,
        content,
        Some(placeholder),
        on_action,
        height,
        Role::Body,
    )
}

/// A multi-line code editor with a placeholder shown only while its content is empty.
pub fn code_editor_with_placeholder<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    placeholder: Option<&'a str>,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
) -> Element<'a, M> {
    editor(look, content, placeholder, on_action, height, Role::Mono)
}

/// A `text_box` that Ctrl+Enter sends, with an id so it can take the keyboard.
pub fn send_box<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    id: &'static str,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    on_send: M,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = Role::Body.metrics();
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .id(iced::widget::Id::new(id))
        .on_action(on_action)
        .font(font)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .height(Length::Fixed(height))
        .padding(Padding::from([10.0, SP3]))
        .key_binding(move |press| {
            let send = matches!(press.status, text_editor::Status::Focused { .. })
                && press.modifiers.command()
                && matches!(
                    press.key.as_ref(),
                    iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                );
            if send {
                Some(text_editor::Binding::Custom(on_send.clone()))
            } else {
                crate::input::text_key(content, press)
            }
        })
        .style(move |_, status| area_style(&look, status))
        .into()
}

/// A message to write: the same well in the interface font, with an id so it can take the keyboard.
pub fn message_box<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    id: &'static str,
    placeholder: &'a str,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
) -> Element<'a, M> {
    let look = *look;
    let (size, _, font) = Role::Body.metrics();
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .id(id)
        .on_action(on_action)
        .placeholder(placeholder)
        .height(Length::Fixed(height))
        .size(size)
        .font(font)
        .padding(Padding::from([10.0, SP3]))
        .style(move |_, status| area_style(&look, status))
        .into()
}

fn editor<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    placeholder: Option<&'a str>,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
    height: f32,
    role: Role,
) -> Element<'a, M> {
    let look = *look;
    let (size, line_px, font) = role.metrics();
    let editor = text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .on_action(on_action);
    let editor = if let Some(placeholder) = placeholder {
        editor.placeholder(placeholder)
    } else {
        editor
    };
    editor
        .font(font)
        .size(size)
        .line_height(iced::widget::text::LineHeight::Absolute(line_px.into()))
        .height(Length::Fixed(height))
        .padding(Padding::from([10.0, SP3]))
        .style(move |_, status| area_style(&look, status))
        .into()
}

/// A multi-line field over content the caller keeps.
pub fn note_box<'a, M: Clone + 'a>(
    look: &Look,
    content: &'a text_editor::Content,
    placeholder: &'a str,
    height: f32,
    on_action: impl Fn(text_editor::Action) -> M + 'a,
) -> Element<'a, M> {
    let look = *look;
    text_editor(content)
        .key_binding(move |press| crate::input::text_key(content, press))
        .placeholder(placeholder)
        .on_action(on_action)
        .size(13)
        .font(Role::Body.metrics().2)
        .height(Length::Fixed(height))
        .padding(Padding::from([10.0, SP3]))
        .style(move |_, status| area_style(&look, status))
        .into()
}

/// The look of a multi-line field, for one that needs its own id.
pub fn area_style(look: &Look, status: text_editor::Status) -> text_editor::Style {
    let focused = matches!(status, text_editor::Status::Focused { .. });
    text_editor::Style {
        background: Background::Color(look.p.well),
        border: Border {
            color: if focused {
                look.field_focus
            } else {
                look.field_ring
            },
            width: if focused { 2.0 } else { 1.0 },
            radius: R_TILE.into(),
        },
        placeholder: look.p.text3,
        value: look.p.text,
        selection: alpha(look.p.accent, 35.0),
    }
}
