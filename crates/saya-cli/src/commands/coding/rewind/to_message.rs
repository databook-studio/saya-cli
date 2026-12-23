//! Putting a folder back to the end of a conversation message.
//!
//! One plan answers both a dry run and the real one, so they name the same
//! files: those whose content differs from what stood at the message. A run
//! holds that state as the newest checkpoint taken in the message or an earlier
//! one, or as its baseline when it had not edited by then. A message older than
//! the run is looked for in the run that answered before it (a session is
//! loaded, rewound or rolled over into a new run), and so on back.

use super::apply::{remove_current, write_back};
use super::{MAX_REWIND_FILE_BYTES, RewindStore, own_writes, store_root};
use crate::commands::coding::{CodingError, NativeCodingJob, known_commit};
use saya_harness::coding::integration::{AssignedPaths, DeltaKind};
use saya_harness::coding::local::before_image::{BeforeImageStore, BeforeState};
use saya_harness::workspace::Workspace;
use saya_types::{JobId, Sha256Digest, sha256_hex};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

/// The most earlier runs one rewind looks back through.
const MAX_RUNS_BACK: usize = 32;

/// What putting the files back to a message changes, or would change.
#[derive(Debug, Default)]
pub(crate) struct ToMessage {
    /// The files put back.
    pub(crate) files: Vec<String>,
    /// The files that should go back and are left as they stand.
    pub(crate) skipped: Vec<String>,
    /// A command ran after the message; what it changed is not undone.
    pub(crate) commands_ran: bool,
}

const UNSURE: &str = "the files cannot be restored surely: a checkpoint there does not say which \
                      message it belongs to (an earlier version or the terminal made it)";
const NOT_COVERED: &str = "that message came before what this session's checkpoints cover: \
                           its files cannot be restored";

const NOT_CAPTURED: &str = "the files cannot be restored: the state after that message could not \
                            be checkpointed";

/// What one path held at the message.
enum Held {
    File(Vec<u8>),
    Absent,
    /// The run kept no bytes for it.
    Unknown,
}

/// The state the runs looked at agree on, the older run's word standing.
#[derive(Default)]
struct Target {
    paths: BTreeMap<String, Held>,
    /// Every run looked at, newest first.
    runs: Vec<RewindStore>,
    records: Vec<PathBuf>,
    commands_ran: bool,
}

impl NativeCodingJob {
    /// States the conversation message the next turns answer, counting from
    /// one, and the job that answered the earlier ones.
    pub(crate) fn note_conversation_turn(&self, turn: u32, previous: Option<&str>) {
        self.root_run.set_conversation_turn(turn);
        let untouched = BeforeImageStore::open(&self.records)
            .and_then(|store| store.entries())
            .is_ok_and(|entries| entries.is_empty());
        let previous = previous.filter(|job| *job != self.job_id().as_str());
        // A note that cannot be written only makes a later rewind refuse.
        let _ =
            self.rewind_store()
                .begin_conversation(turn, previous.map(str::to_owned), untouched);
    }

    /// Records that the running message ran a command.
    pub(super) fn note_command_ran(&self) {
        if let Some(turn) = self.root_run.conversation_turn() {
            let _ = self.rewind_store().note_command(turn);
        }
    }

    /// Puts the files back to the end of message `upto` (zero is before the
    /// first), or states what that would do. `previous` is the job the
    /// session's record names, for a run that has answered nothing yet.
    pub(crate) async fn rewind_to_message(
        &self,
        upto: u32,
        previous: Option<&str>,
        dry: bool,
    ) -> Result<ToMessage, String> {
        let words = |error: CodingError| error.to_string();
        let target = self.state_at(upto, previous).map_err(words)??;
        self.put_back(target, dry).await
    }

    /// Puts the files back to what this run started on, before its first edit.
    pub(crate) async fn restore_to_start(&self) -> Result<ToMessage, String> {
        let words = |error: CodingError| error.to_string();
        let mut target = Target::default();
        let store = self.rewind_store();
        state_of(&self.records, &store, None, &mut target.paths).map_err(words)?;
        target.runs.push(store);
        target.records.push(self.records.clone());
        self.put_back(target, false).await
    }

