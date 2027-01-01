//! Background evaluation worker for work publication reviews (#159, #536, MOD-01..09, MOD-14).
//!
//! Claims jobs from `work_evaluation_jobs`, asks the evaluator outside any database lock, and
//! applies the answer through [`crate::persistence::evaluation::finish_job`], which re-checks
//! the claim, the automation mode and the decision fence in the applying commit.
//!
//! `VINK_EVALUATOR=openai-moderation` asks the free OpenAI moderation endpoint
//! ([`crate::openai_moderation`]); it is opt-in and not yet qualified under MOD-06.
//! Otherwise no AI runs. The owner's bootstrap of 25/11/2026 (#536) runs the consumer with
//! the scripted mock by default in every profile, production included: the mock reads no content,
//! calls no network and approves each valid submission (`approve` bound to the job on its first
//! claim). It is not content moderation. Three switches stay apart:
//!
//! - `VINK_WORKER_EVALUATION=disabled` stops the consumer. With the matching App setting, new
//!   submissions go to people and existing jobs wait for the consumer or a Staff reroute.
//! - `VINK_EVALUATOR=manual` keeps the consumer running without an evaluator: every claimed job
//!   goes to the human queue and a scenario bound earlier is never reused.
//! - An admin pause (MOD-14, `moderation_automation_state`) is the business stop. It lives in the
//!   database, wins over this configuration and survives restarts; the worker never writes it.
//!
//! The local profile also honours the other scripted verdicts (`VINK_MOCK_EVALUATION_SCENARIO`);
//! production accepts only `approve`.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use crate::application::ports::StoreError;
use crate::domain::moderation::WorkEvaluatorAnswer;
use crate::domain::moderation::automation::EvaluatorReadiness;
pub use crate::evaluation_settings::{EvaluationSettings, Evaluator};
use crate::openai_moderation::{self, OpenAiModeration};
use crate::persistence::evaluation::{
    AnsweredBy, ClaimedJob, JobOutcome, MOCK_SCENARIOS, claim_job, finish_answered_job,
    scripted_outcome, submitted_text,
};
use sqlx::postgres::PgPool;
use tokio::sync::watch;
use uuid::Uuid;

pub struct EvaluationWorker {
    pool: PgPool,
    settings: EvaluationSettings,
    openai: Option<OpenAiModeration>,
    worker_id: String,
    processed_count: AtomicU64,
}

impl EvaluationWorker {
    /// `openai` is used only when `settings` select it; without it those jobs go to people.
    pub fn new(
        pool: PgPool,
        settings: EvaluationSettings,
        openai: Option<OpenAiModeration>,
    ) -> Self {
        let worker_id = format!("eval-worker-{}", Uuid::now_v7());
        Self {
            pool,
            settings,
            openai,
            worker_id,
            processed_count: AtomicU64::new(0),
        }
    }

    pub fn processed(&self) -> u64 {
        self.processed_count.load(Ordering::Relaxed)
    }

    /// One claim and finish with test-friendly settings (every scripted verdict honoured, no
    /// default scenario, no retry backoff). Returns whether a job was claimed.
    pub async fn run_once(pool: &PgPool, worker_id: &str) -> Result<bool, StoreError> {
        Ok(Self::pass(pool, worker_id, &Self::test_settings())
            .await?
            .is_some())
    }

    /// Settings for tests: every scripted verdict honoured, no default scenario (a job without a
    /// bound scenario goes to people), no retry backoff.
    pub fn test_settings() -> EvaluationSettings {
        EvaluationSettings {
            mock_scenarios: &MOCK_SCENARIOS,
            mock_scenario: None,
            retry_backoff: Duration::ZERO,
            ..EvaluationSettings::default()
        }
    }

    /// One claim and finish under `settings`, without a provider.
    pub async fn pass(
        pool: &PgPool,
        worker_id: &str,
        settings: &EvaluationSettings,
    ) -> Result<Option<JobOutcome>, StoreError> {
        Self::pass_with(pool, worker_id, settings, None).await
    }

