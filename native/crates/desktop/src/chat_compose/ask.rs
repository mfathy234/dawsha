//! A question an agent asks, and the keys that answer it. Every key is pressed only while the screen still shows
//! the question it answers.

use dawsha_status::prompt::{parse_menu_prompt, submit_row_number, MenuOption, MenuPrompt};

const KEY_GAP_MS: u64 = 70;
const NEXT_QUESTION_MS: u64 = 350;
const ARROW_MS: u64 = 20;
/// How long a screen that has not caught up yet is waited for.
pub const RETRY_MS: u64 = 100;
const TRIES: u8 = 15;
const WORDS_SHOWN: usize = 16;
const DOWN: &[u8] = b"\x1b[B";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub header: String,
    pub question: String,
    /// Several choices may be ticked.
    pub multi: bool,
    pub options: Vec<MenuOption>,
    /// The number of the "type something" row, when the picker has one.
    pub other_number: Option<u32>,
}

/// The question on screen, with the key that tells it from any other.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub key: String,
    pub questions: Vec<Question>,
    /// What the screen showed when the card was drawn.
    pub screen_key: String,
    /// Read from the screen itself, so its words must match letter for letter.
    pub exact: bool,
}

/// What was chosen for one question.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pick {
    pub numbers: Vec<u32>,
    pub other: String,
}

impl Ask {
    /// One question with one choice is answered by the click itself.
    pub fn immediate(&self) -> bool {
        self.questions.len() == 1 && !self.questions[0].multi
    }

    pub fn answered_by(&self, picks: &[Pick]) -> bool {
        !self.questions.is_empty()
            && self.questions.iter().enumerate().all(|(at, question)| {
                picks.get(at).is_some_and(|pick| {
                    !pick.numbers.is_empty()
                        || (question.other_number.is_some() && !one_line(&pick.other).is_empty())
                })
            })
    }
}

/// What the screen must show for a step to be pressed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Need {
    /// The question.
    Shown,
    /// The question with these words in its "type something" row.
    Typed(u32, String),
    /// The review screen that asks to submit the answers.
    Review,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub bytes: Vec<u8>,
    pub wait: u64,
    pub question: usize,
    pub need: Need,
    pub tries: u8,
    pub first: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    Go(Vec<u8>),
    /// The screen has not caught up yet.
    Wait,
    /// Something else is on screen.
    Stop,
}

pub fn ask_key(prompt: &MenuPrompt) -> String {
    let labels: Vec<&str> = prompt
        .options
        .iter()
        .map(|option| option.label.as_str())
        .collect();
    format!("{}|{}", prompt.question, labels.join("|"))
}

pub fn read_ask(tail: &str) -> Option<Ask> {
    parse_menu_prompt(tail).map(|prompt| {
        let key = ask_key(&prompt);
        Ask {
            screen_key: key.clone(),
            key,
            exact: true,
            questions: vec![Question {
                header: String::new(),
                question: prompt.question,
                multi: false,
                options: prompt.options,
                other_number: prompt.other_number,
            }],
        }
    })
}

