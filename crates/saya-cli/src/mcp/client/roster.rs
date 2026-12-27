//! The servers of one lane, from their start on.
//!
//! Each server starts on a thread of its own, so a slow one holds up neither
//! the others nor the run: the run's first message waits a bounded time
//! ([`Roster::wait_first`]), and a server that is ready later is given to the
//! run at its next turn ([`Roster::join`]). When the lane ends, a server that is
//! still starting is stopped with everything it started.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use saya_agent::CancellationToken;
use saya_config::{ResolvedMcpServer, ResolvedMcpServers, SecretResolver};

use super::server::{McpServer, McpTool, Refused};
use super::stop::Stop;
use crate::mcp::oauth::SignInFlag;

/// How often the wait looks whether the run was cancelled.
const LOOK: Duration = Duration::from_millis(100);
/// How long a server that ran out of time may take to be stopped and read.
const SETTLES: Duration = Duration::from_secs(1);

#[derive(Clone)]
pub(super) enum State {
    Starting,
    Ready(Arc<McpServer>),
    Failed(Refused),
}

/// How long the first message waits for `server`. One waited for until its own
/// time runs out is waited for a moment longer, so that its end is known.
fn patience(servers: &ResolvedMcpServers, server: &ResolvedMcpServer) -> Duration {
    let wait = servers.first_wait_for(server);
    if wait >= server.startup_timeout() {
        wait + SETTLES
    } else {
        wait
    }
}

/// What the person has been told about a server.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    Nothing,
    Starting,
    Ended,
}

struct Slot {
    name: String,
    sign_in: SignInFlag,
    stop: Arc<Stop>,
    /// Until when the first message waits for it.
    wait_until: Instant,
    state: State,
    /// Its turn in the run's tool list, once its tools are in it.
    joined: Option<usize>,
    told: Told,
}

/// One server's name, how it stands now, and whether it waits for a sign-in.
pub(super) struct Row {
    pub(super) name: String,
    pub(super) state: State,
    pub(super) needs_sign_in: bool,
}

/// Something the person has not been told yet.
pub(super) struct News {
    pub(super) row: Row,
    /// It was said to be starting before.
    pub(super) was_starting: bool,
}

impl Slot {
    fn row(&self) -> Row {
        Row {
            name: self.name.clone(),
            state: self.state.clone(),
            needs_sign_in: self.sign_in.needed(),
        }
    }

    fn starting(&self) -> bool {
        matches!(self.state, State::Starting)
    }
}

pub(super) struct Roster {
    slots: Mutex<Vec<Slot>>,
    changed: Condvar,
}

impl Roster {
    /// Starts every server, each on its own thread, and waits for none.
    pub(super) fn start(
        servers: &ResolvedMcpServers,
        resolver: &Arc<dyn SecretResolver>,
    ) -> Arc<Self> {
        let begun = Instant::now();
        let slots = servers
            .servers
            .iter()
            .map(|server| Slot {
                name: server.name().to_owned(),
                sign_in: SignInFlag::default(),
                stop: Arc::new(Stop::for_session()),
                wait_until: begun + patience(servers, server),
                state: State::Starting,
                joined: None,
                told: Told::Nothing,
            })
            .collect();
        let roster = Arc::new(Self {
            slots: Mutex::new(slots),
            changed: Condvar::new(),
        });
        for (place, server) in servers.servers.iter().enumerate() {
            roster.start_one(place, server.clone(), Arc::clone(resolver));
        }
        roster
    }

    fn start_one(
        self: &Arc<Self>,
        place: usize,
        server: ResolvedMcpServer,
        resolver: Arc<dyn SecretResolver>,
    ) {
        let (stop, sign_in) = {
            let slots = self.lock();
            let slot = &slots[place];
            (Arc::clone(&slot.stop), slot.sign_in.clone())
        };
        let roster = Arc::clone(self);
        let started = std::thread::Builder::new()
            .name(format!("saya-mcp-start-{}", server.name()))
            .spawn(move || {
                let ended = super::launch::connect_watched(&server, &*resolver, &stop, &sign_in);
                roster.settle(place, ended);
            });
        if started.is_err() {
            let why = "it could not be started: no thread for it".to_owned();
            self.settle(place, Err(Refused::because(why)));
        }
    }

