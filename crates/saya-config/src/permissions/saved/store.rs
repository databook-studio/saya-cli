//! The per-project store of saved "always allow" rules.
//!
//! The file lives in the user's state directory, keyed by the project root —
//! never inside the project. A repository's own files are untrusted input and
//! a model-writable folder must not be able to state the rules that pre-answer
//! a command, so the store sits where the workspace tools cannot reach. Each
//! rule carries when and in which session the user chose it.
//!
//! A file on disk is not trusted because it is there: it is size-bounded,
//! parsed strictly, must name the project it is loaded for, and every prefix is
//! re-vetted against the offer grammar on load. Anything that fails produces a
//! diagnostic and no rule — the closed direction.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::grammar::is_offerable_prefix;

/// At most this many saved rules per project.
pub const MAX_SAVED_RULES: usize = 64;

/// A store file larger than this is not read.
const MAX_FILE_BYTES: u64 = 64 * 1024;

/// One saved rule with its provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedRule {
    /// The exact command prefix the rule states.
    pub prefix: String,
    /// When the user chose it, RFC 3339.
    pub saved_at: String,
    /// The session whose prompt the user answered.
    pub session: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoreFile {
    project: String,
    #[serde(default)]
    allow: Vec<SavedRule>,
}

/// The store of one project.
#[derive(Debug, Clone)]
pub struct SavedRulesStore {
    path: PathBuf,
    project: String,
}

/// What a load found: the rules that passed, and why the rest did not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LoadedRules {
    pub rules: Vec<SavedRule>,
    pub diagnostics: Vec<String>,
}

/// Why a rule could not be saved or removed.
#[derive(Debug, PartialEq, Eq)]
pub enum SavedRulesError {
    /// The store holds [`MAX_SAVED_RULES`] already.
    Full,
    /// The prefix is not one the offer grammar would have produced.
    Refused,
    /// The file could not be read or written.
    Io(String),
}

impl std::fmt::Display for SavedRulesError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Full => write!(
                formatter,
                "the project already has {MAX_SAVED_RULES} saved rules"
            ),
            Self::Refused => write!(formatter, "that prefix is not one that can be saved"),
            Self::Io(error) => write!(formatter, "{error}"),
        }
    }
}

impl SavedRulesStore {
    /// The store for `project_root` under `state_dir`.
    pub fn for_project(state_dir: &Path, project_root: &Path) -> Self {
        let project = project_root.to_string_lossy().into_owned();
        let name = format!("{:016x}.toml", fnv1a(project.as_bytes()));
        Self {
            path: state_dir.join("saved-rules").join(name),
            project,
        }
    }

    /// Where the file is.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The vetted rules, and a diagnostic for everything refused.
    pub fn load(&self) -> LoadedRules {
        let mut loaded = LoadedRules::default();
        match self.read() {
            Ok(None) => {}
            Ok(Some(file)) => {
                for rule in file.allow {
                    if loaded.rules.len() >= MAX_SAVED_RULES {
                        loaded.diagnostics.push(format!(
                            "saved rules: more than {MAX_SAVED_RULES}; the rest are ignored"
                        ));
                        break;
                    }
                    if is_offerable_prefix(&rule.prefix) {
                        loaded.rules.push(rule);
                    } else {
                        loaded.diagnostics.push(format!(
                            "saved rules: `{}` is not a prefix that can be saved; ignored",
                            rule.prefix.escape_debug()
                        ));
                    }
                }
            }
            Err(error) => loaded
                .diagnostics
                .push(format!("saved rules: {error}; none are in force")),
        }
        loaded
    }

    /// Saves one rule. `Ok(false)` when the prefix was already saved.
    pub fn save(&self, rule: SavedRule) -> Result<bool, SavedRulesError> {
        if !is_offerable_prefix(&rule.prefix) {
            return Err(SavedRulesError::Refused);
        }
        let mut file = self.read_for_write()?;
        if file.allow.iter().any(|saved| saved.prefix == rule.prefix) {
            return Ok(false);
        }
        if file.allow.len() >= MAX_SAVED_RULES {
            return Err(SavedRulesError::Full);
        }
        file.allow.push(rule);
        self.write(&file)?;
        Ok(true)
    }

    /// Removes the rule stating exactly `prefix`. `Ok(false)` when none does.
    pub fn forget(&self, prefix: &str) -> Result<bool, SavedRulesError> {
        let mut file = self.read_for_write()?;
        let before = file.allow.len();
        file.allow.retain(|saved| saved.prefix != prefix);
        if file.allow.len() == before {
            return Ok(false);
        }
        self.write(&file)?;
        Ok(true)
    }

    fn read(&self) -> Result<Option<StoreFile>, String> {
        let meta = match std::fs::metadata(&self.path) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("could not read the store ({error})")),
        };
        if meta.len() > MAX_FILE_BYTES {
            return Err(format!("the store is over {MAX_FILE_BYTES} bytes"));
        }
        let text = std::fs::read_to_string(&self.path)
            .map_err(|error| format!("could not read the store ({error})"))?;
        let file: StoreFile =
            toml::from_str(&text).map_err(|_| "the store is not valid".to_owned())?;
        if file.project != self.project {
            return Err("the store names a different project".to_owned());
        }
        Ok(Some(file))
    }

    /// A write starts from what is there; a store that cannot be read is
    /// refused rather than overwritten.
    fn read_for_write(&self) -> Result<StoreFile, SavedRulesError> {
        match self.read() {
            Ok(Some(file)) => Ok(file),
            Ok(None) => Ok(StoreFile {
                project: self.project.clone(),
                allow: Vec::new(),
            }),
            Err(error) => Err(SavedRulesError::Io(error)),
        }
    }

    fn write(&self, file: &StoreFile) -> Result<(), SavedRulesError> {
        let io = |error: std::io::Error| SavedRulesError::Io(error.to_string());
        let text = toml::to_string(file).map_err(|error| SavedRulesError::Io(error.to_string()))?;
        let dir = self.path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir).map_err(io)?;
        let temp = self.path.with_extension("toml.tmp");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut handle = options.open(&temp).map_err(io)?;
        handle.write_all(text.as_bytes()).map_err(io)?;
        handle.sync_all().map_err(io)?;
        drop(handle);
        std::fs::rename(&temp, &self.path).map_err(io)
    }
}

/// A stable 64-bit name for a project path: the file name must not change
/// between releases, so the std hasher is not used.
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}
