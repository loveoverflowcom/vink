//! Private Reader visits. No view receipt or saved membership is involved.
use super::{Vink, ports::StoreError, profile::AuthorAttribution};
use crate::domain::ids::{PrincipalId, WorkId};
use time::OffsetDateTime;
use uuid::Uuid;

pub struct RecentRead {
    pub work: WorkId,
    pub title: String,
    /// The served publication's public excerpt. None = no visible text.
    pub excerpt: Option<String>,
    pub author: AuthorAttribution,
    pub opened_at: OffsetDateTime,
}

#[derive(Debug)]
pub enum RecordError {
    Store(StoreError),
    NotReadable,
    InvalidEvent,
}

impl From<StoreError> for RecordError {
    fn from(error: StoreError) -> Self {
        Self::Store(error)
    }
}

pub trait RecentReadsStore {
    fn recent(
        &self,
        actor: PrincipalId,
    ) -> impl Future<Output = Result<Vec<RecentRead>, StoreError>> + Send;
    fn record(
        &self,
        actor: PrincipalId,
        work: WorkId,
        event: Uuid,
        issued: OffsetDateTime,
    ) -> impl Future<Output = Result<(), RecordError>> + Send;
}

impl<S: RecentReadsStore> Vink<S> {
    pub async fn recent_reads(&self, actor: PrincipalId) -> Result<Vec<RecentRead>, StoreError> {
        self.store.recent(actor).await
    }

    pub async fn record_read(
        &self,
        actor: PrincipalId,
        work: WorkId,
        event: Uuid,
    ) -> Result<(), RecordError> {
        // UUIDv7 time bounds replay only. The server assigns the actual order.
        if event.get_version_num() != 7 || event.get_variant() != uuid::Variant::RFC4122 {
            return Err(RecordError::InvalidEvent);
        }
        let millis = (event.as_u128() >> 80) as i128;
        let issued = OffsetDateTime::from_unix_timestamp_nanos(millis * 1_000_000)
            .map_err(|_| RecordError::InvalidEvent)?;
        self.store.record(actor, work, event, issued).await
    }
}
