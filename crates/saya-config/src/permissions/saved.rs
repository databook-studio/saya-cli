//! Saved "always allow" rules: the grammar that decides what may be offered
//! ([`grammar`]) and the per-project store that keeps what the user chose
//! ([`store`]).

mod destructive;
mod grammar;
mod programs;
mod segment;
mod store;

pub use grammar::{AlwaysRefusal, MAX_COMMANDS, always_allow_prefixes, is_offerable_prefix};
pub use store::{LoadedRules, MAX_SAVED_RULES, SavedRule, SavedRulesError, SavedRulesStore};

#[cfg(test)]
#[path = "saved_grammar_tests.rs"]
mod grammar_tests;

#[cfg(test)]
#[path = "saved_offer_tests.rs"]
mod offer_tests;

#[cfg(test)]
#[path = "saved_offer_forms_tests.rs"]
mod offer_forms_tests;

#[cfg(test)]
#[path = "saved_match_tests.rs"]
mod match_tests;

#[cfg(test)]
#[path = "saved_store_tests.rs"]
mod store_tests;
