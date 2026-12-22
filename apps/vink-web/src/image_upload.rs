//! From a prepared picture to the id the Markdown may name (WR-08, #1219). Pure: which command goes
//! next, what an answer changes, and which answers come too late. The Editor holds the place in the
//! text, [`crate::pages`] owns the requests, the App owns the image.
//!
//! One picture keeps one command key. A lost answer, a cancelled request or an undone paste may hide
//! an image the App already stored, and only the same `POST` finds it again instead of storing twice.

use std::collections::BTreeMap;

/// Uploads at a time. The App reads two bodies of one author and holds four places.
const LANES: usize = 2;
/// Attempts without progress before the author is asked.
const ATTEMPTS: u8 = 3;
/// A full App answers `503` with a short wait, so a burst gets a longer run than a broken network.
const BUSY_ATTEMPTS: u8 = 10;
const BUSY_SECONDS: u32 = 2;
const LONGEST_WAIT_SECONDS: u32 = 30;

/// Words of the Editor's picture card (`ImageState` in `editor/src/images.ts`).
pub mod card {
    pub const PREPARING: &str = "preparing";
    pub const UPLOADING: &str = "uploading";
    pub const NEEDS_TEXT: &str = "needs_text";
    pub const NEEDS_DRAFT: &str = "needs_draft";
    pub const NETWORK: &str = "network";
    pub const BUSY: &str = "busy";
    pub const QUOTA: &str = "quota";
    pub const SESSION: &str = "session";
    pub const REFUSED: &str = "refused";
    pub const UNSUPPORTED_TYPE: &str = "unsupported_type";
    pub const TOO_LARGE: &str = "output_too_large";
    pub const UNREADABLE: &str = "corrupt";
}

/// Whether pictures of this draft may leave the browser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Gate {
    /// Nothing readable to save yet: an image alone never creates a draft.
    NeedsText,
    /// Text exists, version 1 is not confirmed.
    NeedsDraft,
    NeedsSession,
    /// A confirmed draft, who is signed in, and the private scope of that session.
    Open {
        author: String,
        scope: String,
    },
}

/// The part of an App answer that decides the next step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Ready(String),
    Awaiting(String),
    Refused {
        status: u16,
        code: Option<String>,
        retry_after: Option<u32>,
    },
    /// No readable answer: the App may or may not have acted.
    Lost,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// `POST` the command. The same key returns the same image.
    Reserve(String),
    /// `PUT` the bytes of this image.
    Send(String),
    /// Wait this many milliseconds, then take [`Queue::resume`].
    Pause(u32),
    /// The image is stored. Its id may enter the text.
    Land(String),
    /// Nothing more happens by itself. The card shows this state.
    Stop(&'static str),
}

/// One run of one picture. A run that was cancelled, repeated or overtaken by another session is
/// recognised by its number, whatever arrives for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Ticket {
    pub id: u32,
    run: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Place,
    Bytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Phase {
    Preparing,
    Waiting,
    /// Under this private scope.
    Sending(String),
    /// Stored, given up or removed from the text.
    Settled,
}

#[derive(Debug)]
struct Item {
    run: u64,
    phase: Phase,
    key: Option<String>,
    asked: Asked,
    failures: u8,
    busy: u8,
    /// The scope the App refused as signed out. The same scope is not tried again by itself.
    denied: Option<String>,
    shown: &'static str,
}

/// The pictures of one open draft, uploaded in paste order.
#[derive(Debug, Default)]
pub struct Queue {
    items: BTreeMap<u32, Item>,
    runs: u64,
    /// Whose draft this is: the first author who could upload to it.
    author: Option<String>,
}

impl Queue {
    /// The picture entered the text, or the author asked again.
    pub fn start(&mut self, id: u32) -> Ticket {
        self.runs += 1;
        let run = self.runs;
        let item = self.items.entry(id).or_insert(Item {
            run,
            phase: Phase::Preparing,
            key: None,
            asked: Asked::Place,
            failures: 0,
            busy: 0,
            denied: None,
            shown: "",
        });
        *item = Item {
            run,
            phase: Phase::Preparing,
            key: item.key.take(),
            asked: Asked::Place,
            failures: 0,
            busy: 0,
            denied: None,
            shown: card::PREPARING,
        };
        Ticket { id, run }
    }

