//! How Go to file orders a project's files: the exact name, then its start, then the capitals and
//! words of it, then a piece of it, then a name a typo or two away, then loose letters. The name
//! counts before the folder.

const EXACT: u8 = 7;
const PREFIX: u8 = 6;
const HUMPS: u8 = 5;
const PIECE: u8 = 4;
const TYPO: u8 = 3;
const LOOSE: u8 = 2;
const IN_PATH: u8 = 1;
const LOOSE_PATH: u8 = 0;
/// Queries longer than this are not looked at for typos.
const TYPO_LETTERS: usize = 80;

/// How one path matched; the smaller sorts first.
type Key = (std::cmp::Reverse<u8>, usize, usize, usize);

/// What is typed, ready to be matched against many paths.
pub struct Needle {
    words: Vec<Vec<char>>,
    joined: Vec<char>,
    mask: u64,
}

/// Buffers reused between paths, so a keystroke does not allocate for each file.
#[derive(Default)]
struct Scratch {
    name: Vec<char>,
    lower: Vec<char>,
    path: Vec<char>,
    rows: [Vec<usize>; 3],
}

fn lower(c: char) -> char {
    if c.is_ascii() {
        c.to_ascii_lowercase()
    } else {
        c.to_lowercase().next().unwrap_or(c)
    }
}

fn bit(c: char) -> u64 {
    if c.is_ascii_lowercase() {
        1 << (c as u32 - 'a' as u32)
    } else if c.is_ascii_digit() {
        1 << (26 + c as u32 - '0' as u32)
    } else {
        0
    }
}

/// How many letters may be wrong: none for very short words, one up to eight, two beyond.
fn typos(letters: usize) -> usize {
    match letters {
        0..=3 => 0,
        4..=8 => 1,
        _ => 2,
    }
}

fn starts_word(name: &[char], at: usize) -> bool {
    let Some(&here) = name.get(at) else {
        return false;
    };
    let Some(&before) = at.checked_sub(1).and_then(|at| name.get(at)) else {
        return true;
    };
    if "-_. ".contains(before) {
        return !"-_. ".contains(here);
    }
    if here.is_uppercase() {
        return !before.is_uppercase() || name.get(at + 1).is_some_and(|next| next.is_lowercase());
    }
    here.is_ascii_digit() && !before.is_ascii_digit()
}

/// The letters of `query` taken as the starts of the name's words, in order.
fn humps(query: &[char], name: &[char], lowered: &[char]) -> Option<Vec<usize>> {
    fn from(
        query: &[char],
        lowered: &[char],
        starts: &[usize],
        (at, word): (usize, usize),
        dead: &mut [bool],
        found: &mut Vec<usize>,
    ) -> bool {
        if at == query.len() {
            return true;
        }
        let cell = at * (starts.len() + 1) + word;
        if dead[cell] {
            return false;
        }
        for next in word..starts.len() {
            let start = starts[next];
            let same = query[at..]
                .iter()
                .zip(&lowered[start..])
                .take_while(|(a, b)| a == b)
                .count();
            for take in (1..=same).rev() {
                let after = starts[next..]
                    .iter()
                    .position(|&s| s >= start + take)
                    .map_or(starts.len(), |ahead| next + ahead);
                found.extend(start..start + take);
                if from(query, lowered, starts, (at + take, after), dead, found) {
                    return true;
                }
                found.truncate(found.len() - take);
            }
        }
        dead[cell] = true;
        false
    }
    let starts: Vec<usize> = (0..name.len())
        .filter(|&at| starts_word(name, at))
        .collect();
    let mut dead = vec![false; (query.len() + 1) * (starts.len() + 1)];
    let mut found = Vec::with_capacity(query.len());
    from(query, lowered, &starts, (0, 0), &mut dead, &mut found).then_some(found)
}

fn piece(query: &[char], text: &[char]) -> Option<usize> {
    text.windows(query.len()).position(|part| part == query)
}

