//! SVG path data (the `d` strings of Pip's art) turned into canvas paths. Only the commands the art
//! uses are read: M, L, H, V, Q, C and Z, absolute or relative. Anything else is skipped.

use iced::widget::canvas::Path;
use iced::Point;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Command(char),
    Number(f32),
}

/// Splits SVG path data into commands and numbers ("M1-2.5h3" is M, 1, -2.5, h, 3).
fn tokenize(d: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut number = String::new();
    let flush = |number: &mut String, tokens: &mut Vec<Token>| {
        if let Ok(value) = number.parse::<f32>() {
            tokens.push(Token::Number(value));
        }
        number.clear();
    };
    for c in d.chars() {
        if c.is_ascii_alphabetic() {
            flush(&mut number, &mut tokens);
            tokens.push(Token::Command(c));
        } else if c == '-' || c == '+' {
            flush(&mut number, &mut tokens);
            number.push(c);
        } else if c.is_ascii_digit() || c == '.' {
            if c == '.' && number.contains('.') {
                flush(&mut number, &mut tokens);
            }
            number.push(c);
        } else {
            flush(&mut number, &mut tokens);
        }
    }
    flush(&mut number, &mut tokens);
    tokens
}

/// How many numbers one command takes per repeat; the commands Pip's art uses.
fn arity(command: char) -> usize {
    match command.to_ascii_uppercase() {
        'M' | 'L' => 2,
        'H' | 'V' => 1,
        'Q' => 4,
        'C' => 6,
        _ => 0,
    }
}

/// Builds a canvas path from SVG path data with the commands the companion art uses (M, L, H, V,
/// Q, C and Z, in either case). Anything else is skipped.
pub fn svg_path(d: &str) -> Path {
    let tokens = tokenize(d);
    Path::new(|b| {
        let mut at = Point::ORIGIN;
        let mut start = Point::ORIGIN;
        let mut command = 'M';
        let mut index = 0;
        while index < tokens.len() {
            match tokens[index] {
                Token::Command(c) => {
                    index += 1;
                    if c.eq_ignore_ascii_case(&'z') {
                        b.close();
                        at = start;
                    } else {
                        command = c;
                    }
                }
                Token::Number(_) => {
                    let Some(values) = numbers(&tokens, index, arity(command)) else {
                        break;
                    };
                    index += arity(command);
                    let (to, control) = step(command, &values, at);
                    match command.to_ascii_uppercase() {
                        'M' => {
                            b.move_to(to);
                            start = to;
                            command = if command.is_ascii_lowercase() {
                                'l'
                            } else {
                                'L'
                            };
                        }
                        'L' | 'H' | 'V' => b.line_to(to),
                        'Q' => b.quadratic_curve_to(control[0], to),
                        'C' => b.bezier_curve_to(control[0], control[1], to),
                        _ => {}
                    }
                    at = to;
                }
            }
        }
    })
}

/// The `count` numbers from `index`, or None when the data ends early.
fn numbers(tokens: &[Token], index: usize, count: usize) -> Option<Vec<f32>> {
    if count == 0 {
        return None;
    }
    tokens
        .get(index..index + count)?
        .iter()
        .map(|t| match t {
            Token::Number(n) => Some(*n),
            Token::Command(_) => None,
        })
        .collect()
}

/// The end point, and the control points, of one segment, with relative commands made absolute.
fn step(command: char, values: &[f32], at: Point) -> (Point, Vec<Point>) {
    let relative = command.is_ascii_lowercase();
    let absolute = |x: f32, y: f32| {
        if relative {
            Point::new(at.x + x, at.y + y)
        } else {
            Point::new(x, y)
        }
    };
    let pair = |i: usize| absolute(values[i], values[i + 1]);
    match command.to_ascii_uppercase() {
        'H' => {
            let x = if relative {
                at.x + values[0]
            } else {
                values[0]
            };
            (Point::new(x, at.y), vec![])
        }
        'V' => {
            let y = if relative {
                at.y + values[0]
            } else {
                values[0]
            };
            (Point::new(at.x, y), vec![])
        }
        'Q' => (pair(2), vec![pair(0)]),
        'C' => (pair(4), vec![pair(0), pair(2)]),
        _ => (pair(0), vec![]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_split_commands_numbers_and_signs() {
        assert_eq!(
            tokenize("M1-2.5h3.2.5"),
            vec![
                Token::Command('M'),
                Token::Number(1.0),
                Token::Number(-2.5),
                Token::Command('h'),
                Token::Number(3.2),
                Token::Number(0.5),
            ]
        );
    }

    #[test]
    fn arity_matches_the_commands_in_use() {
        assert_eq!(arity('M'), 2);
        assert_eq!(arity('h'), 1);
        assert_eq!(arity('q'), 4);
        assert_eq!(arity('C'), 6);
        assert_eq!(arity('Z'), 0);
    }

    #[test]
    fn relative_and_absolute_steps_agree() {
        let at = Point::new(10.0, 20.0);
        let (absolute, _) = step('L', &[15.0, 25.0], at);
        let (relative, _) = step('l', &[5.0, 5.0], at);
        assert_eq!(absolute, relative);
        let (vertical, _) = step('v', &[3.0], at);
        assert_eq!(vertical, Point::new(10.0, 23.0));
    }

    #[test]
    fn short_data_stops_instead_of_panicking() {
        assert_eq!(numbers(&tokenize("M1"), 1, 2), None);
        assert_eq!(numbers(&[Token::Command('M')], 0, 1), None);
        let _ = svg_path("M1 2L3");
    }
}
