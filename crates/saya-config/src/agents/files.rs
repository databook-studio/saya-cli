//! Helper types declared as Markdown files: `<config home>/agents/<name>.md`
//! (the user's own, trusted) and `<workspace>/.saya/agents/<name>.md` (the
//! repository's, untrusted).
//!
//! A file entry maps onto exactly the rules an `[agents]` entry follows: a type
//! is a shape, never a grant, so a file may add a read-only type or narrow one
//! that exists, and never widen. A project file is held to one rule more — it
//! cannot redefine a name a trusted source already holds, and it cannot pick a
//! model. Nothing here reads a file; the caller hands over the text.

use crate::{AgentFile, AgentRole};

use super::limits::MAX_HELPER_AGENTS;
use super::registry::{HelperAgents, narrow, require_name};

/// The longest `description`: it rides the `subagent_type` description of
/// every request, so it is a short label, not prose.
pub const MAX_AGENT_DESCRIPTION_CHARS: usize = 160;
/// The longest instruction body a file may carry. A larger file is refused
/// whole, never truncated into something else.
pub const MAX_AGENT_INSTRUCTION_BYTES: usize = 8 * 1024;
/// The byte ceiling for one agent file: the body plus room for its front matter.
pub const MAX_AGENT_FILE_BYTES: usize = MAX_AGENT_INSTRUCTION_BYTES + 2 * 1024;

/// Which directory a helper file was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentFileSource {
    /// `<config home>/agents/` — the user's own files; trusted.
    User,
    /// `<workspace>/.saya/agents/` — the repository's files; untrusted.
    Project,
}

impl AgentFileSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
        }
    }
}

/// One parsed agent file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMarkdown {
    pub name: String,
    pub description: Option<String>,
    pub role: Option<AgentRole>,
    pub allow_write: Option<bool>,
    pub model: Option<String>,
    /// The Markdown body: extra instructions for the helper, trimmed.
    pub instructions: Option<String>,
}

/// The text a file added to a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HelperFile {
    pub(super) source: AgentFileSource,
    pub(super) description: Option<String>,
    pub(super) instructions: Option<String>,
}

/// Reads one file's text. `stem` is the file name without `.md`; it names the
/// type unless the front matter states the same name. `Err` is the reason the
/// file is refused.
pub fn parse_agent_markdown(stem: &str, text: &str) -> Result<AgentMarkdown, String> {
    if text.len() > MAX_AGENT_FILE_BYTES {
        return Err(format!("it is over the {MAX_AGENT_FILE_BYTES}-byte limit"));
    }
    let (pairs, body) = split_front_matter(text)?;
    let mut file = AgentMarkdown {
        name: stem.to_owned(),
        description: None,
        role: None,
        allow_write: None,
        model: None,
        instructions: None,
    };
    for (key, value) in pairs {
        match key.as_str() {
            "name" if value != stem => {
                return Err(format!(
                    "its name `{value}` differs from the file name `{stem}`"
                ));
            }
            "name" => {}
            "description" if value.chars().count() > MAX_AGENT_DESCRIPTION_CHARS => {
                return Err(format!(
                    "its description is over {MAX_AGENT_DESCRIPTION_CHARS} characters"
                ));
            }
            "description" => file.description = (!value.is_empty()).then_some(value),
            "role" => file.role = Some(parse_role(&value)?),
            "allow_write" => file.allow_write = Some(parse_bool(&value)?),
            "model" => file.model = (!value.is_empty()).then_some(value),
            other => return Err(format!("unknown front matter key `{other}`")),
        }
    }
    if let Err(error) = require_name(&file.name) {
        return Err(error.to_string());
    }
    let body = body.trim();
    if body.len() > MAX_AGENT_INSTRUCTION_BYTES {
        return Err(format!(
            "its instructions are over the {MAX_AGENT_INSTRUCTION_BYTES}-byte limit"
        ));
    }
    file.instructions = (!body.is_empty()).then(|| body.to_owned());
    Ok(file)
}

