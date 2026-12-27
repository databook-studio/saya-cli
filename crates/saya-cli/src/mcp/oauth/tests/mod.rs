//! Sign-in, against a scripted loopback authorization server.

mod auth_method;
mod callback;
mod changed;
mod discovery;
pub(crate) mod fake_auth;
mod flow;
mod named;
mod pkce;
mod places;
mod query;
mod refresh;
mod shared_store;
mod static_client;
mod status;
mod store;
