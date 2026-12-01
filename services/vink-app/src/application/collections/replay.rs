use std::collections::BTreeMap;

use serde::Deserialize;
use uuid::Uuid;

use super::*;
use crate::{
    application::profile::AuthorAttribution,
    domain::{
        collections::{Metadata, MetadataReviewStatus, WorkMembership},
        document::{Document, DocumentData, DocumentFormat, TitledDocument},
        ids::{EvaluationId, PrincipalId},
        publication::Audience,
    },
};

const VECTORS: &str = include_str!("../../../behavior/collections/collections-vectors.json");

fn work_id(n: u128) -> WorkId {
    WorkId::from_uuid(Uuid::from_u128(n))
}
fn collection_id(n: u128) -> CollectionId {
    CollectionId::from_uuid(Uuid::from_u128(n))
}
fn principal(n: u128) -> PrincipalId {
    PrincipalId::from_uuid(Uuid::from_u128(n))
}
fn evaluation(n: u128) -> EvaluationId {
    EvaluationId::from_uuid(Uuid::from_u128(n))
}
fn metadata(n: u128) -> Metadata {
    Metadata::new(format!("Mùa mưa {n}"), Some("Ở lại".into())).unwrap()
}
fn work_facts(n: u128, live: bool) -> WorkMembership {
    WorkMembership {
        id: work_id(n),
        owner: principal(if n == 4 { 2 } else { 1 }),
        live,
    }
}

#[derive(Deserialize)]
struct Vectors {
    scenarios: Vec<Scenario>,
}
#[derive(Deserialize)]
struct Scenario {
    name: String,
    steps: Vec<Step>,
}
#[derive(Deserialize)]
struct Step {
    command: Command,
    outcome: String,
    state: State,
}
#[derive(Deserialize)]
struct Command {
    op: String,
    actor: u128,
    collection: u128,
    work: u128,
    value: String,
    number: i64,
    order: Vec<u128>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    work_state: BTreeMap<u128, String>,
    shelf: BTreeMap<u128, CollectionState>,
    views: BTreeMap<u128, Vec<u128>>,
    opened: Vec<u128>,
    related: BTreeMap<u128, Vec<u128>>,
    page: Vec<u128>,
    context: Vec<u128>,
    active: bool,
    policy: i64,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CollectionState {
    life: String,
    items: Vec<u128>,
    order_version: i64,
    metadata: u128,
    version: i64,
    audience: String,
    review: String,
}

struct Replay {
    collections: BTreeMap<u128, Collection>,
    works: BTreeMap<u128, String>,
    jobs: BTreeMap<u128, ReviewBinding>,
    active: bool,
    policy: PolicyVersion,
    page: Vec<u128>,
    context: Vec<u128>,
}

impl Replay {
    fn new() -> Self {
        Self {
            collections: BTreeMap::new(),
            works: (1..=4).map(|n| (n, "private".into())).collect(),
            jobs: BTreeMap::new(),
            active: true,
            policy: PolicyVersion::FIRST,
            page: Vec::new(),
            context: Vec::new(),
        }
    }

    fn readable_works(&self) -> Vec<ReadableWork> {
        self.works
            .iter()
            .filter(|(_, state)| matches!(state.as_str(), "published" | "candidate"))
            .map(|(n, _)| ReadableWork {
                id: work_id(*n),
                revision: RevisionId::from_uuid(Uuid::from_u128(*n)),
            })
            .collect()
    }

