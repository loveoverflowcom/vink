//! Taxonomy V2 discovery (#737) on real PostgreSQL, through the production router: parent/child
//! filters, the exact revision a publication serves, child chips, cursors and validators.
//!
//! Every expected list is written by hand from the fixture below, or computed by a test-local
//! model of that same table (author tags, effective children); neither reads the SQL under test
//! nor calls the core's `classify`. FIXTURES, labelled as in `discovery.rs`: publications are made
//! by SQL (revision, sealed snapshot, pointer). Catalog changes go through the operator path
//! (`change_catalog`) and overrides through the operator use case (`override_revision_tag`), so
//! every schema guard and audit row is the production one.

use std::collections::{BTreeMap, BTreeSet};

use vink_app::application::classification::{ClassificationAuthority, OverrideTag};
use vink_app::domain::discovery::{DiscoveryCursor, PagePosition, SearchScope};
use vink_app::domain::ids::{TagId, WorkId};
use vink_app::domain::taxonomy::{CatalogChange, OverrideKind, TagFacet};

use super::discovery::{
    BASE, GIA_DINH, KY_UC, MUA, Meta, Reply, TAN_VAN, THO, curate, get, label, publish, search,
    setup, tag, withdraw, work,
};
use super::*;

const TINH_ME: TagId = tag(21);
const ANH_EM: TagId = tag(22);
const ONG_BA: TagId = tag(23);
const NHA_CU: TagId = tag(25);
const BEP_LUA: TagId = tag(26);
const TUOI_THO: TagId = tag(31);
const MUA_PHUN: TagId = tag(41);

async fn child(pool: &PgPool, id: TagId, text: &str, parent: TagId) {
    curate(
        pool,
        CatalogChange::Create {
            id,
            facet: TagFacet::Theme,
            label: label(text),
            description: None,
            parent: Some(parent),
        },
    )
    .await;
}

async fn pointed(pool: &PgPool, work: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT revision_id FROM publications WHERE work_id = $1")
        .bind(work)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// One accepted Admin command on the work's pointed revision, through the operator use case.
async fn admin(pool: &PgPool, work: Uuid, kind: OverrideKind, tag: TagId) {
    let revision = pointed(pool, work).await;
    let expected: i64 = sqlx::query_scalar(
        "SELECT coalesce((SELECT version FROM revision_tag_override_heads WHERE revision_id = $1), 1)",
    )
    .bind(revision)
    .fetch_one(pool)
    .await
    .unwrap();
    let request = OverrideTag {
        expected_version: expected,
        work: work.to_string(),
        revision: revision.to_string(),
        tag: tag.to_string(),
        kind,
        reason: "Rà soát nhãn chi tiết".into(),
    }
    .validate()
    .unwrap();
    Vink::new(PgStore::new(pool.clone()))
        .override_revision_tag(ClassificationAuthority::operator(), request)
        .await
        .unwrap();
}

fn ids(reply: &Reply) -> Vec<Uuid> {
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    reply.json()["works"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| Uuid::parse_str(w["work_id"].as_str().unwrap()).unwrap())
        .collect()
}

async fn found(app: &Router, q: Option<&str>, tags: &[&str]) -> Vec<Uuid> {
    ids(&get(app, &search(q, tags, Some(24), None), None).await)
}

/// Follows `next_cursor` page by page; asserts every page is bounded and no work repeats.
async fn walk(app: &Router, tags: &[&str], limit: usize) -> Vec<Uuid> {
    let mut all = Vec::new();
    let mut cursor: Option<String> = None;
    for _ in 0..100 {
        let reply = get(
            app,
            &search(None, tags, Some(limit), cursor.as_deref()),
            None,
        )
        .await;
        let page = ids(&reply);
        assert!(page.len() <= limit);
        all.extend(page);
        match reply.json()["next_cursor"].as_str() {
            None => {
                let distinct: BTreeSet<_> = all.iter().collect();
                assert_eq!(distinct.len(), all.len(), "a work appears once: {all:?}");
                return all;
            }
            Some(next) => cursor = Some(next.to_owned()),
        }
    }
    panic!("pagination did not end");
}

fn slugs(value: &Value) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["slug"].as_str().unwrap().to_owned())
        .collect()
}