    /// Writes `target` over the folder, or states what that would change.
    async fn put_back(&self, target: Target, dry: bool) -> Result<ToMessage, String> {
        let words = |error: CodingError| error.to_string();
        let mut done = ToMessage {
            commands_ran: target.commands_ran,
            ..ToMessage::default()
        };
        if target.paths.is_empty() {
            return Ok(done);
        }
        let Some(verified) = self.verified_root_checkout().await.map_err(words)? else {
            return Err(words(CodingError::RewindNoCheckout));
        };
        let scope = AssignedPaths::parse(self.request.write_paths.clone())
            .map_err(CodingError::write_paths)
            .map_err(words)?;
        let workspace = Workspace::open(std::path::Path::new(verified.path().as_str()))
            .map_err(CodingError::owner)
            .map_err(words)?;
        // What this session last left at each path, the newer run's word
        // standing: anything else there is somebody else's change.
        let mut last = BTreeMap::new();
        let mut restored = BTreeMap::new();
        let mut committed = HashMap::new();
        for (store, records) in target.runs.iter().zip(&target.records).rev() {
            last.extend(own_writes::last_written(store).map_err(words)?);
            restored.extend(store.own_writes());
            known_commit::read_all(records, &mut committed).map_err(words)?;
        }
        let mut writes = Vec::new();
        for (path, held) in &target.paths {
            let now = match workspace.read(path, MAX_REWIND_FILE_BYTES) {
                Ok(file) => Some(sha256_hex(&file.bytes)),
                Err(saya_harness::HarnessError::NotFound { .. }) => None,
                // Too large to have been this session's write, or to replace.
                Err(saya_harness::HarnessError::BoundsExceeded { .. }) => {
                    done.skipped.push(path.clone());
                    continue;
                }
                Err(error) => return Err(words(CodingError::owner(error))),
            };
            let wanted = match held {
                Held::File(bytes) => Some(sha256_hex(bytes)),
                Held::Absent | Held::Unknown => None,
            };
            if !matches!(held, Held::Unknown) && wanted == now {
                continue;
            }
            // A change made while a turn ran is in its checkpoint but not in
            // the journal of what the job committed.
            let uncommitted = committed.contains_key(path)
                && restored.get(path) != Some(&now)
                && known_commit::is_foreign(
                    Some(&committed),
                    path,
                    now.as_ref()
                        .map_or(DeltaKind::Deleted, |_| DeltaKind::Modified),
                    now.as_ref()
                        .and_then(|sha| Sha256Digest::parse(sha).ok())
                        .as_ref(),
                );
            let left = matches!(held, Held::Unknown)
                || !scope.contains(path)
                || uncommitted
                || own_writes::changed_since(&workspace, path, &last).map_err(words)?;
            if left {
                done.skipped.push(path.clone());
                continue;
            }
            done.files.push(path.clone());
            writes.push((path, held, wanted));
        }
        if dry || writes.is_empty() {
            return Ok(done);
        }
        let mut written = Vec::with_capacity(writes.len());
        for (path, held, digest) in writes {
            match held {
                Held::File(bytes) => write_back(&workspace, path, bytes).map_err(words)?,
                _ => remove_current(&workspace, path).map_err(words)?,
            }
            written.push((path.clone(), digest));
        }
        for store in &target.runs {
            store.record_own_writes(&written).map_err(words)?;
        }
        self.background.note_rewind();
        Ok(done)
    }

    /// The folder's state at the end of message `upto`, over the paths the
    /// runs since then edited. The inner error is why it cannot be told.
    fn state_at(
        &self,
        upto: u32,
        previous: Option<&str>,
    ) -> Result<Result<Target, String>, CodingError> {
        let mut target = Target::default();
        let mut records = self.records.clone();
        let mut fallback = previous.filter(|job| *job != self.job_id().as_str());
        let mut edited = false;
        for _ in 0..MAX_RUNS_BACK {
            let store = RewindStore::open(&store_root(&records));
            let note = store.conversation();
            let all = store.list()?;
            target.commands_ran |= note.commands.iter().any(|turn| *turn > upto);
            if note.is_unknown_at(upto) {
                return Ok(Err(NOT_CAPTURED.to_owned()));
            }
            let found = all
                .iter()
                .rev()
                .find(|c| c.after_turn.is_some_and(|after| after <= upto))
                .map(|c| c.turn);
            let next = all
                .iter()
                .find(|c| c.after_turn.is_some_and(|after| after > upto))
                .map_or(u32::MAX, |c| c.turn);
            if all
                .iter()
                .any(|c| c.after_turn.is_none() && c.turn > found.unwrap_or(0) && c.turn < next)
            {
                return Ok(Err(UNSURE.to_owned()));
            }
            // With the oldest checkpoints dropped, having none before the
            // message is no proof that nothing was edited by then.
            if found.is_none() && all.first().is_some_and(|c| c.turn != 1) {
                return Ok(Err(NOT_COVERED.to_owned()));
            }
            edited |= !all.is_empty();
            state_of(&records, &store, found, &mut target.paths)?;
            target.runs.push(store);
            target.records.push(records.clone());
            let earlier = note.previous.or_else(|| fallback.take().map(str::to_owned));
            // This run can speak for the message when it had joined by then,
            // or when nothing came before it at all.
            let speaks = found.is_some()
                || note.since.is_some_and(|since| {
                    since <= upto || (earlier.is_none() && since == upto.saturating_add(1))
                });
            if speaks {
                return Ok(Ok(target));
            }
            let Some(earlier) = earlier.and_then(|job| JobId::parse(&job).ok()) else {
                break;
            };
            records = self.application.state_root.join(earlier.as_str());
        }
        Ok(if edited {
            Err(NOT_COVERED.to_owned())
        } else {
            Ok(Target::default())
        })
    }
}

/// Lays one run's state at checkpoint `turn` (or its baseline) over `paths`.
fn state_of(
    records: &std::path::Path,
    store: &RewindStore,
    turn: Option<u32>,
    paths: &mut BTreeMap<String, Held>,
) -> Result<(), CodingError> {
    let images = BeforeImageStore::open(records).map_err(CodingError::owner)?;
    for entry in images.entries().map_err(CodingError::owner)? {
        let held = match &entry.state {
            BeforeState::Absent => Held::Absent,
            BeforeState::File { .. } => images
                .read_image(&entry)
                .map_err(CodingError::owner)?
                .map_or(Held::Unknown, Held::File),
            BeforeState::Unrecorded(_) => Held::Unknown,
        };
        paths.insert(entry.path, held);
    }
    if let Some(turn) = turn {
        for captured in store.images(turn)? {
            let held = captured.bytes.map_or(Held::Absent, Held::File);
            paths.insert(captured.path, held);
        }
    }
    Ok(())
}
