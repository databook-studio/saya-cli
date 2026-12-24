//! The settings and variables known to run nothing. A name not listed here
//! keeps the question.

use std::ffi::OsString;
use std::path::Path;

/// Variables of `git`'s own that change no program and no place a read-only
/// command reads.
const VARIABLES: &[&str] = &[
    "GIT_ASKPASS",
    "GIT_AUTHOR_DATE",
    "GIT_AUTHOR_EMAIL",
    "GIT_AUTHOR_NAME",
    "GIT_COMMITTER_DATE",
    "GIT_COMMITTER_EMAIL",
    "GIT_COMMITTER_NAME",
    "GIT_CONFIG_NOSYSTEM",
    "GIT_EDITOR",
    "GIT_MERGE_AUTOEDIT",
    "GIT_OPTIONAL_LOCKS",
    "GIT_PAGER",
    "GIT_SEQUENCE_EDITOR",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_TERMINAL_PROMPT",
];

/// Whether no `GIT_*` variable outside [`VARIABLES`] is set.
pub(super) fn environment_is_plain(env: &[(OsString, OsString)]) -> bool {
    env.iter().all(|(name, _)| {
        let name = name.to_string_lossy().to_ascii_uppercase();
        !name.starts_with("GIT_") || VARIABLES.contains(&name.as_str())
    })
}

/// What a harmless listing says that the caller still has to check.
pub(super) struct Settings {
    /// The repository says where its working tree is, as a submodule does.
    pub(super) names_worktree: bool,
}

/// Reads `git config --list -z --show-scope --show-origin`: each setting is
/// its scope, its origin, then its key and value. `None` when any is not known
/// to be harmless.
pub(super) fn settings(listing: &[u8], root: &Path) -> Option<Settings> {
    let mut found = Settings {
        names_worktree: false,
    };
    let mut fields = listing.split(|byte| *byte == 0);
    while let Some(scope) = fields.next() {
        // The listing ends with a NUL, which leaves one empty field.
        if scope.is_empty() {
            return fields.next().is_none().then_some(found);
        }
        let (origin, setting) = (fields.next()?, fields.next()?);
        let setting = std::str::from_utf8(setting).ok()?;
        let (key, value) = setting.split_once('\n').unwrap_or((setting, "true"));
        let harmless = match scope {
            b"system" | b"global" => users_own(key, value),
            // Apple's `git` labels the file it ships `unknown`.
            b"unknown" => installed(origin, root) && users_own(key, value),
            b"local" if key == "core.worktree" => {
                found.names_worktree = true;
                true
            }
            b"local" | b"worktree" => repositorys(key, value),
            _ => false,
        };
        if !harmless {
            return None;
        }
    }
    Some(found)
}

/// Whether a setting's origin is a file outside the folder.
fn installed(origin: &[u8], root: &Path) -> bool {
    std::str::from_utf8(origin)
        .ok()
        .and_then(|origin| origin.strip_prefix("file:"))
        .map(Path::new)
        .is_some_and(|path| path.has_root() && !path.starts_with(root))
}

/// The user's own settings are trusted, except where they would have `git`
/// run something out of the folder.
fn users_own(key: &str, value: &str) -> bool {
    match key {
        // A relative path is found in the folder.
        "core.fsmonitor" => boolean(value) || Path::new(value).has_root(),
        // Runs `git` inside nested repositories, under their settings.
        "diff.submodule" => value != "diff",
        _ => true,
    }
}

fn boolean(value: &str) -> bool {
    ["true", "false", "yes", "no", "on", "off", "1", "0", ""]
        .contains(&value.to_ascii_lowercase().as_str())
}