/// Where the letters of `query` stand in `text`, in order, and how far apart the first and last are.
fn loose(query: &[char], text: &[char]) -> Option<usize> {
    let mut first = None;
    let mut from = 0;
    for wanted in query {
        let at = from + text.get(from..)?.iter().position(|c| c == wanted)?;
        first.get_or_insert(at);
        from = at + 1;
    }
    Some(from - first.unwrap_or(0))
}

/// The fewest letters to add, drop, change or swap to turn `query` into the name, its stem, or the
/// start of it. Stops as soon as more than `most` are needed. The second value is 1 for a start only.
fn distance(
    query: &[char],
    text: &[char],
    stem: usize,
    most: usize,
    rows: &mut [Vec<usize>; 3],
) -> Option<(usize, usize)> {
    let width = text.len().min(query.len() + most);
    let [two, one, now] = rows;
    two.clear();
    two.resize(width + 1, 0);
    one.clear();
    one.extend(0..=width);
    now.clear();
    now.resize(width + 1, 0);
    for row in 1..=query.len() {
        now[0] = row;
        let mut best = row;
        for column in 1..=width {
            let same = query[row - 1] == text[column - 1];
            let mut value = (one[column - 1] + usize::from(!same))
                .min(one[column] + 1)
                .min(now[column - 1] + 1);
            if row > 1
                && column > 1
                && query[row - 1] == text[column - 2]
                && query[row - 2] == text[column - 1]
            {
                value = value.min(two[column - 2] + 1);
            }
            now[column] = value;
            best = best.min(value);
        }
        if best > most {
            return None;
        }
        std::mem::swap(two, one);
        std::mem::swap(one, now);
    }
    let whole = [stem, text.len()]
        .into_iter()
        .filter(|&end| end <= width)
        .map(|end| one[end])
        .min()
        .unwrap_or(usize::MAX);
    if whole <= most {
        return Some((whole, 0));
    }
    one.iter()
        .copied()
        .min()
        .filter(|&d| d <= most)
        .map(|d| (d, 1))
}

impl Needle {
    /// Reads what is typed; backslashes count as slashes and case does not matter.
    pub fn new(query: &str) -> Self {
        let words: Vec<Vec<char>> = query
            .split_whitespace()
            .map(|word| {
                word.chars()
                    .map(|c| if c == '\\' { '/' } else { lower(c) })
                    .collect()
            })
            .collect();
        let joined: Vec<char> = words.concat();
        let mask = joined.iter().fold(0, |mask, &c| mask | bit(c));
        Self {
            words,
            joined,
            mask,
        }
    }

    /// Whether nothing is typed.
    pub fn is_empty(&self) -> bool {
        self.joined.is_empty()
    }

    fn name_match(&self, scratch: &mut Scratch) -> Option<(u8, usize)> {
        let Scratch {
            name, lower, rows, ..
        } = scratch;
        let query = &self.joined;
        let stem = lower
            .iter()
            .rposition(|&c| c == '.')
            .filter(|&at| at > 0)
            .unwrap_or(lower.len());
        if lower == query || lower.get(..stem) == Some(query) {
            return Some((EXACT, 0));
        }
        if lower.starts_with(query) {
            return Some((PREFIX, 0));
        }
        if humps(query, name, lower).is_some() {
            return Some((HUMPS, 0));
        }
        if let Some(at) = piece(query, lower) {
            return Some((PIECE, at));
        }
        let most = typos(query.len());
        if most > 0 && query.len() <= TYPO_LETTERS && lower.len() + most >= query.len() {
            let have = lower.iter().fold(0, |mask, &c| mask | bit(c));
            if (self.mask & !have).count_ones() as usize <= most {
                if let Some((wrong, start)) = distance(query, lower, stem, most, rows) {
                    return Some((TYPO, wrong * 2 + start));
                }
            }
        }
        loose(query, lower).map(|span| (LOOSE, span))
    }

