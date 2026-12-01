//! One lane per surface for auth writes that can change the session cookie or its binding.
//!
//! UI lifetime and the request's ability to set a cookie are separate: invalidating the forms
//! (a new `epoch`) never releases the lane while its HTTP request may still take effect. Only
//! the completion of that request ends it. Business requests never take this lane.
//!
//! `O` is the consumer's own operation key; the lane keeps only the server's `Retry-After`
//! per operation. Flow-specific hints (a resend cooldown, copy) stay with the consumer.

use crate::AuthError;

/// Milliseconds since the epoch (browser clock; used only for waiting hints).
pub type Millis = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaneTicket<O> {
    serial: u64,
    epoch: u64,
    operation: O,
}

impl<O: Copy> LaneTicket<O> {
    pub fn operation(&self) -> O {
        self.operation
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

/// What finishing a ticket did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaneFinish {
    /// Not the active write (already finished, or a stale ticket): nothing changed.
    NotActive,
    /// The lane is free. `current`: the forms that started it still own the result.
    Ended { current: bool },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthLane<O> {
    epoch: u64,
    serial: u64,
    active: Option<LaneTicket<O>>,
    retry_until: Vec<(O, Millis)>,
    needs_check: bool,
}

impl<O> Default for AuthLane<O> {
    fn default() -> Self {
        Self {
            epoch: 0,
            serial: 0,
            active: None,
            retry_until: Vec::new(),
            needs_check: false,
        }
    }
}

impl<O: Copy + Eq> AuthLane<O> {
    /// Lifetime of the forms that may start writes. Changes on every auth change.
    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub fn active(&self) -> Option<O> {
        self.active.map(|ticket| ticket.operation)
    }

    /// No write may start until the session has been read again.
    pub fn needs_check(&self) -> bool {
        self.needs_check
    }

    /// Ends the forms' lifetime. An in-flight write keeps the lane until it completes.
    pub fn invalidate(&mut self, needs_check: bool) {
        self.epoch += 1;
        self.needs_check |= needs_check;
    }

    pub fn require_check(&mut self) {
        self.needs_check = true;
    }

    pub fn checked(&mut self) {
        self.needs_check = false;
    }

    /// Whole seconds until the server allows `operation` again (`Retry-After`), rounded up.
    pub fn wait(&self, operation: O, now: Millis) -> Option<u32> {
        self.wait_with(operation, now, 0)
    }

    /// Like [`Self::wait`], also honouring the consumer's own hint for this operation.
    pub fn wait_with(&self, operation: O, now: Millis, hint_until: Millis) -> Option<u32> {
        let until = self
            .retry_until
            .iter()
            .find(|(op, _)| *op == operation)
            .map_or(0, |(_, until)| *until)
            .max(hint_until);
        let remaining = until - now;
        (remaining > 0).then(|| u32::try_from((remaining + 999) / 1_000).unwrap_or(u32::MAX))
    }

    /// Starts a write if the forms are current, the session is known, no write is in flight
    /// and no cooldown applies.
    pub fn begin(
        &mut self,
        operation: O,
        epoch: u64,
        now: Millis,
        hint_until: Millis,
    ) -> Option<LaneTicket<O>> {
        if epoch != self.epoch
            || self.needs_check
            || self.active.is_some()
            || self.wait_with(operation, now, hint_until).is_some()
        {
            return None;
        }
        self.serial += 1;
        let ticket = LaneTicket {
            serial: self.serial,
            epoch,
            operation,
        };
        self.active = Some(ticket);
        Some(ticket)
    }

    /// Whether the forms that started `ticket` may still apply its result.
    pub fn owns(&self, ticket: LaneTicket<O>) -> bool {
        self.active == Some(ticket) && self.epoch == ticket.epoch
    }

    /// Ends the HTTP lane when the request has completed, whether or not the initiating form
    /// still owns the result. A `Retry-After` applies to the operation even across forms.
    pub fn finish(
        &mut self,
        ticket: LaneTicket<O>,
        error: Option<&AuthError>,
        now: Millis,
    ) -> LaneFinish {
        if self.active != Some(ticket) {
            return LaneFinish::NotActive;
        }
        if let Some(AuthError::RateLimited {
            retry_after_seconds: Some(seconds),
        }) = error
        {
            let until = now + Millis::from(*seconds) * 1_000;
            match self
                .retry_until
                .iter_mut()
                .find(|(op, _)| *op == ticket.operation)
            {
                Some((_, slot)) => *slot = until,
                None => self.retry_until.push((ticket.operation, until)),
            }
        }
        self.active = None;
        LaneFinish::Ended {
            current: self.epoch == ticket.epoch,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Op {
        Login,
        Code,
        SignOut,
    }

    #[test]
    fn invalidation_fences_the_form_but_keeps_the_http_lane() {
        let mut lane = AuthLane::default();
        let first = lane.begin(Op::Login, lane.epoch(), 0, 0).unwrap();
        assert!(
            lane.begin(Op::Code, lane.epoch(), 0, 0).is_none(),
            "one write at a time"
        );
        lane.invalidate(true);
        assert!(!lane.owns(first));
        assert!(
            lane.begin(Op::Code, lane.epoch(), 0, 0).is_none(),
            "still in flight"
        );
        assert_eq!(
            lane.finish(first, None, 0),
            LaneFinish::Ended { current: false }
        );
        assert!(
            lane.begin(Op::Code, lane.epoch(), 0, 0).is_none(),
            "await fresh standing"
        );
        lane.checked();
        assert!(
            lane.begin(Op::Code, 0, 0, 0).is_none(),
            "an old view cannot send"
        );
        let next = lane.begin(Op::Code, lane.epoch(), 0, 0).unwrap();
        assert_eq!(
            lane.finish(first, Some(&AuthError::Network), 0),
            LaneFinish::NotActive
        );
        assert!(lane.owns(next), "a late release never clears a newer write");
    }

    #[test]
    fn retry_after_applies_to_its_own_operation_across_forms() {
        let mut lane = AuthLane::default();
        let send = lane.begin(Op::Code, 0, 0, 0).unwrap();
        let limited = AuthError::RateLimited {
            retry_after_seconds: Some(61),
        };
        assert_eq!(
            lane.finish(send, Some(&limited), 0),
            LaneFinish::Ended { current: true }
        );
        lane.invalidate(false);
        assert_eq!(lane.wait(Op::Code, 60_001), Some(1));
        assert!(lane.begin(Op::Code, lane.epoch(), 60_001, 0).is_none());
        let exit = lane.begin(Op::SignOut, lane.epoch(), 60_001, 0).unwrap();
        lane.finish(exit, None, 60_001);
        assert!(lane.begin(Op::Code, lane.epoch(), 61_000, 0).is_some());
    }

    #[test]
    fn a_consumer_hint_delays_only_the_operation_it_is_given_for() {
        let mut lane = AuthLane::default();
        assert_eq!(lane.wait_with(Op::Code, 0, 1_500), Some(2));
        assert!(lane.begin(Op::Code, 0, 0, 1_500).is_none());
        assert!(lane.begin(Op::Login, 0, 0, 0).is_some());
    }
}
