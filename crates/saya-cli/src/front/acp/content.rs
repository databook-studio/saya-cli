//! A `session/prompt`'s content blocks, read into the one message the run
//! receives plus the images that ride it.
//!
//! Text is the message. A `resource_link` to a file in the session's folder
//! becomes an `@path` mention, which the run reads the way it reads any
//! mention: bounded, and a private path is refused in the read tool's words.
//! An embedded text `resource` is the editor's own buffer, so it is carried as
//! text (bounded the same way, private paths refused) instead of being read
//! from disk. An `image` is decoded, size-bounded and signature-checked; one
//! over the bound refuses the whole prompt. A resource with a `blob` is a
//! document ([`super::documents`]), read before the turn starts. `audio` is
//! refused by name. A slash line that names a user command expands to that
//! command's prompt and is never executed.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use saya_agent::ImageBlock;
use serde_json::Value;

use crate::agent::tools::workspace::{MAX_IMAGE_BYTES, media_type};
use crate::chat::document_attach::Unread;
use crate::chat::image_attach::MAX_IMAGES;
use crate::chat::mention_attach::{MAX_FILE_BYTES, MAX_TOTAL_BYTES, private_sentence};
use crate::documents::limits::MAX_DOCUMENTS;
use crate::plugins::skills::Skills;
use crate::slash::catalog;
use crate::slash::parse_slash_command;
use crate::slash::user_commands::{CommandSource, UserCommands, UserLine};

use super::uri::{self, Platform};

/// What a prompt becomes.
#[derive(Debug)]
pub(super) struct Prompt {
    pub(super) text: String,
    /// The text blocks alone: what the person typed, without mentions, editor
    /// buffers, attached context or a command file's expansion.
    pub(super) said: String,
    pub(super) images: Vec<ImageBlock>,
    /// The documents attached as bytes, not read yet.
    pub(super) documents: Vec<Unread>,
    /// The host's attached context (`_meta.saya.context`), already rendered as
    /// untrusted blocks; empty when none. It rides ahead of the composed
    /// message and is never recorded with the turn.
    pub(super) context: String,
    /// A slash line no command of the user's names: a built-in, run by the
    /// built-in layer and never sent to the model. Attachments are dropped, and
    /// `attachments_dropped` says so.
    pub(super) slash: Option<String>,
    /// A line for each attachment the text does not carry.
    pub(super) left_out: Vec<String>,
    /// The line was a built-in and the prompt carried attachments (links,
    /// buffers, images or host context) the built-in cannot use.
    pub(super) attachments_dropped: bool,
}

/// Reads `params["prompt"]`; the refusal is a sentence for `-32602`.
pub(super) fn parse(
    params: &Value,
    cwd: &Path,
    commands: &UserCommands,
    skills: &Skills,
    cap: usize,
) -> Result<Prompt, String> {
    let Some(blocks) = params.get("prompt").and_then(Value::as_array) else {
        return Err("prompt must be an array of content blocks".to_owned());
    };
    let mut words: Vec<&str> = Vec::new();
    let mut mentions: Vec<String> = Vec::new();
    let mut buffers = String::new();
    let mut images: Vec<ImageBlock> = Vec::new();
    let mut documents: Vec<Unread> = Vec::new();
    let (mut bytes, mut buffered) = (0usize, 0usize);
    let mut left_out: Vec<String> = Vec::new();
    for block in blocks {
        match block.get("type").and_then(Value::as_str) {
            Some("text") => {
                let text = block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                bytes = bytes.saturating_add(text.len());
                words.push(text);
            }
            Some("resource_link") => mentions.push(link_mention(block, cwd)?),
            Some("resource") => {
                if let Some(document) = super::documents::attached(&block["resource"])? {
                    if documents.len() == MAX_DOCUMENTS {
                        return Err(format!("only {MAX_DOCUMENTS} documents ride one prompt"));
                    }
                    documents.push(document);
                    continue;
                }
                let skipped = embedded(block, cwd, &mut buffers, &mut buffered, &mut bytes)?;
                left_out.extend(skipped);
            }
            Some("image") => {
                if images.len() == MAX_IMAGES {
                    return Err(format!("only {MAX_IMAGES} images ride one prompt"));
                }
                images.push(image(block)?);
            }
            Some(other) => {
                let other: String = other.chars().take(32).collect();
                return Err(format!("content block `{other}` is not supported"));
            }
            None => return Err("a content block has no type".to_owned()),
        }
        if bytes > cap {
            return Err(format!("the prompt is over {cap} bytes"));
        }
    }
    let context = super::context::render(&super::context::parse(params)?);
    let said = words.join("\n\n");
    let typed = said.clone();
    let bare =
        mentions.is_empty() && buffers.is_empty() && images.is_empty() && documents.is_empty();
    if said.trim().is_empty() && bare {
        return Err("the prompt is empty".to_owned());
    }
    let mut text = match commands.route(said.trim()) {
        UserLine::Prompt(expanded) => expanded,
        UserLine::Refused(reason) => return Err(reason),
        // A skill line, and a line that starts with a path, are messages.
        UserLine::Builtin
            if skills.named(&said).is_none()
                && !matches!(parse_slash_command(said.trim()), Ok(None)) =>
        {
            let slash = Some(said.trim().to_owned());
            let attachments_dropped = !(bare && context.is_empty());
            return Ok(Prompt {
                text: String::new(),
                said: String::new(),
                images: Vec::new(),
                documents: Vec::new(),
                context: String::new(),
                slash,
                left_out: Vec::new(),
                attachments_dropped,
            });
        }
        UserLine::Builtin => said,
    };
    for mention in mentions {
        text.push_str("\n@");
        text.push_str(&mention);
    }
    text.push_str(&buffers);
    Ok(Prompt {
        text,
        said: typed,
        images,
        documents,
        context,
        slash: None,
        left_out,
        attachments_dropped: false,
    })
}

