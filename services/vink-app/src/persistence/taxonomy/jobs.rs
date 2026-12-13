//! Short PostgreSQL transactions for local taxonomy jobs. Lock order follows the override writer:
//! publication → grant → catalog → job. Claiming holds only the job lock, never across dispatch.
use super::{overrides, resolution_nodes};
use crate::application::ports::StoreError;
use crate::application::taxonomy_provider::{self as provider, Child, Request, Scenario};
use crate::domain::document::{Document, DocumentData};
use crate::domain::ids::{RevisionId, TagId, WorkId};
use crate::domain::taxonomy::{
    AiOutcome, AiResponse, AiResult, CatalogTree, EnrichmentGeneration, OverrideVersion,
    RevisionClassification, WorkTags, classify_sources, decide_ai_result,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

#[derive(Debug)]
pub enum Error {
    Storage,
    Denied,
    Conflict,
    Invalid,
}
impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
impl From<StoreError> for Error {
    fn from(_: StoreError) -> Self {
        Self::Storage
    }
}

#[derive(sqlx::FromRow)]
struct Fixture {
    work_id: Uuid,
    revision_id: Uuid,
    grant_id: Uuid,
    epoch: i64,
    pointer_generation: i64,
    control_id: Uuid,
    enabled: bool,
    basis: String,
    catalog_version: i64,
}

async fn fixture(
    tx: &mut Transaction<'_, Postgres>,
    revision: Uuid,
    actor: Option<Uuid>,
) -> Result<Fixture, Error> {
    // Read the grant identity without locking it first, then follow the publication writer's
    // lock order. Pin this same principal in the locked lookup below, including worker calls.
    let (work, owner): (Uuid, Uuid) = sqlx::query_as(
        "SELECT work_id,principal_id FROM taxonomy_fixture_grants WHERE revision_id=$1
         AND database_name=current_database() AND recovery_binding=taxonomy_scratch_binding()",
    )
    .bind(revision)
    .fetch_optional(&mut **tx)
    .await?
    .ok_or(Error::Denied)?;
    if actor.is_some_and(|id| id != owner) {
        return Err(Error::Denied);
    }
    overrides::lock_publication_prefix(tx, WorkId::from_uuid(work)).await?;
    super::super::principal::require_active(tx, crate::domain::ids::PrincipalId::from_uuid(owner))
        .await
        .map_err(|e| match e {
            StoreError::UnknownPrincipal | StoreError::PrincipalSuspended => Error::Denied,
            _ => Error::Storage,
        })?;
    let row: (Uuid,i64,i64,Uuid,bool,String) = sqlx::query_as(
        "SELECT g.id,wp.public_epoch,p.generation,g.control_id,g.enabled,g.basis FROM taxonomy_fixture_grants g
         JOIN work_publications wp USING(work_id) JOIN publications p ON p.work_id=g.work_id AND p.revision_id=g.revision_id JOIN readable_work_publications rp ON rp.work_id=g.work_id AND rp.revision_id=g.revision_id
         WHERE g.revision_id=$1 AND g.database_name=current_database() AND g.recovery_binding=taxonomy_scratch_binding() AND g.principal_id=$2
         FOR UPDATE OF g")
        .bind(revision).bind(owner).fetch_optional(&mut **tx).await?.ok_or(Error::Denied)?;
    let catalog_version = sqlx::query_scalar("SELECT version FROM tag_catalog FOR SHARE")
        .fetch_one(&mut **tx)
        .await?;
    Ok(Fixture {
        work_id: work,
        revision_id: revision,
        grant_id: row.0,
        epoch: row.1,
        pointer_generation: row.2,
        control_id: row.3,
        enabled: row.4,
        basis: row.5,
        catalog_version,
    })
}
async fn catalog(conn: &mut PgConnection) -> Result<Vec<Child>, Error> {
    let rows: Vec<(Uuid, String, Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT c.id,c.label,p.id,p.label,c.description FROM tags c JOIN tags p ON p.id=c.parent_id
         WHERE c.status='active' AND p.status='active' ORDER BY c.id LIMIT $1",
    )
    .bind(provider::MAX_CATALOG + 1)
    .fetch_all(conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, label, parent, parent_label, description)| Child {
            id,
            label,
            parent,
            parent_label,
            description,
        })
        .collect())
}
async fn roots(conn: &mut PgConnection, revision: Uuid) -> Result<Vec<Uuid>, Error> {
    Ok(sqlx::query_scalar("SELECT t.tag_id FROM revisions r JOIN work_metadata_snapshot_tags t ON t.snapshot_id=r.metadata_snapshot_id WHERE r.id=$1 AND t.slot>0 ORDER BY t.slot")
        .bind(revision).fetch_all(conn).await?)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    pub request_id: Uuid,
    pub scenario: Scenario,
    #[serde(default)]
    pub children: Vec<Uuid>,
}

