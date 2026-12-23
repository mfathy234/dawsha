//! ANSI output spans and flame-chart layout used by Files Run & Debug and Profiler.

use dawsha_profiler::speedscope::FlameData;

/// Returns the next retry port, wrapping the end of the TCP range to 1024.
pub fn next_port(port: u16) -> u16 {
    if port == u16::MAX {
        1024
    } else {
        port + 1
    }
}

/// Converts compiler diagnostics to project-relative Files diagnostics after resolving links.
pub fn build_diagnostics(
    folder: &str,
    problems: &[dawsha_debug::model::BuildProblem],
) -> Vec<crate::files_ui::Diagnostic> {
    let Ok(root) = std::fs::canonicalize(folder) else {
        return Vec::new();
    };
    problems
        .iter()
        .filter_map(|problem| {
            let path = std::path::Path::new(&problem.file);
            let candidate = if path.is_absolute() {
                path.to_path_buf()
            } else {
                root.join(path)
            };
            let resolved = std::fs::canonicalize(candidate).ok()?;
            let relative = resolved.strip_prefix(&root).ok()?;
            if !resolved.is_file() {
                return None;
            }
            Some(crate::files_ui::Diagnostic {
                path: relative.to_string_lossy().replace('\\', "/"),
                line: problem.line,
                severity: match problem.severity {
                    dawsha_debug::model::Severity::Error => {
                        crate::files_ui::DiagnosticSeverity::Error
                    }
                    dawsha_debug::model::Severity::Warning => {
                        crate::files_ui::DiagnosticSeverity::Warning
                    }
                },
                message: format!(
                    "Build: {}{}",
                    if problem.code.is_empty() {
                        String::new()
                    } else {
                        format!("{}: ", problem.code)
                    },
                    problem.message
                ),
            })
        })
        .collect()
}

/// One output run, with the foreground colour selected by the current SGR state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputSpan {
    /// Text to display.
    pub text: String,
    /// RGB foreground colour, or `None` for the normal text colour.
    pub color: Option<[u8; 3]>,
}

/// Removes terminal escapes and keeps printable output split by SGR foreground colour.
pub fn parse_ansi(input: &str) -> Vec<OutputSpan> {
    let mut output = Vec::new();
    let mut color = None;
    let mut text = String::new();
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '\u{1b}' {
            text.push(ch);
            continue;
        }
        flush(&mut output, &mut text, color);
        if chars.next_if_eq(&'[').is_some() {
            let mut sequence = String::new();
            for part in chars.by_ref() {
                if ('@'..='~').contains(&part) {
                    if part == 'm' {
                        color = apply_sgr(&sequence, color);
                    }
                    break;
                }
                sequence.push(part);
            }
        } else {
            let _ = chars.next();
        }
    }
    flush(&mut output, &mut text, color);
    output
}

fn flush(output: &mut Vec<OutputSpan>, text: &mut String, color: Option<[u8; 3]>) {
    if text.is_empty() {
        return;
    }
    output.push(OutputSpan {
        text: std::mem::take(text),
        color,
    });
}

fn apply_sgr(sequence: &str, mut color: Option<[u8; 3]>) -> Option<[u8; 3]> {
    let codes: Vec<u16> = sequence
        .split(';')
        .map(|part| {
            if part.is_empty() {
                Some(0)
            } else {
                part.parse().ok()
            }
        })
        .collect::<Option<_>>()?;
    let mut index = 0;
    while index < codes.len() {
        match codes[index] {
            0 | 39 => color = None,
            30..=37 => color = Some(ansi_color(codes[index] - 30, false)),
            90..=97 => color = Some(ansi_color(codes[index] - 90, true)),
            38 if codes.get(index + 1) == Some(&5) => {
                if let Some(value) = codes
                    .get(index + 2)
                    .and_then(|value| u8::try_from(*value).ok())
                {
                    color = Some(indexed_color(value));
                }
                index += 2;
            }
            38 if codes.get(index + 1) == Some(&2) && index + 4 < codes.len() => {
                let rgb = (
                    u8::try_from(codes[index + 2]),
                    u8::try_from(codes[index + 3]),
                    u8::try_from(codes[index + 4]),
                );
                if let (Ok(red), Ok(green), Ok(blue)) = rgb {
                    color = Some([red, green, blue]);
                }
                index += 4;
            }
            _ => {}
        }
        index += 1;
    }
    color
}

fn ansi_color(index: u16, bright: bool) -> [u8; 3] {
    const COLORS: [[u8; 3]; 8] = [
        [0, 0, 0],
        [205, 49, 49],
        [13, 188, 121],
        [229, 229, 16],
        [36, 114, 200],
        [188, 63, 188],
        [17, 168, 205],
        [229, 229, 229],
    ];
    const BRIGHT: [[u8; 3]; 8] = [
        [102, 102, 102],
        [241, 76, 76],
        [35, 209, 139],
        [245, 245, 67],
        [59, 142, 234],
        [214, 112, 214],
        [41, 184, 219],
        [255, 255, 255],
    ];
    let slot = usize::from(index);
    if bright {
        BRIGHT.get(slot).copied().unwrap_or([255; 3])
    } else {
        COLORS.get(slot).copied().unwrap_or([255; 3])
    }
}

