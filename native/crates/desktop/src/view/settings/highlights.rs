//! The highlight rules under Settings > Notifications.

use super::{action, choice, line, toggle, Item, Keys};
use crate::app::highlights::{Ask, HighlightMsg};
use crate::app::{App, Msg};
use crate::highlights::{
    default_rules, first_match, problem, Color as Tint, Rule, Trigger, SAMPLE_LINES,
};
use crate::theme::Palette;
use crate::ui::{self, Ink, Kind, Look, Role, Verb};
use iced::widget::{column, container, row};
use iced::{Element, Length};

fn send(message: HighlightMsg) -> Msg {
    Msg::Highlight(message)
}

/// What a match does besides colouring the line.
fn note(rule: &Rule) -> Option<&'static str> {
    match rule.trigger {
        Some(Trigger::Notify) => Some("Notifies"),
        Some(Trigger::Needs) => Some("Marks needs you"),
        None => None,
    }
}

fn rule_row<'a>(look: &Look, index: usize, rule: &Rule) -> Item<'a> {
    let edit = send(HighlightMsg::Edit(index));
    let remove = send(HighlightMsg::AskRemove(index));
    let mut face = row![
        ui::swatch(rule.color.tint(), 10.0, 10.0, 3.0),
        container(ui::fit_line(
            look,
            Role::Label,
            Ink::Text,
            rule.pattern.clone()
        ))
        .width(Length::Fill),
    ]
    .spacing(ui::tokens::SP2)
    .align_y(iced::Alignment::Center);
    if let Some(note) = note(rule) {
        face = face.push(ui::tc(look, Role::Secondary, Ink::Text2, note));
    }
    let face = face
        .push(ui::btn(look, Kind::Ghost, "Edit").on_press(edit.clone()))
        .push(ui::btn(look, Kind::Ghost, "Remove").on_press(remove.clone()))
        .padding([ui::tokens::SP1, ui::tokens::SP4]);
    let keys = Keys {
        activate: Some(edit),
        back: None,
        next: Some(remove),
    };
    let words = super::words(&rule.pattern, note(rule));
    Item::new(words, face, keys)
}

/// Sample terminal lines coloured as the terminal would colour them.
fn preview<'a>(app: &App, look: &Look) -> Item<'a> {
    let settings = &app.settings.highlights;
    let state = &app.highlights;
    let typed = (problem(&state.pattern, state.regex).is_none()).then(|| Rule {
        pattern: state.pattern.trim().to_string(),
        color: state.color,
        regex: state.regex,
        trigger: state.trigger,
    });
    let mut lines: Vec<(String, Option<Tint>)> = SAMPLE_LINES
        .iter()
        .map(|text| {
            let color = first_match(&settings.rules, text).map(|r| r.color);
            (text.to_string(), color)
        })
        .collect();
    if let Some(rule) = typed {
        let sample = if rule.regex {
            format!("matches /{}/", rule.pattern)
        } else {
            format!("a line with {} in it", rule.pattern)
        };
        let color = first_match(std::slice::from_ref(&rule), &sample).map(|r| r.color);
        lines.push((ui::fit_text(&sample, 60), color));
    }
    let light = look.light;
    let enabled = settings.enabled;
    let rows = lines.into_iter().map(|(text, color)| {
        let color = color.filter(|_| enabled);
        let words = container(ui::line(look, Role::MonoSm, Ink::Text, text))
            .width(Length::Fill)
            .padding([2.0, ui::tokens::SP2]);
        let tint = color.map(|c| c.tint());
        ui::highlighted(words.into(), tint, light, Length::Fill, ui::tokens::SP2)
    });
    let face = container(iced::widget::Column::with_children(rows))
        .padding([ui::tokens::SP2, ui::tokens::SP4]);
    Item::new("highlight preview", face, Keys::default())
}

fn form<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let state = &app.highlights;
    let hint = if state.regex {
        "Regular expression"
    } else {
        "Word or phrase"
    };
    let field = ui::field(look, hint, state.pattern.clone())
        .on_input(|text| send(HighlightMsg::Pattern(text)))
        .on_submit(send(HighlightMsg::Submit));
    let mut face = column![field].spacing(ui::tokens::SP2);
    if let Some(error) = state.error {
        face = face.push(ui::tc(look, Role::Secondary, Ink::Danger, error));
    }
    let editing = state.editing.is_some();
    let title = if editing { "Edit rule" } else { "New rule" };
    let colors = Tint::ALL
        .into_iter()
        .map(|c| (c.label(), state.color == c, send(HighlightMsg::Color(c))))
        .collect();
    let trigger = |label, value| {
        (
            label,
            state.trigger == value,
            send(HighlightMsg::Trigger(value)),
        )
    };
    let submit = send(HighlightMsg::Submit);
    let mut buttons = row![].spacing(ui::tokens::SP2);
    if editing {
        buttons = buttons
            .push(ui::btn(look, Kind::Ghost, "Cancel").on_press(send(HighlightMsg::CancelEdit)));
    }
    buttons = buttons.push(
        ui::btn(
            look,
            Kind::Default,
            if editing { "Save" } else { "Add rule" },
        )
        .on_press(submit.clone()),
    );
    vec![
        Item::new(
            "new rule pattern",
            container(face).padding([ui::tokens::SP2, ui::tokens::SP4]),
            Keys::default(),
        ),
        choice(look, "Rule color", None, colors, true),
        toggle(
            look,
            "Regex",
            None,
            state.regex,
            Some(send(HighlightMsg::Regex(!state.regex))),
        ),
        choice(
            look,
            "When a line matches",
            None,
            vec![
                trigger("Highlight only", None),
                trigger("Notify me", Some(Trigger::Notify)),
                trigger("Needs you", Some(Trigger::Needs)),
            ],
            true,
        ),
        line(look, title, None, buttons, Keys::press(Some(submit))),
    ]
}

pub(super) fn rows<'a>(app: &App, look: &Look) -> Vec<Item<'a>> {
    let settings = &app.settings.highlights;
    let mut items = vec![toggle(
        look,
        "Highlight lines",
        Some(
            "Lines are matched as they arrive, ignoring case. The first matching rule sets the color."
                .into(),
        ),
        settings.enabled,
        Some(send(HighlightMsg::Enabled(!settings.enabled))),
    )];
    items.extend(
        settings
            .rules
            .iter()
            .enumerate()
            .map(|(index, rule)| rule_row(look, index, rule)),
    );
    items.push(preview(app, look));
    items.extend(form(app, look));
    let changed = settings.rules != default_rules();
    items.push(action(
        look,
        "Defaults",
        Some("Replaces your rules with the built-in error, warning and success words.".into()),
        "Reset to defaults",
        changed.then(|| send(HighlightMsg::AskReset)),
    ));
    items
}

/// The question before a rule is removed or all of them are replaced.
pub fn dialog(app: &App, p: Palette) -> Option<Element<'_, Msg>> {
    let look = Look::new(p);
    let (verb, kind, name, consequence) = match app.highlights.ask? {
        Ask::Remove(index) => (
            Verb::Remove,
            "highlight rule",
            app.settings.highlights.rules.get(index)?.pattern.clone(),
            "will stop colouring lines.",
        ),
        Ask::Reset => (
            Verb::Overwrite,
            "set of rules",
            "your highlight rules".to_string(),
            "will be replaced by the built-in words.",
        ),
    };
    let question = ui::confirm(
        &look,
        verb,
        kind,
        &name,
        consequence,
        send(HighlightMsg::Confirm),
        send(HighlightMsg::Cancel),
    );
    Some(ui::dialog_layer(&look, question))
}
