//! #203: typed, optional persistence below the public read owner. Never authority or HTTP cache.
use crate::contract::{Publication, WorkList};
use crate::public_snapshot::{PublicKey, Snapshot};
use serde::{Deserialize, Serialize};
#[cfg(feature = "browser")]
mod idb;
#[cfg(any(test, feature = "browser"))]
mod state;
#[cfg(test)]
pub(crate) use state::{
    Meta as StateMeta, Operation as StateOperation, transition as state_transition,
};

/// Expired is deliberately distinct from missing/unavailable; its UX is a later slice.
#[cfg(any(test, feature = "browser"))]
pub enum RestoreRead {
    Hit(Box<Envelope>),
    Expired,
    Miss,
    Unavailable,
}

/// POLICY-01/02 are OPEN. No production read/write or offline display until exact signoff.
pub const ENABLED: bool = false;
pub const SCHEMA: u32 = 1;
pub const POLICY: &str = "public-snapshot-v1";
pub const MAX_RECORD_BYTES: usize = 512 * 1024;
pub const RETENTION_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "kind",
    content = "data",
    rename_all = "snake_case",
    deny_unknown_fields
)]
enum Payload {
    Works(WorkList),
    Published(Publication),
}

/// Whole page, including its cursor. No entity references or private DTO variant.
/// Fields are private: callers can only construct this from the public snapshot allowlist.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    schema: u32,
    origin: String,
    policy: String,
    key: PublicKey,
    provenance: String,
    validated_at_ms: u64,
    payload: Payload,
}

impl Envelope {
    /// Only call for an accepted origin response, using wall time captured BEFORE its request.
    /// SSR/cache seeds have unknown cross-process age and are deliberately not persisted.
    pub fn from_origin(
        key: PublicKey,
        snapshot: &Snapshot,
        origin: String,
        validated_at_ms: u64,
    ) -> Option<Self> {
        let payload = match snapshot {
            Snapshot::Works(v) => {
                let mut page = v.clone();
                // V1 stores the original public card projection. New network fields require
                // explicit storage admission, independently of their network visibility.
                for row in &mut page.works {
                    row.author = None;
                    row.excerpt = None;
                    row.first_published_at = None;
                }
                Payload::Works(page)
            }
            Snapshot::Publication(v) => {
                let mut publication = v.clone();
                publication.author = None;
                Payload::Published(publication)
            }
            Snapshot::Control(_) => return None,
        };
        let envelope = Self {
            schema: SCHEMA,
            origin,
            policy: POLICY.into(),
            key,
            provenance: "origin_response".into(),
            validated_at_ms,
            payload,
        };
        envelope.valid().then_some(envelope)
    }

    fn valid(&self) -> bool {
        if self.schema != SCHEMA
            || self.policy != POLICY
            || self.provenance != "origin_response"
            || self.origin.is_empty()
            || self.validated_at_ms == 0
            || self.validated_at_ms > MAX_SAFE_INTEGER
        {
            return false;
        }
        match (&self.key, &self.payload) {
            (PublicKey::Reader(id), Payload::Published(p)) => {
                // The closed document DTO accepts only formats the Reader supports.
                !id.is_empty()
                    && id == &p.work_id
                    && !p.revision_id.is_empty()
                    && p.author.is_none()
                    && p.tags.iter().all(|tag| !tag.tag_id.is_empty())
            }
            (PublicKey::Works(q), Payload::Works(p)) => {
                let canonical = crate::discovery::ExploreQuery::new(
                    q.q.clone(),
                    q.tags.clone(),
                    q.cursor.clone(),
                );
                let mut ids = std::collections::BTreeSet::new();
                q == &canonical
                    && p.filters.tags.iter().all(|f| {
                        f.tag.as_ref().is_none_or(|t| {
                            !t.tag_id.is_empty()
                                && t.successor.as_ref().is_none_or(|s| !s.tag_id.is_empty())
                        })
                    })
                    && p.works.iter().all(|w| {
                        w.excerpt.is_none()
                            && w.author.is_none()
                            && w.first_published_at.is_none()
                            && w.tags.iter().all(|tag| !tag.tag_id.is_empty())
                    })
                    && p.works.len() <= 100
                    && p.works
                        .iter()
                        .all(|w| !w.work_id.is_empty() && ids.insert(&w.work_id))
                    && p.next_cursor
                        .as_ref()
                        .is_none_or(|c| !c.is_empty() && Some(c) != q.cursor.as_ref())
            }
            _ => false,
        }
    }

    pub fn encode(&self) -> Option<String> {
        let json = serde_json::to_string(self).ok()?;
        (self.valid() && json.len() <= MAX_RECORD_BYTES).then_some(json)
    }

