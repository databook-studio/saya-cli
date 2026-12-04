//! The session's folder as the listing and the picker say it: one formatter
//! shared by `saya sessions list`, `/sessions list` and the TUI picker, so
//! the three cannot word a folder differently.

use std::path::Path;

/// The widest folder either surface shows, in characters.
pub(crate) const FOLDER_MAX: usize = 28;

/// What a listing says for a session that recorded no folder.
pub(crate) const NO_FOLDER: &str = "-";

/// The current user's home directory, when the environment names one.
pub(crate) fn home_dir() -> Option<String> {
    ["HOME", "USERPROFILE"]
        .into_iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()))
}

/// `root` as one short label: the home directory shortened to `~`, then
/// cut in the middle with `ellipsis` when it is longer than `max` characters.
/// The head and the tail survive, because the tail is the folder's own name.
pub(crate) fn folder_label(root: &str, home: Option<&str>, max: usize, ellipsis: &str) -> String {
    let shown = tilde(root, home);
    let length = shown.chars().count();
    let mark = ellipsis.chars().count();
    if length <= max {
        return shown;
    }
    if max <= mark {
        return shown.chars().take(max).collect();
    }
    let keep = max - mark;
    let tail = keep - keep / 2;
    let head = keep / 2;
    let start: String = shown.chars().take(head).collect();
    let end: String = shown.chars().skip(length - tail).collect();
    format!("{start}{ellipsis}{end}")
}

/// `root` with a leading home directory replaced by `~`.
fn tilde(root: &str, home: Option<&str>) -> String {
    let Some(home) = home else {
        return root.to_owned();
    };
    match Path::new(root).strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.to_string_lossy().replace('\\', "/")),
        Err(_) => root.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_is_shortened_to_a_tilde() {
        assert_eq!(
            folder_label("/home/ana/proj", Some("/home/ana"), 40, "…"),
            "~/proj"
        );
        assert_eq!(folder_label("/home/ana", Some("/home/ana"), 40, "…"), "~");
    }

    #[test]
    fn a_sibling_of_home_is_not_shortened() {
        assert_eq!(
            folder_label("/home/anabel/proj", Some("/home/ana"), 40, "…"),
            "/home/anabel/proj"
        );
        assert_eq!(folder_label("/srv/app", None, 40, "…"), "/srv/app");
    }

    #[test]
    fn a_long_folder_is_cut_in_the_middle_to_exactly_max() {
        let label = folder_label("/srv/data/warehouse/projects/pricing-model", None, 20, "…");
        assert_eq!(label, "/srv/data…cing-model");
        assert_eq!(label.chars().count(), 20);
        let ascii = folder_label(
            "/srv/data/warehouse/projects/pricing-model",
            None,
            20,
            "...",
        );
        assert_eq!(ascii.chars().count(), 20);
        assert_eq!(ascii, "/srv/dat...ing-model");
    }

    #[test]
    fn a_folder_at_the_limit_is_kept_whole() {
        assert_eq!(folder_label("/srv/app", None, 8, "…"), "/srv/app");
    }

    #[test]
    fn a_limit_no_wider_than_the_mark_still_answers_max_characters() {
        assert_eq!(folder_label("/srv/app", None, 1, "…").chars().count(), 1);
    }
}
