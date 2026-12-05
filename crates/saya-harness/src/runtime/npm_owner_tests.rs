use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use async_trait::async_trait;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest as _, Sha512};

use crate::fetch::{FetchBody, FetchRequest, FetchTransport, FetchTransportError, WireResponse};

use super::{integrity, package_lock, package_manifest, private_root, write_project};

fn project_for_tarball(
    tarball: &[u8],
    sri_fill: Option<u8>,
) -> (std::path::PathBuf, crate::workspace::Workspace) {
    let root = private_root("npm-effect-project");
    let integrity = match sri_fill {
        Some(fill) => integrity(fill),
        None => format!("sha512-{}", STANDARD.encode(Sha512::digest(tarball))),
    };
    write_project(
        &root,
        package_manifest("react-dashboard", "1.0.0"),
        package_lock(
            "react-dashboard",
            "1.0.0",
            3,
            "https://registry.npmjs.org/saya-offline-probe/-/saya-offline-probe-1.0.0.tgz",
            &integrity,
        ),
    );
    let project = crate::workspace::Workspace::open(&root).expect("test project opens");
    (root, project)
}

#[derive(Clone, Default)]
struct CountingTransport {
    calls: Arc<AtomicUsize>,
    resolves: Arc<AtomicUsize>,
    gets: Arc<AtomicUsize>,
    body: Arc<Vec<u8>>,
}

impl CountingTransport {
    fn with_body(body: &[u8]) -> Self {
        Self {
            calls: Arc::new(AtomicUsize::new(0)),
            resolves: Arc::new(AtomicUsize::new(0)),
            gets: Arc::new(AtomicUsize::new(0)),
            body: Arc::new(body.to_vec()),
        }
    }

    #[cfg(all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))]
    fn calls(&self) -> usize {
        self.calls.load(Ordering::Relaxed)
    }

    fn resolutions(&self) -> usize {
        self.resolves.load(Ordering::Relaxed)
    }

    fn gets(&self) -> usize {
        self.gets.load(Ordering::Relaxed)
    }
}

struct StaticBody(Option<Vec<u8>>);

#[async_trait]
impl FetchBody for StaticBody {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, FetchTransportError> {
        Ok(self.0.take())
    }
}

#[async_trait]
impl FetchTransport for CountingTransport {
    async fn resolve(&self, _host: &str) -> Result<Vec<std::net::IpAddr>, FetchTransportError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.resolves.fetch_add(1, Ordering::Relaxed);
        Ok(vec![std::net::IpAddr::V4(std::net::Ipv4Addr::new(
            93, 184, 216, 34,
        ))])
    }

    async fn get(&self, _request: FetchRequest) -> Result<WireResponse, FetchTransportError> {
        self.calls.fetch_add(1, Ordering::Relaxed);
        self.gets.fetch_add(1, Ordering::Relaxed);
        Ok(WireResponse {
            status: 200,
            location: None,
            content_range: None,
            content_type: None,
            body: Box::new(StaticBody(Some(self.body.as_ref().clone()))),
        })
    }
}

#[path = "npm_effect_tests.rs"]
mod effects;

#[cfg(all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))]
#[path = "npm_missing_runtime_tests.rs"]
mod missing_runtime;
#[path = "npm_process_tests.rs"]
mod process;
#[cfg(all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))]
#[path = "npm_state_tests.rs"]
mod state;
