//! Upload of one private image into a saved draft (WR-08, #1215).
//!
//! Three steps, so that no transaction spans the network, the codec or the store: reserve a place
//! (short transaction), receive and store the bytes (none), confirm (short transaction that
//! checks the author, the draft and the lease again). A step that fails in between leaves the
//! reservation as the record to reconcile, never a receipt.
//!
//! Reading an image back (#1216) goes through the draft that links it, never through its ID alone.

use std::future::Future;

use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::Vink;
use super::ports::StoreError;
use crate::domain::discussion::submission::CommandKey;
use crate::domain::ids::{AssetId, PrincipalId, WorkId};
use crate::domain::work_image::{
    DeclaredImage, ImageFacts, LinkedImage, Refusal, Rejection, Settlement, Sha256Digest,
    SourceMime, StoredUpload, UploadCommand, UploadLimits, UploadState,
};

/// Untrusted reservation input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReserveImage {
    pub command_key: String,
    pub mime: String,
    pub bytes: u64,
    pub sha256: String,
}

/// What a reservation answered. `created` is true only for the request that wrote the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reservation {
    pub asset: AssetId,
    /// The first receipt again, when the same command already finished.
    pub ready: Option<ImageFacts>,
    pub created: bool,
}

/// The receipt of a ready image: its identity and verified facts, never its location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageReceipt {
    pub asset: AssetId,
    pub facts: ImageFacts,
}

/// Authority and payload come from the same admitted upload, never from the PUT body.
pub struct OpenedUpload {
    owner: PrincipalId,
    work: WorkId,
    asset: AssetId,
    image: DeclaredImage,
    target: UploadTarget,
}

enum UploadTarget {
    Store(Uuid),
    Replay(ImageFacts),
}

impl OpenedUpload {
    pub fn declared(&self) -> DeclaredImage {
        self.image
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkImageError {
    Unauthenticated,
    Suspended,
    /// No such draft or upload of this author. The cases are deliberately indistinguishable.
    NotFound,
    Invalid {
        field: &'static str,
        message: &'static str,
    },
    Refused(Refusal),
    /// More bytes arrived than were reserved.
    TooManyBytes,
    /// The bytes are not the ones the command declared. Nothing was stored.
    ContentMismatch,
    /// No room to work on another image right now.
    Busy,
    Unavailable,
    Internal,
}

impl From<StoreError> for WorkImageError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Unavailable(_) => Self::Unavailable,
            StoreError::UnknownPrincipal => Self::Unauthenticated,
            StoreError::PrincipalSuspended => Self::Suspended,
            StoreError::BotRoleForbidden | StoreError::Integrity(_) => Self::Internal,
        }
    }
}

/// The App database side. Every write takes the work, then the author's standing, and requires a
/// working draft of an active work; `None` means that fence did not hold.
pub trait WorkImageStore: Send + Sync {
    fn reserve_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        command: &UploadCommand,
        limits: &UploadLimits,
    ) -> impl Future<Output = Result<Option<Result<Reservation, Refusal>>, StoreError>> + Send;

    /// Reads the upload under the same conditions without a lock, before its body is accepted.
    fn open_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        asset: AssetId,
    ) -> impl Future<Output = Result<Option<(StoredUpload, Uuid)>, StoreError>> + Send;

    fn confirm_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        asset: AssetId,
        facts: &ImageFacts,
        limits: &UploadLimits,
    ) -> impl Future<Output = Result<Option<Settlement>, StoreError>> + Send;

    /// Settles a pending upload without an image: `Some` for bytes that will never be accepted,
    /// `None` for an object that contradicts the command and needs reconciliation.
    fn close_image(
        &self,
        owner: PrincipalId,
        asset: AssetId,
        rejection: Option<Rejection>,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

/// The links between a working draft and its images (#1216).
pub trait DraftImageStore: Send + Sync {
    /// The location and facts of an image linked to the current version of the actor's own living
    /// draft. `None` covers every other case.
    fn draft_image(
        &self,
        owner: PrincipalId,
        work: WorkId,
        asset: AssetId,
    ) -> impl Future<Output = Result<Option<(Uuid, ImageFacts)>, StoreError>> + Send;
}

/// An image whose author may read it now. The bytes are still to be found and checked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadableImage {
    pub object: Uuid,
    pub facts: ImageFacts,
}

/// Resolved in the same read snapshot as the authorized manuscript. Object keys
/// and digests never enter a wire type. No public constructor by revision id.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct RevisionImages(Vec<(LinkedImage, ReadableImage)>);

impl std::fmt::Debug for RevisionImages {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("RevisionImages")
            .field(&self.0.len())
            .finish()
    }
}

impl RevisionImages {
    pub(crate) fn from_resolved(entries: Vec<(LinkedImage, ReadableImage)>) -> Self {
        Self(entries)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn links(&self) -> impl Iterator<Item = &LinkedImage> {
        self.0.iter().map(|(link, _)| link)
    }

    pub fn image(&self, asset: AssetId) -> Option<ReadableImage> {
        self.0
            .iter()
            .find(|(link, _)| link.asset == asset)
            .map(|(_, image)| *image)
    }

    pub fn readable(&self) -> impl Iterator<Item = ReadableImage> + '_ {
        self.0.iter().map(|(_, image)| *image)
    }
}

