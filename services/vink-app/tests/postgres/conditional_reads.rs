//! READ-01 conditional public reads on real PostgreSQL. The oracle for every validator is an
//! independent SHA-256 of the received body, so a `304` is only correct when the server would
//! send exactly the bytes the client already has. Publish/withdraw/rename have no product
//! command yet: these tests change the rows directly with SQL, labelled as fixtures.

use axum::http::HeaderMap;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use time::macros::datetime;

use super::*;

const LIST: &str = "/api/v1/works";

fn publication_path(work: Uuid) -> String {
    format!("/api/v1/works/{work}/publication")
}

#[derive(Debug)]
pub(super) struct Reply {
    pub(super) status: StatusCode,
    headers: HeaderMap,
    pub(super) body: Vec<u8>,
}

impl Reply {
    fn etag(&self) -> &str {
        self.headers
            .get(header::ETAG)
            .unwrap_or_else(|| panic!("no ETag: {self:?}"))
            .to_str()
            .unwrap()
    }

    fn header(&self, name: header::HeaderName) -> Option<&str> {
        self.headers.get(name).map(|value| value.to_str().unwrap())
    }

    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap()
    }

    /// A full `200` whose validator is the digest of exactly these bytes.
    fn assert_full(&self, vary: Option<&str>) {
        assert_eq!(self.status, StatusCode::OK, "{self:?}");
        assert_eq!(self.etag(), oracle(&self.body), "validator of these bytes");
        assert_eq!(
            self.header(header::CACHE_CONTROL),
            Some("private, no-cache")
        );
        assert_eq!(self.header(header::CONTENT_TYPE), Some("application/json"));
        assert_eq!(self.header(header::VARY), vary);
    }

    fn assert_not_modified(&self, etag: &str) {
        assert_eq!(self.status, StatusCode::NOT_MODIFIED, "{self:?}");
        assert!(self.body.is_empty());
        assert_eq!(self.etag(), etag);
        assert_eq!(
            self.header(header::CACHE_CONTROL),
            Some("private, no-cache")
        );
        assert!(self.header(header::CONTENT_TYPE).is_none());
    }
}

/// Independent of the implementation: quoted hex of the first 128 bits of SHA-256.
fn oracle(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let hex: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

async fn read(app: &Router, method: &str, path: &str, if_none_match: &[&str]) -> Reply {
    let mut request = Request::builder().method(method).uri(path);
    for value in if_none_match {
        request = request.header(header::IF_NONE_MATCH, *value);
    }
    let response = exchange(app, request.body(Body::empty()).unwrap()).await;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        headers,
        body: body.to_vec(),
    }
}

async fn get(app: &Router, path: &str, if_none_match: &[&str]) -> Reply {
    read(app, "GET", path, if_none_match).await
}

#[derive(Debug, PartialEq, Eq)]
struct ProfileHtml {
    markup: String,
    // Byte position in the retained markup, resource ID, and exact JS string contents.
    resources: Vec<(usize, String, String)>,
}

fn profile_html(html: &str) -> ProfileHtml {
    // Leptos emits a fresh nonce per render, including on its resource preload tags.
    let (_, nonce_tail) = html
        .split_once("<script nonce=\"")
        .expect("hydration nonce");
    let (nonce, _) = nonce_tail.split_once('"').expect("end of hydration nonce");
    assert!(!nonce.is_empty());
    let nonce_attr = format!("nonce=\"{nonce}\"");
    let crossorigin = format!("crossorigin=\"{nonce}\"");
    let normalize_nonce = |part: &str| {
        part.replace(&nonce_attr, "nonce=\"request-nonce\"")
            .replace(&crossorigin, "crossorigin=\"request-nonce\"")
    };

    // Only nonce-matched, assignment-only chunks can be combined by the SSR scheduler.
    let open = format!("<script {nonce_attr}>");
    const CLOSE: &str = "</script>";
    let mut markup = String::new();
    let mut resources = Vec::new();
    let mut remaining = html;
    while let Some((before, script)) = remaining.split_once(&open) {
        let Some((body, after)) = script.split_once(CLOSE) else {
            break;
        };
        markup.push_str(&normalize_nonce(before));
        if let Some(assignments) = resolved_resource_assignments(body) {
            let offset = markup.len();
            resources.extend(
                assignments
                    .into_iter()
                    .map(|(id, value)| (offset, id.to_owned(), value.to_owned())),
            );
        } else {
            markup.push_str(&normalize_nonce(&open));
            markup.push_str(&normalize_nonce(body));
            markup.push_str(CLOSE);
        }
        remaining = after;
    }
    markup.push_str(&normalize_nonce(remaining));
    // Stable for repeated assignments to the same ID. Count and order of writes to
    // any one ID are observable, as is moving a chunk across other retained HTML.
    resources.sort_by(|left, right| (&left.0, &left.1).cmp(&(&right.0, &right.1)));
    ProfileHtml { markup, resources }
}

fn resolved_resource_assignments(mut body: &str) -> Option<Vec<(&str, &str)>> {
    let mut assignments = Vec::new();
    while !body.is_empty() {
        let (id, value) = body
            .strip_prefix("__RESOLVED_RESOURCES[")?
            .split_once("] = \"")?;
        if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        let mut escaped = false;
        let end = value.bytes().position(|byte| {
            if escaped {
                escaped = false;
                return false;
            }
            escaped = byte == b'\\';
            byte == b'"'
        })?;
        let (literal, tail) = value.split_at(end);
        body = tail.strip_prefix("\";")?;
        assignments.push((id, literal));
    }
    (!assignments.is_empty()).then_some(assignments)
}

