//! Every bound a package is held to. A package is a Git tree from a stranger, so
//! each limit is explicit and a tree that breaks one is refused whole, never
//! trimmed into something else.

use std::time::Duration;

/// Most files in one package.
pub(crate) const MAX_FILES: usize = 256;
/// Most bytes in one package, all files together.
pub(crate) const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024;
/// Most bytes in one file.
pub(crate) const MAX_FILE_BYTES: u64 = 64 * 1024;
/// Most bytes in one command file: the user-command cap.
pub(crate) const MAX_COMMAND_FILE_BYTES: u64 = 8 * 1024;
/// Deepest path, counting every component (`skills/a/b/c.md` is four).
pub(crate) const MAX_DEPTH: usize = 6;
/// Longest single path component, in bytes.
pub(crate) const MAX_COMPONENT_BYTES: usize = 64;
/// Longest whole path, in bytes.
pub(crate) const MAX_PATH_BYTES: usize = 200;
/// Most commands in one package.
pub(crate) const MAX_COMMANDS: usize = 32;
/// Most skills in one package.
pub(crate) const MAX_PACKAGE_SKILLS: usize = 20;
/// The only file extensions a package may carry.
pub(crate) const EXTENSIONS: &[&str] = &["md", "txt", "json", "toml", "yaml", "yml", "csv"];

/// Most installed packages in one lock.
pub(crate) const MAX_LOCK_ENTRIES: usize = 32;
/// Most bytes read from a lock or trust file.
pub(crate) const MAX_RECORD_BYTES: u64 = 64 * 1024;

/// Longest repository URL, in bytes.
pub(crate) const MAX_URL_BYTES: usize = 512;
/// Longest ref name, in bytes.
pub(crate) const MAX_REF_BYTES: usize = 128;
/// The fetch is aborted when the incoming pack grows past this.
pub(crate) const MAX_PACK_BYTES: u64 = 16 * 1024 * 1024;
/// The fetch is aborted after this long.
pub(crate) const FETCH_TIMEOUT: Duration = Duration::from_secs(60);