/// Storage failure when checking an authorized image outside a database transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageReadError {
    /// The store cannot answer now; retrying later may succeed.
    Unavailable,
    /// The object is gone or is not the recorded image.
    Lost,
}

/// Verifies that an authorized image's stored bytes exist and match its recorded digest.
/// Implementations perform I/O outside any database transaction.
pub trait ImageVerifier: Send + Sync {
    fn verify_image(
        &self,
        image: ReadableImage,
    ) -> impl Future<Output = Result<(), ImageReadError>> + Send;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeepError {
    Rejected(Rejection),
    Busy,
    Unavailable,
    /// The key already holds other bytes. It is never overwritten.
    Conflict,
}

/// Validates, normalizes and stores bytes under a key that is written at most once. Keeping the
/// same bytes under the same key again succeeds with the same facts.
pub trait ImageVault: Send + Sync {
    fn keep(
        &self,
        object: Uuid,
        image: ReceivedImage,
    ) -> impl Future<Output = Result<ImageFacts, KeepError>> + Send;
}

/// Collects a body of undeclared framing without ever holding more than was reserved.
pub struct ImageReceiver {
    declared: DeclaredImage,
    bytes: Vec<u8>,
    hasher: Sha256,
}

/// Bytes that match their command. Only [`ImageReceiver::finish`] builds one.
pub struct ReceivedImage {
    mime: SourceMime,
    bytes: Vec<u8>,
}

impl ReceivedImage {
    pub fn into_parts(self) -> (SourceMime, Vec<u8>) {
        (self.mime, self.bytes)
    }
}

impl ImageReceiver {
    pub fn new(declared: DeclaredImage) -> Self {
        Self {
            declared,
            bytes: Vec::with_capacity(usize::try_from(declared.bytes).unwrap_or(0)),
            hasher: Sha256::new(),
        }
    }

    pub fn push(&mut self, chunk: &[u8]) -> Result<(), WorkImageError> {
        let total = self.bytes.len() as u64 + chunk.len() as u64;
        if total > self.declared.bytes {
            return Err(WorkImageError::TooManyBytes);
        }
        self.hasher.update(chunk);
        self.bytes.extend_from_slice(chunk);
        Ok(())
    }

    pub fn finish(self) -> Result<ReceivedImage, WorkImageError> {
        let digest: [u8; 32] = self.hasher.finalize().into();
        if self.bytes.len() as u64 != self.declared.bytes || digest != self.declared.digest.0 {
            return Err(WorkImageError::ContentMismatch);
        }
        Ok(ReceivedImage {
            mime: self.declared.mime,
            bytes: self.bytes,
        })
    }
}

fn command(input: ReserveImage) -> Result<UploadCommand, WorkImageError> {
    let invalid = |field, message| WorkImageError::Invalid { field, message };
    let key = CommandKey::parse(&input.command_key).map_err(|_| {
        invalid(
            "command_key",
            "command key must be 8-128 characters of A-Z, a-z, 0-9, '-' or '_'",
        )
    })?;
    let mime = SourceMime::parse(&input.mime).ok_or(WorkImageError::Refused(Refusal::Rejected(
        Rejection::UnsupportedType,
    )))?;
    if input.bytes == 0 {
        return Err(invalid("bytes", "bytes must be positive"));
    }
    let digest = Sha256Digest::parse_hex(&input.sha256).ok_or(invalid(
        "sha256",
        "sha256 must be 64 lowercase hexadecimal digits",
    ))?;
    Ok(UploadCommand {
        key,
        image: DeclaredImage {
            mime,
            bytes: input.bytes,
            digest,
        },
    })
}

impl<S: DraftImageStore> Vink<S> {
    /// Decides who may read an image before anything about it is answered.
    pub async fn draft_image(
        &self,
        actor: Option<PrincipalId>,
        work: WorkId,
        asset: AssetId,
    ) -> Result<ReadableImage, WorkImageError> {
        let owner = actor.ok_or(WorkImageError::Unauthenticated)?;
        let (object, facts) = self
            .store
            .draft_image(owner, work, asset)
            .await?
            .ok_or(WorkImageError::NotFound)?;
        Ok(ReadableImage { object, facts })
    }
}

impl<S: WorkImageStore> Vink<S> {
    pub async fn reserve_work_image(
        &self,
        actor: Option<PrincipalId>,
        work: WorkId,
        input: ReserveImage,
        limits: &UploadLimits,
    ) -> Result<Reservation, WorkImageError> {
        let owner = actor.ok_or(WorkImageError::Unauthenticated)?;
        let command = command(input)?;
        self.store
            .reserve_image(owner, work, &command, limits)
            .await?
            .ok_or(WorkImageError::NotFound)?
            .map_err(WorkImageError::Refused)
    }

