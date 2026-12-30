//! Queue position only: never a grant, frozen snapshot, or authority token.
use super::ids::PrincipalId;
use super::principal::PrincipalKind;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum QueueKind {
    Works = 0,
    Appeals = 1,
    // Product keeps the v1 keyset. A Staff cursor must not skip newly visible
    // Admin cases when the same principal switches entrances.
    StaffWorks = 2,
}

/// Effective review-level bucket for the Staff work queue (`MOD-17`, D4).
/// `Admin` covers both `review_level = admin` (including the work floor) and
/// escalated cases of any author; `Moderator` covers everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkQueueLevelFilter {
    Admin,
    Moderator,
}

impl WorkQueueLevelFilter {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "admin" => Some(Self::Admin),
            "moderator" => Some(Self::Moderator),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admin => "admin",
            Self::Moderator => "moderator",
        }
    }

    const fn tag(self) -> u8 {
        match self {
            Self::Admin => 1,
            Self::Moderator => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkQueueFilters {
    pub review_level: Option<WorkQueueLevelFilter>,
    pub author_kind: Option<PrincipalKind>,
}

impl WorkQueueFilters {
    pub const fn is_active(self) -> bool {
        self.review_level.is_some() || self.author_kind.is_some()
    }

    const fn tags(self) -> [u8; 2] {
        let level = match self.review_level {
            None => 0,
            Some(level) => level.tag(),
        };
        let author = match self.author_kind {
            None => 0,
            Some(PrincipalKind::Member) => 1,
            Some(PrincipalKind::Bot) => 2,
        };
        [level, author]
    }
}

#[derive(Clone, Debug)]
pub struct QueueQuery {
    size: usize,
    scope: [u8; 32],
    after: Option<(OffsetDateTime, Uuid)>,
    filters: WorkQueueFilters,
}
impl QueueQuery {
    pub fn parse(
        actor: PrincipalId,
        kind: QueueKind,
        limit: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<Self, &'static str> {
        Self::parse_filtered(actor, kind, limit, cursor, WorkQueueFilters::default())
    }

    pub fn parse_filtered(
        actor: PrincipalId,
        kind: QueueKind,
        limit: Option<&str>,
        cursor: Option<&str>,
        filters: WorkQueueFilters,
    ) -> Result<Self, &'static str> {
        if kind != QueueKind::StaffWorks && filters.is_active() {
            return Err("query");
        }
        let size = match limit {
            None => 50,
            Some(s) if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) => s
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=100).contains(n))
                .ok_or("limit")?,
            _ => return Err("limit"),
        };
        let mut h = Sha256::new();
        h.update(b"vink-moderation-queue-v1");
        h.update(actor.as_uuid().as_bytes());
        h.update([kind as u8, size as u8]);
        // Preserve the exact v1 scope digest when unfiltered so existing fixtures and cursors stay valid.
        if filters.is_active() {
            h.update(b"\xfffilter:");
            h.update(filters.tags());
        }
        let mut query = Self {
            size,
            scope: h.finalize().into(),
            after: None,
            filters,
        };
        if let Some(raw) = cursor {
            if raw.len() != 114 {
                return Err("cursor");
            }
            let bytes = raw
                .as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| {
                    let digit = |b| match b {
                        b'0'..=b'9' => Ok(b - b'0'),
                        b'a'..=b'f' => Ok(b - b'a' + 10),
                        _ => Err("cursor"),
                    };
                    Ok((digit(p[0])? << 4) | digit(p[1])?)
                })
                .collect::<Result<Vec<u8>, &'static str>>()?;
            if bytes[0] != 1 || bytes[1..33] != query.scope {
                return Err("cursor");
            }
            let at = i64::from_be_bytes(bytes[33..41].try_into().map_err(|_| "cursor")?);
            let at = OffsetDateTime::from_unix_timestamp_nanos(i128::from(at) * 1000)
                .map_err(|_| "cursor")?;
            let id = Uuid::from_slice(&bytes[41..]).map_err(|_| "cursor")?;
            query.after = Some((at, id));
        }
        Ok(query)
    }
    /// Opaque effective-authority fingerprint, not a transferable capability.
    pub fn authority_key(&self, global: bool, works: &[uuid::Uuid]) -> String {
        let mut h = Sha256::new();
        h.update(self.scope);
        h.update([global as u8]);
        if !global {
            let mut ids = works.to_vec();
            ids.sort();
            ids.dedup();
            for id in ids {
                h.update(id.as_bytes());
            }
        }
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }
    pub fn filters(&self) -> WorkQueueFilters {
        self.filters
    }
    pub fn size(&self) -> usize {
        self.size
    }
    pub fn fetch(&self) -> i64 {
        (self.size + 1) as i64
    }
    pub fn bounds(&self) -> (Option<OffsetDateTime>, Option<Uuid>) {
        self.after
            .map_or((None, None), |(at, id)| (Some(at), Some(id)))
    }
    pub fn cursor_after(&self, at: OffsetDateTime, id: Uuid) -> String {
        let mut bytes = vec![1];
        bytes.extend(self.scope);
        bytes.extend(((at.unix_timestamp_nanos() / 1000) as i64).to_be_bytes());
        bytes.extend(id.as_bytes());
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn queue_cursor_is_canonical_versioned_and_actor_endpoint_limit_bound() {
        let actor = PrincipalId::from_uuid(Uuid::from_u128(1));
        let q = QueueQuery::parse(actor, QueueKind::Works, None, None).unwrap();
        assert_eq!((q.size(), q.fetch()), (50, 51));
        let at = OffsetDateTime::UNIX_EPOCH;
        let c = q.cursor_after(at, Uuid::from_u128(2));
        assert_eq!(
            QueueQuery::parse(actor, QueueKind::Works, None, Some(&c))
                .unwrap()
                .bounds(),
            (Some(at), Some(Uuid::from_u128(2)))
        );
        assert!(QueueQuery::parse(actor, QueueKind::Appeals, None, Some(&c)).is_err());
        assert!(QueueQuery::parse(actor, QueueKind::Works, Some("1"), Some(&c)).is_err());
        assert!(
            QueueQuery::parse(
                PrincipalId::from_uuid(Uuid::from_u128(3)),
                QueueKind::Works,
                None,
                Some(&c)
            )
            .is_err()
        );
        for raw in ["", "00", &c.to_uppercase(), &format!("{c}00")] {
            assert!(QueueQuery::parse(actor, QueueKind::Works, None, Some(raw)).is_err());
        }
        for raw in ["0", "101", "-1", "1.0", " 2", "9999999999999999999999999"] {
            assert!(QueueQuery::parse(actor, QueueKind::Works, Some(raw), None).is_err());
        }
    }

    #[test]
    fn staff_work_queue_filters_are_staff_only_and_cursor_bound() {
        let actor = PrincipalId::from_uuid(Uuid::from_u128(1));
        let at = OffsetDateTime::UNIX_EPOCH;
        let id = Uuid::from_u128(2);
        let admin_only = WorkQueueFilters {
            review_level: Some(WorkQueueLevelFilter::Admin),
            author_kind: None,
        };
        let bot_only = WorkQueueFilters {
            review_level: None,
            author_kind: Some(PrincipalKind::Bot),
        };
        let admin_bot = WorkQueueFilters {
            review_level: Some(WorkQueueLevelFilter::Admin),
            author_kind: Some(PrincipalKind::Bot),
        };
        let mod_bot = WorkQueueFilters {
            review_level: Some(WorkQueueLevelFilter::Moderator),
            author_kind: Some(PrincipalKind::Bot),
        };

        assert_eq!(
            QueueQuery::parse_filtered(actor, QueueKind::Works, None, None, admin_only)
                .unwrap_err(),
            "query"
        );
        assert_eq!(
            QueueQuery::parse_filtered(actor, QueueKind::Appeals, None, None, bot_only)
                .unwrap_err(),
            "query"
        );

        let unfiltered = QueueQuery::parse(actor, QueueKind::StaffWorks, Some("2"), None).unwrap();
        // The pre-filter v1 wire values for this fixed actor, limit, instant and ID.
        assert_eq!(
            unfiltered.authority_key(true, &[]),
            "cc94879890e883c26f884a12b9af273cede220fc14520a46825f615b24cd30c5"
        );
        assert_eq!(
            unfiltered.cursor_after(at, id),
            "0177b0ab019ba0c3a98b3a81298a51e517ff4c359513c390a5164af992b80ec9b2000000000000000000000000000000000000000000000002"
        );
        let explicit_empty = QueueQuery::parse_filtered(
            actor,
            QueueKind::StaffWorks,
            Some("2"),
            None,
            WorkQueueFilters::default(),
        )
        .unwrap();
        assert_eq!(
            unfiltered.authority_key(true, &[]),
            explicit_empty.authority_key(true, &[])
        );
        assert_eq!(
            unfiltered.cursor_after(at, id),
            explicit_empty.cursor_after(at, id)
        );

        let q_admin =
            QueueQuery::parse_filtered(actor, QueueKind::StaffWorks, Some("2"), None, admin_only)
                .unwrap();
        let c_admin = q_admin.cursor_after(at, id);
        assert_eq!(
            QueueQuery::parse_filtered(
                actor,
                QueueKind::StaffWorks,
                Some("2"),
                Some(&c_admin),
                admin_only,
            )
            .unwrap()
            .bounds(),
            (Some(at), Some(id))
        );
        for other in [WorkQueueFilters::default(), bot_only, admin_bot, mod_bot] {
            assert_eq!(
                QueueQuery::parse_filtered(
                    actor,
                    QueueKind::StaffWorks,
                    Some("2"),
                    Some(&c_admin),
                    other,
                )
                .unwrap_err(),
                "cursor"
            );
        }
        assert_ne!(
            unfiltered.authority_key(true, &[]),
            q_admin.authority_key(true, &[])
        );
    }
}
