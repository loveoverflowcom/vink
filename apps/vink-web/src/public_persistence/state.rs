//! Durable fencing and whole-page admission, shared by all public storage transports.
use super::{Envelope, MAX_SAFE_INTEGER, Payload, RETENTION_MS};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::VecDeque;

pub(super) const MAX_ROWS: usize = 32;
pub(super) const MAX_BYTES: usize = 4 * 1024 * 1024;
pub(super) const MAX_PENDING: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Meta {
    pub incarnation: String,
    pub epoch: u64,
    pub sequence: u64,
    seen_at_ms: u64,
}
impl Meta {
    #[cfg(test)]
    pub(crate) fn initial(incarnation: &str, seen_at_ms: u64) -> Self {
        Self {
            incarnation: incarnation.into(),
            epoch: 0,
            sequence: 0,
            seen_at_ms,
        }
    }
    fn valid(&self) -> bool {
        !self.incarnation.is_empty()
            && self.epoch < MAX_SAFE_INTEGER
            && self.sequence < MAX_SAFE_INTEGER
            && self.seen_at_ms <= MAX_SAFE_INTEGER
    }
    fn same_epoch(&self, other: &Meta) -> bool {
        self.incarnation == other.incarnation && self.epoch == other.epoch
    }
    fn admits(&self, t: &Meta) -> bool {
        t.valid() && self.same_epoch(t) && t.sequence <= self.sequence
    }
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Row {
    key: String,
    text: String,
    sequence: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Operation {
    Capture,
    Current { ticket: Meta },
    Barrier { work: Option<String> },
    Read { ticket: Meta, key: String },
    Restore { ticket: Meta, key: String },
    Write { ticket: Meta, text: String },
}
#[derive(Serialize)]
pub(crate) struct Change {
    meta: Meta,
    rows: Vec<Value>,
    result: Value,
    reset: bool,
}

#[cfg(test)]
impl Change {
    pub(crate) fn into_parts(self) -> (Meta, Vec<Value>, Value, bool) {
        (self.meta, self.rows, self.result, self.reset)
    }
}

pub(crate) fn transition(
    mut meta: Meta,
    rows: Vec<Value>,
    op: Operation,
    now: u64,
    origin: &str,
) -> Option<Change> {
    if !meta.valid() || now == 0 || now > MAX_SAFE_INTEGER {
        return None;
    }
    let mut result = if matches!(op, Operation::Current { .. }) {
        Value::Bool(false)
    } else {
        Value::Null
    };
    if now < meta.seen_at_ms {
        meta.epoch += 1;
        return Some(Change {
            meta,
            rows: vec![],
            result,
            reset: true,
        });
    }
    meta.seen_at_ms = now;
    match &op {
        Operation::Capture => {
            meta.sequence += 1;
            result = json!(meta);
        }
        Operation::Current { ticket } => result = json!(meta.admits(ticket)),
        _ => {}
    }
    if matches!(op, Operation::Capture | Operation::Current { .. }) {
        return Some(Change {
            meta,
            rows,
            result,
            reset: false,
        });
    }
    let mut alive = Vec::new();
    let mut expired = false;
    for raw in rows {
        let Ok(row) = serde_json::from_value::<Row>(raw) else {
            continue;
        };
        let Some(e) = Envelope::decode_at_origin(&row.text, origin) else {
            continue;
        };
        if row.sequence > MAX_SAFE_INTEGER || row.key != serde_json::to_string(&e.key).ok()? {
            continue;
        }
        if e.age_ms(now).is_some() {
            alive.push((row, e));
        } else if matches!(&op,Operation::Restore{key,..} if key==&row.key)
            && now.saturating_sub(e.validated_at_ms) >= RETENTION_MS
        {
            expired = true;
        }
    }
    match op {
        Operation::Barrier { work } => {
            if work.as_deref() == Some("") {
                return None;
            }
            meta.epoch += 1;
            alive.retain(|(_, e)| {
                work.as_ref().is_some_and(|work| match &e.payload {
                    Payload::Published(p) => &p.work_id != work,
                    Payload::Works(p) => p.works.iter().all(|w| &w.work_id != work),
                })
            });
            result = Value::Bool(true);
        }
        Operation::Read { ticket, key } if meta.admits(&ticket) => {
            result = alive
                .iter()
                .find(|(r, _)| r.key == key)
                .map_or(Value::Null, |(r, _)| json!(r.text));
        }
        Operation::Restore { ticket, key } if meta.admits(&ticket) => {
            result = alive.iter().find(|(r, _)| r.key == key).map_or_else(
                || json!({"state":if expired{"expired"}else{"miss"}}),
                |(r, _)| json!({"state":"hit","text":r.text}),
            );
        }
        Operation::Write { ticket, text } if meta.admits(&ticket) => {
            if let Some(e) =
                Envelope::decode_at_origin(&text, origin).filter(|e| e.age_ms(now).is_some())
            {
                let key = serde_json::to_string(&e.key).ok()?;
                if !alive
                    .iter()
                    .any(|(r, _)| r.key == key && r.sequence > ticket.sequence)
                {
                    alive.retain(|(r, _)| r.key != key);
                    alive.push((
                        Row {
                            key: key.clone(),
                            text,
                            sequence: ticket.sequence,
                        },
                        e,
                    ));
                    alive.sort_by(|(a, ea), (b, eb)| {
                        ea.validated_at_ms
                            .cmp(&eb.validated_at_ms)
                            .then_with(|| a.key.cmp(&b.key))
                    });
                    let mut bytes = 0;
                    let mut keep = 0;
                    for (row, _) in alive.iter().rev().take(MAX_ROWS) {
                        bytes += serde_json::to_vec(row).ok()?.len();
                        if bytes > MAX_BYTES {
                            break;
                        }
                        keep += 1;
                    }
                    alive.drain(..alive.len() - keep);
                    result = json!(alive.iter().any(|(r, _)| r.key == key));
                }
            }
        }
        _ => {}
    }
    let rows = alive.into_iter().map(|(r, _)| json!(r)).collect();
    Some(Change {
        meta,
        rows,
        result,
        reset: false,
    })
}

/// The executing write has already left this FIFO. Dropping a replaced sender resolves its
/// waiter as a non-ACK. No network producer waits for capacity.
pub(super) struct Pending<T>(VecDeque<(String, Meta, T)>);
impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self(VecDeque::new())
    }
}
impl<T> Pending<T> {
    pub fn insert(&mut self, key: String, ticket: Meta, item: T) -> bool {
        if let Some(i) = self.0.iter().position(|(k, _, _)| k == &key) {
            let old = &self.0[i].1;
            if old.same_epoch(&ticket) && old.sequence > ticket.sequence {
                return false;
            }
            self.0.remove(i);
        }
        if self.0.len() == MAX_PENDING {
            return false;
        }
        self.0.push_back((key, ticket, item));
        true
    }
    pub fn pop(&mut self) -> Option<(Meta, T)> {
        self.0.pop_front().map(|(_, ticket, item)| (ticket, item))
    }
    #[cfg(feature = "perf-probe")]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rollback_fences_previously_captured_ticket_without_rewinding_clock() {
        let meta = Meta {
            incarnation: "test".into(),
            epoch: 0,
            sequence: 1,
            seen_at_ms: 100,
        };
        let next = transition(
            meta.clone(),
            vec![],
            Operation::Current { ticket: meta },
            99,
            "origin",
        )
        .unwrap();
        assert_eq!(next.result, false);
        assert!(next.reset);
        assert_eq!((next.meta.seen_at_ms, next.meta.epoch), (100, 1));
    }
    #[test]
    fn queue_coalesces_before_capacity_and_rejects_older_ticket() {
        let t = Meta {
            incarnation: "test".into(),
            epoch: 0,
            sequence: 2,
            seen_at_ms: 100,
        };
        let mut queue = Pending::default();
        for i in 0..MAX_PENDING {
            assert!(queue.insert(i.to_string(), t.clone(), i));
        }
        assert!(!queue.insert("another".into(), t.clone(), 10));
        let mut old = t.clone();
        old.sequence = 1;
        assert!(!queue.insert("0".into(), old, 11));
        assert!(queue.insert("0".into(), t, 12));
        assert_eq!(queue.pop().unwrap().1, 1);
    }
}
