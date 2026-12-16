//! Evaluation readiness for App admission and the matching Worker consumer.
use crate::config::Profile;
use std::time::Duration;
use vink_app_core::persistence::evaluation::{MOCK_SCENARIOS, PRODUCTION_MOCK_SCENARIOS};

/// Who gives the verdict for a claimed job.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evaluator {
    /// The scripted mock: the job-bound scenario decides; no content is read.
    Mock,
    /// No evaluator: the human queue decides every job.
    Manual,
    /// The free OpenAI moderation endpoint reads the submitted text (opt-in, not yet qualified
    /// under MOD-06). It can approve or hand over to people; it never rejects.
    OpenAiModeration,
}

impl Evaluator {
    /// Label for logs and operations; never claims an AI review.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mock => "scripted_mock",
            Self::Manual => "manual",
            Self::OpenAiModeration => "openai_moderation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationSettings {
    /// Whether the consumer runs (`VINK_WORKER_EVALUATION`).
    pub enabled: bool,
    pub lease_duration: Duration,
    pub retry_backoff: Duration,
    pub poll_min: Duration,
    pub poll_max: Duration,
    /// Who gives the verdict (`VINK_EVALUATOR`).
    pub evaluator: Evaluator,
    /// Job-bound scripted verdicts honoured in mock mode (production: `approve` only).
    pub mock_scenarios: &'static [&'static str],
    /// Scripted verdict bound to a job on its first claim in mock mode.
    pub mock_scenario: Option<String>,
}

impl Default for EvaluationSettings {
    /// The production defaults of the #536 bootstrap: consumer on, mock approve.
    fn default() -> Self {
        Self {
            enabled: true,
            lease_duration: Duration::from_secs(30),
            retry_backoff: Duration::from_secs(2),
            poll_min: Duration::from_millis(500),
            poll_max: Duration::from_secs(5),
            evaluator: Evaluator::Mock,
            mock_scenarios: &PRODUCTION_MOCK_SCENARIOS,
            mock_scenario: Some("approve".to_owned()),
        }
    }
}

impl EvaluationSettings {
    pub fn readiness(&self) -> vink_app_core::domain::moderation::automation::EvaluatorReadiness {
        use vink_app_core::domain::moderation::automation::EvaluatorReadiness;
        match self.evaluator {
            _ if !self.enabled => EvaluatorReadiness::NotConfigured,
            Evaluator::Mock => EvaluatorReadiness::Mock536,
            Evaluator::Manual => EvaluatorReadiness::NotConfigured,
            Evaluator::OpenAiModeration => EvaluatorReadiness::OpenAiUnqualified,
        }
    }

