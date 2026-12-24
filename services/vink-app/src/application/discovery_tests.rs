//! Application wiring of public discovery (TAG-PR-04, #98). `Scripted` returns fixed facts and
//! records each request; `NoStore` panics on any call. They prove validation order, the use of
//! the real pure rules (slug resolution, `filter_tags`, `public_tags`, scope, page cut) and
//! error mapping. They prove nothing about SQL visibility, snapshots or plans: the PostgreSQL
//! tests (`tests/postgres/discovery.rs`) do.
use std::sync::Mutex;

use time::macros::datetime;
use uuid::Uuid;

use super::catalog::TagResolution;
use super::discovery::{AppliedFilter, DiscoverWorks, DiscoveryError, DiscoveryInput, WorkPage};
use super::ports::{
    DiscoveryFacts, DiscoveryRequest, PublicCardFacts, PublicationFacts, PublicationStore,
    ReaderWorkFacts, SlugFacts, StoreError,
};
use super::*;
use crate::domain::discovery::{
    CursorError, DiscoveryCursor, FilterError, PagePosition, PageSizeError, SearchScope,
    WorkQueryError,
};
use crate::domain::ids::RevisionId;
use crate::domain::ids::TagId;
use crate::domain::taxonomy::{
    CatalogTag, MetadataSnapshot, Override, OverrideAction, SearchKey, SlugHolder, SlugKind,
    TagFacet, TagLabel, TagSlug, TagStatus, WorkTags,
};

fn tag_id(n: u128) -> TagId {
    TagId::from_uuid(Uuid::from_u128(n))
}

fn row(n: u128, facet: TagFacet, label: &str, status: TagStatus) -> CatalogTag {
    let label = TagLabel::parse(label).unwrap();
    CatalogTag::restore(tag_id(n), facet, label.clone(), label.slug(), None, status).unwrap()
}

const TAN_VAN: u128 = 1;
const KY_UC: u128 = 11;
const GIA_DINH: u128 = 12;
const DO_THI: u128 = 13;
const MUA: u128 = 14;

fn catalog() -> Vec<CatalogTag> {
    vec![
        row(TAN_VAN, TagFacet::Form, "Tản văn", TagStatus::Active),
        row(KY_UC, TagFacet::Theme, "Ký ức", TagStatus::Active),
        row(GIA_DINH, TagFacet::Theme, "Gia đình", TagStatus::Active),
        row(
            DO_THI,
            TagFacet::Theme,
            "Đô thị",
            TagStatus::Retired {
                successor: Some(tag_id(MUA)),
            },
        ),
        row(MUA, TagFacet::Theme, "Mùa", TagStatus::Active),
    ]
}

fn tag(n: u128) -> CatalogTag {
    catalog().into_iter().find(|t| t.id() == tag_id(n)).unwrap()
}

fn work(n: u128) -> WorkId {
    WorkId::from_uuid(Uuid::from_u128(
        0x3333_0000_0000_4000_8000_0000_0000_0000 | n,
    ))
}

const NEWEST: OffsetDateTime = datetime!(2026-11-08 12:00:00 UTC);

/// Works newest first, one minute apart.
fn card(n: u128, snapshot: Option<MetadataSnapshot>) -> PublicCardFacts {
    PublicCardFacts {
        work_id: work(n),
        title: Title::parse(&format!("Bài {n}")).unwrap(),
        excerpt: Some(format!("Trích đoạn mẫu {n}")),
        author: "Tác giả".into(),
        published_at: NEWEST - time::Duration::minutes(n as i64),
        first_published_at: None,
        snapshot,
        overrides: vec![],
        stats: None,
    }
}

fn snapshot(form: Option<u128>, themes: &[u128]) -> MetadataSnapshot {
    MetadataSnapshot::capture(
        WorkTags::restore(
            form.map(tag_id),
            themes.iter().copied().map(tag_id).collect(),
        )
        .unwrap(),
    )
}

fn canonical(n: u128) -> SlugFacts {
    let tag = tag(n);
    SlugFacts {
        holder: Some(SlugHolder {
            tag: tag.id(),
            kind: SlugKind::Canonical,
        }),
        tag: Some(tag),
        successor: None,
        end: None,
        parent: None,
    }
}

fn alias_of(n: u128) -> SlugFacts {
    SlugFacts {
        holder: Some(SlugHolder {
            tag: tag_id(n),
            kind: SlugKind::Alias,
        }),
        ..canonical(n)
    }
}

fn retired_with_successor() -> SlugFacts {
    SlugFacts {
        successor: Some(tag(MUA)),
        end: None,
        parent: None,
        ..canonical(DO_THI)
    }
}

