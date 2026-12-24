mod command;
mod commits;
mod compatibility;
mod environment;
mod ignored;
mod index_parser;
mod inventory;
mod inventory_deadline;
mod inventory_types;
mod materialization_check;
mod metadata_scan;
mod parser;
mod process;
mod process_group;
mod process_journal;
mod process_observer;
mod quiet;
mod repository;
mod repository_check;
mod request;
mod service;
mod snapshot_blob;
mod snapshot_input;
mod snapshot_tree_parser;
mod status_fields;
mod status_parser;
mod usable;
mod validation;
mod working_status;
mod worktree;
mod worktree_index;
mod worktree_parser;
#[cfg(windows)]
#[path = "worktree_path_windows.rs"]
mod worktree_path;
#[cfg(not(windows))]
mod worktree_path;

pub use command::{
    GitConfigRisk, GitError, GitObjectFormat, GitOperation, GitRepository, ManagedWorktree,
};
pub use commits::{CommitPage, GitCommit};
pub use compatibility::{
    GitCompatibility, GitVersion, GitVersionInfo, LazyFetchProtection, MINIMUM_SUPPORTED,
};
pub use ignored::IgnoredPaths;
pub use inventory_types::{GitPathStatus, GitRepositoryInventory, GitWorktreeInventory};
pub use process_observer::{
    GitProcessEffect, GitProcessOutcome, GitProcessReceipt, GitProcessSnapshot,
};
pub use quiet::runs_no_repository_program;
pub use repository::{GitBranchState, GitHeadState, GitInventoryError, GitRepositoryIdentity};
pub use service::GitService;
#[cfg(any(unix, windows))]
pub(crate) use snapshot_input::SnapshotIndexInput;
pub use usable::{NO_GIT, NOT_INSTALLED, find_usable_git, usable_git};
pub(crate) use working_status::StatusKind;
