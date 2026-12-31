//! Session timeline: parses agent logs into events, searches them, and finds the lines each edit wrote.

pub mod agy;
pub mod clash;
pub mod clash_edits;
pub mod clash_rows;
pub mod edit_change;
pub mod edit_locate;
pub mod log_tail;
pub mod outcome;
pub mod parse;
pub mod search;
pub mod session_timeline;
pub mod test_run;
pub mod timeline;
pub mod tool;
pub mod transcript;

pub use edit_change::{EditChange, EditPiece};
pub use edit_locate::{locate_edits, LocatableEdit, Located};
pub use log_tail::{LogAgent, LogParser, LogRequest, LogResult, LogTail, LOG_MAX_BYTES};
pub use parse::{create_line_parser, parse_timeline, LineAgent, LineParser};
pub use search::{run_timeline_search, search_session_events, SearchHit, SessionHits};
pub use timeline::{TimelineEvent, TimelineFilter, TimelineKind};