    /// Storage is untrusted. Roundtrip equality also rejects unknown or omitted nested fields
    /// in the network DTOs without changing the network consumer's compatibility rules.
    pub fn decode(json: &str, origin: &str, key: &PublicKey) -> Option<Self> {
        Self::decode_at_origin(json, origin).filter(|value| &value.key == key)
    }
    fn decode_at_origin(json: &str, origin: &str) -> Option<Self> {
        if json.len() > MAX_RECORD_BYTES {
            return None;
        }
        let mut raw: serde_json::Value = serde_json::from_str(json).ok()?;
        let value: Self = serde_json::from_str(json).ok()?;
        // Older v1 page rows predate the optional card excerpt. The public storage
        // allowlist excludes attributed projections and nonempty excerpts.
        if let Some(works) = raw
            .pointer_mut("/payload/data/works")
            .and_then(|v| v.as_array_mut())
        {
            for card in works {
                card.as_object_mut()?
                    .entry("excerpt")
                    .or_insert(serde_json::Value::Null);
            }
        }
        (value.valid() && value.origin == origin && serde_json::to_value(&value).ok()? == raw)
            .then_some(value)
    }

    /// Wall time is only a conservative restart-age bound, never a grant of freshness.
    /// Clock rollback, missing/invalid time and expiry fail closed. Reads never renew this date.
    pub fn age_ms(&self, now_ms: u64) -> Option<u64> {
        if now_ms > MAX_SAFE_INTEGER {
            return None;
        }
        now_ms
            .checked_sub(self.validated_at_ms)
            .filter(|age| *age < RETENTION_MS)
    }

    pub fn snapshot(&self) -> Snapshot {
        match &self.payload {
            Payload::Works(v) => Snapshot::Works(v.clone()),
            Payload::Published(v) => Snapshot::Publication(v.clone()),
        }
    }
}

#[cfg(feature = "browser")]
pub mod browser {
    use super::*;
    use wasm_bindgen::prelude::*;

    use serde_json::json;
    /// Installed by the existing tab owner once; broadcasts only trigger durable rechecks.
    pub fn listen(callback: impl FnMut() + 'static) {
        if !ENABLED {
            return;
        }
        let callback = Closure::<dyn FnMut()>::new(callback);
        idb::js_listen(callback.as_ref().unchecked_ref());
        callback.forget(); // one listener for the tab lifetime, like the read event owner
    }

