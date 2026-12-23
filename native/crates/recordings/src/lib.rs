//! Session recordings for the native Dawsha: the `.cast` and `.json` files the Electron app writes for each
//! terminal, with recording, listing, reading and retention. The folder and file format match Electron's.
pub mod cast;
pub mod clock;
pub mod format;
pub mod limits;
pub mod paths;
pub mod projects;
pub mod recorder;
pub mod retention;
pub mod store;

pub use clock::{Clock, SystemClock};
pub use recorder::{Recorder, RecordingStart, Size};
pub use store::{ReadError, RecordingStore, Retention, Stats, Stored, Summary};