/// Whether a setting the repository supplies is one that runs nothing and
/// reads nothing outside it.
fn repositorys(key: &str, value: &str) -> bool {
    let Some((section, rest)) = key.split_once('.') else {
        return false;
    };
    let (named, name) = match rest.rsplit_once('.') {
        Some((_, name)) => (true, name),
        None => (false, rest),
    };
    if section == "core" && name == "fsmonitor" {
        // `true` is git's own monitor; anything else is a program.
        return !named && boolean(value);
    }
    let names: &[&str] = match (section, named) {
        // `hookspath` is safe because the one hook a read runs is looked for.
        ("core", false) => &[
            "abbrev",
            "autocrlf",
            "bare",
            "bigfilethreshold",
            "checkstat",
            "commitgraph",
            "compression",
            "eol",
            "filemode",
            "fscache",
            "fsyncobjectfiles",
            "hidedotfiles",
            "hookspath",
            "ignorecase",
            "logallrefupdates",
            "longpaths",
            "loosecompression",
            "manyfiles",
            "multipackindex",
            "precomposeunicode",
            "preloadindex",
            "protecthfs",
            "protectntfs",
            "quotepath",
            "repositoryformatversion",
            "safecrlf",
            "sharedrepository",
            "sparsecheckout",
            "sparsecheckoutcone",
            "splitindex",
            "symlinks",
            "trustctime",
            "untrackedcache",
            "whitespace",
        ],
        ("user", false) => &["email", "name", "signingkey", "useconfigonly"],
        ("author" | "committer", false) => &["email", "name"],
        ("remote", true) => &[
            "fetch",
            "followremotehead",
            "gh-resolved",
            "glab-resolved",
            "mirror",
            "prune",
            "prunetags",
            "push",
            "pushurl",
            "skipdefaultupdate",
            "skipfetchall",
            "tagopt",
            "url",
        ],
        ("remote", false) => &["pushdefault"],
        ("branch", true) => &[
            "description",
            "gh-merge-base",
            "gk-associated-issues",
            "gk-disposition",
            "gk-last-accessed",
            "gk-last-modified",
            "gk-merge-base",
            "gk-merge-target",
            "github-pr-owner-number",
            "merge",
            "pushremote",
            "rebase",
            "remote",
            "vscode-merge-base",
        ],
        ("branch", false) => &["autosetupmerge", "autosetuprebase", "sort"],
        // Colors and hints only.
        ("color" | "advice", _) => return true,
        ("commit", false) => &["gpgsign", "verbose"],
        ("diff", false) => &[
            "algorithm",
            "colormoved",
            "context",
            "indentheuristic",
            "interhunkcontext",
            "mnemonicprefix",
            "noprefix",
            "renamelimit",
            "renames",
        ],
        ("extensions", false) => &[
            "objectformat",
            "preciousobjects",
            "refstorage",
            "relativeworktrees",
            "worktreeconfig",
        ],
        ("fetch", false) => &["parallel", "prune", "prunetags"],
        ("gc", false) => &["auto", "autodetach", "autopacklimit"],
        ("gui", false) => &["geometry", "wmstate"],
        ("log", false) => &["abbrevcommit", "date", "decorate"],
        ("gpg", false) => &["format"],
        ("init", false) => &["defaultbranch"],
        ("lfs", false) => &["repositoryformatversion"],
        // `lfs.<url>.access`, which `git lfs` writes on its own.
        ("lfs", true) => &["access"],
        ("maintenance", _) => &["auto", "strategy"],
        ("merge", false) => &[
            "autostash",
            "conflictstyle",
            "ff",
            "log",
            "renamelimit",
            "renames",
        ],
        ("pull", false) => &["ff", "rebase"],
        ("push", false) => &["autosetupremote", "default", "followtags"],
        ("rebase", false) => &["autosquash", "autostash", "updaterefs"],
        ("status", false) => &[
            "branch",
            "relativepaths",
            "short",
            "showstash",
            "showuntrackedfiles",
        ],
        ("submodule", false) => &["active"],
        ("submodule", true) => &[
            "active",
            "branch",
            "fetchrecursesubmodules",
            "ignore",
            "url",
        ],
        ("tag", false) => &["gpgsign", "sort"],
        _ => return false,
    };
    names.contains(&name)
}
