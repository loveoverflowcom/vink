//! Text the Admin typed and has not sent (#1353 AC-08), kept in this document's memory only.
//!
//! The end of a session removes the whole private subtree, fields included. What was typed
//! stays here under the account that typed it and returns when the same account signs in again
//! and reopens the same place. It is never sent by itself, never written to browser storage, and
//! another account, a sign-out or a lost seat drops it.

use std::collections::BTreeMap;

use leptos::prelude::*;

use crate::ask::Ask;
use crate::session::{AdminSession, Gate};

#[derive(Debug, Default)]
struct Book {
    owner: Option<String>,
    texts: BTreeMap<String, String>,
}

impl Book {
    fn put(&mut self, principal: &str, key: &str, text: &str) {
        if self.owner.as_deref() != Some(principal) {
            self.owner = Some(principal.to_owned());
            self.texts.clear();
        }
        if text.trim().is_empty() {
            self.texts.remove(key);
        } else {
            self.texts.insert(key.to_owned(), text.to_owned());
        }
    }

    fn get(&self, principal: &str, key: &str) -> Option<&str> {
        (self.owner.as_deref() == Some(principal))
            .then(|| self.texts.get(key).map(String::as_str))
            .flatten()
    }

    fn forget_sent(&mut self, key: &str, sent: &str) {
        if self
            .texts
            .get(key)
            .is_some_and(|text| text.trim() == sent.trim())
        {
            self.texts.remove(key);
        }
    }

    /// What the gate shows decides who may still find their text here.
    fn follow(&mut self, gate: &Gate) {
        let keep = match gate {
            Gate::Active { staff, .. } => self.owner.as_ref() == Some(&staff.principal_id),
            Gate::Checking | Gate::Expired | Gate::Unavailable => true,
            Gate::Anonymous | Gate::Ineligible => false,
        };
        if !keep {
            *self = Self::default();
        }
    }
}

#[derive(Clone, Copy)]
pub struct Drafts {
    session: AdminSession,
    book: StoredValue<Book>,
}

impl Drafts {
    /// Provided above the gate, so it outlives a shell that an ended session removes.
    pub fn provide() -> Self {
        let drafts = Self {
            session: AdminSession::get(),
            book: StoredValue::new(Book::default()),
        };
        provide_context(drafts);
        Effect::new(move |_| {
            let gate = drafts.session.gate.get();
            drafts.book.update_value(|book| book.follow(&gate));
        });
        drafts
    }

    pub fn get() -> Self {
        expect_context::<Self>()
    }

    pub fn any(self) -> bool {
        self.book.with_value(|book| !book.texts.is_empty())
    }

    fn read(self, key: &str) -> String {
        self.session
            .principal()
            .and_then(|principal| {
                self.book
                    .with_value(|book| book.get(&principal, key).map(str::to_owned))
            })
            .unwrap_or_default()
    }

    fn write(self, key: &str, text: &str) {
        if let Some(principal) = self.session.principal() {
            self.book
                .update_value(|book| book.put(&principal, key, text));
        }
    }

    pub fn forget(self, key: &str) {
        self.book.update_value(|book| {
            book.texts.remove(key);
        });
    }

    /// After a confirmed write of `sent`: gone from `key`, unless other text was typed there since.
    pub fn forget_sent(self, key: &str, sent: &str) {
        self.book.update_value(|book| book.forget_sent(key, sent));
    }

    /// After a confirmed write from `place`, none of its dialogs has anything left to send.
    pub fn forget_dialogs(self, place: &str) {
        let prefix = dialog_prefix(place);
        self.book
            .update_value(|book| book.texts.retain(|key, _| !key.starts_with(&prefix)));
    }

