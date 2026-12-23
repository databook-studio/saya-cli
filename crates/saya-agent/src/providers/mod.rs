mod anthropic;
mod anthropic_events;
mod anthropic_request;
mod anthropic_send;
mod anthropic_stream;
mod anthropic_telemetry;
mod attribution;
#[cfg(test)]
#[path = "attribution_tests.rs"]
mod attribution_tests;
mod auth;
#[cfg(test)]
#[path = "auth_tests.rs"]
mod auth_tests;
mod aws_container;
#[cfg(test)]
#[path = "aws_container_tests.rs"]
mod aws_container_tests;
mod aws_credentials;
#[cfg(test)]
#[path = "aws_credentials_tests.rs"]
mod aws_credentials_tests;
mod aws_date;
mod aws_imds;
#[cfg(test)]
#[path = "aws_imds_tests.rs"]
mod aws_imds_tests;
mod aws_remote;
#[cfg(test)]
#[path = "aws_remote_tests.rs"]
mod aws_remote_tests;
mod aws_sigv4;
#[cfg(test)]
#[path = "aws_sigv4_tests.rs"]
mod aws_sigv4_tests;
#[cfg(test)]
#[path = "azure_responses_tests.rs"]
mod azure_responses_tests;
#[cfg(test)]
#[path = "azure_tests.rs"]
mod azure_tests;
mod bedrock;
mod bedrock_auth;
#[cfg(test)]
#[path = "bedrock_auth_tests.rs"]
mod bedrock_auth_tests;
mod bedrock_events;
#[cfg(test)]
#[path = "bedrock_events_end_tests.rs"]
mod bedrock_events_end_tests;
#[cfg(test)]
#[path = "bedrock_events_tests.rs"]
mod bedrock_events_tests;
mod bedrock_eventstream;
#[cfg(test)]
#[path = "bedrock_eventstream_tests.rs"]
mod bedrock_eventstream_tests;
#[cfg(test)]
pub mod bedrock_frame_fixture;
#[cfg(test)]
#[path = "bedrock_remote_tests.rs"]
mod bedrock_remote_tests;
mod bedrock_request;
#[cfg(test)]
#[path = "bedrock_request_cache_tests.rs"]
mod bedrock_request_cache_tests;
#[cfg(test)]
#[path = "bedrock_request_tests.rs"]
mod bedrock_request_tests;
#[cfg(test)]
#[path = "bedrock_request_thinking_tests.rs"]
mod bedrock_request_thinking_tests;
#[cfg(test)]
#[path = "bedrock_retry_tests.rs"]
mod bedrock_retry_tests;
mod bedrock_stop;
mod bedrock_stream;
#[cfg(test)]
#[path = "bedrock_tests.rs"]
mod bedrock_tests;
mod bedrock_url;
#[cfg(test)]
#[path = "bedrock_url_tests.rs"]
mod bedrock_url_tests;
mod entra;
#[cfg(test)]
#[path = "entra_tests.rs"]
mod entra_tests;
pub(crate) mod framing;
mod gcp_adc;
#[cfg(test)]
#[path = "gcp_adc_tests.rs"]
mod gcp_adc_tests;
mod gcp_credentials;
mod gcp_service_account;
#[cfg(test)]
#[path = "gcp_service_account_refusal_tests.rs"]
mod gcp_service_account_refusal_tests;
#[cfg(test)]
#[path = "gcp_service_account_tests.rs"]
mod gcp_service_account_tests;
mod gemini;
mod gemini_request;
mod gemini_response;
mod http;
mod images;
#[cfg(test)]
mod loopback;
mod ollama;
mod ollama_chunks;
mod ollama_stream;
mod ollama_wire;
mod openai;
mod openai_chunks;
mod openai_request;
mod openai_stream;
mod quirks;
mod responses;
mod responses_events;
mod responses_items;
mod responses_replay;
mod responses_request;
mod responses_stream;
pub(crate) mod retry_notice;
mod settings;
mod stall;
mod switching;
mod tool_assembly;
mod url_style;
#[cfg(test)]
#[path = "user_image_tests.rs"]
mod user_image_tests;
#[cfg(test)]
#[path = "vertex_anthropic_tests.rs"]
mod vertex_anthropic_tests;
#[cfg(test)]
#[path = "vertex_tests.rs"]
mod vertex_tests;
mod wire;

pub use anthropic::AnthropicProvider;
pub use auth::{AccessToken, RequestAuth, Secret, TokenCache, TokenSource};
pub use bedrock::BedrockProvider;
pub use bedrock_auth::{
    BedrockAuth, BedrockCredentialStatus, bedrock_credential_source, bedrock_credential_status,
};
pub use bedrock_url::bedrock_region;
pub use entra::{DEFAULT_AUTHORITY, DEFAULT_SCOPE, EntraClientCredentials};
pub use gcp_adc::{DEFAULT_GOOGLE_TOKEN_HOST, GoogleAuthorizedUser};
pub use gcp_credentials::GoogleCredentials;
pub use gcp_service_account::GoogleServiceAccount;
pub use gemini::GeminiProvider;
pub use ollama::OllamaProvider;
pub use openai::OpenAiCompatibleProvider;
pub use quirks::{MAX_QUIRK_NOTES, QuirkNote, provider_quirk_notes};
pub use responses::OpenAiResponsesProvider;
pub use settings::ProviderSettings;
pub use switching::{EscalationAsker, EscalationMode, RouteGate, RouteMember, SwitchingProvider};
pub use url_style::{UrlStyle, VertexPublisher, vertex_host};
// The turn-level retry in `loop_runner::receive` shares the default backoff
// schedule and the per-delay ceiling the HTTP establishment path uses, and the
// loop's content-progress bound shares the streaming providers' stall window.
pub(crate) use settings::{
    DEFAULT_REQUEST_TIMEOUT, DEFAULT_STALL_TIMEOUT, MAX_RETRY_DELAY, default_retry_delays,
};

#[cfg(test)]
#[path = "context_block_tests.rs"]
mod context_block_tests;
