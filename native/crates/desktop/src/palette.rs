//! The command palette's matching, ranking, groups and group jumps, as the Electron app does them.

/// The order the groups are listed in; other groups come after these.
pub const GROUP_ORDER: [&str; 5] = [
    "Sessions",
    "Closed sessions",
    "Actions",
    "Projects",
    "Layouts",
];
/// The group of the lately run commands, shown first while nothing is typed.
pub const RECENT_GROUP: &str = "Recent";
/// How many lately run commands that group holds.
pub const RECENT_LIMIT: usize = 6;
const KEYWORD_PENALTY: f64 = 300.0;

/// Something the palette can list.
pub trait PaletteItem {
    /// A stable id.
    fn id(&self) -> &str;
    /// The words on the row.
    fn title(&self) -> &str;
    /// The group it is listed under.
    fn group(&self) -> &str;
    /// Extra words that find it.
    fn keywords(&self) -> Option<&str>;
    /// Whether it shows only once something is typed.
    fn search_only(&self) -> bool;
}

/// A plain item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// A stable id.
    pub id: String,
    /// The words on the row.
    pub title: String,
    /// The group.
    pub group: String,
    /// Extra words that find it.
    pub keywords: Option<String>,
    /// Shown only once something is typed.
    pub search_only: bool,
}

impl PaletteItem for Item {
    fn id(&self) -> &str {
        &self.id
    }
    fn title(&self) -> &str {
        &self.title
    }
    fn group(&self) -> &str {
        &self.group
    }
    fn keywords(&self) -> Option<&str> {
        self.keywords.as_deref()
    }
    fn search_only(&self) -> bool {
        self.search_only
    }
}

/// How well a query matches a text, and which characters of it matched.
#[derive(Debug, Clone, PartialEq)]
pub struct Match {
    /// Higher is better.
    pub score: f64,
    /// Character positions in the text, rising.
    pub indexes: Vec<usize>,
}

/// One listed item: its place in the list given to [`build_groups`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The item's index.
    pub index: usize,
    /// The matched characters of its title.
    pub indexes: Vec<usize>,
}

/// A label and its rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// The words above the rows.
    pub label: String,
    /// The rows, best first.
    pub rows: Vec<Row>,
}

/// Lower case, one character for one, so positions stay those of the original.
fn lower(text: &str) -> Vec<char> {
    text.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect()
}

fn is_word_start(text: &[char], index: usize) -> bool {
    index
        .checked_sub(1)
        .and_then(|before| text.get(before))
        .is_none_or(|c| c.is_whitespace() || "-_/.:'\"([".contains(*c))
}

/// Character counts are small, so they convert exactly.
fn number(value: usize) -> f64 {
    u32::try_from(value).map_or(f64::from(u32::MAX), f64::from)
}

fn subsequence(token: &[char], text: &[char]) -> Option<Match> {
    let mut indexes = Vec::with_capacity(token.len());
    let mut from = 0;
    for wanted in token {
        let found = text.get(from..)?.iter().position(|c| c == wanted)? + from;
        indexes.push(found);
        from = found + 1;
    }
    let (first, last) = (*indexes.first()?, *indexes.last()?);
    let mut score = 400.0 - number(last - first);
    for (position, &index) in indexes.iter().enumerate() {
        if position > 0 && index == indexes[position - 1] + 1 {
            score += 8.0;
        }
        if is_word_start(text, index) {
            score += 12.0;
        }
    }
    Some(Match { score, indexes })
}

fn match_token(token: &[char], text: &[char]) -> Option<Match> {
    let found = text.windows(token.len()).position(|part| part == token);
    let Some(at) = found else {
        return subsequence(token, text);
    };
    let start = if is_word_start(text, at) { 200.0 } else { 0.0 };
    Some(Match {
        score: 1000.0 + start - number(at) - (number(text.len()) - number(token.len())) * 0.1,
        indexes: (at..at + token.len()).collect(),
    })
}

/// Matches every word of `query` against `text`; None when one of them is not in it.
pub fn fuzzy_match(query: &str, text: &str) -> Option<Match> {
    let text = lower(text);
    let mut score = 0.0;
    let mut indexes = Vec::new();
    for token in query.split_whitespace() {
        let found = match_token(&lower(token), &text)?;
        score += found.score;
        indexes.extend(found.indexes);
    }
    indexes.sort_unstable();
    indexes.dedup();
    Some(Match { score, indexes })
}

