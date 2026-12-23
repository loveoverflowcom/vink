//! Admission of an author's private image into a work (WR-08, #1215).
//!
//! An upload is one command: a key plus what the client declares it will send. The App reserves a
//! place for it before any image byte arrives, and settles it exactly once: ready, rejected or
//! failed. Every decision here is pure; the adapter loads the facts under its locks.
//!
//! A ready image joins the draft only through a save (#1216): the source names it, and the save
//! links it to that exact version. [`link`] is that decision.

use std::collections::BTreeSet;

use time::Duration;

use super::discussion::submission::CommandKey;
use super::document::{Document, DocumentFormat};
use super::ids::{AssetId, WorkId};

/// Still formats an author may send. The server detects the real format on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMime {
    Jpeg,
    Png,
    Webp,
}

impl SourceMime {
    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Jpeg, Self::Png, Self::Webp]
            .into_iter()
            .find(|mime| mime.as_str() == raw)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sha256Digest(pub [u8; 32]);

impl Sha256Digest {
    /// Exactly 64 lowercase hexadecimal digits, so one payload has one spelling.
    pub fn parse_hex(raw: &str) -> Option<Self> {
        let digits = raw.as_bytes();
        if digits.len() != 64 {
            return None;
        }
        let nibble = |digit: u8| match digit {
            b'0'..=b'9' => Some(digit - b'0'),
            b'a'..=b'f' => Some(digit - b'a' + 10),
            _ => None,
        };
        let mut out = [0; 32];
        for (slot, &[high, low]) in out.iter_mut().zip(digits.as_chunks().0) {
            *slot = nibble(high)? << 4 | nibble(low)?;
        }
        Some(Self(out))
    }
}

/// What the client says it will send. Two commands are the same command only when all of it,
/// and the work, are equal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeclaredImage {
    pub mime: SourceMime,
    pub bytes: u64,
    pub digest: Sha256Digest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadCommand {
    pub key: CommandKey,
    pub image: DeclaredImage,
}

/// Facts of the stored image, read back from the server's own output.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageFacts {
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
    pub digest: Sha256Digest,
}

/// Why the server will never accept these bytes. The same command gets the same answer again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rejection {
    UnsupportedType,
    TooLarge,
    Unreadable,
}

impl Rejection {
    pub const ALL: [Self; 3] = [Self::UnsupportedType, Self::TooLarge, Self::Unreadable];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UnsupportedType => "unsupported_type",
            Self::TooLarge => "too_large",
            Self::Unreadable => "unreadable",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == raw)
    }
}

/// `Pending` holds a place until its lease ends. A pending row past its lease and a `Failed` row
/// may both have left bytes in the store; [`super::image_reclaim`] decides when they go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadState {
    Pending { live: bool },
    Ready(ImageFacts),
    Rejected(Rejection),
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredUpload {
    pub asset: AssetId,
    pub work: WorkId,
    pub image: DeclaredImage,
    pub state: UploadState,
}

/// Trial parameters of #1212, not a product promise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadLimits {
    pub image_bytes: u64,
    pub work_images: u64,
    pub owner_bytes: u64,
    /// Uploads one author may have in flight across all works.
    pub owner_pending: u64,
    /// Uploads one author may have refused within one lease. Each leaves a row and costs a decode
    /// but holds no quota, so without this ceiling they would grow without bound.
    pub owner_refused: u64,
    /// How long a reservation holds its place without becoming ready.
    pub lease: Duration,
}

impl UploadLimits {
    pub const TRIAL: Self = Self {
        image_bytes: 12 * 1024 * 1024,
        work_images: 60,
        owner_bytes: 256 * 1024 * 1024,
        owner_pending: 4,
        owner_refused: 30,
        lease: Duration::minutes(15),
    };
}

/// What the author already holds, **without** the upload being decided. A ready image counts its
/// stored bytes; a live reservation counts the bytes it declared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub work_images: u64,
    pub owner_bytes: u64,
    pub owner_pending: u64,
    /// Recently refused uploads. They hold no place, but too many pause new ones.
    pub owner_refused: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Admission {
    /// A new command: write one reservation.
    Reserve,
    /// The same command, still without its image: extend the lease of the same asset.
    Renew(AssetId),
    /// The same command, already settled as ready: answer the first receipt again.
    Ready(AssetId, ImageFacts),
    Refused(Refusal),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    KeyReused,
    /// The declared size is over the ceiling of one image.
    ImageTooLarge,
    QuotaExceeded,
    TooManyInFlight,
    Rejected(Rejection),
    Closed,
}