/// Author and child slugs of one card in a `200` list.
fn card(reply: &Reply, id: Uuid) -> (Vec<String>, Vec<String>) {
    let json = reply.json();
    let card = json["works"]
        .as_array()
        .unwrap()
        .iter()
        .find(|w| w["work_id"] == id.to_string())
        .unwrap_or_else(|| panic!("{id} not on the page"))
        .clone();
    let children = card.get("child_tags").map_or(Vec::new(), slugs);
    (slugs(&card["tags"]), children)
}

/// The Reader read (`/reader`): `{"status":"published", …publication}` when readable.
async fn reader(app: &Router, id: Uuid) -> (StatusCode, Value) {
    let reply = get(app, &format!("/api/v1/works/{id}/reader"), None).await;
    let body = if reply.status == StatusCode::OK {
        reply.json()
    } else {
        Value::Null
    };
    (reply.status, body)
}

// ------------------------------------------------------------------------------------------
// The library of AC-01: every path a work can match a parent by.
// ------------------------------------------------------------------------------------------

const W1: Uuid = work(101);
const W2: Uuid = work(102);
const W3: Uuid = work(103);
const W4: Uuid = work(104);
const W5: Uuid = work(105);
const W6: Uuid = work(106);
const W7: Uuid = work(107);
const W8: Uuid = work(108);
const W9: Uuid = work(109);
const W10: Uuid = work(110);

/// The fixture as a table, written by hand: (work, public, author tags, effective children after
/// the merge and the retirement below). The test-local model and the hand-written lists agree
/// with it; the SQL never reads it.
fn table() -> Vec<(Uuid, bool, Vec<TagId>, Vec<TagId>)> {
    vec![
        // Three paths to gia-đình: the author's root and two Admin children.
        (W1, true, vec![THO, GIA_DINH], vec![TINH_ME, ANH_EM]),
        (W2, true, vec![TAN_VAN, GIA_DINH], vec![]),
        // Only a child outside the author's roots.
        (W3, true, vec![KY_UC], vec![ONG_BA]),
        // Private: withdrawn after its override.
        (W4, false, vec![GIA_DINH], vec![TINH_ME]),
        // No snapshot, no override.
        (W5, true, vec![], vec![]),
        // An added child later merged into tình-mẹ.
        (W6, true, vec![MUA], vec![TINH_ME]),
        // tình-mẹ added, nhà-cũ excluded; the merge makes them collide and the exclusion wins.
        (W7, true, vec![KY_UC], vec![]),
        // Same instant as W2.
        (W8, true, vec![GIA_DINH], vec![]),
        (W9, true, vec![THO, KY_UC], vec![TUOI_THO]),
        // An added child later retired.
        (W10, true, vec![KY_UC], vec![]),
    ]
}

fn parent_of(tag: TagId) -> Option<TagId> {
    match tag {
        TINH_ME | ANH_EM | ONG_BA | NHA_CU | BEP_LUA => Some(GIA_DINH),
        TUOI_THO => Some(KY_UC),
        MUA_PHUN => Some(MUA),
        _ => None,
    }
}

/// Q12, independently: a work matches a tag when its author chose it, an effective child is it,
/// or an effective child sits under it; filters AND together. Order: newest first, then id.
fn model(filters: &[TagId]) -> Vec<Uuid> {
    let order: BTreeMap<Uuid, i64> = order();
    let mut matching: Vec<Uuid> = table()
        .into_iter()
        .filter(|(_, public, author, children)| {
            *public
                && filters.iter().all(|f| {
                    author.contains(f)
                        || children.contains(f)
                        || children.iter().any(|c| parent_of(*c) == Some(*f))
                })
        })
        .map(|(id, ..)| id)
        .collect();
    matching.sort_by_key(|id| (std::cmp::Reverse(order[id]), *id));
    matching
}