    fn key(&self, path: &str, scratch: &mut Scratch) -> Option<Key> {
        let name_at = path.rfind('/').map_or(0, |at| at + 1);
        scratch.name.clear();
        scratch.name.extend(path[name_at..].chars());
        scratch.lower.clear();
        scratch.lower.extend(scratch.name.iter().map(|&c| lower(c)));
        let depth = path.bytes().filter(|&b| b == b'/').count();
        let done = |(tier, sub): (u8, usize)| {
            Some((std::cmp::Reverse(tier), sub, path.len() - name_at, depth))
        };
        if let Some(found) = self.name_match(scratch) {
            return done(found);
        }
        if self.words.len() > 1
            && self
                .words
                .iter()
                .all(|word| piece(word, &scratch.lower).is_some())
        {
            return done((PIECE, 0));
        }
        scratch.path.clear();
        scratch.path.extend(path.chars().map(lower));
        let mut tier = IN_PATH;
        let mut sub = 0;
        for word in &self.words {
            if piece(word, &scratch.path).is_none() {
                tier = LOOSE_PATH;
                sub += loose(word, &scratch.path)?;
            }
        }
        done((tier, sub))
    }
}

/// The `most` best files for `query`, best first. With nothing typed, the first ones as listed.
pub fn rank(files: &[String], query: &str, most: usize) -> Vec<String> {
    let needle = Needle::new(query);
    if needle.is_empty() {
        return files.iter().take(most).cloned().collect();
    }
    let mut scratch = Scratch::default();
    let mut found: Vec<(Key, &String)> = files
        .iter()
        .filter_map(|path| needle.key(path, &mut scratch).map(|key| (key, path)))
        .collect();
    if found.len() > most && most > 0 {
        found.select_nth_unstable(most - 1);
        found.truncate(most);
    }
    found.sort_unstable();
    found
        .into_iter()
        .take(most)
        .map(|(_, path)| path.clone())
        .collect()
}

/// Which characters of `name` to emphasise for `query`, rising.
pub fn matched(query: &str, name: &str) -> Vec<usize> {
    let needle = Needle::new(query);
    let query = &needle.joined;
    if query.is_empty() {
        return Vec::new();
    }
    let letters: Vec<char> = name.chars().collect();
    let lowered: Vec<char> = letters.iter().map(|&c| lower(c)).collect();
    let mut scratch = Scratch {
        name: letters.clone(),
        lower: lowered.clone(),
        ..Scratch::default()
    };
    // A row found by its folder keeps a plain name: scattered letters would say nothing.
    if needle.words.len() < 2 && needle.name_match(&mut scratch).is_none() {
        return Vec::new();
    }
    if let Some(at) = piece(query, &lowered).filter(|&at| at == 0) {
        return (at..at + query.len()).collect();
    }
    if let Some(found) = humps(query, &letters, &lowered) {
        return found;
    }
    if let Some(at) = piece(query, &lowered) {
        return (at..at + query.len()).collect();
    }
    let parts: Vec<usize> = needle
        .words
        .iter()
        .filter_map(|word| piece(word, &lowered).map(|at| at..at + word.len()))
        .flatten()
        .collect();
    if needle.words.len() > 1 && !parts.is_empty() {
        let mut parts = parts;
        parts.sort_unstable();
        parts.dedup();
        return parts;
    }
    // A typed letter that is not in the name is passed over, so a typo still marks the rest.
    let mut from = 0;
    let mut found = Vec::new();
    for (index, wanted) in query.iter().enumerate() {
        let Some(at) = lowered[from..].iter().position(|c| c == wanted) else {
            continue;
        };
        let jumps = at > 0 && query.get(index + 1) == lowered.get(from);
        if !jumps {
            found.push(from + at);
            from += at + 1;
        }
    }
    found
}
