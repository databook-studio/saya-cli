//! `saya acp`: Saya as an agent for editors that speak the Agent Client
//! Protocol, over stdio.
//!
//! See [`protocol`] for the pinned schema. The wire is JSON-RPC 2.0, one JSON
//! object per line; stdout carries protocol frames and nothing else.

mod answering;
mod approval;
mod asker;
mod builtin;
mod child_load;
mod children;
mod client_words;
mod content;
mod context;
#[cfg_attr(feature = "databases", path = "db/mod.rs")]
#[cfg_attr(not(feature = "databases"), path = "db_none.rs")]
mod db;
mod delete;
#[cfg(all(test, unix))]
mod delete_erase_tests;
#[cfg(all(test, unix))]
mod delete_shared_folder_tests;
#[cfg(test)]
mod delete_tests;
mod details;
mod documents;
mod editor;
mod ending;
mod escalation;
mod fork;
mod front;
mod grants;
mod hold;
mod hooks;
mod instructions;
mod jobs;
mod kept_steps;
mod launch;
mod mcp;
mod mcp_config;
mod mcp_sign_in;
mod memory;
#[cfg(test)]
mod memory_e2e_tests;
mod messages;
mod modes;
mod opening;
mod options;
mod oversize;
mod peer;
mod permission;
mod plan;
mod plan_approval;
pub(crate) mod protocol;
pub(crate) mod protocol_database;
pub(crate) mod protocol_extensions;
mod record;
mod reminders;
mod requests;
mod rewind;
mod run_view;
mod schema;
mod search;
mod server;
mod session;
mod session_open;
mod session_ops;
mod session_run;
mod setup;
mod setup_catalog;
mod setup_check;
mod setup_cloud;
mod setup_local;
mod setup_models;
mod setup_plan_v2;
mod setup_settings;
mod setup_status;
mod setup_web_search;
mod sink;
mod skills;
mod spending;
mod title_request;
mod titles;
mod tool_kind;
mod tool_report;
mod turn_usage;
mod updates;
mod uri;
mod wire;
pub(crate) use launch::serve_process;
#[allow(unused_imports)]
pub(crate) use server::Settings;
#[cfg(test)]
mod ask_user_tests;
#[cfg(test)]
mod attach_tests;
#[cfg(test)]
mod builtin_tests;
#[cfg(test)]
mod cancel_tests;
#[cfg(test)]
mod children_tests;
#[cfg(test)]
mod command_outcome_tests;
#[cfg(test)]
mod config_option_tests;
#[cfg(test)]
mod content_tests;
#[cfg(test)]
mod context_tests;
#[cfg(test)]
mod core_transcript_tests;
#[cfg(test)]
mod create_document_tests;
#[cfg(test)]
mod d1_transcript_tests;
#[cfg(test)]
mod d2_transcript_tests;
#[cfg(test)]
mod decline_tests;
#[cfg(test)]
mod details_tests;
#[cfg(all(test, unix))]
mod documents_tests;
#[cfg(test)]
mod effort_tests;
#[cfg(test)]
mod f1_transcript_tests;
#[cfg(test)]
mod fixture;
#[cfg(test)]
mod folder_lists_tests;
#[cfg(test)]
mod fork_tests;
#[cfg(test)]
mod grants_tests;
#[cfg(test)]
mod held_tests;
#[cfg(test)]
mod hooks_tests;
#[cfg(test)]
mod insert_tests;
#[cfg(test)]
mod instructions_tests;
#[cfg(test)]
mod jobs_tests;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod mcp_both_tests;
#[cfg(test)]
mod mcp_sign_in_both_tests;
#[cfg(test)]
mod mcp_sign_in_tests;
#[cfg(test)]
mod mcp_tests;
#[cfg(all(test, unix))]
mod mcp_words_tests;
#[cfg(test)]
mod memory_tests;
#[cfg(test)]
mod merge_fixes_tests;
#[cfg(all(test, unix))]
mod office_documents_tests;
#[cfg(test)]
mod oversize_tests;
#[cfg(test)]
mod path_message_tests;
#[cfg(test)]
mod permission_tests;
#[cfg(test)]
mod plan_approval_tests;
#[cfg(test)]
mod plan_handoff_tests;
#[cfg(test)]
mod plan_usage_tests;
#[cfg(test)]
mod provider_failure_tests;
#[cfg(test)]
mod read_only_switch_tests;
#[cfg(test)]
mod record_tests;
#[cfg(test)]
mod reminder_tests;
#[cfg(test)]
mod replayed_steps_tests;
#[cfg(test)]
mod rewind_files_tests;
#[cfg(test)]
mod rewind_tests;
#[cfg(test)]
mod sandbox_ask_tests;
#[cfg(test)]
mod scrub;
#[cfg(test)]
mod scrub_tests;
#[cfg(test)]
mod search_tests;
#[cfg(test)]
mod server_tests;
#[cfg(test)]
mod session_close_tests;
#[cfg(test)]
mod session_content_tests;
#[cfg(test)]
mod session_list_tests;
#[cfg(test)]
mod session_tests;
#[cfg(test)]
mod session_title_tests;
#[cfg(test)]
mod session_tool_tests;
#[cfg(test)]
mod setup_plan_tests;
#[cfg(test)]
mod setup_probe_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod setup_web_search_rules_tests;
#[cfg(test)]
mod setup_web_search_tests;
#[cfg(test)]
mod setup_wire_tests;
#[cfg(test)]
mod shared_folder_clobber_tests;
#[cfg(test)]
mod shared_folder_fixture;
#[cfg(test)]
mod shared_folder_tests;
#[cfg(test)]
mod skill_invocation_tests;
#[cfg(test)]
mod skills_list_tests;
#[cfg(test)]
mod spending_tests;
#[cfg(test)]
mod stop_words_tests;
#[cfg(test)]
mod stopped_tests;
#[cfg(test)]
mod test_client;
#[cfg(test)]
mod titles_tests;
#[cfg(test)]
mod tool_tests;
#[cfg(test)]
mod transcript_extension_tests;
#[cfg(test)]
mod transcript_tests;
#[cfg(test)]
mod unread_edit_tests;
#[cfg(test)]
mod updates_tests;
#[cfg(test)]
mod window_tests;
#[cfg(test)]
mod wire_tests;