    /// The picture left the text. Its key stays: undo may bring the picture back.
    pub fn stop(&mut self, id: u32) {
        self.runs += 1;
        if let Some(item) = self.items.get_mut(&id) {
            item.run = self.runs;
            item.phase = Phase::Settled;
        }
    }

    pub fn is_current(&self, ticket: Ticket) -> bool {
        self.items
            .get(&ticket.id)
            .is_some_and(|item| item.run == ticket.run && item.phase != Phase::Settled)
    }

    fn item(&mut self, ticket: Ticket) -> Option<&mut Item> {
        let item = self.items.get_mut(&ticket.id)?;
        (item.run == ticket.run && item.phase != Phase::Settled).then_some(item)
    }

    /// The bytes are ready. `false` when this run is over.
    pub fn prepared(&mut self, ticket: Ticket) -> bool {
        self.item(ticket)
            .map(|item| item.phase = Phase::Waiting)
            .is_some()
    }

    /// This run ends without an image, for a reason the card already shows.
    pub fn give_up(&mut self, ticket: Ticket) {
        if let Some(item) = self.item(ticket) {
            item.phase = Phase::Settled;
        }
    }

    /// The session these pictures may use. Someone else in this tab, seen before the page replaces
    /// the editor, has none.
    fn scope<'a>(&mut self, gate: &'a Gate) -> Option<&'a String> {
        let Gate::Open { author, scope } = gate else {
            return None;
        };
        (self.author.get_or_insert_with(|| author.clone()) == author).then_some(scope)
    }

    /// Interrupts uploads of another session. Their late answers no longer count, and the same
    /// commands go again once the author is back. Returns the interrupted pictures.
    pub fn leave_scope(&mut self, gate: &Gate) -> Vec<u32> {
        if matches!(gate, Gate::NeedsText | Gate::NeedsDraft) {
            return Vec::new();
        }
        let now = self.scope(gate);
        let mut left = Vec::new();
        for (id, item) in &mut self.items {
            if matches!(&item.phase, Phase::Sending(scope) if Some(scope) != now) {
                self.runs += 1;
                item.run = self.runs;
                item.phase = Phase::Waiting;
                left.push(*id);
            }
        }
        left
    }

    /// Fills free lanes in paste order. Returns the runs to start and the cards whose words changed.
    pub fn pump(&mut self, gate: &Gate) -> (Vec<Ticket>, Vec<(u32, &'static str)>) {
        let scope = self.scope(gate);
        let mut free = LANES.saturating_sub(
            self.items
                .values()
                .filter(|item| matches!(item.phase, Phase::Sending(_)))
                .count(),
        );
        let (mut runs, mut cards) = (Vec::new(), Vec::new());
        for (id, item) in &mut self.items {
            if item.phase != Phase::Waiting {
                continue;
            }
            let words = match (gate, scope) {
                (Gate::NeedsText, _) => card::NEEDS_TEXT,
                (Gate::NeedsDraft, _) => card::NEEDS_DRAFT,
                (_, None) => card::SESSION,
                (_, denied) if item.denied.as_ref() == denied => card::SESSION,
                (_, Some(scope)) => {
                    if free > 0 {
                        free -= 1;
                        item.phase = Phase::Sending(scope.clone());
                        item.asked = Asked::Place;
                        runs.push(Ticket {
                            id: *id,
                            run: item.run,
                        });
                    }
                    card::UPLOADING
                }
            };
            if item.shown != words {
                item.shown = words;
                cards.push((*id, words));
            }
        }
        (runs, cards)
    }

    /// The command to send now, first time or after a pause. `None` when this run is over.
    /// `new_key` gives a fresh command key, or nothing when the browser has no randomness.
    pub fn resume(
        &mut self,
        ticket: Ticket,
        new_key: impl FnOnce() -> Option<String>,
    ) -> Option<Step> {
        let item = self.item(ticket)?;
        item.asked = Asked::Place;
        if item.key.is_none() {
            item.key = new_key();
        }
        let step = item
            .key
            .clone()
            .map_or(Step::Stop(card::NETWORK), Step::Reserve);
        Some(self.finish(ticket, step))
    }

    /// What to do after an answer. `None` when the answer belongs to a run that is over: it must
    /// not touch the text, the card or the lanes.
    pub fn answered(&mut self, ticket: Ticket, answer: Answer) -> Option<Step> {
        let item = self.item(ticket)?;
        let step = match answer {
            Answer::Ready(asset) => Step::Land(asset),
            Answer::Awaiting(asset) if item.asked == Asked::Place => {
                item.asked = Asked::Bytes;
                Step::Send(asset)
            }
            Answer::Awaiting(_) | Answer::Lost => item.again(),
            Answer::Refused {
                status,
                code,
                retry_after,
            } => item.refused(status, code.as_deref().unwrap_or(""), retry_after),
        };
        Some(self.finish(ticket, step))
    }

    fn finish(&mut self, ticket: Ticket, step: Step) -> Step {
        if let (Step::Land(_) | Step::Stop(_), Some(item)) = (&step, self.item(ticket)) {
            // A refused session may come back: the picture waits for the next scope.
            item.phase = match step {
                Step::Stop(card::SESSION) => Phase::Waiting,
                _ => Phase::Settled,
            };
            if let Step::Stop(words) = step {
                item.shown = words;
            }
        }
        step
    }
}