    pub fn from_lookup(
        profile: Profile,
        get: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let honoured: &'static [&'static str] = match profile {
            Profile::Production => &PRODUCTION_MOCK_SCENARIOS,
            Profile::Local => &MOCK_SCENARIOS,
        };
        let mut settings = Self {
            mock_scenarios: honoured,
            ..Self::default()
        };
        match get("VINK_WORKER_EVALUATION").as_deref().map(str::trim) {
            None | Some("" | "enabled") => settings.enabled = true,
            Some("disabled") => settings.enabled = false,
            Some(other) => {
                return Err(format!(
                    "VINK_WORKER_EVALUATION: expected `enabled` or `disabled`, got `{other}`"
                ));
            }
        }
        match get("VINK_EVALUATOR").as_deref().map(str::trim) {
            None | Some("" | "mock") => settings.evaluator = Evaluator::Mock,
            Some("manual") => settings.evaluator = Evaluator::Manual,
            Some("openai-moderation") => {
                settings.evaluator = Evaluator::OpenAiModeration;
                // A per-minute provider limit needs a longer wait than the mock.
                settings.retry_backoff = Duration::from_secs(30);
            }
            Some(other) => {
                return Err(format!(
                    "VINK_EVALUATOR: expected `mock`, `manual` or `openai-moderation`, got `{other}`"
                ));
            }
        }
        let scenario = get("VINK_MOCK_EVALUATION_SCENARIO")
            .map(|raw| raw.trim().to_owned())
            .filter(|raw| !raw.is_empty());
        match (settings.evaluator, scenario) {
            (Evaluator::Manual | Evaluator::OpenAiModeration, Some(_)) => {
                return Err(
                    "VINK_MOCK_EVALUATION_SCENARIO: set only with `VINK_EVALUATOR=mock`".to_owned(),
                );
            }
            (Evaluator::Manual | Evaluator::OpenAiModeration, None) => {
                settings.mock_scenarios = &[];
                settings.mock_scenario = None;
            }
            (Evaluator::Mock, None) => {}
            (Evaluator::Mock, Some(scenario)) => {
                if !honoured.contains(&scenario.as_str()) {
                    return Err(format!(
                        "VINK_MOCK_EVALUATION_SCENARIO: expected one of {} in the {} profile, got `{scenario}`",
                        honoured.join(", "),
                        match profile {
                            Profile::Production => "production",
                            Profile::Local => "local",
                        }
                    ));
                }
                settings.mock_scenario = Some(scenario);
            }
        }
        Ok(settings)
    }

    /// The scenario bound to a job on its first claim (mock mode only).
    pub fn default_scenario(&self) -> Option<&str> {
        match self.evaluator {
            Evaluator::Mock => self.mock_scenario.as_deref(),
            Evaluator::Manual | Evaluator::OpenAiModeration => None,
        }
    }

    /// The job-bound verdicts honoured now (mock mode only).
    pub fn honoured_scenarios(&self) -> &'static [&'static str] {
        match self.evaluator {
            Evaluator::Mock => self.mock_scenarios,
            Evaluator::Manual | Evaluator::OpenAiModeration => &[],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lookup(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    fn settings(
        profile: Profile,
        pairs: &'static [(&'static str, &'static str)],
    ) -> EvaluationSettings {
        EvaluationSettings::from_lookup(profile, lookup(pairs)).unwrap()
    }

    fn error(profile: Profile, pairs: &'static [(&'static str, &'static str)]) -> String {
        EvaluationSettings::from_lookup(profile, lookup(pairs)).unwrap_err()
    }

    /// #536 AC-01: without any variable every profile runs the consumer with mock approve.
    #[test]
    fn mock_approve_runs_by_default_in_every_profile() {
        for profile in [Profile::Production, Profile::Local] {
            let settings = settings(profile, &[]);
            assert!(settings.enabled, "{profile:?}");
            assert_eq!(settings.evaluator, Evaluator::Mock);
            assert_eq!(settings.default_scenario(), Some("approve"));
            assert!(settings.honoured_scenarios().contains(&"approve"));
        }
        let empty = settings(
            Profile::Production,
            &[
                ("VINK_WORKER_EVALUATION", " "),
                ("VINK_EVALUATOR", ""),
                ("VINK_MOCK_EVALUATION_SCENARIO", ""),
            ],
        );
        assert_eq!(empty, settings(Profile::Production, &[]));
        assert_eq!(
            settings(Profile::Production, &[]),
            EvaluationSettings::default(),
            "the production defaults are the bootstrap defaults"
        );
    }

    #[test]
    fn production_honours_only_approve() {
        assert_eq!(
            settings(Profile::Production, &[]).honoured_scenarios(),
            &["approve"]
        );
        let explicit = settings(
            Profile::Production,
            &[("VINK_MOCK_EVALUATION_SCENARIO", "approve")],
        );
        assert_eq!(explicit, settings(Profile::Production, &[]));
        for scenario in [
            "reject",
            "needs_admin",
            "invalid_output",
            "timeout",
            "provider_error",
        ] {
            let error = EvaluationSettings::from_lookup(Profile::Production, |key| {
                (key == "VINK_MOCK_EVALUATION_SCENARIO").then(|| scenario.to_owned())
            })
            .unwrap_err();
            assert!(
                error.contains("expected one of approve in the production profile"),
                "{error}"
            );
        }
    }

    #[test]
    fn local_accepts_only_known_scenarios() {
        let settings = settings(
            Profile::Local,
            &[("VINK_MOCK_EVALUATION_SCENARIO", "reject")],
        );
        assert_eq!(settings.default_scenario(), Some("reject"));
        assert_eq!(settings.honoured_scenarios(), &MOCK_SCENARIOS);
        let error = error(
            Profile::Local,
            &[("VINK_MOCK_EVALUATION_SCENARIO", "approve-all")],
        );
        assert!(error.contains("approve-all"), "{error}");
    }

    /// Manual keeps the consumer running, binds nothing and honours no bound scenario.
    #[test]
    fn manual_mode_has_no_evaluator() {
        for profile in [Profile::Production, Profile::Local] {
            let settings = settings(profile, &[("VINK_EVALUATOR", "manual")]);
            assert!(settings.enabled);
            assert_eq!(settings.evaluator, Evaluator::Manual);
            assert_eq!(settings.default_scenario(), None);
            assert!(settings.honoured_scenarios().is_empty());
        }
        let error = error(
            Profile::Local,
            &[
                ("VINK_EVALUATOR", "manual"),
                ("VINK_MOCK_EVALUATION_SCENARIO", "approve"),
            ],
        );
        assert!(error.contains("only with `VINK_EVALUATOR=mock`"), "{error}");
    }

    /// The provider is an explicit opt-in: it binds no scenario and honours none bound earlier.
    #[test]
    fn openai_moderation_is_opt_in_and_never_reuses_a_mock_verdict() {
        use vink_app_core::domain::moderation::automation::EvaluatorReadiness;
        for profile in [Profile::Production, Profile::Local] {
            let on = settings(profile, &[("VINK_EVALUATOR", "openai-moderation")]);
            assert_eq!(on.evaluator, Evaluator::OpenAiModeration);
            assert_eq!(on.default_scenario(), None);
            assert!(on.honoured_scenarios().is_empty());
            assert_eq!(on.readiness(), EvaluatorReadiness::OpenAiUnqualified);
        }
        let stopped = settings(
            Profile::Production,
            &[
                ("VINK_EVALUATOR", "openai-moderation"),
                ("VINK_WORKER_EVALUATION", "disabled"),
            ],
        );
        assert_eq!(stopped.readiness(), EvaluatorReadiness::NotConfigured);
        let error = error(
            Profile::Local,
            &[
                ("VINK_EVALUATOR", "openai-moderation"),
                ("VINK_MOCK_EVALUATION_SCENARIO", "approve"),
            ],
        );
        assert!(error.contains("only with `VINK_EVALUATOR=mock`"), "{error}");
    }

    #[test]
    fn consumer_stops_only_when_disabled_and_invalid_values_fail_startup() {
        let settings = settings(
            Profile::Production,
            &[("VINK_WORKER_EVALUATION", "disabled")],
        );
        assert!(!settings.enabled);
        for (key, value) in [
            ("VINK_WORKER_EVALUATION", "off"),
            ("VINK_WORKER_EVALUATION", "true"),
            ("VINK_EVALUATOR", "ai"),
            ("VINK_EVALUATOR", "none"),
        ] {
            let result = EvaluationSettings::from_lookup(Profile::Production, |k| {
                (k == key).then(|| value.to_owned())
            });
            let error = result.unwrap_err();
            assert!(error.starts_with(key), "{error}");
        }
    }

    #[test]
    fn labels_name_the_evaluator_exactly() {
        assert_eq!(Evaluator::OpenAiModeration.as_str(), "openai_moderation");
        assert_eq!(Evaluator::Mock.as_str(), "scripted_mock");
        assert_eq!(Evaluator::Manual.as_str(), "manual");
    }
}
