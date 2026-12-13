//! Background evaluation worker for work publication reviews (#159, #536, MOD-01..09, MOD-14).
//!
//! Claims jobs from `work_evaluation_jobs`, asks the evaluator outside any database lock, and
//! applies the answer through [`crate::persistence::evaluation::finish_job`], which re-checks
//! the claim, the automation mode and the decision fence in the applying commit.
//!
//! No real AI provider exists. The owner's bootstrap of 25/11/2026 (#536) runs the consumer with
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
pub use crate::evaluation_settings::{EvaluationSettings, Evaluator};
use crate::persistence::evaluation::{
    ClaimedJob, JobOutcome, MOCK_SCENARIOS, claim_job, finish_job, scripted_outcome,
};
use sqlx::postgres::PgPool;
use tokio::sync::watch;
use uuid::Uuid;

pub struct EvaluationWorker {
    pool: PgPool,
    settings: EvaluationSettings,
    worker_id: String,
    processed_count: AtomicU64,
}

impl EvaluationWorker {
    pub fn new(pool: PgPool, settings: EvaluationSettings) -> Self {
        let worker_id = format!("eval-worker-{}", Uuid::now_v7());
        Self {
            pool,
            settings,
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

    /// One claim and finish under `settings`.
    pub async fn pass(
        pool: &PgPool,
        worker_id: &str,
        settings: &EvaluationSettings,
    ) -> Result<Option<JobOutcome>, StoreError> {
        let lease = i64::try_from(settings.lease_duration.as_secs().max(1)).unwrap_or(30);
        let Some(claim) = claim_job(pool, worker_id, lease, settings.default_scenario()).await?
        else {
            return Ok(None);
        };
        let outcome = if claim.exceeded_attempt_budget() {
            None
        } else {
            Self::evaluate(&claim, settings)
        };
        let backoff = i64::try_from(settings.retry_backoff.as_secs()).unwrap_or(0);
        let scripted_verdict = outcome.is_some();
        let finished = finish_job(pool, worker_id, &claim, outcome, backoff).await?;
        tracing::info!(
            job = %claim.id,
            claim_generation = claim.claim_generation,
            attempt = claim.attempts,
            evaluator = settings.evaluator.as_str(),
            scripted_verdict,
            scenario = claim.scenario.as_deref().unwrap_or("none"),
            outcome = ?finished,
            "evaluation job finished"
        );
        Ok(Some(finished))
    }

    /// The evaluator call, outside any transaction. Only the scripted mock exists.
    fn evaluate(
        claim: &ClaimedJob,
        settings: &EvaluationSettings,
    ) -> Option<crate::domain::moderation::WorkEvaluatorAnswer> {
        scripted_outcome(claim, settings.honoured_scenarios())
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
            ai_moderation = "not_implemented",
            "evaluation worker started"
        );
        let mut backoff = self.settings.poll_min;
        loop {
            if *stopped.borrow() {
                tracing::info!("evaluation worker stopping on signal");
                break;
            }
            match Self::pass(&self.pool, &self.worker_id, &self.settings).await {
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
                    tracing::error!(%error, "evaluation worker pass error");
                    tokio::select! {
                        _ = tokio::time::sleep(self.settings.poll_max) => {}
                        _ = stopped.changed() => {}
                    }
                }
            }
        }
    }
}