fn squash(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn unticked(label: &str) -> &str {
    let label = label.trim_start();
    ["[ ]", "[x]", "[X]", "[✔]", "[✓]", "☐", "☒", "✔", "✓"]
        .iter()
        .find_map(|mark| label.strip_prefix(mark))
        .unwrap_or(label)
        .trim()
}

/// Whether the picker on screen is this question's.
pub fn shows(prompt: &MenuPrompt, question: &Question, exact: bool) -> bool {
    let choices: Vec<&MenuOption> = prompt
        .options
        .iter()
        .filter(|option| Some(option.number) != question.other_number)
        .collect();
    if choices.len() != question.options.len() {
        return false;
    }
    if exact {
        return prompt.question == question.question
            && choices
                .iter()
                .zip(&question.options)
                .all(|(seen, known)| seen.number == known.number && seen.label == known.label);
    }
    // The screen wraps long text, so it holds the end of the question and the start of each label.
    let asked = squash(&prompt.question);
    !asked.is_empty()
        && squash(&question.question).ends_with(&asked)
        && choices.iter().zip(&question.options).all(|(seen, known)| {
            let label = squash(unticked(&seen.label));
            seen.number == known.number
                && !label.is_empty()
                && squash(&known.label).starts_with(&label)
        })
}

fn typed(tail: &str, number: u32, words: &str) -> bool {
    let start: String = squash(words).chars().take(WORDS_SHOWN).collect();
    let row = format!("{number}. ");
    !start.is_empty()
        && tail.lines().any(|line| {
            let line = line.trim_start_matches([' ', '│', '┃', '|', '❯', '›', '>', '▸']);
            line.strip_prefix(&row)
                .is_some_and(|rest| squash(unticked(rest)).starts_with(&start))
        })
}

/// Decides whether a step may be pressed with `tail` on screen.
pub fn gate(step: &Step, questions: &[Question], exact: bool, tail: &str) -> Gate {
    let Some(question) = questions.get(step.question) else {
        return Gate::Stop;
    };
    if step.need == Need::Review {
        let start: String = questions
            .first()
            .map(|q| squash(&q.question).chars().take(24).collect())
            .unwrap_or_default();
        return match submit_row_number(tail) {
            Some(number) if !start.is_empty() && squash(tail).contains(&start) => {
                Gate::Go(number.to_string().into_bytes())
            }
            _ => Gate::Wait,
        };
    }
    let prompt = parse_menu_prompt(tail);
    let here = prompt
        .as_ref()
        .is_some_and(|prompt| shows(prompt, question, exact));
    match &step.need {
        Need::Typed(number, words) => match (here, typed(tail, *number, words)) {
            (true, true) => Gate::Go(step.bytes.clone()),
            (true, false) => Gate::Wait,
            _ => Gate::Stop,
        },
        _ if here => Gate::Go(step.bytes.clone()),
        _ => {
            let before = step
                .question
                .checked_sub(1)
                .and_then(|at| questions.get(at));
            let behind = prompt
                .as_ref()
                .zip(before)
                .is_some_and(|(prompt, before)| shows(prompt, before, exact));
            if behind {
                Gate::Wait
            } else {
                Gate::Stop
            }
        }
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect()
}

fn push(steps: &mut Vec<Step>, question: usize, bytes: &[u8], wait: u64, need: Need) {
    steps.push(Step {
        bytes: bytes.to_vec(),
        wait,
        question,
        need,
        tries: TRIES,
        first: steps.is_empty(),
    });
}

fn choose(steps: &mut Vec<Step>, at: usize, number: u32) {
    if number <= 9 {
        push(
            steps,
            at,
            number.to_string().as_bytes(),
            KEY_GAP_MS,
            Need::Shown,
        );
        return;
    }
    for _ in 1..number {
        push(steps, at, DOWN, ARROW_MS, Need::Shown);
    }
    push(steps, at, b"\r", KEY_GAP_MS, Need::Shown);
}

/// The keys that answer every question in order: a row's number; the "type something" row, the words and Enter; or for
/// several choices, arrows from the first row with Space on each and Enter.
pub fn plan(questions: &[Question], picks: &[Pick]) -> Vec<Step> {
    let mut steps = Vec::new();
    for (at, question) in questions.iter().enumerate() {
        let Some(pick) = picks.get(at) else {
            break;
        };
        let words = one_line(&pick.other);
        if let Some(number) = question.other_number.filter(|_| !words.is_empty()) {
            choose(&mut steps, at, number);
            push(&mut steps, at, words.as_bytes(), KEY_GAP_MS, Need::Shown);
            push(
                &mut steps,
                at,
                b"\r",
                KEY_GAP_MS,
                Need::Typed(number, words),
            );
        } else if question.multi {
            let mut numbers = pick.numbers.clone();
            numbers.sort_unstable();
            let mut row = 1;
            for number in numbers {
                while row < number {
                    push(&mut steps, at, DOWN, ARROW_MS, Need::Shown);
                    row += 1;
                }
                push(&mut steps, at, b" ", KEY_GAP_MS, Need::Shown);
            }
            push(&mut steps, at, b"\r", KEY_GAP_MS, Need::Shown);
        } else if let Some(number) = pick.numbers.first() {
            choose(&mut steps, at, *number);
        }
        if let Some(last) = steps.last_mut() {
            last.wait = NEXT_QUESTION_MS;
        }
    }
    let review = questions.len() > 1 || questions.first().is_some_and(|q| q.multi);
    if review && !steps.is_empty() {
        push(&mut steps, 0, b"", KEY_GAP_MS, Need::Review);
    }
    steps
}
