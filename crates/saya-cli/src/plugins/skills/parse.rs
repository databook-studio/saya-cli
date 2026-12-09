//! Reading one `SKILL.md`: the front matter's two keys, and the body.

use super::{MAX_DESCRIPTION_BYTES, MAX_NAME_CHARS};
use crate::slash::user_commands::split_front_matter;

/// What a skill file states.
pub(super) struct Parsed {
    pub(super) name: String,
    pub(super) description: String,
    /// The instructions: front matter removed, outer ends trimmed.
    pub(super) body: String,
}

/// A skill name: lowercase letters, digits and `-`, at most [`MAX_NAME_CHARS`]
/// of them, starting with a letter or digit.
pub(crate) fn is_safe_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_NAME_CHARS
        && name
            .chars()
            .next()
            .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// Reads the file's text; `Err` is the reason it is not a skill.
pub(super) fn parse(text: &str) -> Result<Parsed, String> {
    let (keys, body) = split_front_matter(text)?;
    let find = |wanted: &str| {
        keys.iter()
            .find(|(key, _)| key == wanted)
            .map(|(_, value)| value.as_str())
    };
    let name = find("name").ok_or("its front matter has no `name`")?;
    if !is_safe_name(name) {
        return Err(format!(
            "its name is not valid: a skill name uses lowercase letters, digits, and `-`, \
             at most {MAX_NAME_CHARS} characters"
        ));
    }
    let description = find("description")
        .filter(|value| !value.is_empty())
        .ok_or("its front matter has no `description`")?;
    if description.len() > MAX_DESCRIPTION_BYTES {
        return Err(format!(
            "its description is {} bytes, over the {MAX_DESCRIPTION_BYTES}-byte limit",
            description.len()
        ));
    }
    if description.chars().any(char::is_control) {
        return Err("its description contains control characters".into());
    }
    let body = body.trim();
    if body.is_empty() {
        return Err("it has no instructions after its front matter".into());
    }
    Ok(Parsed {
        name: name.to_owned(),
        description: description.to_owned(),
        body: body.to_owned(),
    })
}
