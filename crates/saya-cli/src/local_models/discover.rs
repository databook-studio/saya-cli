//! Running the probes: in parallel up to a fixed cap, each bounded in time.

use std::time::Duration;

use futures_util::{StreamExt as _, stream};

use super::identify::{Window, identify};
use super::{Found, Target, default_targets};

/// Time and concurrency bounds for one discovery.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// The longest a connect to a closed or silent port is waited for.
    pub(crate) connect: Duration,
    /// The longest one request takes, connect and body read included.
    pub(crate) total: Duration,
    /// Runtimes probed at once.
    pub(crate) parallel: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_millis(300),
            total: Duration::from_millis(1500),
            parallel: 4,
        }
    }
}

/// Probes every default loopback port with the default bounds.
pub(crate) async fn discover() -> Vec<Found> {
    discover_with(&default_targets(), Limits::default()).await
}

/// Probes `targets` in order of the runtimes' presentation; those that answer
/// as themselves are returned in the same order.
pub(crate) async fn discover_with(targets: &[Target], limits: Limits) -> Vec<Found> {
    let window = Window {
        connect: limits.connect,
        total: limits.total,
    };
    stream::iter(targets)
        .map(|target| identify(target, window))
        .buffered(limits.parallel.max(1))
        .filter_map(std::future::ready)
        .collect()
        .await
}

/// [`discover`] for a caller with no runtime of its own: a short-lived thread
/// owns one, so this is safe to call from inside or outside a runtime.
pub(crate) fn discover_blocking() -> Vec<Found> {
    std::thread::spawn(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| runtime.block_on(discover()))
            .unwrap_or_default()
    })
    .join()
    .unwrap_or_default()
}
