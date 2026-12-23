//! How many rows each Home card takes while it has little to show. Cards with nothing in them give up rows, and the
//! arrangement with the fewest holes and the least height wins. Pure.

use crate::home_layout::{place, place_sized, Cell, HomeLayout};

/// The most rounds of changing one card at a time.
const ROUNDS: usize = 12;

/// The heights a card may take in rows, fewest first.
struct Choice {
    id: &'static str,
    rows: Vec<u16>,
    at: usize,
}

/// What an arrangement costs: a hole most, then the page's height, then rows a card does not need.
fn cost(cells: &[(&'static str, Cell)], columns: u16, choices: &[Choice]) -> u32 {
    let bottom = cells
        .iter()
        .map(|(_, cell)| u32::from(cell.row + cell.rows))
        .max()
        .unwrap_or(0);
    let taken: u32 = cells
        .iter()
        .map(|(_, cell)| u32::from(cell.span) * u32::from(cell.rows))
        .sum();
    let holes = (bottom * u32::from(columns)).saturating_sub(taken);
    let spare: u32 = choices
        .iter()
        .map(|choice| u32::from(choice.rows[choice.at] - choice.rows[0]))
        .sum();
    holes * 8 + bottom * 4 + spare
}

/// Places the cards as [`place`] does. `needs` gives, for a card and the rows it was given, the rows it could do
/// with instead, or nothing for a card that keeps its size. No card grows past the rows it was given unless
/// `needs` offers more.
pub fn fitted(
    layout: &HomeLayout,
    columns: u16,
    needs: impl Fn(&str, Cell) -> Vec<u16>,
) -> Vec<(&'static str, Cell)> {
    let saved = place(layout, columns);
    let mut choices: Vec<Choice> = saved
        .iter()
        .filter_map(|&(id, cell)| {
            let mut rows = needs(id, cell);
            if rows.is_empty() {
                return None;
            }
            rows.push(cell.rows);
            rows.retain(|rows| *rows > 0);
            rows.sort_unstable();
            rows.dedup();
            Some(Choice { id, rows, at: 0 })
        })
        .collect();
    if choices.is_empty() {
        return saved;
    }
    let arrange = |choices: &[Choice]| {
        place_sized(layout, columns, |id| {
            choices
                .iter()
                .find(|choice| choice.id == id)
                .map(|choice| choice.rows[choice.at])
        })
    };
    let mut best = cost(&arrange(&choices), columns, &choices);
    for _ in 0..ROUNDS {
        let mut change = None;
        for index in 0..choices.len() {
            let was = choices[index].at;
            for at in 0..choices[index].rows.len() {
                if at == was {
                    continue;
                }
                choices[index].at = at;
                let now = cost(&arrange(&choices), columns, &choices);
                if now < best {
                    best = now;
                    change = Some((index, at));
                }
            }
            choices[index].at = was;
        }
        let Some((index, at)) = change else {
            break;
        };
        choices[index].at = at;
    }
    arrange(&choices)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holes(cells: &[(&'static str, Cell)]) -> u32 {
        let bottom = cells.iter().map(|(_, c)| c.row + c.rows).max().unwrap_or(0);
        let taken: u32 = cells
            .iter()
            .map(|(_, c)| u32::from(c.span) * u32::from(c.rows))
            .sum();
        u32::from(bottom) * 12 - taken
    }

    #[test]
    fn quiet_cards_give_up_rows_without_leaving_holes() {
        let layout = HomeLayout::default();
        let tall = place(&layout, 12);
        // Nobody waits and there is no pull request; the waiting card may list past sessions instead.
        let cells = fitted(&layout, 12, |id, _| match id {
            "needs" => vec![2, 3, 4],
            "pr" => vec![2],
            _ => Vec::new(),
        });
        let rows = |id: &str| cells.iter().find(|(name, _)| *name == id).unwrap().1.rows;
        assert_eq!((rows("needs"), rows("pr")), (4, 2));
        assert_eq!(holes(&cells), 0);
        // A whole quiet day is a shorter page.
        let quiet = fitted(&layout, 12, |id, _| match id {
            "needs" | "pr" | "upnext" | "tokens" | "limits" => vec![2],
            "day" => vec![4],
            _ => Vec::new(),
        });
        let bottom = |cells: &[(&'static str, Cell)]| {
            cells.iter().map(|(_, c)| c.row + c.rows).max().unwrap()
        };
        assert!(bottom(&quiet) < bottom(&tall));
        assert_eq!(fitted(&layout, 12, |_, _| Vec::new()), tall);
    }
}