    /// Keeps `text` under `key`. A new key first brings back what was left there, so the field's
    /// owner must not clear `text` itself when the key changes. No key: nothing is kept.
    pub fn keep(self, key: Signal<Option<String>>, text: RwSignal<String>) {
        Effect::new(move |previous: Option<Option<String>>| {
            let key = key.get();
            let typed = text.get();
            if let Some(key) = &key {
                if previous.as_ref().and_then(Option::as_ref) == Some(key) {
                    self.write(key, &typed);
                } else {
                    let kept = self.read(key);
                    if kept != typed {
                        text.set(kept);
                    }
                }
            }
            key
        });
    }
}

fn dialog_prefix(place: &str) -> String {
    format!("{place}#dialog/")
}

/// Where the text of a dialog is kept: the page it opens on and what it asks.
pub fn dialog_key(place: &str, ask: &Ask) -> String {
    format!("{}{}", dialog_prefix(place), ask.key())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::{SessionTimes, Staff};

    fn active(principal: &str) -> Gate {
        Gate::Active {
            staff: Staff {
                principal_id: principal.into(),
                display_name: "Quản trị thử".into(),
            },
            times: SessionTimes {
                authenticated_at: "2026-12-02T09:00:00Z".into(),
                recent_until: "2026-12-02T09:05:00Z".into(),
                expires_at: "2026-12-02T17:00:00Z".into(),
            },
        }
    }

    #[test]
    fn text_survives_an_expired_session_for_the_same_account_only() {
        let mut book = Book::default();
        book.put("a", "/moderation/comments/1#comment-hide", "Đang viết dở");
        for gate in [Gate::Expired, Gate::Checking, Gate::Unavailable] {
            book.follow(&gate);
        }
        book.follow(&active("a"));
        assert_eq!(
            book.get("a", "/moderation/comments/1#comment-hide"),
            Some("Đang viết dở")
        );
        assert_eq!(book.get("b", "/moderation/comments/1#comment-hide"), None);
        book.follow(&Gate::Expired);
        book.follow(&active("b"));
        assert!(book.texts.is_empty(), "another account finds nothing");
    }

    #[test]
    fn signing_out_or_losing_the_seat_drops_the_text() {
        for gate in [Gate::Anonymous, Gate::Ineligible] {
            let mut book = Book::default();
            book.put("a", "k", "chữ");
            book.follow(&gate);
            assert!(book.texts.is_empty(), "{gate:?}");
        }
    }

    #[test]
    fn a_confirmed_write_forgets_what_was_sent_but_not_newer_text() {
        let mut book = Book::default();
        book.put("a", "k", " Ghi chú ");
        book.forget_sent("k", "Ghi chú");
        assert_eq!(book.get("a", "k"), None);
        book.put("a", "k", "Ghi chú viết tiếp");
        book.forget_sent("k", "Ghi chú");
        assert_eq!(book.get("a", "k"), Some("Ghi chú viết tiếp"));
    }

    #[test]
    fn a_late_dialog_answer_leaves_other_actions_and_new_edits_alone() {
        let mut book = Book::default();
        let unpublish = dialog_key("work/a", &Ask::Unpublish);
        let correct = dialog_key("work/a", &Ask::CorrectToRejected);
        book.put("staff", &unpublish, "Đã gửi");
        book.put("staff", &correct, "Lý do khác");
        book.put("staff", &unpublish, "Viết tiếp");
        book.forget_sent(&unpublish, "Đã gửi");
        assert_eq!(book.get("staff", &unpublish), Some("Viết tiếp"));
        book.forget_sent(&unpublish, "Viết tiếp");
        assert_eq!(book.get("staff", &unpublish), None);
        assert_eq!(book.get("staff", &correct), Some("Lý do khác"));
    }

    #[test]
    fn blank_text_is_no_draft_and_a_new_owner_starts_empty() {
        let mut book = Book::default();
        book.put("a", "k", "chữ");
        book.put("a", "k", "  ");
        assert!(book.texts.is_empty());
        book.put("a", "k", "chữ");
        book.put("b", "m", "khác");
        assert_eq!(book.get("b", "k"), None);
        assert_eq!(book.texts.len(), 1);
    }
}
