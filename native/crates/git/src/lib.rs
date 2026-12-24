//! Git status and repository helpers used by session views: git runs as a child process, its output is parsed by pure functions.

mod head;
mod known;
mod linked;
mod locality;
mod paths;
mod process;
mod repo;
mod session;
mod status;

pub use head::{parse_gitdir_file, parse_head, read_head_branch};
pub use known::{known_project_folder, ProjectFolder};
pub use linked::{external_folders, linked_repos, LinkedRepo};
pub use locality::{check_local, READ_ONLY_SAFE};
pub use paths::{
    dedupe_roots, fold_case, folder_name, inside_root, is_absolute_path, normalize_lexically,
    real_path,
};
pub use process::{run_git, run_git_input, QUICK_TIMEOUT};
pub use repo::{has_head, repo_root, repo_status, repo_status_typed, RepoStatusError};
pub use session::{
    sanitize_baseline, session_baseline, session_status, SessionBaseline, SessionStatus,
    MAX_BASELINE_UNTRACKED,
};
pub use status::{
    parse_numstat_z, parse_status_v2, with_counts, GitFileEntry, GitStatusInfo, NumstatEntry,
    RepoStatus,
};
