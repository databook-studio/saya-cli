//! The helper id reservation: one locked step takes an id (and, for a
//! background helper, a place under the cap), so no two helpers of a session
//! share an id whether they run in the foreground or the background.

use super::{BackgroundHelpers, IdClaim, Inner, Place};
use crate::commands::coding::CodingError;
use saya_types::AgentId;

impl BackgroundHelpers {
    /// Takes a place under the cap AND the helper id, in one locked step. An
    /// explicit id that is already a row or claimed is refused; an assigned one
    /// (`auto`) moves on to the next free `helper-N`. Dropping the place frees
    /// both.
    pub(crate) fn reserve_id(
        &self,
        id: &AgentId,
        auto: bool,
    ) -> Result<(Place<'_>, AgentId), CodingError> {
        let mut inner = self.lock();
        if inner.live >= self.cap {
            return Err(CodingError::BackgroundCap {
                running: inner.live,
            });
        }
        let id = Self::pick_id(&mut inner, id, auto)?;
        inner.live += 1;
        Ok((
            Place {
                owner: self,
                committed: false,
                id: Some(id.clone()),
            },
            id,
        ))
    }

    /// The same id reservation for a helper that runs in the foreground: no
    /// place under the background cap, but the id is taken in the same locked
    /// step, so a foreground and a background helper (or two of either) never
    /// share one. Dropping the claim frees it.
    pub(crate) fn claim_id(
        &self,
        id: &AgentId,
        auto: bool,
    ) -> Result<(IdClaim<'_>, AgentId), CodingError> {
        let id = Self::pick_id(&mut self.lock(), id, auto)?;
        Ok((
            IdClaim {
                owner: self,
                id: id.clone(),
            },
            id,
        ))
    }

    /// Chooses a free id and claims it, under the caller's lock.
    fn pick_id(inner: &mut Inner, id: &AgentId, auto: bool) -> Result<AgentId, CodingError> {
        let taken = |inner: &Inner, id: &AgentId| {
            inner.rows.iter().any(|row| &row.id == id) || inner.claimed.contains(id)
        };
        let mut id = id.clone();
        if auto {
            let mut n = id
                .as_str()
                .strip_prefix("helper-")
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(1);
            while taken(inner, &id) {
                n += 1;
                id = AgentId::parse(&format!("helper-{n}")).map_err(CodingError::owner)?;
            }
        } else if taken(inner, &id) {
            return Err(CodingError::InvalidRequest);
        }
        inner.claimed.push(id.clone());
        Ok(id)
    }
}