    /// How a start ended. One the lane gave up on is dropped, which stops it.
    fn settle(&self, place: usize, ended: Result<McpServer, Refused>) {
        let mut slots = self.lock();
        if !slots[place].starting() {
            drop(slots);
            drop(ended);
            return;
        }
        slots[place].state = match ended {
            Ok(server) => State::Ready(Arc::new(server)),
            Err(why) => State::Failed(why),
        };
        drop(slots);
        self.changed.notify_all();
    }

    /// Waits until each server has started, failed or had the time the first
    /// message gives it.
    pub(super) fn wait_first(&self, cancellation: &CancellationToken) {
        let mut slots = self.lock();
        while !cancellation.is_cancelled() {
            let now = Instant::now();
            let until = (slots.iter())
                .filter(|slot| slot.starting())
                .map(|slot| slot.wait_until)
                .max();
            let Some(left) = until.map(|until| until.saturating_duration_since(now)) else {
                return;
            };
            if left.is_zero() {
                return;
            }
            slots = self
                .changed
                .wait_timeout(slots, left.min(LOOK))
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    /// Gives the run the tools of the servers that became ready since the last
    /// time, in configuration order, behind every tool given before.
    pub(super) fn join(&self) -> Vec<McpTool> {
        let mut slots = self.lock();
        let mut next = slots.iter().filter_map(|slot| slot.joined).max();
        let mut tools = Vec::new();
        for slot in slots.iter_mut().filter(|slot| slot.joined.is_none()) {
            if let State::Ready(server) = &slot.state {
                tools.extend_from_slice(server.tools());
                next = Some(next.map_or(0, |last| last + 1));
                slot.joined = next;
            }
        }
        tools
    }

    /// The servers whose tools the run has, in the order it was given them.
    pub(super) fn joined(&self) -> Vec<Arc<McpServer>> {
        let slots = self.lock();
        let mut joined: Vec<_> = slots
            .iter()
            .filter_map(|slot| match (&slot.state, slot.joined) {
                (State::Ready(server), Some(turn)) => Some((turn, Arc::clone(server))),
                _ => None,
            })
            .collect();
        joined.sort_by_key(|(turn, _)| *turn);
        joined.into_iter().map(|(_, server)| server).collect()
    }

    /// Every server, in configuration order.
    pub(super) fn rows(&self) -> Vec<Row> {
        self.lock().iter().map(Slot::row).collect()
    }

    pub(super) fn knows(&self, name: &str) -> bool {
        self.lock().iter().any(|slot| slot.name == name)
    }

    /// What changed since the last call; the caller says it.
    pub(super) fn news(&self) -> Vec<News> {
        let mut news = Vec::new();
        for slot in self.lock().iter_mut() {
            let now = match slot.state {
                State::Starting => Told::Starting,
                _ => Told::Ended,
            };
            if slot.told != now {
                news.push(News {
                    row: slot.row(),
                    was_starting: slot.told == Told::Starting,
                });
                slot.told = now;
            }
        }
        news
    }

    /// Stops the servers that are still starting: nobody will use them.
    pub(super) fn give_up_starting(&self) {
        self.end(Slot::starting);
    }

    /// Stops every server.
    pub(super) fn close(&self) {
        self.end(|_| true);
    }

    fn end(&self, which: impl Fn(&Slot) -> bool) {
        let mut ended = Vec::new();
        for slot in self.lock().iter_mut().filter(|slot| which(slot)) {
            if slot.starting() {
                slot.stop.fire();
            }
            let why = "it was still starting and was not waited for any longer".to_owned();
            ended.push(std::mem::replace(
                &mut slot.state,
                State::Failed(Refused::because(why)),
            ));
        }
        // Outside the lock: a server takes a moment to end.
        drop(ended);
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Slot>> {
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