    /// Captured before request/restore, never obtained lazily when a delayed response arrives.
    #[derive(Clone, PartialEq, Eq)]
    pub struct Lease(state::Meta);
    pub async fn capture() -> Option<Lease> {
        if !ENABLED {
            return None;
        }
        let token = idb::run(json!({"kind":"capture"})).await?;
        serde_json::from_str(&js_sys::JSON::stringify(&token).ok()?.as_string()?)
            .ok()
            .map(Lease)
    }
    pub async fn current(lease: &Lease) -> Option<bool> {
        idb::run(json!({"kind":"current","ticket":lease.0}))
            .await
            .and_then(|v| v.as_bool())
    }
    pub use super::RestoreRead;
    #[derive(Deserialize)]
    #[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
    enum WireRead {
        Hit { text: String },
        Expired,
        Miss,
        Unavailable,
    }
    pub async fn read(lease: &Lease, key: &PublicKey, origin: &str) -> RestoreRead {
        let Ok(key_json) = serde_json::to_string(key) else {
            return RestoreRead::Miss;
        };
        let Some(text) = idb::run(json!({"kind":"restore","ticket":lease.0,"key":key_json}))
            .await
            .and_then(|v| js_sys::JSON::stringify(&v).ok()?.as_string())
        else {
            return RestoreRead::Unavailable;
        };
        match serde_json::from_str::<WireRead>(&text) {
            Ok(WireRead::Hit { text }) => Envelope::decode(&text, origin, key)
                .map(|envelope| RestoreRead::Hit(Box::new(envelope)))
                .unwrap_or(RestoreRead::Miss),
            Ok(WireRead::Expired) => RestoreRead::Expired,
            Ok(WireRead::Miss) => RestoreRead::Miss,
            _ => RestoreRead::Unavailable,
        }
    }
    /// True only for IDB transaction.oncomplete. Failure has no effect on the active RAM data.
    pub async fn write(lease: &Lease, envelope: &Envelope) -> bool {
        idb::write(lease.0.clone(), envelope).await
    }
    pub async fn barrier(work_id: Option<String>) -> bool {
        if !ENABLED {
            return false;
        }
        let committed = idb::run(json!({"kind":"barrier","work":work_id}))
            .await
            .and_then(|v| v.as_bool())
            == Some(true);
        if committed {
            idb::announce();
        }
        committed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn envelope() -> Envelope {
        let p: Publication = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/publication.get.json"
        ))
        .unwrap();
        Envelope::from_origin(
            PublicKey::Reader(p.work_id.clone()),
            &Snapshot::Publication(p),
            "https://vink.test".into(),
            10_000,
        )
        .unwrap()
    }
    #[test]
    fn envelope_rejects_private_control_unknown_nested_fields_and_wrong_identity() {
        let e = envelope();
        let json = e.encode().unwrap();
        assert_eq!(Envelope::decode(&json, &e.origin, &e.key), Some(e.clone()));
        assert!(Envelope::decode(&json, "https://other.test", &e.key).is_none());
        assert!(Envelope::decode(&json, &e.origin, &PublicKey::Reader("other".into())).is_none());
        for field in [
            "token",
            "own",
            "password",
            "capabilities",
            "draft",
            "pending",
            "moderation",
        ] {
            let mut raw: serde_json::Value = serde_json::from_str(&json).unwrap();
            raw["payload"]["data"][field] = "private".into();
            assert!(Envelope::decode(&raw.to_string(), &e.origin, &e.key).is_none());
        }
        let control = Snapshot::Control(crate::contract::ReaderResponse::Hidden {
            work_id: "w".into(),
        });
        assert!(
            Envelope::from_origin(
                PublicKey::Reader("w".into()),
                &control,
                e.origin.clone(),
                10
            )
            .is_none()
        );
        let mut changed = e.clone();
        changed.schema = 2;
        assert!(changed.encode().is_none());
    }
    #[test]
    fn reader_envelope_accepts_canonical_markdown_and_rejects_unknown_formats() {
        let mut e = envelope();
        let Payload::Published(p) = &mut e.payload else {
            unreachable!("reader fixture");
        };
        p.document = crate::document::markdown_document("# Mưa\n\nThân.\n");
        let wire = e.encode().unwrap();
        assert_eq!(Envelope::decode(&wire, &e.origin, &e.key), Some(e.clone()));
        let mut raw: serde_json::Value = serde_json::from_str(&wire).unwrap();
        raw["payload"]["data"]["document"]["format"] = "asciidoc".into();
        assert!(Envelope::decode(&raw.to_string(), &e.origin, &e.key).is_none());
        raw["payload"]["data"]["document"] = serde_json::json!({"schema_version": 1, "blocks": []});
        assert!(Envelope::decode(&raw.to_string(), &e.origin, &e.key).is_none());
    }

    #[test]
    fn page_decode_requires_whole_members_cursor_scope_and_bounded_payload() {
        let list: WorkList = serde_json::from_str(include_str!(
            "../../../services/vink-app/contracts/http/v1/fixtures/works.list.json"
        ))
        .unwrap();
        let key = PublicKey::Works(crate::discovery::ExploreQuery::default());
        let e = Envelope::from_origin(
            key.clone(),
            &Snapshot::Works(list.clone()),
            "https://vink.test".into(),
            10_000,
        )
        .unwrap();
        let json = e.encode().unwrap();
        assert!(Envelope::decode(&json, &e.origin, &key).is_some());
        let mut raw: serde_json::Value = serde_json::from_str(&json).unwrap();
        raw["payload"]["data"]
            .as_object_mut()
            .unwrap()
            .remove("next_cursor");
        assert!(Envelope::decode(&raw.to_string(), &e.origin, &key).is_none());
        let mut duplicate = list.clone();
        duplicate.works.push(list.works[0].clone());
        assert!(
            Envelope::from_origin(
                key.clone(),
                &Snapshot::Works(duplicate),
                e.origin.clone(),
                10_000
            )
            .is_none()
        );
        let mut orphan = list;
        orphan.next_cursor = Some("same".into());
        let input = PublicKey::Works(crate::discovery::ExploreQuery::new(
            "".into(),
            vec![],
            Some("same".into()),
        ));
        assert!(
            Envelope::from_origin(input, &Snapshot::Works(orphan), e.origin.clone(), 10_000)
                .is_none()
        );
        let mut big = envelope();
        if let Payload::Published(p) = &mut big.payload {
            p.title = "x".repeat(MAX_RECORD_BYTES);
        }
        assert!(big.encode().is_none());
    }

    #[test]
    fn restart_age_never_renews_and_rollback_or_unknown_age_fails_closed() {
        let e = envelope();
        assert_eq!(e.age_ms(10_200), Some(200));
        assert_eq!(e.age_ms(10_200), Some(200));
        assert_eq!(e.age_ms(9_999), None);
        assert_eq!(e.age_ms(0), None);
        assert_eq!(e.age_ms(10_000 + RETENTION_MS), None);
        assert_eq!(e.age_ms(u64::MAX), None);
    }
}
