//! Fetching a package tree with the system `git`, without checking anything
//! out. A bare repository receives a depth-1 fetch of one ref; the files are
//! then read straight from Git's object store, so attributes, filters, smudge
//! and hooks never run, and Saya writes the files itself later.
//!
//! Bounds: the incoming pack is watched while it grows and the fetch is killed
//! past [`MAX_PACK_BYTES`](super::limits::MAX_PACK_BYTES) or
//! [`FETCH_TIMEOUT`](super::limits::FETCH_TIMEOUT). A pack that lands whole
//! inside one 20 ms poll is still measured when the process ends, so the cap is
//! enforced on the stored result and bounded on the wire by the clock. The
//! temporary folder is removed on every path.

mod git;
mod listing;
pub(crate) mod source;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::limits::{FETCH_TIMEOUT, MAX_PACK_BYTES, MAX_TOTAL_BYTES};
use super::refusal::Refusal;
use super::tree::{File, Meta, check_listing};
pub(crate) use git::unique;
use git::{Git, Run, io};
pub(crate) use listing::is_oid;
use listing::{MAX_LISTING_BYTES, parse_listing, read_blobs};
pub(crate) use source::Source;
use source::SourceError;

/// Why a fetch failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum FetchError {
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("git is not installed or not on PATH")]
    GitMissing,
    #[error("the fetch took too long and was stopped")]
    Timeout,
    #[error("the repository is larger than the package limit and the fetch was stopped")]
    PackTooLarge,
    #[error("git said: {0}")]
    Git(String),
    #[error("a file operation failed: {0}")]
    Io(String),
    #[error("the package is refused: {0}")]
    Tree(#[from] Refusal),
}

/// A fetched tree: the resolved commit and its files, not yet validated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fetched {
    /// The full commit id: the pin.
    pub(crate) commit: String,
    pub(crate) files: Vec<File>,
}

pub(crate) struct Fetcher {
    work: PathBuf,
    timeout: Duration,
    max_pack: u64,
    #[cfg(test)]
    pub(super) local: bool,
    #[cfg(test)]
    pub(super) extra_config: Vec<String>,
    /// Test-only: serve this public URL from that local one.
    #[cfg(test)]
    pub(super) redirect: Option<(String, String)>,
}

impl Fetcher {
    /// A fetcher whose scratch folders live under `work`.
    pub(crate) fn new(work: PathBuf) -> Self {
        Self {
            work,
            timeout: FETCH_TIMEOUT,
            max_pack: MAX_PACK_BYTES,
            #[cfg(test)]
            local: false,
            #[cfg(test)]
            extra_config: Vec::new(),
            #[cfg(test)]
            redirect: None,
        }
    }

    /// A fetcher that also accepts `file://` sources, for tests that drive a
    /// whole operation over a local repository.
    #[cfg(test)]
    pub(crate) fn local_for_tests(work: PathBuf) -> Self {
        let mut fetcher = Self::new(work);
        fetcher.local = true;
        fetcher
    }

    /// A local fetcher that answers `public` (a URL the lock accepts) with the
    /// repository at `local`.
    #[cfg(test)]
    pub(crate) fn serving_for_tests(work: PathBuf, public: &str, local: &str) -> Self {
        let mut fetcher = Self::local_for_tests(work);
        fetcher.redirect = Some((public.to_owned(), local.to_owned()));
        fetcher
    }

    #[cfg(test)]
    pub(super) fn with_limits(mut self, timeout: Duration, max_pack: u64) -> Self {
        self.timeout = timeout;
        self.max_pack = max_pack;
        self
    }

    fn local(&self) -> bool {
        #[cfg(test)]
        return self.local;
        #[cfg(not(test))]
        false
    }

    /// The source as fetched: itself, except where a test serves one URL from
    /// a local repository.
    fn served(&self, source: &Source) -> Source {
        #[cfg(test)]
        if let Some((public, local)) = &self.redirect
            && &source.url == public
        {
            return Source {
                url: local.clone(),
                reference: source.reference.clone(),
            };
        }
        source.clone()
    }

    fn extra(&self) -> Vec<String> {
        #[cfg(test)]
        return self.extra_config.clone();
        #[cfg(not(test))]
        Vec::new()
    }

