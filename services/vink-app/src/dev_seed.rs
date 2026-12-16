//! Synthetic development fixture, applied only by `vink-app dev-seed` in the local profile.
//!
//! It is not a migration and never runs at startup. Every value is labelled as sample data so it
//! cannot pass for real authors, statistics or community content.

use sqlx::PgPool;
use sqlx::types::Json;
use uuid::{Uuid, uuid};

use crate::domain::document::{Document, DocumentFormat, TitledDocument};
use crate::domain::revision::RevisionContent;

/// Owner of the sample work. `.env.example` points `VINK_DEV_PRINCIPAL` here.
pub const SAMPLE_AUTHOR: Uuid = uuid!("11111111-1111-4111-8111-111111111111");
/// A second principal for checking that drafts stay private to their owner.
pub const OTHER_PRINCIPAL: Uuid = uuid!("22222222-2222-4222-8222-222222222222");
pub const SAMPLE_WORK: Uuid = uuid!("33333333-3333-4333-8333-333333333333");
pub const SAMPLE_REVISION: Uuid = uuid!("44444444-4444-4444-8444-444444444444");

pub const SAMPLE_TITLE: &str = "[Mẫu] Mưa trên phố cũ";

/// Published stanzas: original synthetic verse written for this fixture.
pub const PUBLISHED_STANZAS: [&[&str]; 2] = [
    &[
        "Phố cũ mưa giăng sợi mỏng,",
        "mái ngói rêu xanh lặng thầm.",
        "Ai để quên chiếc ô vàng",
        "bên hiên quán nước ven sông.",
    ],
    &[
        "Mực loang trên trang giấy trắng,",
        "chữ nghiêng như gió qua cầu.",
        "Câu thơ chưa kịp đặt tên",
        "    đã theo mưa về rất lâu.",
    ],
];

/// Exists only in the working draft; public surfaces must never show it.
pub const DRAFT_ONLY_LINE: &str = "Khổ đang viết dở — chưa công khai.";

/// A Markdown poem: lines joined by `\n`, stanzas separated by one blank line.
fn poem(stanzas: &[&[&str]]) -> TitledDocument {
    let source = stanzas
        .iter()
        .map(|lines| lines.join("\n").replace("\n    ", "\n&#32;&#32;&#32;&#32;"))
        .collect::<Vec<_>>()
        .join("\n\n");
    let document = Document::new(
        DocumentFormat::Markdown,
        format!("# {SAMPLE_TITLE}\n\n{source}"),
    )
    .expect("fixture document is valid");
    TitledDocument::author(document, None).expect("fixture title is valid")
}

/// Idempotent: existing fixture rows are left untouched.
pub async fn apply(pool: &PgPool) -> Result<(), sqlx::Error> {
    let published =
        RevisionContent::new(poem(&PUBLISHED_STANZAS)).expect("fixture revision is valid");
    let mut draft_stanzas: Vec<&[&str]> = PUBLISHED_STANZAS.to_vec();
    draft_stanzas.push(&[DRAFT_ONLY_LINE]);
    let draft = poem(&draft_stanzas);

    let mut tx = pool.begin().await?;
    for (id, name) in [
        (SAMPLE_AUTHOR, "Tác giả mẫu (dữ liệu phát triển)"),
        (OTHER_PRINCIPAL, "Người viết khác (dữ liệu phát triển)"),
    ] {
        sqlx::query(
            "INSERT INTO principals (id, display_name) VALUES ($1, $2) ON CONFLICT (id) DO NOTHING",
        )
        .bind(id)
        .bind(name)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query("INSERT INTO works (id, owner_id) VALUES ($1, $2) ON CONFLICT (id) DO NOTHING")
        .bind(SAMPLE_WORK)
        .bind(SAMPLE_AUTHOR)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO revisions (id, work_id, title, document, content_hash, created_by)
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (id) DO NOTHING",
    )
    .bind(SAMPLE_REVISION)
    .bind(SAMPLE_WORK)
    .bind(published.title().as_str())
    .bind(Json(published.content().document().to_data()))
    .bind(published.hash().as_str())
    .bind(SAMPLE_AUTHOR)
    .execute(&mut *tx)
    .await?;
    // The paired publication state (#158) is seeded only once, with the work: a later run must
    // never re-create a pointer the author has since withdrawn. A schema older than #158 gets the
    // pointer alone, and that migration's backfill pairs it.
    let paired: bool = sqlx::query_scalar("SELECT to_regclass('work_publications') IS NOT NULL")
        .fetch_one(&mut *tx)
        .await?;
    let seed_pointer = if paired {
        sqlx::query(
            "INSERT INTO work_publications (work_id, audience, lifecycle, generation,
                                            intent_revision_id, intent_generation,
                                            pointer_revision_id, pointer_intent_generation,
                                            ever_public, public_epoch,
                                            policy_version, updated_at)
             VALUES ($1, 'public', 'active', 2, $2, 2, $2, 2, ARRAY[$2], 1, 1, now())
             ON CONFLICT (work_id) DO NOTHING",
        )
        .bind(SAMPLE_WORK)
        .bind(SAMPLE_REVISION)
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1
    } else {
        true
    };
    if seed_pointer {
        if paired {
            sqlx::query(
                "INSERT INTO work_revision_moderation (work_id, revision_id, decision_version,
                                                       moderation, provenance_kind)
                 VALUES ($1, $2, 2, 'approved', 'legacy_bootstrap')
                 ON CONFLICT (work_id, revision_id) DO NOTHING",
            )
            .bind(SAMPLE_WORK)
            .bind(SAMPLE_REVISION)
            .execute(&mut *tx)
            .await?;
        }
        sqlx::query(
            "INSERT INTO publications (work_id, revision_id, generation, published_at)
             VALUES ($1, $2, 2, now()) ON CONFLICT (work_id) DO NOTHING",
        )
        .bind(SAMPLE_WORK)
        .bind(SAMPLE_REVISION)
        .execute(&mut *tx)
        .await?;
    }
    // This named sample also seeds pre-label schemas in upgrade tests. Its title is
    // authoritative on both sides of the migration, so no inferred label is needed.
    sqlx::query(
        "INSERT INTO working_drafts (work_id, version, title, document)
         VALUES ($1, 1, $2, $3) ON CONFLICT (work_id) DO NOTHING",
    )
    .bind(SAMPLE_WORK)
    .bind(draft.title().as_str())
    .bind(Json(draft.document().to_data()))
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}
