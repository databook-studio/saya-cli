//! Where to look: a runtime, a loopback host and a port.
//!
//! A [`Target`] cannot be built for any host but loopback, so no probe can
//! leave this machine.

use std::net::IpAddr;

/// The four runtimes Saya knows how to recognise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Runtime {
    Ollama,
    LmStudio,
    LlamaCpp,
    Vllm,
}

impl Runtime {
    pub(crate) const fn display(self) -> &'static str {
        match self {
            Runtime::Ollama => "Ollama",
            Runtime::LmStudio => "LM Studio",
            Runtime::LlamaCpp => "llama.cpp",
            Runtime::Vllm => "vLLM",
        }
    }

    pub(crate) const fn default_port(self) -> u16 {
        match self {
            Runtime::Ollama => 11434,
            Runtime::LmStudio => 1234,
            Runtime::LlamaCpp => 8080,
            Runtime::Vllm => 8000,
        }
    }

    /// Whether this runtime speaks the Ollama protocol (and so is already
    /// treated as local by the data-sharing rule). The others speak the
    /// OpenAI-compatible protocol.
    pub(crate) const fn is_ollama(self) -> bool {
        matches!(self, Runtime::Ollama)
    }
}

/// A refused target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TargetError(pub(crate) String);

/// A runtime on a loopback host and port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) runtime: Runtime,
    host: String,
    pub(crate) port: u16,
}

impl Target {
    /// Refuses every host that is not `localhost` or a loopback address.
    pub(crate) fn new(runtime: Runtime, host: &str, port: u16) -> Result<Self, TargetError> {
        if !is_loopback_host(host) {
            return Err(TargetError(format!("{host} is not a loopback host")));
        }
        Ok(Self {
            runtime,
            host: host.to_owned(),
            port,
        })
    }

    /// `http://host:port`, bracketing an IPv6 literal.
    pub(crate) fn origin(&self) -> String {
        if self.host.contains(':') {
            format!(
                "http://[{}]:{}",
                self.host.trim_matches(['[', ']']),
                self.port
            )
        } else {
            format!("http://{}:{}", self.host, self.port)
        }
    }
}

fn is_loopback_host(host: &str) -> bool {
    let bare = host.trim_matches(['[', ']']);
    bare.eq_ignore_ascii_case("localhost")
        || bare
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

/// Each runtime on `127.0.0.1` at its default port.
pub(crate) fn default_targets() -> Vec<Target> {
    [
        Runtime::Ollama,
        Runtime::LmStudio,
        Runtime::LlamaCpp,
        Runtime::Vllm,
    ]
    .into_iter()
    .filter_map(|runtime| Target::new(runtime, "127.0.0.1", runtime.default_port()).ok())
    .collect()
}