/// Decides a reservation. `existing` is the row of the same author and key, if any.
pub fn admit(
    existing: Option<&StoredUpload>,
    work: WorkId,
    image: &DeclaredImage,
    usage: Usage,
    limits: &UploadLimits,
) -> Admission {
    if let Some(stored) = existing {
        if stored.work != work || stored.image != *image {
            return Admission::Refused(Refusal::KeyReused);
        }
        match stored.state {
            UploadState::Ready(facts) => return Admission::Ready(stored.asset, facts),
            UploadState::Rejected(kind) => return Admission::Refused(Refusal::Rejected(kind)),
            UploadState::Failed => return Admission::Refused(Refusal::Closed),
            UploadState::Pending { .. } => {}
        }
    }
    if image.bytes > limits.image_bytes {
        return Admission::Refused(Refusal::ImageTooLarge);
    }
    if usage.owner_pending >= limits.owner_pending || usage.owner_refused >= limits.owner_refused {
        return Admission::Refused(Refusal::TooManyInFlight);
    }
    if !fits(image.bytes, usage, limits) {
        return Admission::Refused(Refusal::QuotaExceeded);
    }
    existing.map_or(Admission::Reserve, |stored| Admission::Renew(stored.asset))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Settlement {
    Confirm,
    /// A concurrent request of the same command settled it first: answer its receipt.
    AlreadyReady(ImageFacts),
    Refused(Refusal),
}

/// Decides whether a stored image becomes ready. The output can be larger than the declared
/// source, so the quota is checked again with the bytes that were really stored.
pub fn settle(
    state: UploadState,
    facts: &ImageFacts,
    usage: Usage,
    limits: &UploadLimits,
) -> Settlement {
    match state {
        UploadState::Ready(first) => Settlement::AlreadyReady(first),
        UploadState::Rejected(kind) => Settlement::Refused(Refusal::Rejected(kind)),
        UploadState::Failed | UploadState::Pending { live: false } => {
            Settlement::Refused(Refusal::Closed)
        }
        UploadState::Pending { live: true } if fits(facts.bytes, usage, limits) => {
            Settlement::Confirm
        }
        UploadState::Pending { live: true } => Settlement::Refused(Refusal::QuotaExceeded),
    }
}

fn fits(bytes: u64, usage: Usage, limits: &UploadLimits) -> bool {
    usage.work_images < limits.work_images
        && usage
            .owner_bytes
            .checked_add(bytes)
            .is_some_and(|total| total <= limits.owner_bytes)
}

/// The images one source names (WR-08). Naming an image proves nothing about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImageReferences {
    assets: BTreeSet<AssetId>,
    malformed: BTreeSet<String>,
}

impl ImageReferences {
    /// Only Markdown has image nodes; the same text in a literal document stays text.
    pub fn of(document: &Document) -> Self {
        if document.format() != DocumentFormat::Markdown {
            return Self::default();
        }
        let found = vink_markdown_text::media::media_references(document.source());
        Self {
            assets: found
                .ids
                .iter()
                .filter_map(|id| AssetId::parse(id))
                .collect(),
            malformed: found.malformed.into_iter().collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.assets.is_empty() && self.malformed.is_empty()
    }

    /// The evaluator receives the unmodified title and source. Even a pasted private
    /// byte URL in an ordinary paragraph must not be part of its input.
    pub fn needs_human(&self, title: &str, source: &str) -> bool {
        !self.is_empty()
            || [title, source].iter().any(|value| {
                value.split_whitespace().any(|part| {
                    part.contains("/api/v1/")
                        && part.contains("/images/")
                        && part.contains("/content")
                })
            })
    }

    /// Capture cannot silently drop an old unlinked or malformed reference.
    pub fn matches(&self, linked: &[uuid::Uuid]) -> bool {
        self.malformed.is_empty()
            && self
                .assets()
                .map(|id| id.as_uuid())
                .eq(linked.iter().copied())
    }

    pub fn assets(&self) -> impl Iterator<Item = AssetId> + '_ {
        self.assets.iter().copied()
    }
}

/// The save names images this draft may not have. The reason is never told apart: an unknown ID,
/// another work's image and an unfinished upload look the same.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UnusableImages {
    /// Empty when only malformed references were refused; at most [`REPORTED_IMAGES`].
    pub assets: Vec<AssetId>,
}

/// A source may name thousands of invented IDs; an answer stays small.
pub const REPORTED_IMAGES: usize = 60;