    pub async fn open_work_image(
        &self,
        actor: Option<PrincipalId>,
        work: WorkId,
        asset: AssetId,
    ) -> Result<OpenedUpload, WorkImageError> {
        let owner = actor.ok_or(WorkImageError::Unauthenticated)?;
        let (upload, object) = self
            .store
            .open_image(owner, work, asset)
            .await?
            .ok_or(WorkImageError::NotFound)?;
        let target = match upload.state {
            UploadState::Pending { live: true } => UploadTarget::Store(object),
            UploadState::Ready(facts) => UploadTarget::Replay(facts),
            UploadState::Rejected(kind) => {
                return Err(WorkImageError::Refused(Refusal::Rejected(kind)));
            }
            UploadState::Pending { live: false } | UploadState::Failed => {
                return Err(WorkImageError::Refused(Refusal::Closed));
            }
        };
        Ok(OpenedUpload {
            owner,
            work,
            asset,
            image: upload.image,
            target,
        })
    }

    /// Stores verified bytes and confirms them. Losing the author's standing, the draft or the
    /// lease in the meantime refuses the receipt; the stored object stays named by its row.
    pub async fn finish_work_image<V: ImageVault>(
        &self,
        upload: OpenedUpload,
        image: ReceivedImage,
        vault: &V,
        limits: &UploadLimits,
    ) -> Result<ImageReceipt, WorkImageError> {
        let OpenedUpload {
            owner,
            work,
            asset,
            target,
            ..
        } = upload;
        // A replay checks the same bytes and current authority, without another codec or store write.
        let facts = match target {
            UploadTarget::Replay(first) => first,
            UploadTarget::Store(object) => match vault.keep(object, image).await {
                Ok(facts) => facts,
                Err(KeepError::Busy) => return Err(WorkImageError::Busy),
                Err(KeepError::Unavailable) => return Err(WorkImageError::Unavailable),
                Err(KeepError::Rejected(kind)) => {
                    self.store.close_image(owner, asset, Some(kind)).await?;
                    return Err(WorkImageError::Refused(Refusal::Rejected(kind)));
                }
                Err(KeepError::Conflict) => {
                    self.store.close_image(owner, asset, None).await?;
                    return Err(WorkImageError::Refused(Refusal::Closed));
                }
            },
        };
        match self
            .store
            .confirm_image(owner, work, asset, &facts, limits)
            .await?
            .ok_or(WorkImageError::NotFound)?
        {
            Settlement::Confirm => Ok(ImageReceipt { asset, facts }),
            Settlement::AlreadyReady(first) => Ok(ImageReceipt {
                asset,
                facts: first,
            }),
            Settlement::Refused(refusal) => Err(WorkImageError::Refused(refusal)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared(bytes: &[u8]) -> DeclaredImage {
        DeclaredImage {
            mime: SourceMime::Png,
            bytes: bytes.len() as u64,
            digest: Sha256Digest(Sha256::digest(bytes).into()),
        }
    }

    #[test]
    fn a_receiver_stops_at_the_reserved_size_and_checks_the_digest() {
        let mut exact = ImageReceiver::new(declared(b"abcdef"));
        exact.push(b"abc").unwrap();
        exact.push(b"def").unwrap();
        assert_eq!(exact.bytes.len(), 6);
        assert_eq!(exact.push(b"g"), Err(WorkImageError::TooManyBytes));
        assert_eq!(exact.bytes.len(), 6, "the excess chunk is never kept");
        assert_eq!(exact.finish().ok().unwrap().into_parts().1, b"abcdef");

        for sent in [&b"abcde"[..], b"abcdeX", b""] {
            let mut other = ImageReceiver::new(declared(b"abcdef"));
            other.push(sent).unwrap();
            assert_eq!(
                other.finish().err(),
                Some(WorkImageError::ContentMismatch),
                "{sent:?}"
            );
        }
    }

    #[test]
    fn a_command_is_parsed_before_any_store_is_asked() {
        let input = |key: &str, mime: &str, bytes, sha256: String| ReserveImage {
            command_key: key.into(),
            mime: mime.into(),
            bytes,
            sha256,
        };
        let hex = "ab".repeat(32);
        assert!(command(input("anh-0001", "image/png", 1, hex.clone())).is_ok());
        let field = |result: Result<UploadCommand, WorkImageError>| match result.unwrap_err() {
            WorkImageError::Invalid { field, .. } => field,
            other => panic!("{other:?}"),
        };
        assert_eq!(
            field(command(input("ngắn", "image/png", 1, hex.clone()))),
            "command_key"
        );
        assert_eq!(
            field(command(input("anh-0001", "image/png", 0, hex.clone()))),
            "bytes"
        );
        assert_eq!(
            field(command(input("anh-0001", "image/png", 1, "AB".repeat(32)))),
            "sha256"
        );
        for mime in ["image/svg+xml", "image/gif", "image/png; q=1", ""] {
            assert_eq!(
                command(input("anh-0001", mime, 1, hex.clone())),
                Err(WorkImageError::Refused(Refusal::Rejected(
                    Rejection::UnsupportedType
                )))
            );
        }
    }
}
