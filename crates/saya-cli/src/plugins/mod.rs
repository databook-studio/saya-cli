//! The built-in run plugins.
//!
//! A plugin contributes tool definitions, an executor, untrusted context, and
//! turn policy to a run through [`saya_agent::RunPlugin`]. The coding job's tool
//! surface already hands the database plugin to a [`saya_agent::PluginRegistry`]
//! and routes its names through it; the chat surface still assembles the same
//! tools itself, and its wiring through a registry comes later.

pub(crate) mod ask_user;
pub(crate) mod attachment;
#[cfg(feature = "databases")]
pub(crate) mod database;
pub(crate) mod reminder;
// Without databases the plugin is absent; what a run carries for it is one
// empty budget, so the sessions and compositions that hold one keep one shape.
#[cfg(not(feature = "databases"))]
#[path = "no_database.rs"]
pub(crate) mod database;
pub(crate) mod editor;
pub(crate) mod memory;
pub(crate) mod packages;
pub(crate) mod skills;
