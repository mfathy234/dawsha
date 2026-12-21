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

/// Layout for a compact flame chart, sorted into stable parent and child order.
pub struct FlameLayout<'a> {
    data: &'a FlameData,
}

impl<'a> FlameLayout<'a> {
    /// Creates a layout over one trace.
    pub fn new(data: &'a FlameData) -> Self {
        Self { data }
    }

    /// Places each frame in a row, scaling widths by total time and nesting children within parents.
    pub fn layout(&self, width: f32) -> Vec<FlameBox> {
        if width <= 0.0 || self.data.rows.is_empty() || self.data.rows[0].2 <= 0.0 {
            return Vec::new();
        }
        let mut boxes = Vec::with_capacity(self.data.rows.len());
        boxes.push(FlameBox {
            row: 0,
            x: 0.0,
            width,
            depth: 0,
        });
        for row in 1..self.data.rows.len() {
            let parent = self.data.rows[row].4;
            let Ok(parent_index) = usize::try_from(parent) else {
                continue;
            };
            let Some(parent_box) = boxes.get(parent_index).cloned() else {
                continue;
            };
            let x = boxes
                .iter()
                .filter(|item| {
                    item.depth == parent_box.depth + 1
                        && self
                            .data
                            .rows
                            .get(item.row)
                            .is_some_and(|entry| entry.4 == parent)
                })
                .map(|item| item.width)
                .sum::<f32>()
                + parent_box.x;
            let parent_total = self.data.rows[parent_index].2;
            if parent_total <= 0.0 {
                continue;
            }
            boxes.push(FlameBox {
                row,
                x,
                width: parent_box.width * (self.data.rows[row].2 / parent_total) as f32,
                depth: parent_box.depth + 1,
            });
        }
        boxes
    }
}
