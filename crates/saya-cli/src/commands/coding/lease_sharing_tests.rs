//! Which runs of one process may share an in-place folder: chat sessions share
//! it, a job stays one to a folder, and the lock is handed to a session before
//! a job when its holder ends.

use std::{
    fs,
    path::PathBuf,
    process,
    time::{SystemTime, UNIX_EPOCH},
};

use saya_harness::coding::local::LocalRoot;

use super::CodingError;
use super::in_place_lease::{InPlaceLease, LeaseCell, leased};
use super::lease_registry::{Claim, LeaseKind, lease_owner};
use crate::chat::{WorkspaceShape, workspace_shape};

struct Folder {
    base: PathBuf,
    folder: PathBuf,
    state: PathBuf,
    root_id: String,
}

impl Folder {
    fn new(label: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base =
            std::env::temp_dir().join(format!("saya-shared-{label}-{}-{stamp}", process::id()));
        fs::create_dir_all(base.join("site")).unwrap();
        fs::create_dir_all(base.join("state")).unwrap();
        let base = base.canonicalize().unwrap();
        let (folder, state) = (base.join("site"), base.join("state"));
        let root = LocalRoot::open(&folder, &state).expect("the folder is an in-place root");
        let root_id = root.id().as_str().to_owned();
        Self {
            base,
            folder,
            state,
            root_id,
        }
    }

    /// The run of the chat session `name`.
    fn session(&self, name: &str) -> Result<LeaseCell, CodingError> {
        self.admit(name, LeaseKind::Session, name)
    }

    /// A job `job` that the session `parent` started.
    fn job(&self, parent: &str, job: &str) -> Result<LeaseCell, CodingError> {
        self.admit(parent, LeaseKind::Job, job)
    }

    fn admit(&self, parent: &str, kind: LeaseKind, job: &str) -> Result<LeaseCell, CodingError> {
        let claim = Claim {
            name: parent,
            parent: Some(parent),
            kind,
            job,
        };
        InPlaceLease::admit(&self.state, &self.root_id, &claim)
    }

    fn shape(&self, session: &str) -> WorkspaceShape {
        workspace_shape(&self.folder, &self.state, session)
    }

    fn held(&self) -> bool {
        leased(&self.state, &self.root_id).expect("the folder's lease is readable")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// Ends a run: its slot gives the lease up, as a run's end does.
fn end(cell: &LeaseCell) {
    let lease = cell.lock().unwrap().take();
    drop(lease);
}

#[test]
fn sessions_share_the_folder_and_the_last_one_releases_it() {
    let folder = Folder::new("sessions");
    let a = folder.session("a").unwrap();
    assert_eq!(folder.shape("b"), WorkspaceShape::Writable);
    let b = folder.session("b").unwrap();
    let c = folder.session("c").unwrap();
    end(&a);
    assert!(folder.held());
    assert_eq!(lease_owner(&folder.root_id).as_deref(), Some("b"));
    end(&c);
    assert!(folder.held());
    end(&b);
    assert!(!folder.held());
    assert_eq!(lease_owner(&folder.root_id), None);
}

#[test]
fn a_job_of_one_session_keeps_the_other_sessions_and_their_jobs_out() {
    let folder = Folder::new("foreign-job");
    let a = folder.session("a").unwrap();
    let job = folder.job("a", "a-job").unwrap();
    assert!(matches!(
        folder.session("b"),
        Err(CodingError::InPlaceRootBusy)
    ));
    assert!(matches!(
        folder.job("b", "b-job"),
        Err(CodingError::InPlaceRootBusy)
    ));
    assert!(matches!(
        folder.shape("b"),
        WorkspaceShape::ReadOnlyFiles { .. }
    ));
    end(&job);
    assert_eq!(folder.shape("b"), WorkspaceShape::Writable);
    end(&a);
}

#[test]
fn a_session_does_not_start_a_job_beside_another_sessions_lease() {
    let folder = Folder::new("job-beside");
    let a = folder.session("a").unwrap();
    let b = folder.session("b").unwrap();
    assert!(matches!(
        folder.job("b", "b-job"),
        Err(CodingError::InPlaceRootBusy)
    ));
    end(&a);
    // The folder is b's now, so b's job is one of the holder's own.
    let job = folder.job("b", "b-job").unwrap();
    end(&job);
    end(&b);
}

#[test]
fn a_session_inherits_before_a_job_and_the_job_stays_counted() {
    let folder = Folder::new("order");
    let a = folder.session("a").unwrap();
    let b = folder.session("b").unwrap();
    let job = folder.job("a", "a-job").unwrap();
    end(&a);
    assert_eq!(lease_owner(&folder.root_id).as_deref(), Some("b"));
    assert!(matches!(
        folder.session("c"),
        Err(CodingError::InPlaceRootBusy)
    ));
    assert!(matches!(
        folder.job("b", "b-job"),
        Err(CodingError::InPlaceRootBusy)
    ));
    end(&b);
    assert!(folder.held(), "the job inherits after the last session");
    assert_eq!(lease_owner(&folder.root_id).as_deref(), Some("a-job"));
    end(&job);
    assert!(!folder.held());
}