    fn dispatch(&mut self, c: &Command) -> &'static str {
        self.page.clear();
        self.context.clear();
        match c.op.as_str() {
            "work" => {
                let state = self.works.get_mut(&c.work).unwrap();
                if state == "deleted" {
                    return "work_unavailable";
                }
                state.clone_from(&c.value);
                return "work_changed";
            }
            "retire" => {
                self.active = false;
                return "retired";
            }
            "policy" => {
                self.policy = self.policy.next().unwrap();
                return "policy_changed";
            }
            "create" => {
                if !self.active || c.actor != 1 {
                    return "not_found";
                }
                if self.collections.contains_key(&c.collection) {
                    return "already_exists";
                }
                self.collections.insert(
                    c.collection,
                    Collection::new(collection_id(c.collection), principal(c.actor), metadata(1)),
                );
                return "created";
            }
            "page" | "context" => return self.read(c),
            "resolve" => return self.resolve(c),
            _ => {}
        }
        let Some(target) = self
            .collections
            .get_mut(&c.collection)
            .filter(|_| self.active)
        else {
            return "not_found";
        };
        let actor = principal(c.actor);
        let id = work_id(c.work);
        match c.op.as_str() {
            "add" => outcome(
                target.add(actor, work_facts(c.work, self.works[&c.work] != "deleted")),
                "added",
            ),
            "remove" => outcome(target.remove(actor, id), "removed"),
            "reorder" => outcome(
                target.reorder(
                    actor,
                    c.number,
                    c.order.iter().copied().map(work_id).collect(),
                ),
                "reordered",
            ),
            "edit" => outcome(
                target.edit_metadata(actor, c.number, metadata(c.work)),
                "edited",
            ),
            "request" => {
                match target.request_public(actor, c.number, evaluation(c.work), self.policy) {
                    Ok(Some(job)) => {
                        assert!(self.jobs.insert(c.work, job.binding).is_none());
                        "requested"
                    }
                    Ok(None) => "unchanged",
                    Err(error) => outcome(Err(error), "requested"),
                }
            }
            "close" => outcome(target.make_private(actor), "closed"),
            "delete" => outcome(target.delete(actor).map(|()| Change::Applied), "deleted"),
            unexpected => panic!("unknown command {unexpected}"),
        }
    }

    fn resolve(&mut self, c: &Command) -> &'static str {
        let Some(target) = self.collections.get_mut(&c.collection) else {
            return "stale_review";
        };
        let Some(binding) = self.jobs.get(&c.work).filter(|_| c.actor == 0) else {
            return "stale_review";
        };
        let (decision, label) = match c.value.as_str() {
            "approved" => (ReviewOutcome::Approved, "approved"),
            "rejected" => (ReviewOutcome::Rejected, "rejected"),
            "retryable" => (ReviewOutcome::Retryable, "retryable"),
            value => panic!("unknown decision {value}"),
        };
        outcome(
            apply_metadata_decision(target, *binding, decision, self.policy, self.active),
            label,
        )
    }

    fn read(&mut self, c: &Command) -> &'static str {
        let id = collection_id(c.collection);
        let readable = self.readable_works();
        let view = self
            .collections
            .get(&c.collection)
            .and_then(|target| public_view(target, self.active, self.policy, &readable));
        if c.op == "context" {
            if let Some(value) = selected_context(view.as_ref(), id, work_id(c.work)) {
                self.context = vec![
                    value.position as u128,
                    value.count as u128,
                    value.previous.map_or(0, |w| w.as_uuid().as_u128()),
                    value.next.map_or(0, |w| w.as_uuid().as_u128()),
                ];
            }
            return "context";
        }
        let cursor = (c.work != 0).then(|| PageCursor {
            collection: id,
            projection: projection_stamp(&c.order.iter().copied().map(work_id).collect::<Vec<_>>()),
            after: work_id(c.work),
        });
        match page(view.as_ref(), cursor, NonZeroUsize::MIN) {
            Ok(response) if response.members.is_empty() => "end",
            Ok(response) => {
                self.page = raw_ids(response.members);
                "page"
            }
            Err(PublicReadError::NotFound) => "not_found",
            Err(PublicReadError::InvalidCursor) => "cursor_invalid",
        }
    }

    fn check(&self, state: &State) {
        assert_eq!(self.active, state.active);
        assert_eq!(self.policy.get(), state.policy);
        assert_eq!(self.works, state.work_state);
        assert_eq!(self.page, state.page);
        assert_eq!(self.context, state.context);
        let readable = self.readable_works();
        let mut projected = Vec::new();
        for (&n, expected) in &state.shelf {
            let target = self.collections.get(&n);
            assert_eq!(target.is_none(), expected.life == "missing");
            if let Some(target) = target {
                let owner = target.owner_view(principal(1)).ok();
                assert_eq!(owner.is_some(), expected.life == "live");
                if let Some(owner) = owner {
                    assert_eq!(owner.metadata, &metadata(expected.metadata));
                    assert_eq!(owner.metadata_version, expected.version);
                    assert_eq!(owner.order_version, expected.order_version);
                    assert_eq!(raw_ids(owner.members), expected.items);
                    assert_eq!(
                        owner.requested_audience == Audience::Public,
                        expected.audience == "public"
                    );
                    let review = match owner.review {
                        MetadataReviewStatus::Idle => "idle",
                        MetadataReviewStatus::Pending => "pending",
                        MetadataReviewStatus::Approved => "approved",
                        MetadataReviewStatus::Rejected => "rejected",
                        MetadataReviewStatus::Retryable => "retryable",
                    };
                    assert_eq!(review, expected.review);
                }
            }
            let view =
                target.and_then(|target| public_view(target, self.active, self.policy, &readable));
            assert_eq!(view.is_some(), state.opened.contains(&n));
            if let Some(view) = view {
                assert_eq!(view.metadata, &metadata(expected.metadata));
                assert_eq!(raw_ids(&view.members), state.views[&n]);
                projected.push(view);
            } else {
                assert!(state.views[&n].is_empty());
            }
        }
        for (&work, expected) in &state.related {
            let actual: Vec<_> = related(&projected, work_id(work))
                .map(|view| view.id.as_uuid().as_u128())
                .collect();
            assert_eq!(actual, *expected);
        }
    }
}