/// Decides the links of the next version. `usable` holds the ready images of this very work among
/// `named`; `replaced` is what the stored source already named. A reference the author did not
/// just add never blocks the text around it: it stays a description without an image.
pub fn link(
    named: &ImageReferences,
    usable: &BTreeSet<AssetId>,
    replaced: impl FnOnce() -> ImageReferences,
) -> Result<BTreeSet<AssetId>, UnusableImages> {
    let links = &named.assets & usable;
    if links.len() < named.assets.len() || !named.malformed.is_empty() {
        let replaced = replaced();
        let assets: Vec<_> = named
            .assets()
            .filter(|asset| !links.contains(asset) && !replaced.assets.contains(asset))
            .take(REPORTED_IMAGES)
            .collect();
        if !assets.is_empty() || !named.malformed.is_subset(&replaced.malformed) {
            return Err(UnusableImages { assets });
        }
    }
    Ok(links)
}

/// An image linked to the current version of a draft, as its author reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkedImage {
    pub asset: AssetId,
    pub bytes: u64,
    pub width: u32,
    pub height: u32,
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;

    const LIMITS: UploadLimits = UploadLimits {
        image_bytes: 100,
        work_images: 2,
        owner_bytes: 250,
        owner_pending: 2,
        owner_refused: 3,
        lease: Duration::minutes(1),
    };
    const FACTS: ImageFacts = ImageFacts {
        bytes: 80,
        width: 4,
        height: 3,
        digest: Sha256Digest([9; 32]),
    };

    fn image(bytes: u64) -> DeclaredImage {
        DeclaredImage {
            mime: SourceMime::Png,
            bytes,
            digest: Sha256Digest([1; 32]),
        }
    }

    fn work(n: u128) -> WorkId {
        WorkId::from_uuid(Uuid::from_u128(n))
    }

    fn stored(state: UploadState) -> StoredUpload {
        StoredUpload {
            asset: AssetId::from_uuid(Uuid::from_u128(7)),
            work: work(1),
            image: image(100),
            state,
        }
    }

    #[test]
    fn a_new_command_must_fit_every_ceiling() {
        let decide = |bytes, usage| admit(None, work(1), &image(bytes), usage, &LIMITS);
        let refused = |refusal| Admission::Refused(refusal);
        assert_eq!(decide(100, Usage::default()), Admission::Reserve);
        assert_eq!(
            decide(101, Usage::default()),
            refused(Refusal::ImageTooLarge)
        );
        let usage = |work_images, owner_bytes, owner_pending| Usage {
            work_images,
            owner_bytes,
            owner_pending,
            ..Usage::default()
        };
        assert_eq!(decide(100, usage(1, 150, 1)), Admission::Reserve);
        assert_eq!(
            decide(100, usage(1, 151, 1)),
            refused(Refusal::QuotaExceeded)
        );
        assert_eq!(decide(1, usage(2, 0, 0)), refused(Refusal::QuotaExceeded));
        assert_eq!(decide(1, usage(0, 0, 2)), refused(Refusal::TooManyInFlight));
        for (owner_refused, expected) in [
            (2, Admission::Reserve),
            (3, refused(Refusal::TooManyInFlight)),
        ] {
            let usage = Usage {
                owner_refused,
                ..Usage::default()
            };
            assert_eq!(decide(1, usage), expected);
        }
        assert_eq!(
            decide(1, usage(0, u64::MAX, 0)),
            refused(Refusal::QuotaExceeded)
        );
    }

    #[test]
    fn a_key_answers_only_its_own_work_and_bytes() {
        let ready = stored(UploadState::Ready(FACTS));
        let full = Usage {
            work_images: 9,
            owner_bytes: 999,
            owner_pending: 9,
            owner_refused: 9,
        };
        // A settled answer never depends on the quota left today.
        assert_eq!(
            admit(Some(&ready), work(1), &image(100), full, &LIMITS),
            Admission::Ready(ready.asset, FACTS)
        );
        let mut other_digest = image(100);
        other_digest.digest = Sha256Digest([2; 32]);
        let mut other_mime = image(100);
        other_mime.mime = SourceMime::Webp;
        for (target, declared) in [
            (work(2), image(100)),
            (work(1), image(99)),
            (work(1), other_digest),
            (work(1), other_mime),
        ] {
            assert_eq!(
                admit(Some(&ready), target, &declared, Usage::default(), &LIMITS),
                Admission::Refused(Refusal::KeyReused)
            );
        }
    }

    #[test]
    fn a_retry_renews_the_same_asset_or_repeats_the_first_refusal() {
        let decide = |state| {
            admit(
                Some(&stored(state)),
                work(1),
                &image(100),
                Usage::default(),
                &LIMITS,
            )
        };
        let asset = stored(UploadState::Failed).asset;
        for live in [true, false] {
            assert_eq!(
                decide(UploadState::Pending { live }),
                Admission::Renew(asset)
            );
        }
        for kind in Rejection::ALL {
            assert_eq!(
                decide(UploadState::Rejected(kind)),
                Admission::Refused(Refusal::Rejected(kind))
            );
            assert_eq!(Rejection::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(
            decide(UploadState::Failed),
            Admission::Refused(Refusal::Closed)
        );
    }

    #[test]
    fn only_a_live_reservation_within_quota_becomes_ready() {
        let decide = |state, owner_bytes| {
            let usage = Usage {
                owner_bytes,
                ..Usage::default()
            };
            settle(state, &FACTS, usage, &LIMITS)
        };
        let live = UploadState::Pending { live: true };
        assert_eq!(decide(live, 170), Settlement::Confirm);
        assert_eq!(
            decide(live, 171),
            Settlement::Refused(Refusal::QuotaExceeded)
        );
        for closed in [UploadState::Pending { live: false }, UploadState::Failed] {
            assert_eq!(decide(closed, 0), Settlement::Refused(Refusal::Closed));
        }
        let first = ImageFacts { bytes: 1, ..FACTS };
        assert_eq!(
            decide(UploadState::Ready(first), 999),
            Settlement::AlreadyReady(first)
        );
    }

    #[test]
    fn a_digest_has_one_spelling() {
        let hex = "0f".repeat(32);
        assert_eq!(Sha256Digest::parse_hex(&hex), Some(Sha256Digest([15; 32])));
        for bad in [hex.to_uppercase(), hex[1..].to_owned(), "zz".repeat(32)] {
            assert_eq!(Sha256Digest::parse_hex(&bad), None, "{bad}");
        }
    }

    fn references(source: &str) -> ImageReferences {
        ImageReferences::of(&Document::new(DocumentFormat::Markdown, source).unwrap())
    }

    fn asset(last: u8) -> AssetId {
        AssetId::parse(&format!("019b8000-0000-7000-8000-0000000000{last:02x}")).unwrap()
    }

    fn node(last: u8) -> String {
        format!("![Mưa](vink-media:{})", asset(last))
    }

    #[test]
    fn a_private_content_url_in_text_or_title_is_also_kept_from_evaluators() {
        let ordinary = "Gió lộng qua thềm";
        let url = format!("/api/v1/drafts/{}/images/{}/content", asset(2), asset(1));
        assert!(references(&url).needs_human(ordinary, &url));
        assert!(references(ordinary).needs_human(&url, ordinary));
        assert!(references(&node(1)).needs_human(ordinary, &node(1)));
        assert!(!references(ordinary).needs_human(ordinary, ordinary));
    }

    #[test]
    fn a_save_links_only_usable_images_and_refuses_new_unusable_ones() {
        let nothing = || ImageReferences::default();
        let usable = BTreeSet::from([asset(1), asset(2)]);
        let named = references(&format!("Mưa {} {} {}", node(2), node(1), node(2)));
        assert_eq!(link(&named, &usable, nothing), Ok(usable.clone()));
        // Usable but not named: removing the last position removes the link.
        let named = references(&format!("Mưa {}", node(1)));
        assert_eq!(
            link(&named, &usable, || panic!("nothing to forgive")),
            Ok(BTreeSet::from([asset(1)]))
        );

        let named = references(&format!("Mưa {} {}", node(1), node(3)));
        assert_eq!(
            link(&named, &usable, nothing),
            Err(UnusableImages {
                assets: vec![asset(3)]
            })
        );
        // It was already there, without its image: the text around it can still be saved.
        assert_eq!(
            link(&named, &usable, || references(&node(3))),
            Ok(BTreeSet::from([asset(1)]))
        );
        let malformed = references("Mưa ![a](vink-media:cho-tai-len)");
        assert_eq!(
            link(&malformed, &usable, nothing),
            Err(UnusableImages::default())
        );
        assert_eq!(
            link(&malformed, &usable, || malformed.clone()),
            Ok(BTreeSet::new())
        );
    }

    #[test]
    fn a_literal_document_names_no_image() {
        let literal = Document::new(DocumentFormat::Default, node(1)).unwrap();
        assert!(ImageReferences::of(&literal).is_empty());
        assert!(!references(&node(1)).is_empty());
    }
}