pub async fn enqueue(pool: &PgPool, revision: Uuid, actor: Uuid, run: Run) -> Result<Uuid, Error> {
    if run.children.len() > 10 || (run.scenario != Scenario::Manual && !run.children.is_empty()) {
        return Err(Error::Invalid);
    }
    let mut tx = pool.begin().await?;
    let f = fixture(&mut tx, revision, Some(actor)).await?;
    if !f.enabled {
        return Err(Error::Denied);
    }
    materialize(&mut tx, &f).await?;
    if let Some((id, matches))=sqlx::query_as::<_,(Uuid,bool)>("SELECT id,grant_id=$2 AND epoch=$3 AND scenario=$4 AND manual_ids=$5 AND pointer_generation=$6 AND control_id=$7 FROM taxonomy_jobs WHERE request_id=$1")
        .bind(run.request_id).bind(f.grant_id).bind(f.epoch).bind(run.scenario.name()).bind(&run.children).bind(f.pointer_generation).bind(f.control_id).fetch_optional(&mut *tx).await? {
        return if matches {Ok(id)} else {Err(Error::Conflict)};
    }
    let id=sqlx::query_scalar("INSERT INTO taxonomy_jobs(grant_id,revision_id,epoch,generation,catalog_version,provenance,scenario,manual_ids,request_id,pointer_generation,control_id)
        SELECT $1,$2,$3,coalesce(max(generation),0)+1,$4,$5,$6,$7,$8,$9,$10 FROM taxonomy_jobs WHERE grant_id=$1 AND epoch=$3 RETURNING id")
        .bind(f.grant_id).bind(revision).bind(f.epoch).bind(f.catalog_version)
        .bind(if run.scenario==Scenario::Manual {"MANUAL"} else {"MOCK"}).bind(run.scenario.name()).bind(&run.children).bind(run.request_id).bind(f.pointer_generation).bind(f.control_id).fetch_one(&mut *tx).await?;
    tx.commit().await?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
pub struct Claim {
    pub id: Uuid,
    revision_id: Uuid,
    grant_id: Uuid,
    epoch: i64,
    pointer_generation: i64,
    control_id: Uuid,
    generation: i64,
    catalog_version: i64,
    attempts: i32,
    scenario: String,
    manual_ids: Vec<Uuid>,
}

async fn materialize(tx: &mut Transaction<'_, Postgres>, f: &Fixture) -> Result<(), Error> {
    sqlx::query("WITH event AS (DELETE FROM taxonomy_publication_events
        WHERE grant_id=$1 AND epoch=$2 AND pointer_generation=$3 AND control_id=$4 RETURNING *)
        INSERT INTO taxonomy_jobs(grant_id,revision_id,epoch,pointer_generation,control_id,generation,catalog_version,provenance,scenario)
        SELECT grant_id,revision_id,epoch,pointer_generation,control_id,
            1+coalesce((SELECT max(generation) FROM taxonomy_jobs WHERE grant_id=$1 AND epoch=$2),0),catalog_version,'MOCK','success' FROM event")
        .bind(f.grant_id).bind(f.epoch).bind(f.pointer_generation).bind(f.control_id).execute(&mut **tx).await?;
    Ok(())
}

async fn consume_event(pool: &PgPool) -> Result<(), Error> {
    let mut tx = pool.begin().await?;
    let event: Option<(Uuid,Uuid,i64,i64,Uuid)> = sqlx::query_as("SELECT grant_id,revision_id,epoch,pointer_generation,control_id FROM taxonomy_publication_events ORDER BY grant_id,epoch,pointer_generation LIMIT 1")
        .fetch_optional(&mut *tx).await?;
    if let Some((grant, revision, epoch, pointer, control)) = event {
        match fixture(&mut tx, revision, None).await {
            Ok(f)
                if f.enabled
                    && f.grant_id == grant
                    && f.epoch == epoch
                    && f.pointer_generation == pointer
                    && f.control_id == control =>
            {
                materialize(&mut tx, &f).await?
            }
            Ok(_) | Err(Error::Denied) => {
                sqlx::query("DELETE FROM taxonomy_publication_events WHERE grant_id=$1 AND epoch=$2 AND pointer_generation=$3")
                    .bind(grant).bind(epoch).bind(pointer).execute(&mut *tx).await?;
            }
            Err(e) => return Err(e),
        }
    }
    tx.commit().await?;
    Ok(())
}

pub async fn claim(pool: &PgPool) -> Result<Option<Claim>, Error> {
    consume_event(pool).await?;
    // All worker processes share two scratch dispatch slots. The admission lock is
    // transaction-scoped and is released before request building or simulated latency.
    let mut tx = pool.begin().await?;
    let acquired: bool = sqlx::query_scalar("SELECT pg_try_advisory_xact_lock(739,1)")
        .fetch_one(&mut *tx)
        .await?;
    if !acquired {
        return Ok(None);
    }
    // Crashing on the final attempt cannot leave a permanently running job.
    sqlx::query("UPDATE taxonomy_jobs SET state='failed',reason='lease_exhausted',lease_until=NULL,finished_at=now()
        WHERE state='running' AND lease_until<=now() AND attempts=3").execute(&mut *tx).await?;
    let claimed=sqlx::query_as("WITH candidate AS (
        SELECT j.id FROM taxonomy_jobs j JOIN taxonomy_fixture_grants g ON g.id=j.grant_id
        WHERE (SELECT count(*) FROM taxonomy_jobs WHERE state='running' AND lease_until>now())<2
          AND g.database_name=current_database() AND g.recovery_binding=taxonomy_scratch_binding() AND j.attempts<3 AND
          ((j.state IN ('queued','retry') AND j.available_at<=now()) OR (j.state='running' AND j.lease_until<=now()))
        ORDER BY j.created_at,j.id LIMIT 1 FOR UPDATE OF j SKIP LOCKED)
        UPDATE taxonomy_jobs j SET state='running',attempts=attempts+1,lease_until=now()+interval '15 seconds',reason=NULL
        FROM candidate WHERE j.id=candidate.id RETURNING j.*").fetch_optional(&mut *tx).await?;
    tx.commit().await?;
    Ok(claimed)
}

async fn admitted(tx: &mut Transaction<'_, Postgres>, ticket: &Claim) -> Result<bool, Error> {
    let f = match fixture(tx, ticket.revision_id, None).await {
        Ok(f) => f,
        Err(Error::Denied) => return Ok(false),
        Err(e) => return Err(e),
    };
    if !f.enabled
        || ticket.control_id != f.control_id
        || ticket.pointer_generation != f.pointer_generation
        || f.grant_id != ticket.grant_id
        || f.epoch != ticket.epoch
        || f.catalog_version != ticket.catalog_version
    {
        return Ok(false);
    }
    Ok(sqlx::query_scalar::<_,bool>("SELECT true FROM taxonomy_jobs j WHERE j.id=$1 AND j.state='running' AND j.attempts=$2 AND j.lease_until>clock_timestamp()
        AND j.policy=$3 AND j.model=$4 AND j.policy_digest=$5 AND NOT EXISTS(SELECT 1 FROM taxonomy_jobs n WHERE n.grant_id=j.grant_id AND n.epoch=j.epoch AND n.generation>j.generation)
        FOR UPDATE OF j").bind(ticket.id).bind(ticket.attempts).bind(provider::POLICY).bind(provider::MODEL).bind(provider::policy_digest()).fetch_optional(&mut **tx).await?.is_some())
}

async fn stale(tx: &mut Transaction<'_, Postgres>, ticket: &Claim) -> Result<(), Error> {
    sqlx::query("UPDATE taxonomy_jobs SET state='stale',reason='fence',finished_at=now(),lease_until=NULL WHERE id=$1 AND state='running' AND attempts=$2 AND lease_until>clock_timestamp()")
        .bind(ticket.id).bind(ticket.attempts).execute(&mut **tx).await?;
    Ok(())
}

pub async fn dispatch(
    pool: &PgPool,
    ticket: &Claim,
) -> Result<Option<Result<Request, provider::Failure>>, Error> {
    let mut tx = pool.begin().await?;
    if !admitted(&mut tx, ticket).await? {
        stale(&mut tx, ticket).await?;
        tx.commit().await?;
        return Ok(None);
    }
    let (title, sqlx::types::Json(data)): (String, sqlx::types::Json<DocumentData>) =
        sqlx::query_as("SELECT title,document FROM revisions WHERE id=$1")
            .bind(ticket.revision_id)
            .fetch_one(&mut *tx)
            .await?;
    let catalog = catalog(&mut tx).await?;
    let roots = roots(&mut tx, ticket.revision_id).await?;
    let req = Document::parse(data)
        .map_err(|_| provider::Failure::Document)
        .and_then(|doc| {
            provider::prepare(
                ticket.dispatch_id(),
                &doc,
                &title,
                &roots,
                ticket.catalog_version,
                catalog,
            )
        });
    tx.commit().await?;
    Ok(Some(req))
}

impl Claim {
    pub fn scenario(&self) -> Result<Scenario, Error> {
        serde_json::from_value(serde_json::Value::String(self.scenario.clone()))
            .map_err(|_| Error::Storage)
    }

    pub fn manual_ids(&self) -> &[Uuid] {
        &self.manual_ids
    }

    pub fn failed_dispatch(&self, code: provider::Failure) -> provider::Reply {
        provider::Reply {
            dispatch: self.dispatch_id(),
            outcome: Err(code),
        }
    }

    fn dispatch_id(&self) -> provider::DispatchId {
        provider::DispatchId {
            job: self.id,
            attempt: self.attempts,
        }
    }
}

pub async fn complete(
    pool: &PgPool,
    ticket: &Claim,
    reply: provider::Reply,
    bytes: usize,
) -> Result<(), Error> {
    if reply.dispatch != ticket.dispatch_id() {
        return Ok(());
    }
    let response = reply.outcome;
    let mut tx = pool.begin().await?;
    if !admitted(&mut tx, ticket).await? {
        stale(&mut tx, ticket).await?;
        tx.commit().await?;
        return Ok(());
    }
    let revision = RevisionId::from_uuid(ticket.revision_id);
    let generation = EnrichmentGeneration::new(ticket.generation).ok_or(Error::Invalid)?;
    let valid = match response {
        Err(code) => Err(code),
        Ok(output) => {
            let ids = output.into_ids();
            let tree = CatalogTree::restore(resolution_nodes(&mut tx, &ids).await?)
                .map_err(|_| Error::Storage)?;
            let state = RevisionClassification::restore(
                revision,
                generation,
                vec![],
                None,
                vec![],
                OverrideVersion::FIRST,
            )
            .ok_or(Error::Storage)?;
            let result = AiResult {
                revision,
                generation,
                response: AiResponse::Labels(ids.into_iter().map(TagId::from_uuid).collect()),
            };
            match decide_ai_result(&state, &result, &tree) {
                AiOutcome::Replaced(write) => Ok(write
                    .children()
                    .iter()
                    .map(TagId::as_uuid)
                    .collect::<Vec<_>>()),
                _ => Err(provider::Failure::InvalidChildren),
            }
        }
    };
    let reason = valid.as_ref().err().copied();
    let status = match reason {
        None => "applied",
        Some(failure) if failure.retryable() && ticket.attempts < 3 => "retry",
        Some(_) => "failed",
    };
    sqlx::query("UPDATE taxonomy_jobs SET state=$3,reason=$4,result=$5,lease_until=NULL,input_bytes=$6,elapsed_ms=(extract(epoch FROM clock_timestamp()-created_at)*1000)::bigint,
        available_at=now()+attempts*interval '250 milliseconds',finished_at=CASE WHEN $3='retry' THEN NULL ELSE now() END
        WHERE id=$1 AND attempts=$2 AND state='running' AND lease_until>clock_timestamp()")
        .bind(ticket.id).bind(ticket.attempts).bind(status).bind(reason.map(provider::Failure::code)).bind(valid.ok()).bind(bytes as i32).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(())
}

#[derive(Serialize, sqlx::FromRow)]
pub struct Audit {
    pub id: Uuid,
    pub generation: i64,
    pub catalog_version: i64,
    pub policy: String,
    pub model: String,
    pub policy_digest: String,
    pub elapsed_ms: Option<i64>,
    pub provenance: String,
    pub state: String,
    pub attempts: i32,
    pub reason: Option<String>,
    pub input_bytes: Option<i32>,
    pub result: Option<Vec<Uuid>>,
}
#[derive(Serialize)]
pub struct Snapshot {
    pub basis: String,
    pub overrides: Vec<OverrideAudit>,
    pub work_id: Uuid,
    pub revision_id: Uuid,
    pub epoch: i64,
    pub catalog_version: i64,
    pub catalog: Vec<Child>,
    pub roots: Vec<Uuid>,
    pub shadow: Vec<Uuid>,
    pub effective: Vec<Uuid>,
    pub override_version: i64,
    pub jobs: Vec<Audit>,
    pub policy_digest: String,
}
#[derive(Serialize, sqlx::FromRow)]
pub struct OverrideAudit {
    pub version: i64,
    pub tag_id: Uuid,
    pub kind: String,
    pub authority: String,
}

pub async fn fixtures(pool: &PgPool, actor: Uuid) -> Result<Vec<Uuid>, Error> {
    Ok(sqlx::query_scalar("SELECT g.revision_id FROM taxonomy_fixture_grants g JOIN readable_work_publications p USING(work_id,revision_id)
        WHERE g.principal_id=$1 AND g.database_name=current_database() AND g.recovery_binding=taxonomy_scratch_binding() ORDER BY g.revision_id").bind(actor).fetch_all(pool).await?)
}
pub async fn snapshot(pool: &PgPool, revision: Uuid, actor: Uuid) -> Result<Snapshot, Error> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await?;
    let f = fixture(&mut tx, revision, Some(actor)).await?;
    let jobs=sqlx::query_as("SELECT * FROM taxonomy_jobs WHERE grant_id=$1 AND epoch=$2 ORDER BY generation DESC LIMIT 20").bind(f.grant_id).bind(f.epoch).fetch_all(&mut *tx).await?;
    let shadow:Vec<Uuid>=sqlx::query_scalar("SELECT result FROM taxonomy_jobs WHERE grant_id=$1 AND epoch=$2 AND state='applied' AND pointer_generation=$3 AND control_id=$4 AND $5 ORDER BY generation DESC LIMIT 1").bind(f.grant_id).bind(f.epoch).bind(f.pointer_generation).bind(f.control_id).bind(f.enabled).fetch_optional(&mut *tx).await?.unwrap_or_default();
    let rev = RevisionId::from_uuid(revision);
    let version = sqlx::query_scalar(
        "SELECT version FROM revision_tag_override_heads WHERE revision_id=$1 FOR SHARE",
    )
    .bind(revision)
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(1);
    let overrides = overrides::public_overrides(&mut tx, &[revision])
        .await?
        .remove(&revision)
        .unwrap_or_default();
    let mut ids = shadow.clone();
    ids.extend(overrides.iter().map(|o| o.tag.as_uuid()));
    let tree =
        CatalogTree::restore(resolution_nodes(&mut tx, &ids).await?).map_err(|_| Error::Storage)?;
    let ai = shadow
        .iter()
        .copied()
        .map(TagId::from_uuid)
        .collect::<Vec<_>>();
    let effective = classify_sources(&WorkTags::EMPTY, &ai, &overrides, &tree)
        .map_err(|_| Error::Storage)?
        .children()
        .iter()
        .map(TagId::as_uuid)
        .collect();
    let history=sqlx::query_as("SELECT version,tag_id,kind,authority FROM revision_tag_override_changes WHERE revision_id=$1 ORDER BY version DESC LIMIT 20").bind(revision).fetch_all(&mut *tx).await?;
    let snapshot = Snapshot {
        basis: f.basis,
        overrides: history,
        work_id: f.work_id,
        revision_id: f.revision_id,
        epoch: f.epoch,
        catalog_version: f.catalog_version,
        catalog: catalog(&mut tx).await?,
        roots: roots(&mut tx, rev.as_uuid()).await?,
        shadow,
        effective,
        override_version: version,
        jobs,
        policy_digest: provider::policy_digest(),
    };
    tx.commit().await?;
    Ok(snapshot)
}
