//! Two small owners of in-flight work for the Admin draft: [`InFlight`] allows one write at a
//! time (a second press while one is open creates no second request) and [`LastSeatFlow`] is
//! the multi-step revocation of the last Admin seat. Both hand out tickets; a reply that
//! carries a ticket that is no longer current changes nothing.

use super::backend::{Id, reason_error};

/// What one write is for. The subject keeps a reply from landing on another person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Appoint,
    Renew,
    RevokeModerator,
    AddSeat,
    RemoveSeat,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    seq: u64,
    pub subject: Id,
    pub action: Action,
}

#[derive(Debug, Default)]
pub struct InFlight {
    next: u64,
    open: Option<Ticket>,
}

impl InFlight {
    /// `None` while a write is open: the press does nothing.
    pub fn begin(&mut self, subject: &str, action: Action) -> Option<Ticket> {
        if self.open.is_some() {
            return None;
        }
        self.next += 1;
        let ticket = Ticket {
            seq: self.next,
            subject: subject.into(),
            action,
        };
        self.open = Some(ticket.clone());
        Some(ticket)
    }

    pub fn busy(&self) -> bool {
        self.open.is_some()
    }

    pub fn current(&self) -> Option<&Ticket> {
        self.open.as_ref()
    }

    /// `true` once for the reply of the open write; a repeated or older reply is refused.
    pub fn finish(&mut self, ticket: &Ticket) -> bool {
        if self.open.as_ref() == Some(ticket) {
            self.open = None;
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Consequences and reason.
    Consequence,
    Password,
    Code,
    Done,
}

impl Step {
    pub const fn number(self) -> usize {
        match self {
            Self::Consequence => 1,
            Self::Password => 2,
            Self::Code | Self::Done => 3,
        }
    }
}

/// A reply ticket for the current step of one flow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowTicket {
    flow: u64,
    step: Step,
}

/// What the person left behind by finishing: the truth read back after the DELETE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finished {
    pub seats_left: usize,
    pub viewer_lost: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastSeatFlow {
    id: u64,
    pub target: Id,
    /// The Staff session this flow belongs to; a new session ends the flow.
    pub session_epoch: u64,
    /// The seat holders when the flow began; a different set means the consequences changed.
    pub basis: Vec<Id>,
    pub step: Step,
    pub reason: String,
    pub understood: bool,
    pub challenge_expires_at: Option<i64>,
    busy: bool,
    pub finished: Option<Finished>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    Reason(&'static str),
    NotUnderstood,
}

impl LastSeatFlow {
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Step 1 → 2 needs a lawful reason and the person's acknowledgement of the consequences.
    pub fn proceed(&mut self) -> Result<(), Blocked> {
        if let Some(message) = reason_error(&self.reason) {
            return Err(Blocked::Reason(message));
        }
        if !self.understood {
            return Err(Blocked::NotUnderstood);
        }
        self.step = Step::Password;
        Ok(())
    }

    /// Open one request for the current step; none while another is open.
    pub fn begin(&mut self) -> Option<FlowTicket> {
        if self.busy || !matches!(self.step, Step::Password | Step::Code) {
            return None;
        }
        self.busy = true;
        Some(FlowTicket {
            flow: self.id,
            step: self.step,
        })
    }

    fn accepts(&self, ticket: FlowTicket) -> bool {
        self.busy && ticket.flow == self.id && ticket.step == self.step
    }

    /// The password step was answered with a challenge.
    pub fn challenge_sent(&mut self, ticket: FlowTicket, expires_at: i64) -> bool {
        if !self.accepts(ticket) || self.step != Step::Password {
            return false;
        }
        self.busy = false;
        self.challenge_expires_at = Some(expires_at);
        self.step = Step::Code;
        true
    }

    /// The DELETE succeeded.
    pub fn finish(&mut self, ticket: FlowTicket, finished: Finished) -> bool {
        if !self.accepts(ticket) || self.step != Step::Code {
            return false;
        }
        self.busy = false;
        self.finished = Some(finished);
        self.step = Step::Done;
        true
    }

    /// A refused request: the step stays and the person may try again.
    pub fn refused(&mut self, ticket: FlowTicket) -> bool {
        if !self.accepts(ticket) {
            return false;
        }
        self.busy = false;
        true
    }

    /// The challenge cannot be used any more (expired, replaced, new session): back to the
    /// password step, reason and acknowledgement kept.
    pub fn restart_challenge(&mut self, session_epoch: u64) {
        self.busy = false;
        self.challenge_expires_at = None;
        self.session_epoch = session_epoch;
        self.step = Step::Password;
    }

    /// Do the seat holders still match what the person confirmed?
    pub fn basis_holds(&self, seats: &[Id]) -> bool {
        let (mut a, mut b) = (self.basis.clone(), seats.to_vec());
        a.sort();
        b.sort();
        a == b
    }
}

/// Owns at most one flow. Leaving the page, cancelling, switching person or ending the session
/// closes it; a reply for a closed or replaced flow is refused.
#[derive(Clone, Debug, Default)]
pub struct FlowOwner {
    next: u64,
    flow: Option<LastSeatFlow>,
}

impl FlowOwner {
    pub fn open(&mut self, target: &str, session_epoch: u64, basis: Vec<Id>) -> &mut LastSeatFlow {
        self.next += 1;
        self.flow.insert(LastSeatFlow {
            id: self.next,
            target: target.into(),
            session_epoch,
            basis,
            step: Step::Consequence,
            reason: String::new(),
            understood: false,
            challenge_expires_at: None,
            busy: false,
            finished: None,
        })
    }

    pub fn close(&mut self) {
        self.flow = None;
    }

    pub fn get(&self) -> Option<&LastSeatFlow> {
        self.flow.as_ref()
    }

    #[cfg(test)]
    pub fn get_mut(&mut self) -> Option<&mut LastSeatFlow> {
        self.flow.as_mut()
    }

    /// The flow for `target`, if that is the one open.
    pub fn for_target(&mut self, target: &str) -> Option<&mut LastSeatFlow> {
        self.flow.as_mut().filter(|f| f.target == target)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_press_while_a_write_is_open_creates_no_request() {
        let mut gate = InFlight::default();
        let first = gate.begin("a", Action::AddSeat).expect("first press");
        assert!(gate.busy());
        assert_eq!(gate.begin("a", Action::AddSeat), None);
        assert_eq!(gate.begin("b", Action::Appoint), None);
        assert!(gate.finish(&first));
        assert!(!gate.finish(&first), "a reply is applied once");
        let next = gate.begin("a", Action::AddSeat).expect("free again");
        assert_ne!(next, first);
        assert!(
            !gate.finish(&first),
            "an older reply cannot close a newer write"
        );
    }

    fn flow(owner: &mut FlowOwner) -> &mut LastSeatFlow {
        owner.open("viewer", 1, vec!["viewer".into()])
    }

    fn ready(f: &mut LastSeatFlow) {
        f.reason = "Chuyển giao cho nhóm vận hành mới".into();
        f.understood = true;
        f.proceed().unwrap();
    }

    #[test]
    fn the_first_step_needs_a_reason_and_an_acknowledgement() {
        let mut owner = FlowOwner::default();
        let f = flow(&mut owner);
        assert!(matches!(f.proceed(), Err(Blocked::Reason(_))));
        f.reason = "Lý do".into();
        assert_eq!(f.proceed(), Err(Blocked::NotUnderstood));
        f.understood = true;
        assert_eq!(f.proceed(), Ok(()));
        assert_eq!(f.step, Step::Password);
    }

    #[test]
    fn steps_run_in_order_and_each_reply_belongs_to_its_step() {
        let mut owner = FlowOwner::default();
        let f = flow(&mut owner);
        assert_eq!(f.begin(), None, "no request before the password step");
        ready(f);
        let password = f.begin().expect("password request");
        assert_eq!(f.begin(), None, "one request at a time");
        assert!(f.challenge_sent(password, 500));
        assert!(!f.challenge_sent(password, 600), "the same reply twice");
        let code = f.begin().expect("code request");
        assert!(!f.finish(
            password,
            Finished {
                seats_left: 0,
                viewer_lost: true
            }
        ));
        assert!(f.finish(
            code,
            Finished {
                seats_left: 0,
                viewer_lost: true
            }
        ));
        assert_eq!(f.step, Step::Done);
    }

    #[test]
    fn a_refused_request_keeps_the_step_for_another_try() {
        let mut owner = FlowOwner::default();
        let f = flow(&mut owner);
        ready(f);
        let t = f.begin().unwrap();
        assert!(f.refused(t));
        assert_eq!(f.step, Step::Password);
        assert!(f.begin().is_some());
    }

    #[test]
    fn cancelling_or_switching_person_makes_the_old_challenge_unusable() {
        let mut owner = FlowOwner::default();
        let f = flow(&mut owner);
        ready(f);
        let stale = f.begin().unwrap();
        owner.close(); // Hủy, or leaving for another person's profile
        assert!(owner.get().is_none());
        // The reply for the closed flow has nowhere to land.
        assert!(owner.get_mut().is_none_or(|f| !f.challenge_sent(stale, 1)));
        // A new flow gets a new identity: a ticket of the old one is refused.
        let f = flow(&mut owner);
        ready(f);
        let fresh = f.begin().unwrap();
        assert_ne!(stale, fresh);
        assert!(!f.challenge_sent(stale, 1));
        assert!(f.challenge_sent(fresh, 1));
    }

    #[test]
    fn a_flow_is_found_only_for_its_own_target() {
        let mut owner = FlowOwner::default();
        flow(&mut owner);
        assert!(owner.for_target("viewer").is_some());
        assert!(owner.for_target("someone-else").is_none());
    }

    #[test]
    fn a_new_session_returns_to_the_password_step_and_keeps_the_reason() {
        let mut owner = FlowOwner::default();
        let f = flow(&mut owner);
        ready(f);
        let t = f.begin().unwrap();
        f.challenge_sent(t, 500);
        f.restart_challenge(2);
        assert_eq!(
            (f.step, f.session_epoch, f.challenge_expires_at),
            (Step::Password, 2, None)
        );
        assert!(f.understood && !f.reason.is_empty());
    }

    #[test]
    fn changed_seat_holders_no_longer_match_what_was_confirmed() {
        let mut owner = FlowOwner::default();
        let f = flow(&mut owner);
        assert!(f.basis_holds(&["viewer".into()]));
        assert!(!f.basis_holds(&["viewer".into(), "other".into()]));
        assert!(!f.basis_holds(&[]));
    }
}
