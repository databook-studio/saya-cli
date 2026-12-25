#[path = "../support/saya_command.rs"]
mod saya_command;

mod clarification;
mod cli;
mod common;
mod config;
#[cfg(unix)]
mod db_goldens;
mod paths;
mod profiles;
mod provider;
mod query;
mod session;
mod session_auto_compact;
mod session_budget_wording;
mod session_cancel_metrics;
mod session_cost_ceiling;
mod session_line_chat;
mod session_question_budget;
mod session_verbose_metrics;
