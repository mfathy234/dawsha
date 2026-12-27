//! How many rows each Home card takes while it has little to show. Cards with nothing in them give up rows, and the
//! arrangement with the fewest holes and the least height wins. Pure.

use crate::home_layout::{filled, place, place_sized, Cell, HomeLayout};

/// The most rounds of changing one card at a time.
const ROUNDS: usize = 12;

/// The heights a card may take in rows, fewest first.
struct Choice {
    id: &'static str,
    rows: Vec<u16>,
    at: usize,
}

/// How many cells above the last row no card covers.
fn holes(cells: &[(&'static str, Cell)], columns: u16) -> u32 {
    let taken: u32 = cells
        .iter()
        .map(|(_, cell)| u32::from(cell.span) * u32::from(cell.rows))
        .sum();
    (bottom(cells) * u32::from(columns)).saturating_sub(taken)
}

fn bottom(cells: &[(&'static str, Cell)]) -> u32 {
    cells
        .iter()
        .map(|(_, cell)| u32::from(cell.row + cell.rows))
        .max()
        .unwrap_or(0)
}

/// What an arrangement costs: a hole most, then the page's height, then rows a card does not need.
fn cost(cells: &[(&'static str, Cell)], columns: u16, choices: &[Choice]) -> u32 {
    let spare: u32 = choices
        .iter()
        .map(|choice| u32::from(choice.rows[choice.at] - choice.rows[0]))
        .sum();
    holes(cells, columns) * 8 + bottom(cells) * 4 + spare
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
    let whole = holes(&saved, columns) == 0;
    let arrange = |choices: &[Choice]| {
        let cells = place_sized(layout, columns, |id| {
            choices
                .iter()
                .find(|choice| choice.id == id)
                .map(|choice| choice.rows[choice.at])
        });
        // Cards widen into the room given up, unless the person left holes of their own.
        if whole {
            filled(cells, columns)
        } else {
            cells
        }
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
        assert_eq!(holes(&cells, 12), 0);
        // Somebody waits: the day grows beside the longer list and the chart gives up the row.
        let waiting = fitted(&layout, 12, |id, _| match id {
            "pr" => vec![2],
            "limits" => vec![4, 5, 6],
            "day" => vec![4, 5, 6],
            "tokens" => vec![3, 4],
            _ => Vec::new(),
        });
        let rows = |id: &str| waiting.iter().find(|(name, _)| *name == id).unwrap().1.rows;
        assert_eq!((rows("day"), rows("tokens")), (5, 3));
        assert_eq!(holes(&waiting, 12), 0);
        // A whole quiet day is a shorter page.
        let quiet = fitted(&layout, 12, |id, _| match id {
            "needs" | "pr" | "upnext" | "tokens" | "limits" => vec![2],
            "day" => vec![4],
            _ => Vec::new(),
        });
        assert!(bottom(&quiet) < bottom(&tall));
        assert_eq!(fitted(&layout, 12, |_, _| Vec::new()), tall);
    }
}
