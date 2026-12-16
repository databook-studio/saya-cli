//! The lists `/model` and `/provider` offer when typed bare, and the one
//! operation that builds them for every surface.
//!
//! The full-screen surface opens a picker over a [`PickList`]; the line front
//! prints the same list as numbered text ([`text`]). Choosing an entry is the
//! typed form of the command ([`PickKind::command`]), so a pick is never a
//! second way to change the model or the provider.
//!
//! Nothing here runs at start-up. The model list is built, and the provider's
//! own model listing fetched ([`fetch`]), only when a picker opens.

mod fetch;
mod fetch_facts;
mod list;
mod text;

#[cfg(test)]
pub(crate) mod fake_endpoint;
#[cfg(test)]
mod fetch_tests;
#[cfg(test)]
mod list_tests;
#[cfg(test)]
mod text_tests;

#[allow(unused_imports)]
pub(crate) use fetch::{Fetch, FetchSpec, MAX_BODY_BYTES, fetch_bytes, fetch_models};
#[allow(unused_imports)]
pub(crate) use list::{
    DISPLAY_ENTRIES, ListedModel, Listing, MAX_ENTRIES, ModelSource, PickEntry, PickKind, PickList,
    models, providers,
};
#[allow(unused_imports)]
pub(crate) use text::{TEXT_ROWS, text};
