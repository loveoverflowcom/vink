//! A cursor names a position in the current Admin's filtered audit query.

use sha2::{Digest, Sha256};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use crate::domain::ids::PrincipalId;

const ACTIONS: &[&str] = &[
    "grant_created",
    "grant_revoked",
    "group_created",
    "group_member_added",
    "group_member_removed",
    "moderator_appointed",
    "moderator_renewed",
    "moderator_revoked",
    "seat_added",
    "seat_removed",
    "automation_paused",
    "automation_resumed",
    "work_policy_changed",
    "work_approved",
    "work_rejected",
    "work_escalated",
    "appeal_filed",
    "appeal_closed",
    "appeal_upheld",
    "appeal_reversed",
    "unpublish",
    "correction",
    "comment_approved",
    "comment_rejected",
    "comment_removed",
    "hide",
    "restore",
    "report_escalated",
    "report_dismissed",
    "report_actioned",
    "report_content_changed",
];

const TARGETS: &[&str] = &[
    "grant",
    "group",
    "seat",
    "automation",
    "work_revision",
    "appeal",
    "comment",
    "report",
];
const CURSOR_BYTES: usize = 67;

#[derive(Debug, Clone, Copy)]
pub struct AuditPosition {
    pub at: OffsetDateTime,
    pub source_order: i16,
    pub id: Uuid,
    pub version: i64,
}

#[derive(Default)]
pub struct AuditFilters<'a> {
    pub actor: Option<&'a str>,
    pub action_kind: Option<&'a str>,
    pub target_type: Option<&'a str>,
    pub from: Option<&'a str>,
    pub until: Option<&'a str>,
    pub limit: Option<&'a str>,
    pub cursor: Option<&'a str>,
}

pub struct AuditQuery<'a> {
    pub actor: Option<Uuid>,
    pub action_kind: Option<&'a str>,
    pub target_type: Option<&'a str>,
    pub from: Option<OffsetDateTime>,
    pub until: Option<OffsetDateTime>,
    pub limit: usize,
    pub after: Option<AuditPosition>,
    scope: [u8; 32],
}

impl<'a> AuditQuery<'a> {
    pub fn parse(reader: PrincipalId, filters: AuditFilters<'a>) -> Result<Self, &'static str> {
        let actor = filters
            .actor
            .map(|actor| Uuid::parse_str(actor).map_err(|_| "actor"))
            .transpose()?;
        if filters
            .action_kind
            .is_some_and(|action| !ACTIONS.contains(&action))
        {
            return Err("action_kind");
        }
        if filters
            .target_type
            .is_some_and(|target| !TARGETS.contains(&target))
        {
            return Err("target_type");
        }
        let parse_date = |raw: &str| {
            OffsetDateTime::parse(raw, &Rfc3339)
                .ok()
                .filter(|at| at.nanosecond().is_multiple_of(1000))
        };
        let from = filters
            .from
            .map(|s| parse_date(s).ok_or("from"))
            .transpose()?;
        let until = filters
            .until
            .map(|s| parse_date(s).ok_or("until"))
            .transpose()?;
        if from.zip(until).is_some_and(|(from, until)| from >= until) {
            return Err("until");
        }
        let limit = match filters.limit {
            None => 50,
            Some(raw) => raw
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=100).contains(n) && raw.bytes().all(|b| b.is_ascii_digit()))
                .ok_or("limit")?,
        };
        let mut scope = Sha256::new();
        scope.update(b"vink-staff-system-audit-v1");
        scope.update(reader.as_uuid().as_bytes());
        scope.update(format!(
            "{actor:?}:{:?}:{:?}:{:?}:{:?}:{limit}",
            filters.action_kind,
            filters.target_type,
            from.map(micros),
            until.map(micros)
        ));
        let mut query = Self {
            actor,
            action_kind: filters.action_kind,
            target_type: filters.target_type,
            from,
            until,
            limit,
            after: None,
            scope: scope.finalize().into(),
        };
        query.after = filters
            .cursor
            .map(|raw| query.decode_cursor(raw))
            .transpose()?;
        Ok(query)
    }

    pub fn cursor_after(&self, row: AuditPosition) -> String {
        let mut bytes = Vec::with_capacity(CURSOR_BYTES);
        bytes.push(1);
        bytes.extend(self.scope);
        bytes.extend(micros(row.at).to_be_bytes());
        bytes.extend(row.source_order.to_be_bytes());
        bytes.extend(row.id.as_bytes());
        bytes.extend(row.version.to_be_bytes());
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn decode_cursor(&self, raw: &str) -> Result<AuditPosition, &'static str> {
        if raw.len() != CURSOR_BYTES * 2
            || !raw
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("cursor");
        }
        let mut bytes = [0u8; CURSOR_BYTES];
        for (index, out) in bytes.iter_mut().enumerate() {
            *out = u8::from_str_radix(&raw[index * 2..index * 2 + 2], 16).map_err(|_| "cursor")?;
        }
        if bytes[0] != 1 || bytes[1..33] != self.scope {
            return Err("cursor");
        }
        let at = i64::from_be_bytes(bytes[33..41].try_into().map_err(|_| "cursor")?);
        Ok(AuditPosition {
            at: OffsetDateTime::from_unix_timestamp_nanos(i128::from(at) * 1000)
                .map_err(|_| "cursor")?,
            source_order: i16::from_be_bytes(bytes[41..43].try_into().map_err(|_| "cursor")?),
            id: Uuid::from_slice(&bytes[43..59]).map_err(|_| "cursor")?,
            version: i64::from_be_bytes(bytes[59..67].try_into().map_err(|_| "cursor")?),
        })
    }
}

fn micros(at: OffsetDateTime) -> i64 {
    at.unix_timestamp_nanos().div_euclid(1000) as i64
}