fn indexed_color(index: u8) -> [u8; 3] {
    const BASE: [[u8; 3]; 16] = [
        [0, 0, 0],
        [205, 49, 49],
        [13, 188, 121],
        [229, 229, 16],
        [36, 114, 200],
        [188, 63, 188],
        [17, 168, 205],
        [229, 229, 229],
        [102, 102, 102],
        [241, 76, 76],
        [35, 209, 139],
        [245, 245, 67],
        [59, 142, 234],
        [214, 112, 214],
        [41, 184, 219],
        [255, 255, 255],
    ];
    if index < 16 {
        return BASE[usize::from(index)];
    }
    if index >= 232 {
        let level = 8u16 + (u16::from(index) - 232) * 10;
        let Ok(level) = u8::try_from(level) else {
            return [255; 3];
        };
        return [level; 3];
    }
    let value = u16::from(index) - 16;
    let component = |part: u16| -> u8 {
        if part == 0 {
            0
        } else {
            u8::try_from(55 + part * 40).unwrap_or(255)
        }
    };
    [
        component(value / 36),
        component((value / 6) % 6),
        component(value % 6),
    ]
}

/// A flame frame's horizontal position and width, in pixels at the requested chart width.
#[derive(Debug, Clone, PartialEq)]
pub struct FlameBox {
    /// Row index in the trace call tree.
    pub row: usize,
    /// Horizontal start position.
    pub x: f32,
    /// Width proportional to self plus child time.
    pub width: f32,
    /// Call depth below the root.
    pub depth: usize,
}

/// The call tree of a trace with the lookups a flame graph needs, children in name order.
pub struct FlameLayout<'a> {
    data: &'a FlameData,
    children: Vec<Vec<usize>>,
}

impl<'a> FlameLayout<'a> {
    /// Creates a layout over one trace.
    pub fn new(data: &'a FlameData) -> Self {
        let mut children = vec![Vec::new(); data.rows.len()];
        for (node, row) in data.rows.iter().enumerate().skip(1) {
            if let Some(list) = usize::try_from(row.4)
                .ok()
                .filter(|parent| *parent < node)
                .and_then(|parent| children.get_mut(parent))
            {
                list.push(node);
            }
        }
        let mut layout = Self { data, children };
        let mut children = std::mem::take(&mut layout.children);
        for list in &mut children {
            list.sort_by_key(|node| layout.name(*node));
        }
        layout.children = children;
        layout
    }

    /// The frame's name.
    pub fn name(&self, node: usize) -> &'a str {
        self.data
            .rows
            .get(node)
            .and_then(|row| self.data.names.get(row.0))
            .map_or("", String::as_str)
    }

    fn total(&self, node: usize) -> f64 {
        self.data.rows.get(node).map_or(0.0, |row| row.2)
    }

    /// How many levels the subtree under `root` has.
    pub fn height(&self, root: usize) -> usize {
        let mut deepest = 0;
        let mut stack = vec![(root, 1)];
        while let Some((node, depth)) = stack.pop() {
            deepest = deepest.max(depth);
            for child in self.children.get(node).into_iter().flatten() {
                stack.push((*child, depth + 1));
            }
        }
        deepest
    }

    /// The boxes of the whole trace.
    pub fn layout(&self, width: f32) -> Vec<FlameBox> {
        self.layout_from(0, width)
    }

    /// The boxes under `root`, scaled to `width`; a box narrower than a pixel is left out with its children.
    pub fn layout_from(&self, root: usize, width: f32) -> Vec<FlameBox> {
        let total = self.total(root);
        if width <= 0.0 || total <= 0.0 {
            return Vec::new();
        }
        let mut boxes = Vec::new();
        let mut stack = vec![FlameBox {
            row: root,
            x: 0.0,
            width,
            depth: 0,
        }];
        while let Some(found) = stack.pop() {
            let mut x = found.x;
            for child in self.children.get(found.row).into_iter().flatten() {
                let size = width * (self.total(*child) / total) as f32;
                if size >= 1.0 {
                    stack.push(FlameBox {
                        row: *child,
                        x,
                        width: size,
                        depth: found.depth + 1,
                    });
                }
                x += size;
            }
            boxes.push(found);
        }
        boxes
    }

    /// The frame above, or none at the top.
    pub fn parent(&self, node: usize) -> Option<usize> {
        if node == 0 {
            return None;
        }
        usize::try_from(self.data.rows.get(node)?.4).ok()
    }

    /// The frame beside this one, to the left (-1) or right (1).
    pub fn sibling(&self, node: usize, forward: bool) -> Option<usize> {
        let list = self.children.get(self.parent(node)?)?;
        let at = list.iter().position(|item| *item == node)?;
        let next = if forward { at + 1 } else { at.checked_sub(1)? };
        list.get(next).copied()
    }

    /// The child that took the most time.
    pub fn first_child(&self, node: usize) -> Option<usize> {
        self.children
            .get(node)?
            .iter()
            .copied()
            .max_by(|a, b| self.total(*a).total_cmp(&self.total(*b)))
    }
}
