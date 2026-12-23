//! The text core of the native Files editor, in place of Monaco: a rope buffer with encodings and line endings, cursors and commands,
//! undo groups, find and replace, bidi line mapping, syntax spans and diffs. It draws nothing; the window does that.

pub mod bidi;
pub mod buffer;
pub mod diff;
pub mod document;
pub mod edit;
pub mod editor;
pub mod find;
pub mod highlight;
pub mod history;
pub mod incremental;
pub mod indent;
pub mod language;
pub mod lines;
pub mod motion;
pub mod palette;
pub mod selection;
pub mod structure;

pub use buffer::{Buffer, Change, EditError, Position, Splice};
pub use diff::{inline_diff, side_by_side, InlineLine, LineChange, SideRow};
pub use document::{Document, Encoding, LineEnding, LoadError};
pub use edit::Edit;
pub use editor::Editor;
pub use find::{
    count_matches, find_all, find_bounded, next_match, replace_all, FindError, FindOptions,
};
pub use highlight::{Span, SyntaxHighlighter};
pub use incremental::LineHighlighter;
pub use indent::{indent, indent_rules, outdent, IndentRules};
pub use language::{language_for_path, CommentToken, Language};
pub use motion::Motion;
pub use palette::{editor_colors, EditorColors};
pub use selection::{Selection, Selections};