#[test]
fn profile_html_only_reorders_recognized_resource_chunks() {
    const ONE: &str = r#"__RESOLVED_RESOURCES[2] = "{\"text\":\"mưa; \u003c\"}";"#;
    const TWO: &str = r#"__RESOLVED_RESOURCES[4] = "[]";"#;
    let render = |nonce, chunks: &[&str]| {
        let scripts: String = chunks
            .iter()
            .map(|chunk| format!(r#"<script nonce="{nonce}">{chunk}</script>"#))
            .collect();
        format!(
            r#"<script nonce="{nonce}">__RESOLVED_RESOURCES=[];</script><main>Public</main>{scripts}<script nonce="{nonce}">__INCOMPLETE_CHUNKS=[];</script>"#
        )
    };
    let original = render("one", &[ONE, TWO]);
    let regrouped = render("two", &[&format!("{TWO}{ONE}")]);
    let expected = profile_html(&original);
    assert_eq!(expected.resources.len(), 2);
    assert_eq!(expected, profile_html(&regrouped));
    assert_eq!(
        profile_html(&render("one", &[ONE, ONE, TWO]))
            .resources
            .len(),
        3
    );
    for changed in [
        render("one", &[ONE]),
        render("one", &[ONE, TWO, TWO]),
        original.replace("[4] = ", "[5] = "),
        original.replace(r#"[4] = "[]";"#, r#"[4] = "[false]";"#),
        original.replace(
            r#"nonce="one">__RESOLVED_RESOURCES[4]"#,
            r#"nonce="other">__RESOLVED_RESOURCES[4]"#,
        ),
        original.replace(
            r#"nonce="one">__RESOLVED_RESOURCES[4]"#,
            r#"nonce="request-nonce">__RESOLVED_RESOURCES[4]"#,
        ),
        original.replace("</main><script", "<script").replace(
            "[]\";</script><script nonce=\"one\">__INCOMPLETE_CHUNKS",
            "[]\";</script></main><script nonce=\"one\">__INCOMPLETE_CHUNKS",
        ),
        original.replace("__INCOMPLETE_CHUNKS=[]", "__INCOMPLETE_CHUNKS=[4]"),
        original.replace("Public", "Private"),
        render("one", &[ONE, &format!("{TWO}window.extra = 'private';")]),
    ] {
        assert_ne!(expected, profile_html(&changed), "{changed}");
    }
    const OVERWRITE: &str = r#"__RESOLVED_RESOURCES[4] = "[1]";"#;
    assert_ne!(
        profile_html(&render("one", &[TWO, OVERWRITE])),
        profile_html(&render("one", &[OVERWRITE, TWO]))
    );
}

/// Fixture publish: an immutable revision plus the public pointer, as one transaction.
pub(super) async fn publish(
    pool: &PgPool,
    work: Uuid,
    owner: Uuid,
    title: &str,
    line: &str,
    published_at: OffsetDateTime,
) -> Uuid {
    publish_revision(
        pool,
        work,
        owner,
        titled(title, doc(&[&[line]])),
        published_at,
    )
    .await
}

async fn publish_revision(
    pool: &PgPool,
    work: Uuid,
    owner: Uuid,
    content: TitledDocument,
    published_at: OffsetDateTime,
) -> Uuid {
    let revision = RevisionContent::new(content).unwrap();
    let revision_id = Uuid::now_v7();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("INSERT INTO works (id, owner_id) VALUES ($1, $2) ON CONFLICT (id) DO NOTHING")
        .bind(work)
        .bind(owner)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(revision_id)
    .bind(work)
    .bind(revision.title().as_str())
    .bind(sqlx::types::Json(revision.content().document().to_data()))
    .bind(revision.hash().as_str())
    .bind(owner)
    .execute(&mut *tx)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO publications (work_id, revision_id, generation, published_at)
         VALUES ($1, $2, 1, $3)
         ON CONFLICT (work_id) DO UPDATE
            SET revision_id = EXCLUDED.revision_id,
                generation = publications.generation + 1,
                published_at = EXCLUDED.published_at",
    )
    .bind(work)
    .bind(revision_id)
    .bind(published_at)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    revision_id
}

async fn rename(pool: &PgPool, principal: Uuid, name: &str) {
    sqlx::query("UPDATE principals SET display_name = $2 WHERE id = $1")
        .bind(principal)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
}

fn listed_ids(reply: &Reply) -> Vec<String> {
    reply.json()["works"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["work_id"].as_str().unwrap().to_string())
        .collect()
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn unchanged_public_reads_revalidate_with_not_modified(pool: PgPool) {
    let app = app(&pool).await;
    for path in [LIST.to_string(), publication_path(dev_seed::SAMPLE_WORK)] {
        let vary = Some("Accept");
        let full = get(&app, &path, &[]).await;
        full.assert_full(vary);
        let etag = full.etag().to_string();
        assert_eq!(get(&app, &path, &[]).await.etag(), etag, "{path}: stable");

        let weak = format!("W/{etag}");
        let listed = format!(r#""stale", {etag}"#);
        for field in [etag.as_str(), weak.as_str(), listed.as_str(), "*"] {
            let reply = get(&app, &path, &[field]).await;
            reply.assert_not_modified(&etag);
            assert_eq!(reply.header(header::VARY), vary);
        }
        // Separate field lines combine into one list.
        get(&app, &path, &[r#""stale""#, &etag])
            .await
            .assert_not_modified(&etag);

        // A near-miss, a malformed field and an oversized one are a full answer, never a 304.
        let prefix = &etag[..etag.len() - 2];
        let near = format!("{prefix}\"");
        let unquoted = etag.trim_matches('"').to_string();
        let star_list = format!("*, {etag}");
        let oversized = vec![etag.as_str(); 200].join(", ");
        for field in [&near, &unquoted, &star_list, &oversized] {
            let reply = get(&app, &path, &[field]).await;
            reply.assert_full(vary);
            assert_eq!(reply.body, full.body, "{path}");
        }

        // HEAD: same validator and policy, no content; conditional HEAD is a 304 as well.
        let head = read(&app, "HEAD", &path, &[]).await;
        assert_eq!(head.status, StatusCode::OK);
        assert!(head.body.is_empty());
        assert_eq!(head.etag(), etag);
        assert_eq!(
            head.header(header::CACHE_CONTROL),
            Some("private, no-cache")
        );
        read(&app, "HEAD", &path, &[&etag])
            .await
            .assert_not_modified(&etag);
    }

    // A private draft save is not part of the public representation: still 304.
    let list = get(&app, LIST, &[]).await;
    let publication = get(&app, &publication_path(dev_seed::SAMPLE_WORK), &[]).await;
    Vink::new(PgStore::new(pool.clone()))
        .save_draft(
            author(),
            save(
                sample_work(),
                1,
                "Tiêu đề riêng",
                doc(&[&[dev_seed::DRAFT_ONLY_LINE]]),
            ),
        )
        .await
        .unwrap();
    get(&app, LIST, &[list.etag()])
        .await
        .assert_not_modified(list.etag());
    get(
        &app,
        &publication_path(dev_seed::SAMPLE_WORK),
        &[publication.etag()],
    )
    .await
    .assert_not_modified(publication.etag());

    // The SSR reader is not an API representation and does not carry the API validator.
    let html = get(
        &app,
        &format!("/w/{}/mau-mua-tren-pho-cu", dev_seed::SAMPLE_WORK),
        &["*"],
    )
    .await;
    assert_eq!(html.status, StatusCode::OK);
    assert!(html.header(header::ETAG).is_none());
}

/// An already-approved scratch fixture qualifies read boundaries independently of admission.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn markdown_visibility_precedes_validation_for_json_and_html(pool: PgPool) {
    let app = app(&pool).await;
    let work = Uuid::now_v7();
    let title = "Tên Markdown của fixture";
    let source = format!("# {title}\n\n**Dòng công khai fixture**\n");
    let owner = dev_seed::SAMPLE_AUTHOR;
    let at = datetime!(2026-11-01 08:00:00 UTC);
    let reader = format!("/api/v1/works/{work}/reader");
    let publication = publication_path(work);
    let html = format!("/w/{work}/ten-markdown-cua-fixture");
    let unpublished = get(&app, &reader, &["*"]).await;
    assert_eq!(unpublished.status, StatusCode::NOT_FOUND);
    assert!(unpublished.header(header::ETAG).is_none());
    assert_eq!(unpublished.header(header::CACHE_CONTROL), Some("no-store"));

    publish_revision(
        &pool,
        work,
        owner,
        titled(title, super::source("default", &source)),
        at,
    )
    .await;
    let default = get(&app, &reader, &[]).await;
    default.assert_full(Some("Accept"));
    let markdown = TitledDocument::author(
        Document::new(DocumentFormat::Markdown, &source).unwrap(),
        None,
    )
    .unwrap();
    let revision = publish_revision(&pool, work, owner, markdown, at).await;
    let published = get(&app, &reader, &[default.etag()]).await;
    published.assert_full(Some("Accept"));
    assert_eq!(published.json()["revision_id"], revision.to_string());
    assert_eq!(
        published.json()["document"],
        json!({"format": "markdown", "source": source})
    );
    get(&app, &reader, &[published.etag()])
        .await
        .assert_not_modified(published.etag());
    let direct = get(&app, &publication, &[published.etag()]).await;
    direct.assert_full(Some("Accept"));
    assert_ne!(
        direct.etag(),
        published.etag(),
        "two different JSON representations"
    );
    let ssr = get(&app, &html, &[published.etag(), direct.etag()]).await;
    assert_eq!(ssr.status, StatusCode::OK);
    assert!(
        ssr.header(header::ETAG).is_none(),
        "JSON cannot validate HTML"
    );
    let body = String::from_utf8(ssr.body).unwrap();
    assert!(body.contains("<strong>Dòng công khai fixture"), "{body}");
    assert!(body.contains("data-revision=\"") && body.contains(&revision.to_string()));

    // No delete command yet. Project durable controls with synthetic rows and the public
    // projection removed atomically, leaving the immutable revision untouched.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(work)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO work_publications (
             work_id, lifecycle, audience, generation, intent_revision_id, intent_generation,
             review_withdrawn_revision_id, review_withdrawn_intent_generation, ever_public
         ) VALUES ($1, 'active', 'public', 2, $2, 2, $2, 2, ARRAY[$2]::uuid[])",
    )
    .bind(work)
    .bind(revision)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    for control in ["review_withdrawn", "hidden", "tombstone"] {
        match control {
            "hidden" => {
                sqlx::query(
                    "UPDATE work_publications SET audience = 'private', generation = 3,
                            intent_revision_id = NULL, intent_generation = NULL,
                            review_withdrawn_revision_id = NULL, review_withdrawn_intent_generation = NULL,
                            hidden_revision_id = $2, hidden_intent_generation = 2 WHERE work_id = $1",
                )
                .bind(work)
                .bind(revision)
                .execute(&pool)
                .await
                .unwrap();
            }
            "tombstone" => {
                sqlx::query(
                    "UPDATE work_publications SET lifecycle = 'author_deleted', generation = 4,
                            hidden_revision_id = NULL, hidden_intent_generation = NULL,
                            deletion_provenance = 'tombstone', tombstone_revision_id = $2,
                            tombstone_intent_generation = 2 WHERE work_id = $1",
                )
                .bind(work)
                .bind(revision)
                .execute(&pool)
                .await
                .unwrap();
            }
            _ => {}
        }
        for field in [published.etag(), "*"] {
            let response = get(&app, &reader, &[field]).await;
            assert_eq!(response.header(header::CACHE_CONTROL), Some("no-store"));
            assert!(response.header(header::ETAG).is_none());
            // HTTP contract v1 since #550 (account deletion): the Reader of a tombstone answers
            // the neutral `author_deleted` status; only the publication read is 404.
            let status = if control == "tombstone" {
                "author_deleted"
            } else {
                control
            };
            assert_eq!(response.status, StatusCode::OK);
            assert_eq!(response.json()["status"], status);
            assert!(response.json().get("document").is_none());
            let previous = get(&app, &publication, &[field]).await;
            assert_eq!(previous.status, StatusCode::NOT_FOUND);
            assert!(previous.header(header::ETAG).is_none());
            let previous_html = get(&app, &html, &[field]).await;
            assert_eq!(previous_html.status, response.status);
            assert!(previous_html.header(header::ETAG).is_none());
            assert!(
                !String::from_utf8(previous_html.body)
                    .unwrap()
                    .contains(title)
            );
        }
    }
}

/// Each step changes the rows; a stale tag must get the new bytes and their own tag, and an
/// unchanged representation must still answer its tag with 304.
async fn step(
    app: &Router,
    sample: &str,
    list: &mut Reply,
    detail: &mut Reply,
    list_changes: bool,
    detail_changes: bool,
) {
    for (path, before, changes) in [(LIST, list, list_changes), (sample, detail, detail_changes)] {
        let reply = get(app, path, &[before.etag()]).await;
        if changes {
            reply.assert_full(Some("Accept"));
            assert_ne!(reply.etag(), before.etag(), "{path}");
            assert_ne!(reply.body, before.body, "{path}");
            *before = reply;
        } else {
            reply.assert_not_modified(before.etag());
        }
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn every_displayed_change_produces_a_new_validator(pool: PgPool) {
    let app = app(&pool).await;
    let sample = publication_path(dev_seed::SAMPLE_WORK);
    let mut list = get(&app, LIST, &[]).await;
    let mut detail = get(&app, &sample, &[]).await;

    // Author rename: the revision is unchanged, the byline is not.
    rename(&pool, dev_seed::SAMPLE_AUTHOR, "Tác giả đã đổi tên").await;
    step(&app, &sample, &mut list, &mut detail, true, true).await;
    assert_eq!(
        detail.json()["author_display_name"],
        "Tác giả đã đổi tên",
        "the new body carries the new byline"
    );

    // Renaming someone with no publication changes nothing public.
    rename(&pool, dev_seed::OTHER_PRINCIPAL, "Người khác đổi tên").await;
    step(&app, &sample, &mut list, &mut detail, false, false).await;

    // Pointer moves to a new revision of the same work (title and body change).
    let at = datetime!(2026-11-01 08:00:00 UTC);
    let revision = publish(
        &pool,
        dev_seed::SAMPLE_WORK,
        dev_seed::SAMPLE_AUTHOR,
        "Mưa trên phố cũ (bản hai)",
        "Một dòng của bản hai.",
        at,
    )
    .await;
    step(&app, &sample, &mut list, &mut detail, true, true).await;
    assert_eq!(detail.json()["revision_id"], revision.to_string());

    // Same title, body and time: only the pointed revision differs. Still a new representation.
    publish(
        &pool,
        dev_seed::SAMPLE_WORK,
        dev_seed::SAMPLE_AUTHOR,
        "Mưa trên phố cũ (bản hai)",
        "Một dòng của bản hai.",
        at,
    )
    .await;
    step(&app, &sample, &mut list, &mut detail, false, true).await;

    // Membership: another author's work at the SAME instant (tie broken by work_id).
    let tied = Uuid::from_u128(0x0000_0000_0000_4000_8000_0000_0000_0001);
    publish(
        &pool,
        tied,
        dev_seed::OTHER_PRINCIPAL,
        "Bài cùng thời điểm",
        "Một dòng.",
        at,
    )
    .await;
    step(&app, &sample, &mut list, &mut detail, true, false).await;
    let order = listed_ids(&list);
    assert_eq!(
        order,
        [tied.to_string(), dev_seed::SAMPLE_WORK.to_string()],
        "a tie is ordered by work_id"
    );
    for _ in 0..3 {
        get(&app, LIST, &[list.etag()])
            .await
            .assert_not_modified(list.etag());
    }

    // Reorder without membership change: the sample work becomes newer.
    sqlx::query("UPDATE publications SET published_at = $2 WHERE work_id = $1")
        .bind(dev_seed::SAMPLE_WORK)
        .bind(datetime!(2026-11-02 08:00:00 UTC))
        .execute(&pool)
        .await
        .unwrap();
    step(&app, &sample, &mut list, &mut detail, true, true).await;
    assert_eq!(
        listed_ids(&list),
        [dev_seed::SAMPLE_WORK.to_string(), tied.to_string()]
    );

    // Withdrawal fixture: the list shrinks, and an old tag for the work is 404, never 304.
    let tied_path = publication_path(tied);
    let tied_reply = get(&app, &tied_path, &[]).await;
    tied_reply.assert_full(Some("Accept"));
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(tied)
        .execute(&pool)
        .await
        .unwrap();
    step(&app, &sample, &mut list, &mut detail, true, false).await;
    assert_eq!(listed_ids(&list), [dev_seed::SAMPLE_WORK.to_string()]);
    for field in [tied_reply.etag(), "*"] {
        let gone = get(&app, &tied_path, &[field]).await;
        assert_eq!(gone.status, StatusCode::NOT_FOUND, "{field}");
        assert_eq!(gone.json()["error"]["code"], "not_found");
        assert_eq!(gone.header(header::CACHE_CONTROL), Some("no-store"));
        assert!(gone.header(header::ETAG).is_none());
    }
    // Missing and malformed identifiers: 404 with no-store even when the client sends `*`.
    for path in [
        publication_path(Uuid::now_v7()),
        "/api/v1/works/not-a-uuid/publication".to_string(),
    ] {
        let missing = get(&app, &path, &["*"]).await;
        assert_eq!(missing.status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(missing.header(header::CACHE_CONTROL), Some("no-store"));
    }

    // Empty collection is a representation too: it has its own validator.
    sqlx::query("DELETE FROM publications")
        .execute(&pool)
        .await
        .unwrap();
    let empty = get(&app, LIST, &[list.etag()]).await;
    empty.assert_full(Some("Accept"));
    assert_eq!(
        empty.json(),
        json!({ "works": [], "filters": { "q": null, "tags": [] }, "next_cursor": null })
    );
    get(&app, LIST, &[empty.etag()])
        .await
        .assert_not_modified(empty.etag());
}

/// Each read is one SQL statement (one snapshot) serialized once, so under concurrent renames a
/// validator always belongs to the body it travels with, and a tag from one state never yields
/// a 304 in the other.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn concurrent_renames_never_pair_a_validator_with_another_body(pool: PgPool) {
    let app = app(&pool).await;
    const NAMES: [&str; 2] = ["Tên thứ nhất", "Tên thứ hai"];
    let path = publication_path(dev_seed::SAMPLE_WORK);
    let mut tags = Vec::new();
    for name in NAMES {
        rename(&pool, dev_seed::SAMPLE_AUTHOR, name).await;
        let reply = get(&app, &path, &[]).await;
        reply.assert_full(Some("Accept"));
        tags.push(reply.etag().to_string());
    }
    assert_ne!(tags[0], tags[1]);

    let writer = {
        let pool = pool.clone();
        tokio::spawn(async move {
            for round in 0..60 {
                rename(&pool, dev_seed::SAMPLE_AUTHOR, NAMES[round % 2]).await;
                tokio::task::yield_now().await;
            }
        })
    };
    let readers: Vec<_> = (0..8)
        .map(|reader| {
            let app = app.clone();
            let path = path.clone();
            let tags = tags.clone();
            tokio::spawn(async move {
                let mut not_modified = 0;
                for _ in 0..25 {
                    // Ask with the tag of one known state; the answer is a 304 for that state
                    // or the full other state with its own tag.
                    let asked = &tags[reader % 2];
                    let reply = get(&app, &path, &[asked]).await;
                    match reply.status {
                        StatusCode::NOT_MODIFIED => {
                            reply.assert_not_modified(asked);
                            not_modified += 1;
                        }
                        _ => {
                            reply.assert_full(Some("Accept"));
                            let name = reply.json()["author_display_name"].clone();
                            let index = NAMES.iter().position(|n| name == *n).unwrap();
                            assert_eq!(reply.etag(), tags[index], "tag of the body's own state");
                            assert_ne!(reply.etag(), asked);
                        }
                    }
                }
                not_modified
            })
        })
        .collect();
    writer.await.unwrap();
    for reader in readers {
        reader.await.unwrap();
    }
    // After the writer stops, the settled state answers its own tag with 304.
    let settled = get(&app, &path, &[]).await;
    settled.assert_full(Some("Accept"));
    get(&app, &path, &[settled.etag()])
        .await
        .assert_not_modified(settled.etag());
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn profile_two_writers_retry_only_the_intended_field_at_the_current_version(pool: PgPool) {
    let app = app(&pool).await;
    let actor = super::handle::create(&pool, "profile-race", "Bút danh ban đầu")
        .await
        .as_uuid();
    let own = "/api/v1/me/profile";
    let initial = json(&call(&app, "GET", own, Some(actor), None, None).await.2);
    let save = |body, origin| call(&app, "PUT", own, Some(actor), origin, Some(body));
    let payload = |snapshot: &Value| {
        json!({
            "principal_id": actor, "expected_version": snapshot["profile_version"],
            "pen_name": snapshot["pen_name"], "bio": snapshot["bio"], "policies": snapshot["policies"]
        })
    };
    let mut name = payload(&initial);
    name["pen_name"] = json!("Tên sau cơn mưa");
    let mut bio = payload(&initial);
    bio["bio"] = json!("Giới thiệu qua thềm");
    let (name_reply, bio_reply) = tokio::join!(
        save(name.clone(), Some(ORIGIN)),
        save(bio.clone(), Some(ORIGIN))
    );
    let (committed, field, losing) = match (name_reply.0.as_u16(), bio_reply.0.as_u16()) {
        (200, 409) => (json(&name_reply.2), "bio", &bio),
        (409, 200) => (json(&bio_reply.2), "pen_name", &name),
        other => panic!("expected one commit for the shared starting version: {other:?}"),
    };
    let mut retry = payload(&committed);
    retry[field] = losing[field].clone();
    let (status, cache, body) = save(retry, Some(ORIGIN)).await;
    assert_eq!((status.as_u16(), cache.as_deref()), (200, Some("no-store")));
    let current = json(&body);
    assert_eq!(current["pen_name"], name["pen_name"]);
    assert_eq!(current["bio"], bio["bio"]);
    assert_eq!(current["profile_version"], 2);
    assert_eq!(current["policies"], initial["policies"]);
    for key in [
        "handle",
        "handle_setup_complete",
        "remaining_handle_changes",
    ] {
        assert_eq!(current[key], initial[key]);
    }
    let path = format!("/api/v1/authors/{}", current["handle"].as_str().unwrap());
    let public = get(&app, &path, &[]).await;
    public.assert_full(Some("Accept"));
    assert_eq!(public.json()["author"]["pen_name"], current["pen_name"]);
    assert_eq!(public.json()["bio"], current["bio"]);

    // A same-field retry at the current version becomes the durable latest write.
    let mut newer = payload(&current);
    newer["bio"] = json!("Đoạn mới nhất");
    assert_eq!(
        save(newer.clone(), Some("https://other.example")).await.0,
        403
    );
    assert_eq!(save(newer.clone(), Some(ORIGIN)).await.0, 200);
    assert_eq!(save(newer, Some(ORIGIN)).await.0, 409);
    let public = get(&app, &path, &[public.etag()]).await;
    public.assert_full(Some("Accept"));
    assert_eq!(public.json()["bio"], "Đoạn mới nhất");

    // A request with otherwise valid authority and version still stops at the lifecycle fence.
    sqlx::query(
        "INSERT INTO principal_suspensions (id, principal_id, reason) VALUES ($1, $2, 'test')",
    )
    .bind(Uuid::new_v4())
    .bind(actor)
    .execute(&pool)
    .await
    .unwrap();
    let mut suspended = payload(&current);
    suspended["expected_version"] = json!(3);
    suspended["bio"] = json!("Không được ghi");
    let (status, cache, _) = save(suspended, Some(ORIGIN)).await;
    assert_eq!((status.as_u16(), cache.as_deref()), (403, Some("no-store")));
    let persisted: (i64, Option<String>) =
        sqlx::query_as("SELECT profile_version, bio FROM author_profiles WHERE principal_id = $1")
            .bind(actor)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(persisted, (3, Some("Đoạn mới nhất".into())));
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn profile_owner_cas_revoke_and_public_page_share_the_current_projection(pool: PgPool) {
    use super::handle::create;

    let app = app(&pool).await;
    let a = create(&pool, "profile-a", "Hai bút danh trùng")
        .await
        .as_uuid();
    let b = create(&pool, "profile-b", "Hai bút danh trùng")
        .await
        .as_uuid();
    let own = "/api/v1/me/profile";
    let (status, cache, body) = call(&app, "GET", own, Some(a), None, None).await;
    assert_eq!(
        (status, cache.as_deref()),
        (StatusCode::OK, Some("no-store"))
    );
    let initial = json(&body);
    let mut policies = initial["policies"].clone();
    assert_eq!(
        policies,
        json!({
            "pen_name": "everyone", "avatar": "everyone", "bio": "everyone",
            "date_of_birth": "self", "followers_list": "everyone", "followers_count": "everyone",
            "following_list": "self", "following_count": "self"
        })
    );
    let handle = initial["handle"].as_str().unwrap();
    let path = format!("/api/v1/authors/{handle}");
    let web = format!("/@{handle}");
    let absent = get(&app, &path, &[]).await;
    let (status, cache, absent_html) = call(&app, "GET", &web, None, None, None).await;
    let absent_html = profile_html(&absent_html);
    assert!(
        !absent_html.resources.is_empty(),
        "profile async hydration resources"
    );
    assert_eq!(
        (status, cache.as_deref()),
        (StatusCode::OK, Some("no-store"))
    );
    absent.assert_full(Some("Accept"));
    assert_eq!(absent.json()["publications"]["works"], json!([]));
    assert!(absent.json().get("bio").is_none());
    let command = |version, bio: Option<&str>, policies: &Value| {
        json!({
            "principal_id": a, "expected_version": version, "pen_name": "Hai bút danh trùng",
            "bio": bio, "policies": policies
        })
    };
    for (actor, status) in [(None, 401), (Some(b), 403)] {
        let (result, cache, _) = call(
            &app,
            "PUT",
            own,
            actor,
            Some(ORIGIN),
            Some(command(0, Some("Không ghi"), &policies)),
        )
        .await;
        assert_eq!(result.as_u16(), status);
        assert_eq!(cache.as_deref(), Some("no-store"));
    }
    let a_call = call(
        &app,
        "PUT",
        own,
        Some(a),
        Some(ORIGIN),
        Some(command(0, Some("Mưa qua thềm"), &policies)),
    );
    let b_call = call(
        &app,
        "PUT",
        own,
        Some(a),
        Some(ORIGIN),
        Some(command(0, Some("Sương qua thềm"), &policies)),
    );
    let (one, two) = tokio::join!(a_call, b_call);
    let winner = match (one.0.as_u16(), two.0.as_u16()) {
        (200, 409) => json(&one.2),
        (409, 200) => json(&two.2),
        other => panic!("expected exactly one commit, got {other:?}"),
    };
    assert_eq!(winner["profile_version"], 1);
    let bio = winner["bio"].as_str().unwrap();
    let public = get(&app, &path, &[absent.etag()]).await;
    public.assert_full(Some("Accept"));
    assert_eq!(public.json()["bio"], bio);
    assert!(
        call(&app, "GET", &web, None, None, None)
            .await
            .2
            .contains(bio)
    );

    policies["bio"] = json!("self");
    let (_, _, saved) = call(
        &app,
        "PUT",
        own,
        Some(a),
        Some(ORIGIN),
        Some(command(1, Some(bio), &policies)),
    )
    .await;
    assert_eq!(json(&saved)["policies"]["followers_count"], "everyone");
    assert_eq!(json(&saved)["bio"], bio);
    let revoked = get(&app, &path, &[public.etag()]).await;
    revoked.assert_full(Some("Accept"));
    assert_eq!(
        revoked.body, absent.body,
        "private equals absent byte-for-byte"
    );
    assert_eq!(revoked.etag(), absent.etag());
    get(&app, &path, &[absent.etag()])
        .await
        .assert_not_modified(absent.etag());
    let head = read(&app, "HEAD", &path, &[public.etag()]).await;
    assert_eq!(head.status, StatusCode::OK);
    assert_eq!(head.etag(), absent.etag());
    assert!(head.body.is_empty());
    for actor in [None, Some(b), Some(a)] {
        let (status, _, html) = call(&app, "GET", &web, actor, None, None).await;
        assert_eq!(status, 200);
        assert_eq!(
            profile_html(&html),
            absent_html,
            "HTML, head and hydration match the absent Bio"
        );
        assert!(
            !html.contains(bio)
                && !html.contains("profile_version")
                && !html.contains(&a.to_string())
        );
        let (_, _, body) = call(&app, "GET", &path, actor, None, None).await;
        assert_eq!(body.as_bytes(), revoked.body);
    }

    // Revoking followers_list hides only the list link while preserving public followers_count
    // and moving the public ETag so the previous validator misses cleanly.
    policies["followers_list"] = json!("self");
    let (status, _, saved_list) = call(
        &app,
        "PUT",
        own,
        Some(a),
        Some(ORIGIN),
        Some(command(2, Some(bio), &policies)),
    )
    .await;
    assert_eq!(status, 200);
    assert_eq!(json(&saved_list)["policies"]["followers_list"], "self");
    assert_eq!(json(&saved_list)["policies"]["followers_count"], "everyone");
    let revoked_list = get(&app, &path, &[absent.etag()]).await;
    revoked_list.assert_full(Some("Accept"));
    assert_ne!(revoked_list.etag(), absent.etag());
    let revoked_list_json = revoked_list.json();
    assert_eq!(revoked_list_json["relationships"]["followers_count"], 0);
    assert!(
        revoked_list_json["relationships"]
            .get("followers_href")
            .is_none()
    );

    // Revoking followers_count removes the last relationship summary field from public output.
    policies["followers_count"] = json!("self");
    let (status, _, _) = call(
        &app,
        "PUT",
        own,
        Some(a),
        Some(ORIGIN),
        Some(command(3, Some(bio), &policies)),
    )
    .await;
    assert_eq!(status, 200);
    let revoked_all = get(&app, &path, &[revoked_list.etag()]).await;
    revoked_all.assert_full(Some("Accept"));
    assert!(revoked_all.json().get("relationships").is_none());
    let (_, _, body) = call(&app, "GET", own, Some(b), None, None).await;
    assert_eq!(json(&body)["bio"], Value::Null);
    let (status, _, _) = call(
        &app,
        "PUT",
        own,
        Some(a),
        Some(ORIGIN),
        Some(command(4, Some(bio), &initial["policies"])),
    )
    .await;
    assert_eq!(status, 422, "unconfirmed disclosure is refused");
    let mut birth = command(4, Some("bio"), &policies);
    birth["date_of_birth"] = json!("2000-01-01");
    let mut no_bio = command(4, Some("bio"), &policies);
    no_bio.as_object_mut().unwrap().remove("bio");
    for invalid in [birth.clone(), no_bio] {
        // Unknown fields and an omitted Bio key are contract errors, never a silent clear.
        let (status, cache, body) =
            call(&app, "PUT", own, Some(a), Some(ORIGIN), Some(invalid)).await;
        assert_eq!((status.as_u16(), cache.as_deref()), (422, Some("no-store")));
        assert_eq!(json(&body)["error"]["code"], "validation_failed");
        assert_eq!(json(&body)["error"]["field"], "body");
    }
    // The session is checked before the body: a guest learns nothing about validation.
    assert_eq!(
        call(&app, "PUT", own, None, Some(ORIGIN), Some(birth))
            .await
            .0,
        401
    );
    let (_, _, kept) = call(&app, "GET", own, Some(a), None, None).await;
    assert_eq!(
        json(&kept)["bio"],
        json!(bio),
        "rejected saves leave the Bio intact"
    );
    assert_eq!(
        call(
            &app,
            "PUT",
            own,
            Some(a),
            Some(ORIGIN),
            Some(command(4, Some("Riêng mới"), &policies))
        )
        .await
        .0,
        200
    );
    // A new server context over the persisted schema still rejects the old public validator.
    let reopened = super::app(&pool).await;
    let verified = get(&reopened, &path, &[public.etag()]).await;
    verified.assert_full(Some("Accept"));
    assert_eq!(verified.body, revoked_all.body);

    // One confirmation cannot widen another field or be replayed after a new version.
    policies["bio"] = json!("everyone");
    let mut disclose = command(5, Some("Riêng mới"), &policies);
    disclose["confirmed_public_field"] = json!("followers_list");
    assert_eq!(
        call(
            &app,
            "PUT",
            own,
            Some(a),
            Some(ORIGIN),
            Some(disclose.clone())
        )
        .await
        .0,
        422
    );
    disclose["confirmed_public_field"] = json!("bio");
    assert_eq!(
        call(
            &app,
            "PUT",
            own,
            Some(a),
            Some(ORIGIN),
            Some(disclose.clone())
        )
        .await
        .0,
        200
    );
    assert_eq!(
        call(&app, "PUT", own, Some(a), Some(ORIGIN), Some(disclose))
            .await
            .0,
        409
    );
    let restored = get(&app, &path, &[verified.etag()]).await;
    restored.assert_full(Some("Accept"));
    assert_eq!(restored.json()["bio"], "Riêng mới");
    assert!(restored.json().get("relationships").is_none());

    let recent = datetime!(2026-11-19 01:00 UTC);
    let mut expected = Vec::new();
    for offset in 0..13 {
        let work = Uuid::now_v7();
        publish(
            &pool,
            work,
            a,
            "Tác phẩm đúng tác giả",
            "Văn bản",
            recent - time::Duration::minutes(offset),
        )
        .await;
        expected.push(work.to_string());
    }
    publish(
        &pool,
        Uuid::now_v7(),
        b,
        "Tác phẩm của người trùng tên",
        "Văn bản",
        recent + time::Duration::hours(1),
    )
    .await;
    let withdrawn = Uuid::now_v7();
    publish(
        &pool,
        withdrawn,
        a,
        "Mới rút",
        "Không còn công khai",
        recent + time::Duration::hours(2),
    )
    .await;
    sqlx::query("DELETE FROM publications WHERE work_id = $1")
        .bind(withdrawn)
        .execute(&pool)
        .await
        .unwrap();
    let unpublished = Uuid::now_v7();
    sqlx::query("INSERT INTO works(id, owner_id) VALUES($1, $2)")
        .bind(unpublished)
        .bind(a)
        .execute(&pool)
        .await
        .unwrap();

    let first = get(&app, &path, &[]).await.json();
    let rows = |page: &Value| {
        page["publications"]["works"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["work_id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(rows(&first), expected[..12]);
    let cursor = first["publications"]["next_cursor"].as_str().unwrap();
    let second = get(&app, &format!("{path}?cursor={cursor}"), &[])
        .await
        .json();
    assert_eq!(rows(&second), expected[12..]);
    let other_handle = PgStore::new(pool.clone())
        .own_handle(PrincipalId::from_uuid(b))
        .await
        .unwrap()
        .handle;
    let other = get(
        &app,
        &format!("/api/v1/authors/{other_handle}?cursor={cursor}"),
        &[],
    )
    .await
    .json();
    assert_eq!(other["publications"], json!({"state":"restart"}));
    let handle_state = PgStore::new(pool.clone())
        .own_handle(PrincipalId::from_uuid(a))
        .await
        .unwrap();
    assert_eq!(
        (
            handle_state.handle.as_str(),
            handle_state.setup_complete,
            handle_state.version,
            handle_state.remaining_changes
        ),
        (handle, false, 0, 2)
    );
    assert!(handle_state.aliases.is_empty());
}

pub(super) async fn get_protobuf(app: &Router, path: &str, etag: Option<&str>) -> Reply {
    let mut request = Request::builder()
        .uri(path)
        .header(header::ACCEPT, "application/protobuf");
    if let Some(etag) = etag {
        request = request.header(header::IF_NONE_MATCH, etag);
    }
    let response = exchange(app, request.body(Body::empty()).unwrap()).await;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    Reply {
        status,
        headers,
        body: body.to_vec(),
    }
}

fn protobuf_etag(bytes: &[u8]) -> String {
    oracle(&[b"application/protobuf\0".as_slice(), bytes].concat())
}

// AC-03: exact HTTP bodies captured with this seed on develop@4dbbe2d3, before account_kind.
#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn member_publication_and_profile_keep_pre_label_bytes_and_validators(pool: PgPool) {
    let app = app(&pool).await;
    sqlx::query(
        "UPDATE publications SET published_at = '2026-10-30 08:00:00+00' WHERE work_id = $1",
    )
    .bind(dev_seed::SAMPLE_WORK)
    .execute(&pool)
    .await
    .unwrap();
    let member = super::handle::create(&pool, "member-etag", "Nhật Ánh").await;
    sqlx::query("INSERT INTO author_handle_names (handle, principal_id) VALUES ('ngay-nang', $1)")
        .bind(member.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE author_profiles SET current_handle = 'ngay-nang' WHERE principal_id = $1")
        .bind(member.as_uuid())
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE author_handle_rollout SET ready = true WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();

    for (path, json, pb) in [
        (
            publication_path(dev_seed::SAMPLE_WORK),
            include_bytes!("../fixtures/conditional_reads/member-publication.json").as_slice(),
            include_bytes!("../fixtures/conditional_reads/member-publication.pb").as_slice(),
        ),
        (
            "/api/v1/authors/ngay-nang".into(),
            include_bytes!("../fixtures/conditional_reads/member-profile.json").as_slice(),
            include_bytes!("../../contracts/http/v1/fixtures/profile.author.current.pb").as_slice(),
        ),
    ] {
        let full = get(&app, &path, &[]).await;
        full.assert_full(Some("Accept"));
        assert_eq!(full.body, json, "{path}");
        get(&app, &path, &[&oracle(json)])
            .await
            .assert_not_modified(full.etag());

        let full = get_protobuf(&app, &path, None).await;
        assert_eq!(full.status, StatusCode::OK);
        assert_eq!(full.body, pb, "{path}");
        assert_eq!(full.etag(), protobuf_etag(pb));
        get_protobuf(&app, &path, Some(full.etag()))
            .await
            .assert_not_modified(full.etag());
    }
}

#[sqlx::test(migrator = "vink_app::persistence::MIGRATOR")]
async fn bot_account_kind_invalidates_pre_label_etag_while_member_omits_field(pool: PgPool) {
    use prost::Message;
    use vink_app::domain::principal::PenName;
    use vink_app::http::proto::{common_pb, discovery_pb, profile_pb, publication_pb};
    use vink_app::persistence::bot;

    let app = app(&pool).await;
    sqlx::query("UPDATE author_handle_rollout SET ready = true WHERE singleton")
        .execute(&pool)
        .await
        .unwrap();
    let store = PgStore::new(pool.clone());
    let created = bot::create(&store, Uuid::now_v7(), &PenName::parse("Bot ETag").unwrap())
        .await
        .unwrap();
    let bot_id = created.bound.principal;
    let bot_handle = store.own_handle(bot_id).await.unwrap().handle;
    let subject = Uuid::now_v7();
    let admin_id = super::handle::create(&pool, &subject.to_string(), "Admin ETag").await;
    vink_app::persistence::moderation::grant_admin_seat(
        &mut pool.acquire().await.unwrap(),
        "fixture",
        admin_id,
        None,
        Some(&FixtureInvalidation(subject)),
    )
    .await
    .unwrap();
    let (bot_work, _) = super::author_account_kind::publish_bot_work(
        &pool,
        admin_id,
        bot_id,
        "Bài Bot ETag",
        "Nội dung kiểm ETag.",
    )
    .await;

    let strip_author_kind = |projection: &mut Option<common_pb::AuthorProjection>| {
        if let Some(common_pb::AuthorProjection {
            kind: Some(common_pb::author_projection::Kind::Linked(author)),
        }) = projection.as_mut()
        {
            author.account_kind = None;
        }
    };

    // AC-04: Pre-label ETag (without account_kind) receives 200 with new body and new ETag on both codecs.
    let bot_pub_path = publication_path(bot_work);
    let bot_profile_path = format!("/api/v1/authors/{bot_handle}");
    for path in [
        LIST.to_string(),
        bot_pub_path.clone(),
        bot_profile_path.clone(),
    ] {
        let full = get(&app, &path, &[]).await;
        full.assert_full(Some("Accept"));
        // Re-serializing a serde_json::Value sorts object keys and changes the old validator.
        // This fixture has exactly one bot. Remove only its trailing field, keeping all other bytes.
        let body = std::str::from_utf8(&full.body).unwrap();
        let field = r#","account_kind":"bot""#;
        assert_eq!(body.matches(field).count(), 1, "{path}");
        let legacy_json_etag = oracle(body.replace(field, "").as_bytes());
        assert_ne!(
            legacy_json_etag,
            full.etag(),
            "json etag must change: {path}"
        );
        let replayed = get(&app, &path, &[&legacy_json_etag]).await;
        replayed.assert_full(Some("Accept"));
        assert_eq!(replayed.body, full.body);
        get(&app, &path, &[full.etag()])
            .await
            .assert_not_modified(full.etag());

        let pb = get_protobuf(&app, &path, None).await;
        assert_eq!(pb.status, StatusCode::OK);
        assert_eq!(pb.etag(), protobuf_etag(&pb.body));
        let legacy_pb_bytes = if path == LIST {
            let mut decoded = discovery_pb::WorkList::decode(pb.body.as_slice()).unwrap();
            for card in &mut decoded.works {
                if card.work_id == bot_work.to_string() {
                    strip_author_kind(&mut card.author);
                }
            }
            decoded.encode_to_vec()
        } else if path == bot_pub_path {
            let mut decoded = publication_pb::Publication::decode(pb.body.as_slice()).unwrap();
            strip_author_kind(&mut decoded.author);
            decoded.encode_to_vec()
        } else {
            let mut decoded = profile_pb::AuthorResolution::decode(pb.body.as_slice()).unwrap();
            if let Some(profile_pb::author_resolution::State::Current(current)) =
                decoded.state.as_mut()
            {
                current.author.as_mut().unwrap().account_kind = None;
            }
            decoded.encode_to_vec()
        };
        let legacy_pb_etag = protobuf_etag(&legacy_pb_bytes);
        assert_ne!(legacy_pb_etag, pb.etag(), "pb etag must change: {path}");
        let replayed = get_protobuf(&app, &path, Some(&legacy_pb_etag)).await;
        assert_eq!(replayed.status, StatusCode::OK, "pb {path}");
        assert_eq!(replayed.body, pb.body);
        get_protobuf(&app, &path, Some(pb.etag()))
            .await
            .assert_not_modified(pb.etag());
    }
}

#[path = "conditional_reads/product_moderation.rs"]
mod product_moderation;
