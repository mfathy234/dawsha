//! The find bar over a terminal and the matches it lights.

use crate::app::term_find::{field_id, FindMsg};
use crate::app::term_tools::TermMsg;
use crate::app::{App, Msg};
use crate::pane::Pane;
use crate::term_find::{pattern, ranges, Find, Flag};
use crate::ui::{self, Look};
use iced::Element;

fn msg(message: FindMsg) -> Msg {
    Msg::Term(TermMsg::Find(message))
}

fn find_of<'a>(app: &'a App, pane: &Pane) -> Option<&'a Find> {
    app.term
        .find
        .as_ref()
        .filter(|(session, _)| *session == pane.snapshot.session)
        .map(|(_, find)| find)
}

/// The matches on the rows now shown: row, characters and whether it is the current one.
pub(super) fn marks(app: &App, pane: &Pane) -> Vec<(usize, usize, usize, bool)> {
    let Some(find) = find_of(app, pane) else {
        return Vec::new();
    };
    let Some(pattern) = pattern(&find.query, find.options) else {
        return Vec::new();
    };
    let cache = app.term.cache.get(&pane.snapshot.session);
    let mut out = Vec::new();
    for (r, line) in pane.snapshot.lines.iter().enumerate() {
        let kept = cache.and_then(|cache| {
            let row = cache.top(pane.offset) + r;
            let same = cache.rows.get(row)?.text == line.trim_end();
            same.then_some(row)
        });
        match kept {
            Some(row) => {
                for (number, found) in find.found.iter().enumerate() {
                    let here = found.spans.iter().filter(|span| span.0 == row);
                    out.extend(
                        here.map(|&(_, start, end)| (r, start, end, number == find.current)),
                    );
                }
            }
            None => out.extend(
                ranges(&pattern, find.options.word, line)
                    .into_iter()
                    .map(|(start, end)| (r, start, end, false)),
            ),
        }
    }
    out
}

pub(super) fn bar<'a>(app: &App, pane: &Pane, look: &Look) -> Option<Element<'a, Msg>> {
    let find = find_of(app, pane)?;
    let input = ui::field(look, "Find", find.query.clone())
        .id(field_id())
        .on_input(|query| msg(FindMsg::Query(query)))
        .on_submit(msg(FindMsg::Submit));
    let toggle = |label: &'static str, tip: &'static str, on: bool, flag: Flag| {
        let button = ui::btn(look, ui::Kind::Ghost, label)
            .size(ui::Size::Sm)
            .pressed(on)
            .on_press(msg(FindMsg::Toggle(flag)));
        ui::tip_on(look, button, tip)
    };
    let toggles = vec![
        toggle("Aa", "Match case", find.options.case, Flag::Case),
        toggle("W", "Whole word", find.options.word, Flag::Word),
        toggle(".*", "Regular expression", find.options.regex, Flag::Regex),
    ];
    let bar = ui::chat_rows::find_bar_with(
        look,
        input,
        find.count_label(),
        96.0,
        toggles,
        (
            msg(FindMsg::Step(-1)),
            msg(FindMsg::Step(1)),
            msg(FindMsg::Close),
        ),
    );
    Some(ui::on_escape(bar, msg(FindMsg::Close)))
}
