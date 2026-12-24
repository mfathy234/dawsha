//! Line diff and unified text patch helpers for review files.

/// A changed range in two line sequences.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LineChange {
    pub from_a: usize,
    pub to_a: usize,
    pub from_b: usize,
    pub to_b: usize,
}

/// Computes one replacement range, returning `None` when the edit limit is exceeded.
pub fn line_diff(a: &[String], b: &[String], max_edits: usize) -> Option<Vec<LineChange>> {
    let mut prefix = 0;
    while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
        prefix += 1;
    }
    let mut end_a = a.len();
    let mut end_b = b.len();
    while end_a > prefix && end_b > prefix && a[end_a - 1] == b[end_b - 1] {
        end_a -= 1;
        end_b -= 1;
    }
    let n = end_a - prefix;
    let m = end_b - prefix;
    if n == 0 && m == 0 {
        return Some(Vec::new());
    }
    if n == 0 || m == 0 {
        return Some(vec![LineChange {
            from_a: prefix,
            to_a: end_a,
            from_b: prefix,
            to_b: end_b,
        }]);
    }
    let max = n.saturating_add(m).min(max_edits);
    let offset = max + 1;
    let mut v = vec![0_isize; 2 * max + 3];
    let mut trace: Vec<Vec<isize>> = Vec::new();
    let mut found = None;
    for d in 0..=max {
        trace.push(v.clone());
        let d_signed = isize::try_from(d).ok()?;
        for k in (-d_signed..=d_signed).step_by(2) {
            let index = usize::try_from(isize::try_from(offset).ok()? + k).ok()?;
            let left = v.get(index.checked_sub(1)?)?;
            let right = *v.get(index + 1)?;
            let mut x = if k == -d_signed || (k != d_signed && *left < right) {
                right
            } else {
                *left + 1
            };
            let mut y = x - k;
            while x >= 0
                && y >= 0
                && usize::try_from(x).ok()? < n
                && usize::try_from(y).ok()? < m
                && a[prefix + usize::try_from(x).ok()?] == b[prefix + usize::try_from(y).ok()?]
            {
                x += 1;
                y += 1;
            }
            v[index] = x;
            if usize::try_from(x).ok()? >= n && usize::try_from(y).ok()? >= m {
                found = Some(d);
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let found = found?;
    let mut removed = Vec::new();
    let mut added = Vec::new();
    let mut x = isize::try_from(n).ok()?;
    let mut y = isize::try_from(m).ok()?;
    for d in (1..=found).rev() {
        let prior = trace.get(d)?;
        let d_signed = isize::try_from(d).ok()?;
        let k = x - y;
        let index = usize::try_from(isize::try_from(offset).ok()? + k).ok()?;
        let down = k == -d_signed
            || (k != d_signed && prior.get(index.checked_sub(1)?)? < prior.get(index + 1)?);
        let prev_k = if down { k + 1 } else { k - 1 };
        let prev_index = usize::try_from(isize::try_from(offset).ok()? + prev_k).ok()?;
        let prev_x = *prior.get(prev_index)?;
        let prev_y = prev_x - prev_k;
        while x > prev_x && y > prev_y {
            x -= 1;
            y -= 1;
        }
        if down {
            added.push(prefix + usize::try_from(prev_y).ok()?);
        } else {
            removed.push(prefix + usize::try_from(prev_x).ok()?);
        }
        x = prev_x;
        y = prev_y;
    }
    removed.reverse();
    added.reverse();
    let removed: std::collections::BTreeSet<_> = removed.into_iter().collect();
    let added: std::collections::BTreeSet<_> = added.into_iter().collect();
    let (mut i, mut j) = (prefix, prefix);
    let mut changes = Vec::new();
    while i < a.len() || j < b.len() {
        if !removed.contains(&i) && !added.contains(&j) {
            if i >= a.len() || j >= b.len() {
                break;
            }
            i += 1;
            j += 1;
            continue;
        }
        let mut change = LineChange {
            from_a: i,
            to_a: i,
            from_b: j,
            to_b: j,
        };
        while removed.contains(&i) {
            i += 1;
        }
        while added.contains(&j) {
            j += 1;
        }
        change.to_a = i;
        change.to_b = j;
        changes.push(change);
    }
    Some(changes)
}

/// Builds a compact unified patch with up to three context lines.
pub fn text_patch(before: &str, after: &str) -> String {
    if before == after {
        return String::new();
    }
    let lines = |text: &str| -> Vec<String> {
        if text.is_empty() {
            return Vec::new();
        }
        text.replace("\r\n", "\n")
            .strip_suffix('\n')
            .unwrap_or(&text.replace("\r\n", "\n"))
            .split('\n')
            .map(str::to_owned)
            .collect()
    };
    let left = lines(before);
    let right = lines(after);
    if left.len().saturating_add(right.len()) > 50_000 {
        return String::new();
    }
    let Some(change) = line_diff(&left, &right, 4_000).and_then(|v| v.into_iter().next()) else {
        return String::new();
    };
    let prefix = 3.min(change.from_a).min(change.from_b);
    let suffix = 3
        .min(left.len().saturating_sub(change.to_a))
        .min(right.len().saturating_sub(change.to_b));
    let start_a = change.from_a - prefix;
    let start_b = change.from_b - prefix;
    let count_a = change.to_a + suffix - start_a;
    let count_b = change.to_b + suffix - start_b;
    let mut rows = vec![format!(
        "@@ -{},{} +{},{} @@",
        start_a + usize::from(count_a > 0),
        count_a,
        start_b + usize::from(count_b > 0),
        count_b
    )];
    rows.extend(
        left[start_a..change.from_a]
            .iter()
            .map(|line| format!(" {line}")),
    );
    rows.extend(
        left[change.from_a..change.to_a]
            .iter()
            .map(|line| format!("-{line}")),
    );
    rows.extend(
        right[change.from_b..change.to_b]
            .iter()
            .map(|line| format!("+{line}")),
    );
    rows.extend(
        left[change.to_a..change.to_a + suffix]
            .iter()
            .map(|line| format!(" {line}")),
    );
    rows.join("\n")
}