fn raw_ids(works: &[WorkId]) -> Vec<u128> {
    works.iter().map(|id| id.as_uuid().as_u128()).collect()
}

fn outcome(result: Result<Change, Error>, applied: &'static str) -> &'static str {
    match result {
        Ok(Change::Applied) => applied,
        Ok(Change::Unchanged) => "unchanged",
        Err(Error::NotFound) => "not_found",
        Err(Error::ForeignWork) => "foreign_work",
        Err(Error::WorkUnavailable) => "work_unavailable",
        Err(Error::OrderConflict { .. }) => "order_conflict",
        Err(Error::InvalidOrder) => "invalid_order",
        Err(Error::MetadataConflict { .. }) => "metadata_conflict",
        Err(Error::StaleReview) => "stale_review",
        Err(Error::VersionExhausted | Error::InvalidStoredState) => {
            panic!("unexpected collection integrity error")
        }
    }
}

#[test]
fn quint_collections_replays_through_domain_and_application() {
    let vectors: Vectors = serde_json::from_str(VECTORS).unwrap();
    assert_eq!(vectors.scenarios.len(), 2);
    for scenario in vectors.scenarios {
        let mut core = Replay::new();
        for (index, step) in scenario.steps.iter().enumerate() {
            assert_eq!(
                core.dispatch(&step.command),
                step.outcome,
                "{} step {} ({})",
                scenario.name,
                index + 1,
                step.command.op
            );
            core.check(&step.state);
        }
    }
}

#[test]
fn page_cursors_do_not_expose_hidden_membership_changes() {
    let actor = principal(1);
    let mut collection = Collection::new(collection_id(1), actor, metadata(1));
    let policy = PolicyVersion::FIRST;
    for work in [1, 2] {
        collection.add(actor, work_facts(work, true)).unwrap();
    }
    let review = collection
        .request_public(actor, 1, evaluation(1), policy)
        .unwrap()
        .unwrap();
    apply_metadata_decision(
        &mut collection,
        review.binding,
        ReviewOutcome::Approved,
        policy,
        true,
    )
    .unwrap();
    let readable: Vec<_> = [1, 2]
        .into_iter()
        .map(|n| ReadableWork {
            id: work_id(n),
            revision: RevisionId::from_uuid(Uuid::from_u128(n)),
        })
        .collect();
    let first_view = public_view(&collection, true, policy, &readable).unwrap();
    let cursor = page(Some(&first_view), None, NonZeroUsize::MIN)
        .unwrap()
        .next
        .unwrap();
    collection.add(actor, work_facts(3, true)).unwrap();
    collection
        .reorder(actor, 4, vec![work_id(3), work_id(1), work_id(2)])
        .unwrap();
    let view = public_view(&collection, true, policy, &readable).unwrap();
    let second_page = page(Some(&view), Some(cursor), NonZeroUsize::MIN).unwrap();
    assert_eq!(second_page.members, &[work_id(2)]);
    assert_eq!(second_page.count, 2);
    let narrowed = public_view(&collection, true, policy, &readable[1..]).unwrap();
    assert_eq!(
        page(Some(&narrowed), Some(cursor), NonZeroUsize::MIN),
        Err(PublicReadError::InvalidCursor)
    );
    assert_eq!(
        page(None, Some(cursor), NonZeroUsize::MIN),
        Err(PublicReadError::NotFound)
    );
}

#[test]
fn callbacks_require_every_binding_and_never_publish_changed_metadata() {
    let actor = principal(1);
    let mut collection = Collection::new(collection_id(1), actor, metadata(1));
    let policy = PolicyVersion::FIRST;
    let current = collection
        .request_public(actor, 1, evaluation(1), policy)
        .unwrap()
        .unwrap();
    for binding in [
        ReviewBinding {
            collection: collection_id(2),
            ..current.binding
        },
        ReviewBinding {
            generation: 2,
            ..current.binding
        },
        ReviewBinding {
            metadata_version: 2,
            ..current.binding
        },
        ReviewBinding {
            evaluation: evaluation(2),
            ..current.binding
        },
        ReviewBinding {
            metadata_digest: [0; 32],
            ..current.binding
        },
        ReviewBinding {
            policy: policy.next().unwrap(),
            ..current.binding
        },
    ] {
        assert_eq!(
            apply_metadata_decision(
                &mut collection,
                binding,
                ReviewOutcome::Approved,
                policy,
                true
            ),
            Err(Error::StaleReview)
        );
        assert!(public_view(&collection, true, policy, &[]).is_none());
    }
    apply_metadata_decision(
        &mut collection,
        current.binding,
        ReviewOutcome::Approved,
        policy,
        true,
    )
    .unwrap();
    assert_eq!(
        public_view(&collection, true, policy, &[])
            .unwrap()
            .metadata,
        &metadata(1)
    );
    collection.edit_metadata(actor, 1, metadata(2)).unwrap();
    assert!(public_view(&collection, true, policy, &[]).is_none());
    assert_eq!(
        apply_metadata_decision(
            &mut collection,
            current.binding,
            ReviewOutcome::Approved,
            policy,
            true
        ),
        Err(Error::StaleReview)
    );
}

#[test]
fn publication_tombstones_are_not_body_read_facts() {
    let id = work_id(1);
    let author = AuthorAttribution::project("Mai".into(), None, false);
    for read in [
        ReaderWork::Hidden { work_id: id },
        ReaderWork::AuthorDeleted { work_id: id },
        ReaderWork::ReviewWithdrawn {
            work_id: id,
            author: author.clone(),
        },
    ] {
        assert_eq!(ReadableWork::from_reader(&read), None);
    }
    let document = Document::parse(DocumentData {
        format: DocumentFormat::Default.as_str().into(),
        source: "Một ngày mưa.".into(),
    })
    .unwrap();
    let revision = RevisionId::from_uuid(Uuid::from_u128(71));
    let published = ReaderWork::Published(PublicWork {
        work_id: id,
        revision_id: revision,
        content: TitledDocument::author(document, Some("Mưa")).unwrap(),
        author,
        published_at: time::OffsetDateTime::UNIX_EPOCH,
        tags: Vec::new(),
        children: Vec::new(),
    });
    assert_eq!(
        ReadableWork::from_reader(&published),
        Some(ReadableWork { id, revision })
    );
}

#[test]
fn quint_collection_counterexamples_are_refused_by_core() {
    #[derive(Deserialize)]
    struct Counterexample {
        violation: Vec<Scenario>,
    }

    for (raw, last_outcome) in [
        (
            include_str!("../../../behavior/collections/collections-or-counterexample.json"),
            "work_changed",
        ),
        (
            include_str!("../../../behavior/collections/collections-pending-counterexample.json"),
            "requested",
        ),
        (
            include_str!("../../../behavior/collections/collections-stale-counterexample.json"),
            "stale_review",
        ),
    ] {
        let vectors: Counterexample = serde_json::from_str(raw).unwrap();
        let [scenario] = vectors.violation.as_slice() else {
            panic!("counterexample should have one scenario");
        };
        let mut core = Replay::new();
        let mut actual = "";
        for step in &scenario.steps {
            actual = core.dispatch(&step.command);
        }
        assert_eq!(actual, last_outcome, "{}", scenario.name);
        let collection = &core.collections[&1];
        assert!(
            public_view(collection, true, core.policy, &core.readable_works()).is_none(),
            "{}",
            scenario.name
        );
    }
}

#[test]
fn rehydration_checks_stored_state_and_metadata_binding() {
    use crate::domain::collections::MetadataReview;

    let owner = principal(1);
    let mut collection = Collection::new(collection_id(1), owner, metadata(1));
    collection.add(owner, work_facts(1, true)).unwrap();
    let review = collection
        .request_public(owner, 1, evaluation(1), PolicyVersion::FIRST)
        .unwrap()
        .unwrap();
    let facts = collection.facts().clone();
    assert_eq!(Collection::restore(facts.clone()).unwrap(), collection);

    let mut corrupted = facts.clone();
    corrupted.members.push(work_id(1));
    assert_eq!(
        Collection::restore(corrupted),
        Err(Error::InvalidStoredState)
    );

    let mut corrupted = facts.clone();
    corrupted.review = MetadataReview::Resolved(
        ReviewBinding {
            metadata_digest: [0; 32],
            ..review.binding
        },
        ReviewOutcome::Approved,
    );
    assert_eq!(
        Collection::restore(corrupted),
        Err(Error::InvalidStoredState)
    );

    let mut corrupted = facts;
    corrupted.deleted = true;
    assert_eq!(
        Collection::restore(corrupted),
        Err(Error::InvalidStoredState)
    );
}

#[test]
fn competing_membership_changes_fence_reorder_and_readd_appends() {
    let owner = principal(1);
    let mut collection = Collection::new(collection_id(1), owner, metadata(1));
    for work in [1, 2] {
        assert_eq!(
            collection.add(owner, work_facts(work, true)),
            Ok(Change::Applied)
        );
    }
    let initial = collection.owner_view(owner).unwrap().order_version;
    assert_eq!(
        collection.add(owner, work_facts(2, true)),
        Ok(Change::Unchanged)
    );
    assert_eq!(collection.owner_view(owner).unwrap().order_version, initial);

    collection.add(owner, work_facts(3, true)).unwrap();
    assert_eq!(
        collection.reorder(owner, initial, vec![work_id(2), work_id(1)]),
        Err(Error::OrderConflict {
            current: initial + 1
        })
    );
    collection.remove(owner, work_id(1)).unwrap();
    assert_eq!(
        collection.reorder(owner, initial + 1, vec![work_id(3), work_id(2), work_id(1)]),
        Err(Error::OrderConflict {
            current: initial + 2
        })
    );

    collection.add(owner, work_facts(1, true)).unwrap();
    assert_eq!(
        raw_ids(collection.owner_view(owner).unwrap().members),
        [2, 3, 1]
    );
}
