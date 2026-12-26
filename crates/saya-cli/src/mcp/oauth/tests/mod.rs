//! Sign-in, against a scripted loopback authorization server.

mod auth_method;
mod callback;
mod changed;
mod discovery;
pub(crate) mod fake_auth;
mod flow;
mod pkce;
mod query;
mod refresh;
mod static_client;
mod status;
mod store;