impl Item {
    /// Unknown outcome or a passing fault: the same command finds out.
    fn again(&mut self) -> Step {
        self.failures += 1;
        if self.failures >= ATTEMPTS {
            return Step::Stop(card::NETWORK);
        }
        Step::Pause(1000 << (self.failures - 1))
    }

    fn refused(&mut self, status: u16, code: &str, retry_after: Option<u32>) -> Step {
        match (code, status) {
            ("image_upload_busy", _) => {
                self.busy += 1;
                if self.busy >= BUSY_ATTEMPTS {
                    return Step::Stop(card::BUSY);
                }
                let seconds = retry_after.unwrap_or(BUSY_SECONDS);
                Step::Pause(seconds.clamp(1, LONGEST_WAIT_SECONDS) * 1000)
            }
            // The place ran out while the bytes travelled: the old command opens it again. Only a
            // command that is itself closed needs a new key.
            ("image_upload_closed", _) => {
                if self.asked == Asked::Place {
                    self.key = None;
                }
                self.again()
            }
            ("idempotency_key_reused", _) => {
                self.key = None;
                self.again()
            }
            ("image_quota_exceeded", _) => Step::Stop(card::QUOTA),
            ("image_type_unsupported", _) => Step::Stop(card::UNSUPPORTED_TYPE),
            ("image_too_large", _) | (_, 413) => Step::Stop(card::TOO_LARGE),
            ("image_unreadable", _) => Step::Stop(card::UNREADABLE),
            // The body arrived damaged or late. Nothing was stored.
            ("image_content_mismatch" | "image_upload_timeout", _) => self.again(),
            (_, 401) => {
                if let Phase::Sending(scope) = &self.phase {
                    self.denied = Some(scope.clone());
                }
                Step::Stop(card::SESSION)
            }
            (_, 408 | 429 | 500..) => self.again(),
            _ => Step::Stop(card::REFUSED),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Gate {
        session("a", 1)
    }

    fn session(author: &str, generation: u32) -> Gate {
        Gate::Open {
            author: author.into(),
            scope: format!("{author}/{generation}"),
        }
    }

    fn refused(status: u16, code: &str) -> Answer {
        Answer::Refused {
            status,
            code: Some(code.into()),
            retry_after: None,
        }
    }

    fn ready(queue: &mut Queue, id: u32) -> Ticket {
        let ticket = queue.start(id);
        assert!(queue.prepared(ticket));
        ticket
    }

    /// The one started run and its first command.
    fn sending(queue: &mut Queue, id: u32, key: &str) -> Ticket {
        ready(queue, id);
        let (runs, _) = queue.pump(&open());
        assert_eq!(runs.len(), 1);
        assert_eq!(reserve(queue, runs[0], key), Step::Reserve(key.into()));
        runs[0]
    }

    fn reserve(queue: &mut Queue, ticket: Ticket, key: &str) -> Step {
        queue.resume(ticket, || Some(key.into())).unwrap()
    }

    #[test]
    fn a_picture_waits_for_words_then_for_version_one_then_for_its_author() {
        let mut queue = Queue::default();
        ready(&mut queue, 1);
        for (gate, words) in [
            (Gate::NeedsText, card::NEEDS_TEXT),
            (Gate::NeedsDraft, card::NEEDS_DRAFT),
            (Gate::NeedsSession, card::SESSION),
        ] {
            let (runs, cards) = queue.pump(&gate);
            assert!(runs.is_empty(), "{gate:?} must not send anything");
            assert_eq!(cards, [(1, words)]);
            assert_eq!(queue.pump(&gate).1, [], "the same words are said once");
        }
        let (runs, cards) = queue.pump(&open());
        assert_eq!((runs.len(), cards), (1, vec![(1, card::UPLOADING)]));
    }

    #[test]
    fn three_pictures_share_two_lanes_in_paste_order() {
        let mut queue = Queue::default();
        let tickets: Vec<_> = [1, 2, 3].map(|id| queue.start(id)).into();
        // Preparation may finish in any order.
        for index in [2, 0, 1] {
            queue.prepared(tickets[index]);
        }
        let (runs, cards) = queue.pump(&open());
        assert_eq!(runs, tickets[..2]);
        assert_eq!(cards.len(), 3);
        assert!(queue.pump(&open()).0.is_empty());
        reserve(&mut queue, tickets[1], "b");
        assert_eq!(
            queue.answered(tickets[1], Answer::Ready("x".into())),
            Some(Step::Land("x".into()))
        );
        assert_eq!(queue.pump(&open()).0, tickets[2..]);
    }

    #[test]
    fn a_lost_answer_repeats_the_same_command_and_then_asks_the_author() {
        let mut queue = Queue::default();
        let ticket = sending(&mut queue, 1, "k1");
        assert_eq!(
            queue.answered(ticket, Answer::Awaiting("a".into())),
            Some(Step::Send("a".into()))
        );
        assert_eq!(
            queue.answered(ticket, Answer::Lost),
            Some(Step::Pause(1000))
        );
        assert_eq!(
            reserve(&mut queue, ticket, "k2"),
            Step::Reserve("k1".into())
        );
        assert_eq!(
            queue.answered(ticket, refused(500, "internal")),
            Some(Step::Pause(2000))
        );
        reserve(&mut queue, ticket, "k2");
        assert_eq!(
            queue.answered(ticket, Answer::Lost),
            Some(Step::Stop(card::NETWORK))
        );
        // A retry by hand is a new run of the old command.
        let again = ready(&mut queue, 1);
        assert_eq!(queue.pump(&open()).0, [again]);
        assert_eq!(reserve(&mut queue, again, "k3"), Step::Reserve("k1".into()));
    }

    #[test]
    fn only_a_closed_command_gets_a_new_key() {
        let mut queue = Queue::default();
        let ticket = sending(&mut queue, 1, "k1");
        queue.answered(ticket, Answer::Awaiting("a".into()));
        assert!(matches!(
            queue.answered(ticket, refused(409, "image_upload_closed")),
            Some(Step::Pause(_))
        ));
        assert_eq!(
            reserve(&mut queue, ticket, "k2"),
            Step::Reserve("k1".into())
        );
        assert!(matches!(
            queue.answered(ticket, refused(409, "image_upload_closed")),
            Some(Step::Pause(_))
        ));
        assert_eq!(
            reserve(&mut queue, ticket, "k2"),
            Step::Reserve("k2".into())
        );
        assert_eq!(
            queue.answered(ticket, refused(422, "idempotency_key_reused")),
            Some(Step::Stop(card::NETWORK)),
            "a loop of closed commands ends"
        );
    }

    #[test]
    fn a_full_app_is_asked_again_when_it_says() {
        let mut queue = Queue::default();
        let ticket = sending(&mut queue, 1, "k1");
        for (header, wait) in [
            (None, 2000),
            (Some(5), 5000),
            (Some(0), 1000),
            (Some(900), 30_000),
        ] {
            let answer = Answer::Refused {
                status: 503,
                code: Some("image_upload_busy".into()),
                retry_after: header,
            };
            assert_eq!(queue.answered(ticket, answer), Some(Step::Pause(wait)));
            assert_eq!(
                reserve(&mut queue, ticket, "k2"),
                Step::Reserve("k1".into())
            );
        }
        let steps: Vec<_> = (0..20)
            .map_while(|_| queue.answered(ticket, refused(503, "image_upload_busy")))
            .collect();
        assert_eq!(steps.len(), usize::from(BUSY_ATTEMPTS) - 4);
        assert_eq!(steps.last(), Some(&Step::Stop(card::BUSY)));
    }

    #[test]
    fn a_removed_picture_ignores_late_answers_and_returns_with_its_command() {
        let mut queue = Queue::default();
        let first = sending(&mut queue, 1, "k1");
        queue.answered(first, Answer::Awaiting("a".into()));
        queue.stop(1);
        assert!(!queue.is_current(first));
        assert_eq!(queue.answered(first, Answer::Ready("a".into())), None);
        assert_eq!(queue.resume(first, || Some("k2".into())), None);
        assert_eq!(queue.pump(&open()), (vec![], vec![]));
        // Redo: the App stored the image meanwhile and answers with it, so no bytes go again.
        let second = ready(&mut queue, 1);
        assert_eq!(queue.answered(first, Answer::Ready("a".into())), None);
        assert_eq!(queue.pump(&open()).0, [second]);
        assert_eq!(
            reserve(&mut queue, second, "k2"),
            Step::Reserve("k1".into())
        );
        assert_eq!(
            queue.answered(second, Answer::Ready("a".into())),
            Some(Step::Land("a".into()))
        );
    }

    #[test]
    fn another_session_never_receives_an_upload_in_progress() {
        let mut queue = Queue::default();
        let first = sending(&mut queue, 1, "k1");
        assert_eq!(queue.leave_scope(&Gate::NeedsText), [0; 0]);
        assert_eq!(queue.leave_scope(&open()), [0; 0]);
        assert_eq!(queue.leave_scope(&Gate::NeedsSession), [1]);
        assert_eq!(queue.answered(first, Answer::Ready("a".into())), None);
        assert!(queue.pump(&Gate::NeedsSession).0.is_empty());
        // Another account in the same tab gets nothing, also before the page replaces the editor.
        assert_eq!(
            queue.pump(&session("b", 2)),
            (vec![], vec![]),
            "the card already asks for the author's session"
        );
        let (runs, _) = queue.pump(&session("a", 3));
        assert_ne!(runs, [first]);
        assert_eq!(
            reserve(&mut queue, runs[0], "k2"),
            Step::Reserve("k1".into())
        );
        assert_eq!(queue.leave_scope(&session("b", 4)), [1]);
    }

    #[test]
    fn a_signed_out_answer_waits_for_a_new_session_instead_of_looping() {
        let mut queue = Queue::default();
        let ticket = sending(&mut queue, 1, "k1");
        assert_eq!(
            queue.answered(ticket, refused(401, "unauthenticated")),
            Some(Step::Stop(card::SESSION))
        );
        assert!(queue.pump(&open()).0.is_empty());
        assert_eq!(queue.pump(&session("a", 2)).0.len(), 1);
    }

    #[test]
    fn final_refusals_name_their_reason() {
        for (status, code, words) in [
            (409, "image_quota_exceeded", card::QUOTA),
            (415, "image_type_unsupported", card::UNSUPPORTED_TYPE),
            (413, "image_too_large", card::TOO_LARGE),
            (413, "payload_too_large", card::TOO_LARGE),
            (422, "image_unreadable", card::UNREADABLE),
            (403, "principal_suspended", card::REFUSED),
            (404, "not_found", card::REFUSED),
            (422, "validation", card::REFUSED),
        ] {
            let mut queue = Queue::default();
            let ticket = sending(&mut queue, 1, "k1");
            assert_eq!(
                queue.answered(ticket, refused(status, code)),
                Some(Step::Stop(words)),
                "{status} {code}"
            );
            assert!(queue.pump(&open()).0.is_empty(), "{code} ends the run");
        }
    }
}
