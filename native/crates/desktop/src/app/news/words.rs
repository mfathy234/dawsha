//! What is said of a question, a release and a clean-up. A command is never shown, whole or in part.

use crate::app::tools::cleanup::Report;
use crate::news::{Kind, News, Open};
use dawsha_devops::release_run::Run;
use dawsha_status::prompt::permission_prompt_text;

/// The longest question said in the agent's own words; a longer one would be cut.
const OWN_MAX: usize = 90;

/// What a waiting session asks, from the bottom of its screen.
pub(super) fn asked(tail: &str) -> String {
    let tool = dawsha_status::prompt::parse_permission_detail(tail).tool;
    if tool == "Bash" {
        return "It wants to run a command".to_string();
    }
    if tool == "Requested action" && permission_prompt_text(tail).is_empty() {
        let line = crate::home_needs::card_ask(tail);
        if line.ends_with(['?', '\u{61F}']) && line.chars().count() <= OWN_MAX {
            return line;
        }
    }
    "It has a question".to_string()
}

/// A release run that reached its end, or stopped; nothing while it goes on.
pub(in crate::app) fn release_news(folder: &str, run: &Run, now_ms: i64) -> Option<News> {
    let project = crate::away_card::project_name(folder);
    let name = format!("{project} {}", run.version);
    let news = if run.next().is_none() {
        let key = format!("release:{folder}:{}", run.version);
        News::new(Kind::Release, key, &name)
    } else {
        let failure = run.failed.as_ref()?;
        let key = format!("release-stopped:{folder}:{}:{now_ms}", run.version);
        News::new(Kind::Failed, key, &name).line(&failure.message)
    };
    Some(news.opens(Open::Releases(folder.to_string())))
}

pub(in crate::app) fn cleanup_news(report: &Report, now_ms: i64) -> News {
    let freed = format!("{} freed", crate::cleanup_rows::size(report.freed));
    let key = format!("cleanup:{now_ms}");
    match report.skipped.len() {
        0 => News::new(Kind::Done, key, "Clean-up").line(&freed),
        left => News::new(Kind::Failed, key, "Clean-up")
            .line(&format!("{left} could not be removed, {freed}"))
            .opens(Open::Cleanup),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(question: &str) -> String {
        format!("{question}\n\n\u{276f} 1. Red\n  2. Blue\n\nEnter to select")
    }

    #[test]
    fn a_question_is_said_whole_or_not_at_all() {
        assert_eq!(asked(&menu("Which color?")), "Which color?");
        let long = format!("Which of {}should it be?", "these colors ".repeat(10));
        assert_eq!(asked(&menu(&long)), "It has a question");
        let command = "Bash command\n\n  npm run migrate\n\nDo you want to proceed?\n\u{276f} 1. Yes\n  2. No";
        assert_eq!(asked(command), "It wants to run a command");
    }
}