    /// One claim and finish under `settings`, asking `openai` when the settings select it.
    pub async fn pass_with(
        pool: &PgPool,
        worker_id: &str,
        settings: &EvaluationSettings,
        openai: Option<&OpenAiModeration>,
    ) -> Result<Option<JobOutcome>, StoreError> {
        if !settings.enabled {
            return Ok(None);
        }
        let lease = i64::try_from(settings.lease_duration.as_secs().max(1)).unwrap_or(30);
        let Some(claim) = claim_job(pool, worker_id, lease, settings.default_scenario()).await?
        else {
            return Ok(None);
        };
        let (answered_by, outcome) = match settings.evaluator {
            Evaluator::OpenAiModeration => (
                AnsweredBy::Provider {
                    model: openai_moderation::MODEL,
                },
                Self::ask_openai(pool, worker_id, &claim, openai).await?,
            ),
            Evaluator::Mock | Evaluator::Manual => {
                let scripted = (!claim.exceeded_attempt_budget())
                    .then(|| scripted_outcome(&claim, settings.honoured_scenarios()))
                    .flatten();
                (AnsweredBy::Script, scripted)
            }
        };
        let backoff = i64::try_from(settings.retry_backoff.as_secs()).unwrap_or(0);
        let verdict = outcome.is_some();
        let finished =
            finish_answered_job(pool, worker_id, &claim, outcome, answered_by, backoff).await?;
        tracing::info!(
            job = %claim.id,
            claim_generation = claim.claim_generation,
            attempt = claim.attempts,
            evaluator = settings.evaluator.as_str(),
            verdict,
            scenario = claim.scenario.as_deref().unwrap_or("none"),
            outcome = ?finished,
            "evaluation job finished"
        );
        Ok(Some(finished))
    }

    /// The provider call, outside any transaction. A spent attempt budget, a missing provider or
    /// a claim that no longer holds sends nothing out; people decide or the finish is stale.
    async fn ask_openai(
        pool: &PgPool,
        worker_id: &str,
        claim: &ClaimedJob,
        openai: Option<&OpenAiModeration>,
    ) -> Result<Option<WorkEvaluatorAnswer>, StoreError> {
        let Some(openai) = openai else {
            return Ok(None);
        };
        // A lost acknowledgement may hide a flagged answer. Only a committed
        // retry (new job id) can send again. Reclaims go to a person.
        if claim.exceeded_attempt_budget()
            || claim.claim_generation != 1
            || claim.scenario.as_deref() != Some(EvaluatorReadiness::OpenAiUnqualified.routing())
        {
            return Ok(None);
        }
        Ok(Some(
            openai
                .moderate(claim.id, async {
                    submitted_text(pool, worker_id, claim).await.ok().flatten()
                })
                .await,
        ))
    }

    /// Supervised loop for a tokio task.
    pub async fn run(self, mut stopped: watch::Receiver<bool>) {
        if !self.settings.enabled {
            tracing::warn!(
                "evaluation consumer disabled: existing jobs wait for the consumer or a Staff reroute"
            );
            return;
        }
        tracing::info!(
            worker_id = %self.worker_id,
            evaluator = self.settings.evaluator.as_str(),
            mock = self.settings.default_scenario().unwrap_or("none"),
            "evaluation worker started"
        );
        let mut backoff = self.settings.poll_min;
        loop {
            if *stopped.borrow() {
                tracing::info!("evaluation worker stopping on signal");
                break;
            }
            match Self::pass_with(
                &self.pool,
                &self.worker_id,
                &self.settings,
                self.openai.as_ref(),
            )
            .await
            {
                Ok(Some(_)) => {
                    self.processed_count.fetch_add(1, Ordering::Relaxed);
                    backoff = self.settings.poll_min;
                }
                Ok(None) => {
                    tokio::select! {
                        _ = tokio::time::sleep(backoff) => {
                            backoff = (backoff * 2).min(self.settings.poll_max);
                        }
                        _ = stopped.changed() => {}
                    }
                }
                Err(error) => {
                    tracing::error!(error = %error.for_log(), "evaluation worker pass error");
                    tokio::select! {
                        _ = tokio::time::sleep(self.settings.poll_max) => {}
                        _ = stopped.changed() => {}
                    }
                }
            }
        }
    }
}