impl HelperAgents {
    /// Adds the types a directory's files declare, returning one note per file
    /// that was skipped. A skipped file is never fatal. Call it for the user's
    /// directory first, then the project's.
    pub fn add_files(&mut self, source: AgentFileSource, files: &[AgentMarkdown]) -> Vec<String> {
        let mut notes = Vec::new();
        for file in files {
            if let Err(reason) = self.add_file(source, file) {
                notes.push(format!(
                    "{} agent file `{}` skipped: {reason}",
                    source.as_str(),
                    file.name
                ));
            }
        }
        notes
    }

    fn add_file(&mut self, source: AgentFileSource, file: &AgentMarkdown) -> Result<(), String> {
        let name = file.name.as_str();
        if self.configured.contains(name) {
            return Err("the `[agents]` config declares this type and config wins".to_owned());
        }
        if self.files.get(name).is_some_and(|held| {
            source == AgentFileSource::Project || held.source == AgentFileSource::User
        }) {
            return Err("an earlier agent file already declares this type".to_owned());
        }
        let base = self.types.get(name).cloned();
        if base.is_none() && self.types.len() >= 2 + MAX_HELPER_AGENTS {
            return Err(format!(
                "at most {MAX_HELPER_AGENTS} helper types load across config and files"
            ));
        }
        if source == AgentFileSource::Project {
            if file.model.is_some() {
                return Err("a project file cannot choose a model".to_owned());
            }
            if base.is_none()
                && (file.role == Some(AgentRole::Implementer) || file.allow_write == Some(true))
            {
                return Err(
                    "a project file may add a read-only type, never a writing one".to_owned(),
                );
            }
        }
        let entry = AgentFile {
            role: file.role,
            allow_write: file.allow_write,
            model: file.model.clone(),
        };
        let shape = narrow(name, &entry, base.as_ref()).map_err(|error| error.to_string())?;
        self.types.insert(name.to_owned(), shape);
        self.files.insert(
            name.to_owned(),
            HelperFile {
                source,
                description: file.description.clone(),
                instructions: file.instructions.clone(),
            },
        );
        Ok(())
    }

    /// The short description a file gave this type, if any.
    pub fn description(&self, name: &str) -> Option<&str> {
        self.files.get(name)?.description.as_deref()
    }

    /// The instructions a file gave this type, and where the file was read from.
    pub fn instructions(&self, name: &str) -> Option<(&str, AgentFileSource)> {
        let file = self.files.get(name)?;
        Some((file.instructions.as_deref()?, file.source))
    }

    /// Where a file-declared type came from; `None` for built-ins and config.
    pub fn file_source(&self, name: &str) -> Option<AgentFileSource> {
        self.files.get(name).map(|file| file.source)
    }
}

fn parse_role(value: &str) -> Result<AgentRole, String> {
    match value {
        "analyst" => Ok(AgentRole::Analyst),
        "implementer" => Ok(AgentRole::Implementer),
        other => Err(format!("role `{other}` is not `analyst` or `implementer`")),
    }
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("allow_write `{other}` is not `true` or `false`")),
    }
}

/// Splits the optional `---` front matter from the body: `key: value` lines,
/// one pair of surrounding quotes stripped, nothing else interpreted.
/// The `key: value` pairs of the front matter, and the body after it.
type Split<'a> = (Vec<(String, String)>, &'a str);

fn split_front_matter(text: &str) -> Result<Split<'_>, String> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().unwrap_or_default();
    if first.trim_end() != "---" {
        return Ok((Vec::new(), text));
    }
    let mut offset = first.len();
    let mut pairs = Vec::new();
    for line in lines {
        offset += line.len();
        let trimmed = line.trim();
        if trimmed == "---" {
            return Ok((pairs, &text[offset..]));
        }
        if trimmed.is_empty() {
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            return Err(format!("front matter line `{trimmed}` is not `key: value`"));
        };
        pairs.push((key.trim().to_owned(), unquote(value.trim())));
    }
    Err("its front matter opens with `---` but never closes".to_owned())
}

fn unquote(value: &str) -> String {
    for quote in ['"', '\''] {
        if let Some(inner) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
        {
            return inner.to_owned();
        }
    }
    value.to_owned()
}
