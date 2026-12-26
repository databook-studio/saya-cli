//! Which tools a coding-shaped surface advertises by default, and the evidence
//! that turns the optional ones on.
//!
//! The default set is the lean one: `read`, `write`, `edit`, `glob`, `grep`,
//! `shell`, `checklist` — plus whatever the composition adds for a reason the
//! operator stated (plan mode, a background run, a notebook, MCP servers, a
//! database profile). `list` and `delete` are covered by `shell`; the web tools
//! and `helpers` are advertised only when the request itself asks for them, or
//! when the user explicitly names them in `[tools] allow` / `--tools`.
//!
//! The rule is a pure function of the request texts, whether the web lane is
//! configured, and the stated allow list. A chat's later messages can add an
//! optional tool; none ever removes one. Every surface that composes these
//! tools applies it at the same point — after composition, before
//! advertisement — so the coding root and a helper cannot
//! disagree about what a model sees.

use saya_config::ResolvedTools;

mod documents;
mod words;

/// The names this rule can suppress. Every other composed name is advertised
/// exactly as composed.
const ON_EVIDENCE: &[&str] = &[
    "list",
    "delete",
    "web_fetch",
    "web_search",
    "helpers",
    "create_document",
];

/// What the run has been asked, read into the facts the optional tools follow,
/// and whether the user configured a web search backend (the only web setting
/// that exists). Facts are only ever added.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Evidence {
    url: bool,
    helpers: bool,
    /// A Word, Excel or PowerPoint file is asked for, or one was attached.
    document: bool,
    web_configured: bool,
}

impl Evidence {
    /// The evidence of the text a run is composed or first asked with.
    pub(crate) fn new(request: impl AsRef<str>, web_configured: bool) -> Self {
        let request = request.as_ref();
        Self {
            url: names_url(request),
            helpers: names_helpers(request) || words::asks_for_people(&words::own_words(request)),
            document: documents::asks_for_one(&words::own_words(request)),
            web_configured,
        }
    }

    /// Adds what a later message asks. Only the person's own words are read, so
    /// an attached file cannot change the tool list, and nothing is taken back.
    pub(crate) fn add(&mut self, message: &str) {
        let typed = words::own_words(message);
        self.url |= names_url(&typed);
        self.helpers |= names_helpers(&typed) || words::asks_for_people(&typed);
        self.document |= documents::asks_for_one(&typed);
    }

    /// Notes that the person attached a Word, Excel or PowerPoint file.
    pub(crate) fn add_office_file(&mut self) {
        self.document = true;
    }

    /// Whether a request text contained an absolute http(s) URL.
    pub(crate) fn mentions_url(&self) -> bool {
        self.url
    }

    /// Whether a request text asked for helpers.
    pub(crate) fn asks_for_helpers(&self) -> bool {
        self.helpers
    }

    /// Whether the user enabled web in configuration.
    pub(crate) fn web_configured(&self) -> bool {
        self.web_configured
    }
}

fn names_url(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("http://") || lower.contains("https://")
}

/// A helper, subagent or sub-agent, parallel work, a fan-out, or a delegation.
fn names_helpers(text: &str) -> bool {
    let tokens: Vec<String> = text
        .split(|character: char| !(character.is_alphanumeric() || character == '-'))
        .filter(|token| !token.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    tokens
        .iter()
        .enumerate()
        .any(|(index, token)| match token.as_str() {
            "helper" | "helpers" | "subagent" | "subagents" | "sub-agent" | "sub-agents"
            | "parallel" | "fan-out" | "fan-outs" => true,
            "fan" => tokens.get(index + 1).is_some_and(|next| next == "out"),
            other => other.starts_with("delegat"),
        })
}

/// Whether `name` is advertised under `evidence` and the stated allow list.
///
/// `tools.states(name)` is the explicit override: naming a default-suppressed
/// tool in `[tools] allow` advertises it again, so a user can opt back in to
/// `list`, `delete`, the web tools, `helpers`, or `create_document`.
pub(crate) fn advertised(evidence: &Evidence, tools: &ResolvedTools, name: &str) -> bool {
    if !ON_EVIDENCE.contains(&name) {
        return true;
    }
    if tools.states(name) {
        return true;
    }
    match name {
        "list" | "delete" => false,
        "web_fetch" | "web_search" => evidence.mentions_url() || evidence.web_configured(),
        "helpers" => evidence.asks_for_helpers(),
        "create_document" => evidence.document,
        _ => true,
    }
}