fn unknown() -> SlugFacts {
    SlugFacts {
        holder: None,
        tag: None,
        successor: None,
        end: None,
        parent: None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seen {
    query: Option<String>,
    slugs: Vec<String>,
    after: Option<PagePosition>,
    fetch: usize,
}

struct Scripted {
    answer: Result<DiscoveryFacts, StoreError>,
    seen: Mutex<Vec<Seen>>,
}

impl Scripted {
    fn new(answer: Result<DiscoveryFacts, StoreError>) -> Vink<Self> {
        Vink::new(Self {
            answer,
            seen: Mutex::new(Vec::new()),
        })
    }

    fn facts(filters: Vec<SlugFacts>, works: Vec<PublicCardFacts>) -> Vink<Self> {
        Self::new(Ok(DiscoveryFacts {
            query_key: None,
            filters,
            works,
            catalog: catalog(),
        }))
    }
}

impl PublicationStore for Scripted {
    async fn discover_works(
        &self,
        request: &DiscoveryRequest<'_>,
    ) -> Result<DiscoveryFacts, StoreError> {
        // The queries in these wiring tests have the same key in Rust and PostgreSQL.
        let key = request
            .query
            .map(|q| SearchKey::of(q.text()).as_str().to_owned());
        self.seen.lock().unwrap().push(Seen {
            query: key.clone(),
            slugs: request
                .filter
                .slugs()
                .iter()
                .map(|s| s.as_str().to_owned())
                .collect(),
            after: request.after,
            fetch: request.size.fetch(),
        });
        self.answer.clone().map(|mut facts| {
            facts.query_key = key;
            facts
        })
    }

    async fn publication(&self, _: WorkId) -> Result<Option<PublicationFacts>, StoreError> {
        panic!("discovery must not read a single publication")
    }

    async fn reader_work(&self, _: WorkId) -> Result<Option<ReaderWorkFacts>, StoreError> {
        panic!("discovery must not read a single reader work")
    }
}

struct NoStore;

impl PublicationStore for NoStore {
    async fn discover_works(&self, _: &DiscoveryRequest<'_>) -> Result<DiscoveryFacts, StoreError> {
        panic!("invalid input must not reach the store")
    }

    async fn publication(&self, _: WorkId) -> Result<Option<PublicationFacts>, StoreError> {
        panic!("invalid input must not reach the store")
    }

    async fn reader_work(&self, _: WorkId) -> Result<Option<ReaderWorkFacts>, StoreError> {
        panic!("invalid input must not reach the store")
    }
}

fn search(
    q: Option<&str>,
    tags: &[&str],
    limit: Option<&str>,
    cursor: Option<&str>,
) -> DiscoverWorks {
    DiscoverWorks {
        query: q.map(Into::into),
        tags: tags.iter().map(|t| (*t).into()).collect(),
        limit: limit.map(Into::into),
        cursor: cursor.map(Into::into),
    }
}

fn ids(page: &WorkPage) -> Vec<WorkId> {
    page.works.iter().map(|w| w.work_id).collect()
}

#[tokio::test]
async fn invalid_input_is_refused_before_any_read_in_a_fixed_order() {
    let vink = Vink::new(NoStore);
    let too_many = ["a", "b", "c", "d", "e"];
    let cases: Vec<(DiscoverWorks, DiscoveryInput)> = vec![
        (
            search(Some("!!!"), &["ký--ức"], Some("0"), Some("zz")),
            DiscoveryInput::Query(WorkQueryError::NoLetterOrDigit),
        ),
        (
            search(Some(&"a".repeat(101)), &[], None, None),
            DiscoveryInput::Query(WorkQueryError::TooLong),
        ),
        (
            search(Some("mưa"), &["ký--ức"], Some("0"), Some("zz")),
            DiscoveryInput::Tag(FilterError::Malformed),
        ),
        (
            search(None, &too_many, None, None),
            DiscoveryInput::Tag(FilterError::TooMany),
        ),
        (
            search(None, &["ký-ức"], Some("0"), Some("zz")),
            DiscoveryInput::Limit(PageSizeError::OutOfRange),
        ),
        (
            search(None, &[], Some("25"), None),
            DiscoveryInput::Limit(PageSizeError::OutOfRange),
        ),
        (
            search(None, &[], Some("12.0"), None),
            DiscoveryInput::Limit(PageSizeError::OutOfRange),
        ),
        (
            search(None, &[], Some(" 3"), None),
            DiscoveryInput::Limit(PageSizeError::OutOfRange),
        ),
        (
            search(None, &[], Some("3"), Some("zz")),
            DiscoveryInput::Cursor(CursorError::Malformed),
        ),
    ];
    for (input, expected) in cases {
        let field = expected.field();
        assert_eq!(
            vink.discover_works(input.clone()).await,
            Err(DiscoveryError::Invalid(expected)),
            "{input:?}"
        );
        assert!(["q", "tag", "limit", "cursor"].contains(&field));
    }
}

#[tokio::test]
async fn blank_parameters_are_absent_and_the_default_page_is_the_home_page() {
    let vink = Scripted::facts(vec![], vec![card(1, None)]);
    let page = vink
        .discover_works(search(Some("  "), &["", " "], Some(""), Some(" ")))
        .await
        .unwrap();
    assert_eq!(page.query, None);
    assert!(page.filters.is_empty());
    assert_eq!(ids(&page), [work(1)]);
    assert!(page.next.is_none());
    assert!(page.works[0].tags.is_empty(), "published without metadata");
    let seen = vink.store().seen.lock().unwrap().clone();
    assert_eq!(
        seen,
        [Seen {
            query: None,
            slugs: vec![],
            after: None,
            fetch: 13,
        }]
    );
}

#[tokio::test]
async fn a_page_is_cut_with_a_cursor_bound_to_the_canonical_search() {
    let rows: Vec<PublicCardFacts> = (1..=4)
        .map(|n| card(n, Some(snapshot(None, &[KY_UC]))))
        .collect();
    let vink = Scripted::facts(vec![alias_of(KY_UC)], rows.clone());
    let page = vink
        .discover_works(search(Some("Mưa"), &["hồi-ức"], Some("3"), None))
        .await
        .unwrap();
    assert_eq!(ids(&page), [work(1), work(2), work(3)]);
    let next = page.next.expect("a fourth row was read");
    assert_eq!(
        next.after(),
        PagePosition {
            published_at: rows[2].published_at,
            work_id: work(3)
        }
    );
    assert_eq!(
        next.scope(),
        SearchScope::of(Some("mua"), &[tag_id(KY_UC)]),
        "alias resolved before the scope; accents folded"
    );
    assert_eq!(
        page.filters,
        [AppliedFilter {
            requested: TagSlug::parse("hồi-ức").unwrap(),
            resolution: Some(TagResolution::Redirect(tag(KY_UC))),
            parent: None,
        }]
    );
    assert_eq!(
        page.query.as_deref(),
        Some("Mưa"),
        "query text kept as typed"
    );

    // The canonical slug and another spelling of the query continue the same list.
    let wire = next.encode();
    let vink = Scripted::facts(vec![canonical(KY_UC)], rows[3..].to_vec());
    let page = vink
        .discover_works(search(Some("MUA"), &["ký-ức"], Some("3"), Some(&wire)))
        .await
        .unwrap();
    assert_eq!(ids(&page), [work(4)]);
    assert!(page.next.is_none());
    assert_eq!(
        vink.store().seen.lock().unwrap()[0].after,
        Some(next.after())
    );

    // Another query or another tag set refuses the cursor instead of applying it elsewhere.
    for (q, tags, filters) in [
        (Some("mưa hè"), vec!["ký-ức"], vec![canonical(KY_UC)]),
        (Some("mưa"), vec![], vec![]),
        (None, vec!["ký-ức"], vec![canonical(KY_UC)]),
        (
            Some("mưa"),
            vec!["ký-ức", "gia-đình"],
            vec![canonical(KY_UC), canonical(GIA_DINH)],
        ),
    ] {
        let vink = Scripted::facts(filters, rows[3..].to_vec());
        assert_eq!(
            vink.discover_works(search(q, &tags, Some("3"), Some(&wire)))
                .await,
            Err(DiscoveryError::Invalid(DiscoveryInput::CursorScope)),
            "{q:?} {tags:?}"
        );
    }
}

#[tokio::test]
async fn unknown_or_retired_filters_match_nothing_and_say_why() {
    for (facts, expected) in [
        (unknown(), None),
        (
            retired_with_successor(),
            Some(TagResolution::Retired {
                tag: tag(DO_THI),
                successor: Some(tag(MUA)),
            }),
        ),
    ] {
        let vink = Scripted::facts(vec![canonical(KY_UC), facts], vec![]);
        let cursor = DiscoveryCursor::new(
            PagePosition {
                published_at: NEWEST,
                work_id: work(9),
            },
            SearchScope::of(None, &[]),
        )
        .encode();
        // A cursor cannot make an impossible filter match; the page is empty and final.
        let page = vink
            .discover_works(search(None, &["ký-ức", "đô-thị"], None, Some(&cursor)))
            .await
            .unwrap();
        assert!(page.works.is_empty() && page.next.is_none());
        assert_eq!(page.filters[1].resolution, expected);
        assert_eq!(
            page.filters[0].resolution,
            Some(TagResolution::Canonical(tag(KY_UC)))
        );
    }
    // Rows for an impossible filter mean the adapter disagreed with the rule.
    let vink = Scripted::facts(vec![unknown()], vec![card(1, None)]);
    assert_eq!(
        vink.discover_works(search(None, &["không-có"], None, None))
            .await,
        Err(DiscoveryError::Internal)
    );
}

#[tokio::test]
async fn cards_show_active_tags_in_snapshot_order_and_corruption_is_not_empty() {
    let vink = Scripted::facts(
        vec![],
        vec![card(
            1,
            Some(snapshot(Some(TAN_VAN), &[GIA_DINH, DO_THI, KY_UC])),
        )],
    );
    let page = vink.discover_works(DiscoverWorks::default()).await.unwrap();
    let shown: Vec<TagId> = page.works[0].tags.iter().map(CatalogTag::id).collect();
    assert_eq!(
        shown,
        [tag_id(TAN_VAN), tag_id(GIA_DINH), tag_id(KY_UC)],
        "retired Đô thị stays in the snapshot but is not shown"
    );

    for broken in [
        // A snapshot tag without its catalog row.
        DiscoveryFacts {
            query_key: None,
            filters: vec![],
            works: vec![card(1, Some(snapshot(None, &[99])))],
            catalog: catalog(),
        },
        // One slug fact for two requested slugs.
        DiscoveryFacts {
            query_key: None,
            filters: vec![canonical(KY_UC)],
            works: vec![],
            catalog: catalog(),
        },
        // A holder that names another tag than the row read for it.
        DiscoveryFacts {
            query_key: None,
            filters: vec![
                SlugFacts {
                    tag: Some(tag(MUA)),
                    ..canonical(KY_UC)
                },
                canonical(GIA_DINH),
            ],
            works: vec![],
            catalog: catalog(),
        },
    ] {
        let tags = if broken.filters.is_empty() {
            vec![]
        } else {
            vec!["ký-ức", "gia-đình"]
        };
        let vink = Scripted::new(Ok(broken));
        assert_eq!(
            vink.discover_works(search(None, &tags, None, None)).await,
            Err(DiscoveryError::Internal)
        );
    }
}

#[tokio::test]
async fn outages_and_integrity_errors_are_never_an_empty_page() {
    for (error, expected) in [
        (
            StoreError::Unavailable("down".into()),
            DiscoveryError::Unavailable,
        ),
        (
            StoreError::Integrity("bad".into()),
            DiscoveryError::Internal,
        ),
    ] {
        let vink = Scripted::new(Err(error));
        assert_eq!(
            vink.discover_works(DiscoverWorks::default()).await,
            Err(expected)
        );
    }
}

// Taxonomy V2 (#737): child chips of the served revision.

const TINH_ME: u128 = 21;
const ANH_EM: u128 = 22;
const ONG_BA: u128 = 23;
const CHI_GAI: u128 = 24;
const EM_UT: u128 = 25;
const NHA_CU: u128 = 26;
const BEP_LUA: u128 = 27;

fn child(n: u128, label: &str, status: TagStatus) -> CatalogTag {
    row(n, TagFacet::Theme, label, status)
        .under(tag_id(GIA_DINH))
        .unwrap()
}

/// The V1 catalog plus children of Gia đình: one merged into Tình mẹ, one retired.
fn tree_catalog() -> Vec<CatalogTag> {
    let mut rows = catalog();
    rows.extend([
        child(TINH_ME, "Tình mẹ", TagStatus::Active),
        child(ANH_EM, "Anh em", TagStatus::Active),
        child(ONG_BA, "Ông bà", TagStatus::Active),
        child(CHI_GAI, "Chị gái", TagStatus::Active),
        child(EM_UT, "Em út", TagStatus::Active),
        child(
            NHA_CU,
            "Nhà cũ",
            TagStatus::Merged {
                into: tag_id(TINH_ME),
            },
        ),
        child(BEP_LUA, "Bếp lửa", TagStatus::Retired { successor: None }),
    ]);
    rows
}

fn add(n: u128) -> Override {
    Override {
        tag: tag_id(n),
        action: OverrideAction::Add,
    }
}

fn exclude(n: u128) -> Override {
    Override {
        tag: tag_id(n),
        action: OverrideAction::Exclude,
    }
}

/// Five Admin children, a retired one, and an exclusion that a merge made collide with Tình mẹ.
fn admin_overrides() -> Vec<Override> {
    vec![
        add(TINH_ME),
        add(ANH_EM),
        add(ONG_BA),
        add(CHI_GAI),
        add(EM_UT),
        add(BEP_LUA),
        exclude(NHA_CU),
    ]
}

fn slugs(tags: &[CatalogTag]) -> Vec<&str> {
    tags.iter().map(|t| t.slug().as_str()).collect()
}

struct OnePublication(PublicationFacts);

impl PublicationStore for OnePublication {
    async fn discover_works(&self, _: &DiscoveryRequest<'_>) -> Result<DiscoveryFacts, StoreError> {
        panic!("a publication read never searches")
    }

    async fn publication(&self, _: WorkId) -> Result<Option<PublicationFacts>, StoreError> {
        Ok(Some(self.0.clone()))
    }

    async fn reader_work(&self, _: WorkId) -> Result<Option<ReaderWorkFacts>, StoreError> {
        Ok(Some(ReaderWorkFacts::Published(self.0.clone())))
    }
}

fn publication_facts(overrides: Vec<Override>, catalog: Vec<CatalogTag>) -> PublicationFacts {
    use crate::domain::document::{Document, DocumentFormat, TitledDocument};
    let document = Document::new(DocumentFormat::Default, "Bếp lửa chiều đông.").unwrap();
    PublicationFacts {
        images: Vec::new(),
        work_id: work(1),
        revision_id: RevisionId::from_uuid(Uuid::from_u128(71)),
        content: TitledDocument::author(document, Some("Bếp lửa")).unwrap(),
        author: "Tác giả".into(),
        published_at: NEWEST,
        snapshot: Some(snapshot(Some(TAN_VAN), &[KY_UC])),
        overrides,
        catalog,
    }
}

#[tokio::test]
async fn child_chips_are_effective_canonical_children_three_in_catalog_order() {
    let mut chips = card(1, Some(snapshot(Some(TAN_VAN), &[KY_UC])));
    chips.overrides = admin_overrides();
    let plain = card(2, None);
    let vink = Scripted::new(Ok(DiscoveryFacts {
        query_key: None,
        filters: vec![],
        works: vec![chips, plain],
        catalog: tree_catalog(),
    }));
    let page = vink.discover_works(DiscoverWorks::default()).await.unwrap();
    assert_eq!(
        slugs(&page.works[0].tags),
        ["tản-văn", "ký-ức"],
        "the author's choice keeps its field and order"
    );
    // Effective: Anh em, Chị gái, Em út, Ông bà (Tình mẹ excluded through the merged Nhà cũ,
    // Bếp lửa retired). Catalog order folds marks; three chips, no inferred parent.
    assert_eq!(
        slugs(&page.works[0].children),
        ["anh-em", "chị-gái", "em-út"]
    );
    assert!(
        page.works[1].children.is_empty(),
        "no snapshot, no override"
    );

    // The Reader and the publication read use the same projection.
    let store = OnePublication(publication_facts(admin_overrides(), tree_catalog()));
    let vink = Vink::new(store);
    let public = vink.publication(work(1)).await.unwrap();
    assert_eq!(slugs(&public.tags), ["tản-văn", "ký-ức"]);
    assert_eq!(slugs(&public.children), ["anh-em", "chị-gái", "em-út"]);
    let ReaderWork::Published(reader) = vink.reader_work(work(1)).await.unwrap() else {
        panic!("published");
    };
    assert_eq!(reader.children, public.children);
}

#[tokio::test]
async fn an_override_without_its_catalog_rows_is_corruption_not_an_empty_chip_row() {
    let mut broken = card(1, Some(snapshot(None, &[KY_UC])));
    broken.overrides = vec![add(99)];
    let vink = Scripted::new(Ok(DiscoveryFacts {
        query_key: None,
        filters: vec![],
        works: vec![broken],
        catalog: tree_catalog(),
    }));
    assert_eq!(
        vink.discover_works(DiscoverWorks::default()).await,
        Err(DiscoveryError::Internal)
    );
    // A child whose parent row was not read cannot form a tree either.
    let orphan: Vec<CatalogTag> = tree_catalog()
        .into_iter()
        .filter(|t| t.id() != tag_id(GIA_DINH))
        .collect();
    let vink = Vink::new(OnePublication(publication_facts(vec![add(ANH_EM)], orphan)));
    assert_eq!(vink.publication(work(1)).await, Err(ReadError::Internal));
}
