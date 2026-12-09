//! What the model and the user read about the loaded skills: the one context
//! block a request carries, and the `/skills` listing.

use saya_agent::ContextBlock;

use super::{LISTED_DESCRIPTION_BYTES, MAX_LISTING_BYTES, Skill, Skills};

/// The label of the block a request carries.
pub(super) const BLOCK_LABEL: &str = "skills";

/// How much of a description `/skills` shows.
const SHOWN_DESCRIPTION_BYTES: usize = 100;

/// The footer's reserve inside the block's bound, so the note that skills were
/// left out is never itself what overflows it.
const FOOTER_RESERVE: usize = 128;

/// The one block a request carries: each skill's name and a short form of its
/// description, bounded by [`MAX_LISTING_BYTES`]. `None` when there are none —
/// the caller registers no plugin then, so this is only a guard.
pub(super) fn context_block(skills: &Skills) -> Option<ContextBlock> {
    if skills.is_empty() {
        return None;
    }
    let mut body = String::from(
        "Skills you can load. Call the `skill` tool with a name to read that skill's \
         instructions before you use it.",
    );
    let total = skills.iter().count();
    let mut listed = 0;
    for skill in skills.iter() {
        let line = format!(
            "\n- {}: {}",
            skill.name,
            shortened(&skill.description, LISTED_DESCRIPTION_BYTES)
        );
        if body.len() + line.len() > MAX_LISTING_BYTES - FOOTER_RESERVE {
            break;
        }
        body.push_str(&line);
        listed += 1;
    }
    if listed < total {
        body.push_str(&format!(
            "\n({} more not listed; the `skill` tool still loads them by name, \
             and the user can run /skills to see them)",
            total - listed
        ));
    }
    Some(ContextBlock {
        label: BLOCK_LABEL.to_owned(),
        body,
        truncated: false,
    })
}

/// The `/skills` listing: one row per skill, then whatever the loader skipped.
pub(crate) fn list_text(skills: &Skills) -> String {
    let mut out = if skills.is_empty() {
        String::from(
            "No skills found. A skill is a folder with a SKILL.md (a `name` and a \
             `description` in its front matter) in the `skills` folder of your config \
             home, or in .saya/skills/ in this workspace.",
        )
    } else {
        rows(skills)
    };
    let skipped: Vec<&String> = skills.notices().collect();
    if !skipped.is_empty() {
        out.push_str("\n\nSkipped:");
        for notice in skipped {
            out.push_str("\n  ");
            out.push_str(notice);
        }
    }
    out
}

fn rows(skills: &Skills) -> String {
    let width = skills
        .iter()
        .map(|skill| skill.name.len())
        .max()
        .unwrap_or(0);
    // Never narrower than `project `, so a listing with no package is unchanged.
    let label_width = skills
        .iter()
        .map(|skill| skill.label().len())
        .max()
        .unwrap_or(0)
        .max(7);
    let mut out = format!("Skills ({}):", skills.iter().count());
    for skill in skills.iter() {
        out.push_str(&format!(
            "\n  {:<width$}  {:<label_width$}  {}",
            skill.name,
            skill.label(),
            shortened(&skill.description, SHOWN_DESCRIPTION_BYTES)
        ));
    }
    if skills.iter().any(is_project) {
        out.push_str(
            "\n\nProject skills come from the repository: text for the model that \
             grants no permission.",
        );
    }
    if skills.iter().any(|skill| skill.package.is_some()) {
        out.push_str(
            "\n\nPackage skills were installed from a Git repository at the commit shown: \
             text for the model that grants no permission.",
        );
    }
    out
}

fn is_project(skill: &Skill) -> bool {
    skill.is_untrusted()
}

/// `text` cut to at most `max` bytes at a character boundary, with `…` when it
/// was cut.
fn shortened(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_owned();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}
