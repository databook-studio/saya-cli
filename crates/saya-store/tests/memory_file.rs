//! MEMORY.md: the file format, the bounds, safe writes and the one-time move
//! of the old SQLite rows.

#[path = "memory_file/support.rs"]
mod support;

#[path = "memory_file/format.rs"]
mod format;

#[path = "memory_file/safety.rs"]
mod safety;

#[path = "memory_file/migration.rs"]
mod migration;

#[path = "memory_file/headings.rs"]
mod headings;