    pub(crate) fn is_strict(&self) -> bool {
        !self.local()
    }

    /// Fetches `source` and returns its commit and files.
    pub(crate) fn fetch(&self, source: &Source) -> Result<Fetched, FetchError> {
        if !(self.local() && source.url.starts_with("file://")) {
            source::check_url(&source.url)?;
        }
        if let Some(reference) = &source.reference {
            source::check_ref(reference)?;
        }
        fs::create_dir_all(&self.work).map_err(io)?;
        let scratch = Scratch::create(&self.work)?;
        let git = Git {
            empty: scratch.path.join("empty"),
            scratch: scratch.path.clone(),
            timeout: self.timeout,
            max_pack: self.max_pack,
            local_transport: self.local(),
            extra_config: self.extra(),
        };
        fs::create_dir(&git.empty).map_err(io)?;
        let served = self.served(source);
        read_tree(&git, &served)
    }
}

/// A scratch folder removed when it goes out of scope, on every path.
struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn create(work: &Path) -> Result<Self, FetchError> {
        let path = work.join(format!(".fetch-{}", unique()));
        fs::create_dir(&path).map_err(io)?;
        Ok(Self { path })
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // A helper that was just killed may still be closing a file.
        for _ in 0..20 {
            if fs::remove_dir_all(&self.path).is_ok() || !self.path.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }
}

fn read_tree(git: &Git, source: &Source) -> Result<Fetched, FetchError> {
    let repo = git.scratch.join("repo");
    let (repo_arg, empty_arg) = (
        path_arg(&repo),
        format!("--template={}", path_arg(&git.empty)),
    );
    git.run(&Run {
        args: &["init", "--bare", "--quiet", &empty_arg, &repo_arg],
        stdin: None,
        stdout: None,
        watch: None,
        limit: None,
    })?;
    let objects = repo.join("objects");
    git.run(&Run {
        args: &[
            "-C",
            &repo_arg,
            "fetch",
            "--quiet",
            "--depth",
            "1",
            "--no-tags",
            "--no-recurse-submodules",
            "--",
            &source.url,
            source.fetch_ref(),
        ],
        stdin: None,
        stdout: None,
        watch: Some(&objects),
        limit: None,
    })?;
    let out = git.scratch.join("out");
    git.run(&Run {
        args: &[
            "-C",
            &repo_arg,
            "rev-parse",
            "--verify",
            "--quiet",
            "FETCH_HEAD^{commit}",
        ],
        stdin: None,
        stdout: Some(&out),
        watch: None,
        limit: None,
    })?;
    let commit = fs::read_to_string(&out).map_err(io)?.trim().to_owned();
    if !is_oid(&commit) {
        return Err(FetchError::Git(
            "the ref did not resolve to a commit".into(),
        ));
    }
    git.run(&Run {
        args: &[
            "-C",
            &repo_arg,
            "ls-tree",
            "-r",
            "-l",
            "-z",
            "--full-tree",
            &commit,
        ],
        stdin: None,
        stdout: Some(&out),
        watch: Some(&out),
        limit: Some(MAX_LISTING_BYTES),
    })?;
    if fs::metadata(&out).map_err(io)?.len() > MAX_LISTING_BYTES {
        return Err(Refusal::ListingTooLarge.into());
    }
    let rows = parse_listing(&fs::read(&out).map_err(io)?)?;
    // Counts, kinds, names and sizes are judged before a single blob is read.
    let metas: Vec<Meta> = rows.iter().map(|row| row.meta.clone()).collect();
    check_listing(&metas)?;
    let wanted = git.scratch.join("oids");
    let list: String = rows.iter().map(|row| format!("{}\n", row.oid)).collect();
    fs::write(&wanted, list).map_err(io)?;
    git.run(&Run {
        args: &["-C", &repo_arg, "cat-file", "--batch"],
        stdin: Some(&wanted),
        stdout: Some(&out),
        watch: Some(&out),
        // The listing already bounded the sizes; headers add a few bytes each.
        limit: Some(MAX_TOTAL_BYTES + 64 * 1024),
    })?;
    let files = read_blobs(&out, &rows)?;
    Ok(Fetched { commit, files })
}

fn path_arg(path: &Path) -> String {
    path.display().to_string()
}