/// The folder-relative path a file URI names, when it names a file inside `cwd`.
fn inside(uri: &str, cwd: &Path) -> Result<PathBuf, String> {
    let folder = cwd.to_string_lossy();
    let path = PathBuf::from(uri::file_uri_path(uri, Platform::HOST, &folder)?);
    if !path.is_absolute() {
        return Err("a resource uri must be an absolute file path".to_owned());
    }
    // A path that does not exist yet (an unsaved buffer) is judged as stated.
    let resolved = std::fs::canonicalize(&path);
    let unsaved = resolved.is_err();
    let real = resolved.unwrap_or(path);
    match real.strip_prefix(cwd) {
        Ok(relative) if !relative.as_os_str().is_empty() => return Ok(relative.to_path_buf()),
        _ => {}
    }
    if cfg!(windows)
        && unsaved
        && let Some(relative) = uri::unsaved_relative(&real.to_string_lossy(), &folder)
    {
        return Ok(PathBuf::from(relative));
    }
    Err("a resource must be a file inside the session's folder".to_owned())
}

fn link_mention(block: &Value, cwd: &Path) -> Result<String, String> {
    let uri = block.get("uri").and_then(Value::as_str).unwrap_or_default();
    let relative = inside(uri, cwd)?;
    let text = relative.to_string_lossy().into_owned();
    // A picture that is not on disk would be dropped without a word.
    if crate::chat::image_paths::is_image_name(&text) && !cwd.join(&relative).is_file() {
        let shown: String = text.chars().take(120).collect();
        return Err(format!("{shown} is not a file in the session's folder"));
    }
    if text.chars().any(char::is_whitespace) {
        return Err("a resource path with whitespace cannot be mentioned".to_owned());
    }
    Ok(text)
}

fn embedded(
    block: &Value,
    cwd: &Path,
    out: &mut String,
    buffered: &mut usize,
    bytes: &mut usize,
) -> Result<Option<String>, String> {
    let resource = &block["resource"];
    let uri = resource
        .get("uri")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let relative = inside(uri, cwd)?;
    let Some(text) = resource.get("text").and_then(Value::as_str) else {
        return Err("a resource needs a text or a blob".to_owned());
    };
    let name = relative.to_string_lossy();
    if saya_harness::workspace::private_path(&name) {
        out.push_str(&format!(
            "\n--- {name} (refused: {}) ---\n",
            private_sentence(&name)
        ));
        let why = private_sentence(&name);
        return Ok(Some(format!("not attached: {name} ({why})")));
    }
    let mut end = text.len().min(MAX_FILE_BYTES as usize);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    if *buffered + end > MAX_TOTAL_BYTES {
        out.push_str(&format!(
            "\n--- {name} (not attached: the {MAX_TOTAL_BYTES}-byte total is spent) ---\n"
        ));
        return Ok(Some(format!(
            "not attached: {name} (the {MAX_TOTAL_BYTES}-byte total is spent)"
        )));
    }
    *buffered += end;
    *bytes = bytes.saturating_add(end);
    let cut = if end < text.len() { " [truncated]" } else { "" };
    out.push_str(&format!(
        "\n--- {name} (editor buffer, {} bytes{cut}) ---\n{}\n",
        text.len(),
        &text[..end]
    ));
    Ok(None)
}

fn image(block: &Value) -> Result<ImageBlock, String> {
    let data = block
        .get("data")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // Refused whole, before decoding: base64 is four bytes for every three.
    if data.len() as u64 / 4 * 3 > MAX_IMAGE_BYTES + 3 {
        return Err(format!("an image is over the {MAX_IMAGE_BYTES}-byte bound"));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| "an image's data is not valid base64".to_owned())?;
    if bytes.len() as u64 > MAX_IMAGE_BYTES {
        return Err(format!("an image is over the {MAX_IMAGE_BYTES}-byte bound"));
    }
    let Some(kind) = media_type(&bytes) else {
        return Err("an image is not a png, jpeg, gif or webp image".to_owned());
    };
    Ok(ImageBlock {
        media_type: kind.to_owned(),
        data_base64: data.to_owned(),
    })
}

/// The `available_commands_update`: the user's own commands, then the
/// built-ins that run over the protocol (a command of the user's with the same
/// name replaces the built-in), then the skills neither of those names, marked
/// `_meta.saya.kind: "skill"`. Names and descriptions only, local data that
/// adds nothing to any request.
pub(super) fn available_commands(commands: &UserCommands, skills: &Skills) -> Value {
    let mut list: Vec<Value> = commands
        .ready()
        .map(|command| {
            let mut entry = serde_json::json!({
                "name": command.name,
                "description": command.description.clone().unwrap_or_default(),
            });
            // Saya's own `commit` and `pr` act on a Git folder.
            if matches!(command.source, CommandSource::Builtin) {
                entry["_meta"] = serde_json::json!({"saya": {"needs": "git"}});
            }
            entry
        })
        .collect();
    for name in super::builtin::RUNNING {
        if !commands.ready().any(|command| command.name == name) {
            list.push(super::builtin::announced(name));
        }
    }
    for skill in skills.iter() {
        if !catalog::is_command(&skill.name) && !commands.claimed().any(|name| name == skill.name) {
            let description: String = super::updates::one_line(&skill.description)
                .chars()
                .take(super::details::MAX_DESCRIPTION_CHARS)
                .collect();
            list.push(serde_json::json!({
                "name": skill.name,
                "description": description,
                "_meta": {"saya": {"kind": "skill"}},
            }));
        }
    }
    serde_json::json!({ "sessionUpdate": "available_commands_update", "availableCommands": list })
}
