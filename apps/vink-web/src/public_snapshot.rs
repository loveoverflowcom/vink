//! Pure public-read key, snapshot value model and retention weight accounting.
//!
//! Independent of Leptos, HTTP transport, browser lifecycle and optional persistence so the
//! coordinator, storage adapter and views share one semantic value model without reverse edges.

#[cfg(any(feature = "browser", test))]
use crate::contract::WorkCard;
use crate::contract::{
    AuthorProjection, PublicTagDto, Publication, ReaderResponse, TagDto, WorkList,
};
use crate::discovery::ExploreQuery;
use crate::read_cache::RetentionBudget;

/// What a cached representation is: the endpoint and the parameter that selects it. No
/// identity, cookie or token belongs here (public reads take none).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum PublicKey {
    Works(ExploreQuery),
    Reader(String),
}

impl PublicKey {
    pub fn path(&self) -> String {
        match self {
            Self::Works(query) => query.api_path(),
            Self::Reader(id) => format!("/api/v1/works/{id}/reader"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Snapshot {
    Works(WorkList),
    Publication(Publication),
    /// Live control fact only; never retained by SnapshotCache.
    Control(ReaderResponse),
}

pub(crate) fn reader_snapshot(reader: ReaderResponse) -> Snapshot {
    match reader {
        ReaderResponse::Published(p) => Snapshot::Publication(p),
        control => Snapshot::Control(control),
    }
}

pub(crate) fn snapshot_reader(snapshot: &Snapshot) -> Option<ReaderResponse> {
    match snapshot {
        Snapshot::Publication(p) => Some(ReaderResponse::Published(p.clone())),
        Snapshot::Control(control) => Some(control.clone()),
        Snapshot::Works(_) => None,
    }
}

#[cfg(any(feature = "browser", test))]
pub(crate) fn clear_card_attribution(card: &mut WorkCard) {
    card.author_display_name.clear();
    card.author = Some(AuthorProjection::Unsupported);
}

#[cfg(any(feature = "browser", test))]
impl Snapshot {
    pub(crate) fn clear_attribution(&mut self) {
        match self {
            Self::Works(list) => {
                for card in &mut list.works {
                    clear_card_attribution(card);
                }
            }
            Self::Publication(publication) => {
                publication.author_display_name.clear();
                publication.author = Some(AuthorProjection::Unsupported);
            }
            Self::Control(ReaderResponse::ReviewWithdrawn {
                author_name,
                account_kind,
                ..
            }) => {
                *author_name = "Chưa xác nhận được tác giả".into();
                *account_kind = None;
            }
            Self::Control(_) => {}
        }
    }

    pub(crate) fn carries_linked_attribution(&self) -> bool {
        match self {
            Self::Works(list) => list.works.iter().any(|card| {
                card.author
                    .as_ref()
                    .is_some_and(AuthorProjection::is_linked)
            }),
            Self::Publication(publication) => publication
                .author
                .as_ref()
                .is_some_and(AuthorProjection::is_linked),
            Self::Control(_) => false,
        }
    }

    pub(crate) fn valid_for(&self, key: &PublicKey) -> bool {
        match (key, self) {
            (PublicKey::Works(_), Self::Works(list)) => {
                let mut ids = std::collections::BTreeSet::new();
                list.works.iter().all(|w| ids.insert(&w.work_id))
            }
            (PublicKey::Reader(id), Self::Publication(p)) => id == &p.work_id,
            (
                PublicKey::Reader(id),
                Self::Control(
                    ReaderResponse::Hidden { work_id }
                    | ReaderResponse::AuthorDeleted { work_id }
                    | ReaderResponse::ReviewWithdrawn { work_id, .. },
                ),
            ) => id == work_id,
            _ => false,
        }
    }
}

/// READ-02 in-tab RAM retention budget (`WEB-PERF-07 / CHOICE-01 B`): 1 MiB per entry and
/// 2 MiB total. The #237 measurements selected these limits for the retired blocks/lines
/// document. The canonical document (#255) retains one source string, so its weight includes
/// exact UTF-8 source bytes (including NFD and line endings), without per-line allocations.
/// Historical clone/heap measurements do not describe this representation. Independent of the
/// disabled disk quota; this is a deterministic proxy, never host RSS or GPU memory.
pub const READ_CACHE_BUDGET: RetentionBudget = RetentionBudget {
    max_total_bytes: Some(2 * 1024 * 1024),
    max_entry_bytes: Some(1024 * 1024),
};

/// Zero-allocation deterministic UTF-8 + structural container weight proxy for optional
/// `SnapshotCache` retention accounting. Active views and in-flight buffers are outside this sum.
#[must_use]
pub fn snapshot_weight_bytes(snapshot: &Snapshot) -> usize {
    fn opt_str_len(s: &Option<String>) -> usize {
        s.as_ref().map_or(0, String::len)
    }
    fn author_bytes(author: &AuthorProjection) -> usize {
        80usize.saturating_add(match author {
            AuthorProjection::Linked(author) => author
                .pen_name
                .len()
                .saturating_add(author.handle.len())
                .saturating_add(author.href.len())
                .saturating_add(author.avatar.as_ref().map_or(0, |avatar| {
                    72usize
                        .saturating_add(avatar.id.len())
                        .saturating_add(avatar.url_128.len())
                        .saturating_add(avatar.url_256.len())
                })),
            AuthorProjection::Deleted { label } | AuthorProjection::Unavailable { label, .. } => {
                label.len()
            }
            AuthorProjection::Unsupported => 0,
        })
    }
    fn public_tag_bytes(t: &PublicTagDto) -> usize {
        64usize
            .saturating_add(t.tag_id.len())
            .saturating_add(t.facet.len())
            .saturating_add(t.label.len())
            .saturating_add(t.slug.len())
    }
    fn tag_dto_bytes(t: &TagDto) -> usize {
        let refs = t
            .successor
            .iter()
            .chain(&t.parent)
            .fold(0usize, |bytes, s| {
                bytes
                    .saturating_add(48)
                    .saturating_add(s.tag_id.len())
                    .saturating_add(s.label.len())
                    .saturating_add(s.slug.len())
            });
        128usize
            .saturating_add(t.tag_id.len())
            .saturating_add(t.facet.len())
            .saturating_add(t.label.len())
            .saturating_add(t.slug.len())
            .saturating_add(opt_str_len(&t.description))
            .saturating_add(t.status.len())
            .saturating_add(refs)
    }

    match snapshot {
        Snapshot::Works(list) => {
            let mut bytes = 64usize
                .saturating_add(opt_str_len(&list.filters.q))
                .saturating_add(opt_str_len(&list.next_cursor));
            for filter in &list.filters.tags {
                bytes = bytes
                    .saturating_add(64)
                    .saturating_add(filter.requested.len())
                    .saturating_add(filter.resolution.len())
                    .saturating_add(filter.tag.as_ref().map_or(0, tag_dto_bytes));
            }
            for card in &list.works {
                bytes = bytes
                    .saturating_add(128)
                    .saturating_add(card.work_id.len())
                    .saturating_add(card.title.len())
                    .saturating_add(opt_str_len(&card.excerpt))
                    .saturating_add(card.author_display_name.len())
                    .saturating_add(card.author.as_ref().map_or(0, author_bytes))
                    .saturating_add(card.published_at.len())
                    .saturating_add(opt_str_len(&card.first_published_at));
                if let Some(stats) = &card.stats {
                    bytes = bytes.saturating_add(32);
                    if let Some(views) = &stats.views {
                        bytes = bytes
                            .saturating_add(32)
                            .saturating_add(opt_str_len(&views.counted_since));
                    }
                }
                for tag in card.tags.iter().chain(&card.child_tags) {
                    bytes = bytes.saturating_add(public_tag_bytes(tag));
                }
            }
            bytes
        }
        Snapshot::Publication(pub_) => {
            let mut bytes = 256usize
                .saturating_add(pub_.work_id.len())
                .saturating_add(pub_.revision_id.len())
                .saturating_add(pub_.title.len())
                .saturating_add(pub_.author_display_name.len())
                .saturating_add(pub_.author.as_ref().map_or(0, author_bytes))
                .saturating_add(pub_.published_at.len());
            for link in &pub_.images {
                bytes = bytes
                    .saturating_add(128)
                    .saturating_add(link.asset_id.len())
                    .saturating_add(link.image.as_ref().map_or(0, |image| image.mime.len()));
            }
            for tag in pub_.tags.iter().chain(&pub_.child_tags) {
                bytes = bytes.saturating_add(public_tag_bytes(tag));
            }
            // One String plus allocator header; format is an inline enum, covered by the base.
            bytes
                .saturating_add(28)
                .saturating_add(pub_.document.source.len())
        }
        Snapshot::Control(_) => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{DocumentDto, DocumentFormatDto, WorkFilters};

    fn card(id: &str) -> WorkCard {
        WorkCard {
            work_id: id.into(),
            title: format!("Title {id}"),
            excerpt: None,
            author_display_name: "Author".into(),
            author: None,
            published_at: "2026-11-15T00:00:00Z".into(),
            first_published_at: None,
            child_tags: vec![],
            tags: vec![],
            stats: None,
        }
    }

    fn publication(id: &str, source: &str) -> Publication {
        Publication {
            images: Box::default(),
            work_id: id.into(),
            revision_id: "rev-1".into(),
            title: id.into(),
            author_display_name: "Tác giả".into(),
            author: None,
            published_at: "2026-11-17T00:00:00Z".into(),
            document: DocumentDto {
                format: DocumentFormatDto::Default,
                source: source.into(),
            },
            child_tags: vec![],
            tags: vec![],
        }
    }

    #[test]
    fn key_paths_and_snapshot_validation_enforce_scope_identity() {
        let query = ExploreQuery::new("mưa".into(), vec!["tho".into()], Some("c1".into()));
        let works_key = PublicKey::Works(query.clone());
        assert_eq!(works_key.path(), query.api_path());
        assert_eq!(
            PublicKey::Reader("w1".into()).path(),
            "/api/v1/works/w1/reader"
        );

        let valid_list = Snapshot::Works(WorkList {
            works: vec![card("w1"), card("w2")],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        });
        assert!(valid_list.valid_for(&works_key));
        assert!(!valid_list.valid_for(&PublicKey::Reader("w1".into())));

        let dup_list = Snapshot::Works(WorkList {
            works: vec![card("w1"), card("w1")],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        });
        assert!(!dup_list.valid_for(&works_key));

        let pub_snap = Snapshot::Publication(publication("w1", "Nội dung"));
        assert!(pub_snap.valid_for(&PublicKey::Reader("w1".into())));
        assert!(!pub_snap.valid_for(&PublicKey::Reader("w2".into())));
        assert!(!pub_snap.valid_for(&works_key));

        let control = ReaderResponse::Hidden {
            work_id: "w1".into(),
        };
        let control_snap = reader_snapshot(control.clone());
        assert!(control_snap.valid_for(&PublicKey::Reader("w1".into())));
        assert!(!control_snap.valid_for(&PublicKey::Reader("w2".into())));
        assert_eq!(snapshot_reader(&control_snap), Some(control));
        assert_eq!(snapshot_weight_bytes(&control_snap), 0);
    }

    #[test]
    fn child_tag_bytes_count_towards_retention_on_both_endpoints() {
        let tag = PublicTagDto {
            tag_id: "id".into(),
            facet: "theme".into(),
            slug: "tho".into(),
            label: "ơ".repeat(512 * 1024),
        };
        let mut work = card("w1");
        work.child_tags.push(tag.clone());
        let mut body = publication("w1", "x");
        body.child_tags.push(tag);
        let list = WorkList {
            works: vec![work],
            filters: WorkFilters {
                q: None,
                tags: vec![],
            },
            next_cursor: None,
        };
        for snapshot in [Snapshot::Works(list), Snapshot::Publication(body)] {
            assert!(snapshot_weight_bytes(&snapshot) > READ_CACHE_BUDGET.max_entry_bytes.unwrap());
        }
    }
}