/// Minutes after BASE each work was published (W2 and W8 share an instant).
fn order() -> BTreeMap<Uuid, i64> {
    BTreeMap::from([
        (W1, 10),
        (W2, 9),
        (W3, 8),
        (W4, 7),
        (W5, 6),
        (W6, 5),
        (W7, 4),
        (W8, 9),
        (W9, 3),
        (W10, 2),
    ])
}

async fn library(pool: &PgPool) -> Router {
    let app = setup(pool).await;
    child(pool, TINH_ME, "Tình mẹ", GIA_DINH).await;
    child(pool, ANH_EM, "Anh em", GIA_DINH).await;
    child(pool, ONG_BA, "Ông bà", GIA_DINH).await;
    child(pool, NHA_CU, "Nhà cũ", GIA_DINH).await;
    child(pool, BEP_LUA, "Bếp lửa", GIA_DINH).await;
    child(pool, TUOI_THO, "Tuổi thơ", KY_UC).await;
    child(pool, MUA_PHUN, "Mưa phùn", MUA).await;
    let at = |id: Uuid| BASE + time::Duration::minutes(order()[&id]);
    let author = dev_seed::SAMPLE_AUTHOR;
    for (id, title, meta) in [
        (W1, "Mưa trên phố", Meta::Tags(Some(THO), &[GIA_DINH][..])),
        (
            W2,
            "Bữa cơm chiều",
            Meta::Tags(Some(TAN_VAN), &[GIA_DINH][..]),
        ),
        (W3, "Chiếc ghế mây", Meta::Tags(None, &[KY_UC][..])),
        (W4, "Bản nháp riêng", Meta::Tags(None, &[GIA_DINH][..])),
        (W5, "Không thẻ", Meta::Untagged),
        (W6, "Mái hiên", Meta::Tags(None, &[MUA][..])),
        (W7, "Góc bếp", Meta::Tags(None, &[KY_UC][..])),
        (W8, "Ngày giỗ", Meta::Tags(None, &[GIA_DINH][..])),
        (W9, "Mưa đầu mùa", Meta::Tags(Some(THO), &[KY_UC][..])),
        (W10, "Lửa hồng", Meta::Tags(None, &[KY_UC][..])),
    ] {
        publish(pool, id, author, title, at(id), meta).await;
    }
    use OverrideKind::{Add, Exclude};
    for (id, kind, tag) in [
        (W1, Add, TINH_ME),
        (W1, Add, ANH_EM),
        (W3, Add, ONG_BA),
        (W4, Add, TINH_ME),
        (W6, Add, NHA_CU),
        (W7, Add, TINH_ME),
        (W7, Exclude, NHA_CU),
        (W9, Add, TUOI_THO),
        (W10, Add, BEP_LUA),
    ] {
        admin(pool, id, kind, tag).await;
    }
    withdraw(pool, W4).await;
    curate(
        pool,
        CatalogChange::Merge {
            source: NHA_CU,
            target: TINH_ME,
        },
    )
    .await;
    curate(
        pool,
        CatalogChange::Retire {
            id: BEP_LUA,
            successor: None,
        },
    )
    .await;
    app
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn parents_match_directly_or_through_children_and_every_work_appears_once(pool: PgPool) {
    let app = library(&pool).await;

    // Hand-written lists (newest first; W2 and W8 tie on time, so the smaller id first).
    let (w2, w8) = if W2 < W8 { (W2, W8) } else { (W8, W2) };
    assert_eq!(
        found(&app, None, &["gia-đình"]).await,
        [W1, w2, w8, W3, W6],
        "direct ∪ through children; W4 private, W7 excluded, W10 retired child"
    );
    assert_eq!(found(&app, None, &["tình-mẹ"]).await, [W1, W6]);
    // A merged slug filters by its target: a redirect, the same list and the same cursor scope.
    let merged = get(&app, &search(None, &["nhà-cũ"], Some(24), None), None).await;
    assert_eq!(ids(&merged), [W1, W6]);
    assert_eq!(
        merged.json()["filters"]["tags"][0]["resolution"],
        "redirect"
    );
    assert_eq!(
        merged.json()["filters"]["tags"][0]["tag"]["slug"],
        "tình-mẹ"
    );
    // A child filter echoes its root, so a deep link can open the right branch.
    assert_eq!(
        merged.json()["filters"]["tags"][0]["tag"]["parent"]["slug"],
        "gia-đình"
    );
    // Parent + its own child = the child; two siblings need both; a child outside the author's
    // roots still selects the parent; form, q and tags AND together.
    assert_eq!(found(&app, None, &["gia-đình", "tình-mẹ"]).await, [W1, W6]);
    assert_eq!(found(&app, None, &["tình-mẹ", "anh-em"]).await, [W1]);
    assert_eq!(found(&app, None, &["ông-bà"]).await, [W3]);
    assert_eq!(found(&app, Some("mưa"), &["thơ", "gia-đình"]).await, [W1]);
    assert_eq!(found(&app, Some("mua"), &["thơ"]).await, [W1, W9]);
    assert_eq!(
        found(&app, None, &["ký-ức"]).await,
        [W3, W7, W9, W10],
        "author roots; a child of ký-ức adds nothing new"
    );
    assert_eq!(found(&app, None, &["hồi-ức", "tuổi-thơ"]).await, [W9]);
    assert_eq!(found(&app, None, &["mùa"]).await, [W6]);
    assert!(found(&app, None, &["mưa-phùn"]).await.is_empty());
    // A retired child matches nothing and says so.
    let retired = get(&app, &search(None, &["bếp-lửa"], None, None), None).await;
    assert!(ids(&retired).is_empty());
    assert_eq!(
        retired.json()["filters"]["tags"][0]["resolution"],
        "retired"
    );

    // Page 2 and beyond: the same list in bounded pages, no work twice or lost.
    for limit in [1, 2, 3] {
        assert_eq!(
            walk(&app, &["gia-đình"], limit).await,
            [W1, w2, w8, W3, W6],
            "limit {limit}"
        );
    }

    // The independent model over every active tag, alone and in pairs.
    let tags: [(TagId, &str); 11] = [
        (TAN_VAN, "tản-văn"),
        (THO, "thơ"),
        (KY_UC, "ký-ức"),
        (GIA_DINH, "gia-đình"),
        (MUA, "mùa"),
        (TINH_ME, "tình-mẹ"),
        (ANH_EM, "anh-em"),
        (ONG_BA, "ông-bà"),
        (TUOI_THO, "tuổi-thơ"),
        (MUA_PHUN, "mưa-phùn"),
        (NHA_CU, "nhà-cũ"),
    ];
    let canonical = |id: TagId| if id == NHA_CU { TINH_ME } else { id };
    for (a, slug_a) in tags {
        assert_eq!(
            found(&app, None, &[slug_a]).await,
            model(&[canonical(a)]),
            "{slug_a}"
        );
        for (b, slug_b) in tags {
            assert_eq!(
                walk(&app, &[slug_a, slug_b], 2).await,
                model(&[canonical(a), canonical(b)]),
                "{slug_a} + {slug_b}"
            );
        }
    }

    // Running the same search twice reads the same canonical set (read-time join, no state).
    assert_eq!(
        found(&app, None, &["gia-đình"]).await,
        found(&app, None, &["gia-đình"]).await
    );
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn author_tags_keep_their_field_and_child_chips_are_three_in_catalog_order(pool: PgPool) {
    let app = library(&pool).await;
    let page = get(&app, &search(None, &["gia-đình"], Some(24), None), None).await;
    assert_eq!(
        card(&page, W1),
        (
            vec!["thơ".to_owned(), "gia-đình".to_owned()],
            vec!["anh-em".to_owned(), "tình-mẹ".to_owned()]
        ),
        "author part unchanged; chips in catalog order, no inferred parent"
    );
    assert_eq!(
        card(&page, W2),
        (vec!["tản-văn".to_owned(), "gia-đình".to_owned()], vec![]),
        "no child: the field is absent, as in V1"
    );
    assert!(
        page.json()["works"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["work_id"] == W2.to_string())
            .unwrap()
            .get("child_tags")
            .is_none()
    );
    assert_eq!(card(&page, W6).1, ["tình-mẹ"], "the merge target, once");
    assert_eq!(card(&page, W3).1, ["ông-bà"]);

    // More than five Admin children (Q17): three chips, every one still filters.
    let extra: Vec<(TagId, &str)> = vec![
        (tag(51), "Chị gái"),
        (tag(52), "Bà nội"),
        (tag(53), "Cha con"),
        (tag(54), "Ấm áp"),
    ];
    for (id, text) in &extra {
        child(&pool, *id, text, GIA_DINH).await;
        admin(&pool, W2, OverrideKind::Add, *id).await;
    }
    admin(&pool, W2, OverrideKind::Add, TINH_ME).await;
    admin(&pool, W2, OverrideKind::Add, ONG_BA).await;
    let page = get(&app, &search(None, &[], Some(24), None), None).await;
    // Catalog order folds marks: ấm-áp (am ap), bà-nội (ba noi), cha-con, chị-gái, ông-bà, tình-mẹ.
    assert_eq!(card(&page, W2).1, ["ấm-áp", "bà-nội", "cha-con"]);
    for slug in ["ấm-áp", "bà-nội", "cha-con", "chị-gái", "ông-bà", "tình-mẹ"] {
        assert!(
            found(&app, None, &[slug]).await.contains(&W2),
            "{slug} filters W2"
        );
    }
    let (status, body) = reader(&app, W2).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "published");
    assert_eq!(slugs(&body["tags"]), ["tản-văn", "gia-đình"]);
    assert_eq!(slugs(&body["child_tags"]), ["ấm-áp", "bà-nội", "cha-con"]);
    let publication = get(&app, &format!("/api/v1/works/{W2}/publication"), None).await;
    assert_eq!(publication.status, StatusCode::OK);
    let body = publication.json();
    assert_eq!(slugs(&body["child_tags"]), ["ấm-áp", "bà-nội", "cha-con"]);

    // The V1 Web decoder still reads both answers.
    let list: vink_web::contract::WorkList = serde_json::from_slice(&page.body).unwrap();
    assert!(list.works.iter().any(|w| w.work_id == W2.to_string()));
    let publication: vink_web::contract::Publication = serde_json::from_value(body).unwrap();
    assert_eq!(publication.tags.len(), 2);
}

// ------------------------------------------------------------------------------------------
// AC-02: only the revision a publication serves contributes, and changes are seen whole.
// ------------------------------------------------------------------------------------------

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn only_the_served_revision_classifies_and_pointer_moves_switch_list_and_reader(
    pool: PgPool,
) {
    let app = library(&pool).await;
    let r1 = pointed(&pool, W9).await;
    let s1: Uuid =
        sqlx::query_scalar("SELECT metadata_snapshot_id FROM publications WHERE work_id = $1")
            .bind(W9)
            .fetch_one(&pool)
            .await
            .unwrap();
    // R2: a new revision with another author choice; the pointer serves it.
    publish(
        &pool,
        W9,
        dev_seed::SAMPLE_AUTHOR,
        "Mưa đầu mùa",
        BASE + time::Duration::minutes(3),
        Meta::Tags(None, &[MUA][..]),
    )
    .await;
    admin(&pool, W9, OverrideKind::Add, ANH_EM).await;
    let r2 = pointed(&pool, W9).await;
    assert_ne!(r1, r2);
    assert!(found(&app, None, &["anh-em"]).await.contains(&W9));
    assert!(
        !found(&app, None, &["tuổi-thơ"]).await.contains(&W9),
        "R1's child left with R1"
    );
    let (_, body) = reader(&app, W9).await;
    assert_eq!(body["revision_id"], r2.to_string());
    assert_eq!(slugs(&body["child_tags"]), ["anh-em"]);

    // Back to R1 (R2 now pending or rejected): R1's author tags and R1's child only, in the list
    // and the Reader together.
    sqlx::query(
        "UPDATE publications SET revision_id = $2, metadata_snapshot_id = $3 WHERE work_id = $1",
    )
    .bind(W9)
    .bind(r1)
    .bind(s1)
    .execute(&pool)
    .await
    .unwrap();
    assert!(found(&app, None, &["tuổi-thơ"]).await.contains(&W9));
    assert!(!found(&app, None, &["anh-em"]).await.contains(&W9));
    assert!(!found(&app, None, &["gia-đình"]).await.contains(&W9));
    let page = get(&app, &search(None, &["ký-ức"], Some(24), None), None).await;
    assert_eq!(
        card(&page, W9),
        (
            vec!["thơ".to_owned(), "ký-ức".to_owned()],
            vec!["tuổi-thơ".to_owned()]
        )
    );
    let (_, body) = reader(&app, W9).await;
    assert_eq!(body["revision_id"], r1.to_string());
    assert_eq!(slugs(&body["child_tags"]), ["tuổi-thơ"]);
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn interleaved_writers_are_seen_whole_and_validators_never_hide_a_change(pool: PgPool) {
    let app = library(&pool).await;
    let path = search(None, &["gia-đình"], Some(24), None);
    let first = get(&app, &path, None).await;
    let etag = first.headers[header::ETAG].to_str().unwrap().to_owned();
    assert_eq!(
        get(&app, &path, Some(&etag)).await.status,
        StatusCode::NOT_MODIFIED
    );

    // A second connection moves W1's pointer away and holds the transaction open: readers keep
    // the committed state (W1 still matches, the validator still holds); after commit, W1 leaves
    // the list and the old validator gets a full 200.
    let mut other = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(W1)
        .execute(&mut *other)
        .await
        .unwrap();
    assert!(ids(&get(&app, &path, None).await).contains(&W1));
    assert_eq!(
        get(&app, &path, Some(&etag)).await.status,
        StatusCode::NOT_MODIFIED
    );
    other.commit().await.unwrap();
    let after = get(&app, &path, Some(&etag)).await;
    assert_eq!(
        after.status,
        StatusCode::OK,
        "never a 304 for a changed list"
    );
    assert!(!ids(&after).contains(&W1));
    assert_eq!(reader(&app, W1).await.0, StatusCode::NOT_FOUND);

    // An override excluding W3's only child: W3 leaves the parent's list at the next read.
    let etag = after.headers[header::ETAG].to_str().unwrap().to_owned();
    admin(&pool, W3, OverrideKind::Exclude, ONG_BA).await;
    let excluded = get(&app, &path, Some(&etag)).await;
    assert_eq!(excluded.status, StatusCode::OK);
    assert!(!ids(&excluded).contains(&W3));
    let (_, body) = reader(&app, W3).await;
    assert!(body.get("child_tags").is_none(), "{body}");
    // `clear` returns the group to the AI result (none yet): still no child.
    admin(&pool, W3, OverrideKind::Clear, ONG_BA).await;
    assert!(!found(&app, None, &["gia-đình"]).await.contains(&W3));
    admin(&pool, W3, OverrideKind::Add, ONG_BA).await;
    assert!(found(&app, None, &["gia-đình"]).await.contains(&W3));

    // Account deletion with the pointer still in place: gone from the list, chips and Reader.
    let w11 = work(111);
    publish(
        &pool,
        w11,
        dev_seed::OTHER_PRINCIPAL,
        "Thư gửi mẹ",
        BASE + time::Duration::minutes(1),
        Meta::Tags(None, &[GIA_DINH][..]),
    )
    .await;
    admin(&pool, w11, OverrideKind::Add, TINH_ME).await;
    assert!(found(&app, None, &["tình-mẹ"]).await.contains(&w11));
    assert_eq!(reader(&app, w11).await.0, StatusCode::OK);
    sqlx::query(
        "INSERT INTO principal_bindings (authority, subject_id, principal_id)
         VALUES ('fixture', 'discovery-v2', $1) ON CONFLICT DO NOTHING",
    )
    .bind(dev_seed::OTHER_PRINCIPAL)
    .execute(&pool)
    .await
    .unwrap();
    let mut other = pool.begin().await.unwrap();
    sqlx::query(
        "INSERT INTO account_deletions (account_id, operation_id, accepted_at, principal_id)
         VALUES (gen_random_uuid(), gen_random_uuid(), now(), $1)",
    )
    .bind(dev_seed::OTHER_PRINCIPAL)
    .execute(&mut *other)
    .await
    .unwrap();
    assert!(
        found(&app, None, &["tình-mẹ"]).await.contains(&w11),
        "uncommitted"
    );
    other.commit().await.unwrap();
    assert!(!found(&app, None, &["gia-đình"]).await.contains(&w11));
    assert!(!found(&app, None, &["tình-mẹ"]).await.contains(&w11));
    assert_ne!(reader(&app, w11).await.0, StatusCode::OK);
}

// ------------------------------------------------------------------------------------------
// AC-03: URLs and cursors stay valid while their meaning does.
// ------------------------------------------------------------------------------------------

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn cursors_continue_across_aliases_and_restart_after_a_merge_changes_the_scope(pool: PgPool) {
    let app = library(&pool).await;
    let first = get(&app, &search(None, &["gia-đình"], Some(2), None), None).await;
    let next = first.json()["next_cursor"].as_str().unwrap().to_owned();
    // An alias of the same identity continues the same scope; so does parent + child ≡ child.
    curate(
        &pool,
        CatalogChange::AddAlias {
            target: GIA_DINH,
            label: label("Nhà mình"),
        },
    )
    .await;
    let continued = get(
        &app,
        &search(None, &["nhà-mình"], Some(24), Some(&next)),
        None,
    )
    .await;
    let mut all = ids(&first);
    all.extend(ids(&continued));
    assert_eq!(all, model(&[GIA_DINH]));
    let child_page = get(&app, &search(None, &["tình-mẹ"], Some(1), None), None).await;
    let child_next = child_page.json()["next_cursor"]
        .as_str()
        .unwrap()
        .to_owned();
    let both = get(
        &app,
        &search(None, &["gia-đình", "tình-mẹ"], Some(24), Some(&child_next)),
        None,
    )
    .await;
    assert_eq!(ids(&both), [W6]);

    // A V1 cursor (same wire version, no tags) continues the unfiltered list.
    let w2_at = BASE + time::Duration::minutes(9);
    let v1 = DiscoveryCursor::new(
        PagePosition {
            published_at: w2_at,
            work_id: WorkId::from_uuid(W2.min(W8)),
        },
        SearchScope::of(None, &[]),
    )
    .encode();
    let rest = ids(&get(&app, &search(None, &[], Some(24), Some(&v1)), None).await);
    assert_eq!(rest[0], W2.max(W8));

    // A merge that changes the filter's canonical identity: the old cursor is refused with the
    // contract's recovery signal, the first page of the new scope works.
    child(&pool, tag(61), "Cha mẹ", GIA_DINH).await;
    admin(&pool, W8, OverrideKind::Add, tag(61)).await;
    admin(&pool, W2, OverrideKind::Add, tag(61)).await;
    let page = get(&app, &search(None, &["cha-mẹ"], Some(1), None), None).await;
    let stale = page.json()["next_cursor"].as_str().unwrap().to_owned();
    curate(
        &pool,
        CatalogChange::Merge {
            source: tag(61),
            target: TINH_ME,
        },
    )
    .await;
    let refused = get(
        &app,
        &search(None, &["cha-mẹ"], Some(1), Some(&stale)),
        None,
    )
    .await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text()
    );
    assert_eq!(refused.json()["error"]["field"], "cursor");
    let mut expected = model(&[TINH_ME]);
    expected.extend([W2, W8]);
    expected.sort_by_key(|id| (std::cmp::Reverse(order()[id]), *id));
    assert_eq!(walk(&app, &["cha-mẹ"], 1).await, expected);
}