fn score_item(item: &impl PaletteItem, query: &str) -> Option<Match> {
    if let Some(found) = fuzzy_match(query, item.title()) {
        return Some(found);
    }
    let keywords = item.keywords()?.to_lowercase();
    query
        .split_whitespace()
        .all(|token| keywords.contains(&token.to_lowercase()))
        .then(|| Match {
            score: 1000.0 - KEYWORD_PENALTY,
            indexes: Vec::new(),
        })
}

fn group_rank(label: &str) -> usize {
    GROUP_ORDER
        .iter()
        .position(|known| *known == label)
        .unwrap_or(GROUP_ORDER.len())
}

/// Puts rows under their group labels, in the order labels first appear, then by rank.
fn collect<T: PaletteItem>(items: &[T], rows: Vec<Row>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for row in rows {
        let label = items[row.index].group();
        match groups.iter_mut().find(|group| group.label == label) {
            Some(group) => group.rows.push(row),
            None => groups.push(Group {
                label: label.to_string(),
                rows: vec![row],
            }),
        }
    }
    groups.sort_by_key(|group| group_rank(&group.label));
    groups
}

fn plain(index: usize) -> Row {
    Row {
        index,
        indexes: Vec::new(),
    }
}

fn browse<T: PaletteItem>(items: &[T], recents: &[String]) -> Vec<Group> {
    let shown = || (0..items.len()).filter(|&i| !items[i].search_only());
    let recent: Vec<usize> = recents
        .iter()
        .filter_map(|id| shown().find(|&i| items[i].id() == id))
        .take(RECENT_LIMIT)
        .collect();
    let rest = shown().filter(|&i| !recent.iter().any(|&r| items[r].id() == items[i].id()));
    let mut groups = collect(items, rest.map(plain).collect());
    if !recent.is_empty() {
        groups.insert(
            0,
            Group {
                label: RECENT_GROUP.to_string(),
                rows: recent.into_iter().map(plain).collect(),
            },
        );
    }
    groups
}

/// The groups for `query`: everything browsable when it is blank, otherwise the matches, best first.
pub fn build_groups<T: PaletteItem>(items: &[T], query: &str, recents: &[String]) -> Vec<Group> {
    if query.trim().is_empty() {
        return browse(items, recents);
    }
    let mut scored: Vec<(Row, f64)> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| {
            score_item(item, query).map(|found| {
                let row = Row {
                    index,
                    indexes: found.indexes,
                };
                (row, found.score)
            })
        })
        .collect();
    let order: Vec<String> = scored
        .iter()
        .map(|(row, _)| items[row.index].group().to_string())
        .collect();
    // Labels keep the order the items have, as ties between unknown groups do in Electron.
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut groups = collect(items, scored.into_iter().map(|(row, _)| row).collect());
    groups.sort_by_key(|group| {
        let first = order.iter().position(|label| *label == group.label);
        (group_rank(&group.label), first)
    });
    groups
}

/// The row `delta` groups away from `selected`: forward to the next group's first row, backward to
/// this group's first row and then to the previous one. Wraps.
pub fn jump_group(groups: &[Group], selected: usize, forward: bool) -> usize {
    let starts: Vec<usize> = groups
        .iter()
        .scan(0, |offset, group| {
            let start = *offset;
            *offset += group.rows.len();
            Some(start)
        })
        .collect();
    let count = starts.len();
    if count == 0 {
        return 0;
    }
    let current = starts.iter().filter(|&&s| s <= selected).count().max(1) - 1;
    let target = if forward {
        current + 1
    } else if starts[current] == selected {
        current + count - 1
    } else {
        current
    };
    starts[target % count]
}

/// The row `delta` away from `current` in a list of `length`, wrapping.
pub fn move_selection(current: usize, delta: isize, length: usize) -> usize {
    let (Ok(length), Ok(current)) = (isize::try_from(length), isize::try_from(current)) else {
        return 0;
    };
    if length <= 0 {
        return 0;
    }
    usize::try_from((current + delta).rem_euclid(length)).unwrap_or(0)
}

/// `recents` with `id` first, without duplicates, at most `limit` long.
pub fn push_recent(recents: &[String], id: &str, limit: usize) -> Vec<String> {
    std::iter::once(id.to_string())
        .chain(recents.iter().filter(|known| *known != id).cloned())
        .take(limit)
        .collect()
}
