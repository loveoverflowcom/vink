//! Typed document owners. Decision authority continues to come from the v1 registry.
use super::record::{self, Key, Registry};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, path::Path};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Specification {
    pub schema_version: u16,
    pub title: String,
    pub scope: String,
    pub decision_domains: Vec<String>,
    pub section: Vec<Section>,
    #[serde(default)]
    pub decision_reading: Vec<DecisionReading>,
    #[serde(default)]
    pub implementation: Vec<Implementation>,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    #[serde(default)]
    pub dependency_boundary: Vec<DependencyBoundary>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Section {
    pub kind: RequirementKind,
    pub title: String,
    pub context: String,
    pub requirement: Vec<Requirement>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum RequirementKind {
    Requirement,
    UseCase,
    Invariant,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Requirement {
    pub id: String,
    pub title: String,
    pub statement: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<String>,
    pub acceptance: Option<String>,
    pub priority: Option<String>,
    pub priority_context: Option<String>,
    pub design_proposal: Option<String>,
    pub source_note: Option<String>,
    pub brief_status: Option<BriefStatus>,
    pub implementation_scope: Option<String>,
    pub verification_needed: Option<String>,
    /// Present when the requirement no longer applies. The ID and its original wording stay so
    /// old links resolve; `by` names the requirements that now own its meaning.
    pub replaced: Option<Replacement>,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Replacement {
    /// `YYYY-MM-DD` of the decision that replaced the requirement.
    pub since: String,
    pub by: Vec<String>,
    pub disposition: String,
}

impl Replacement {
    /// `01/12/2026` for `2026-12-01`, the date style of the Vietnamese documents.
    pub fn since_label(&self) -> String {
        let mut parts = self.since.split('-');
        match (parts.next(), parts.next(), parts.next()) {
            (Some(y), Some(m), Some(d)) => format!("{d}/{m}/{y}"),
            _ => self.since.clone(),
        }
    }
}

fn valid_date(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && (1..=12).contains(&raw[5..7].parse::<u8>().unwrap_or(0))
        && (1..=31).contains(&raw[8..10].parse::<u8>().unwrap_or(0))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum BriefStatus {
    ProductConfirmed,
    Deferred,
    Open,
}

impl BriefStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::ProductConfirmed => "PRODUCT_CONFIRMED",
            Self::Deferred => "DEFERRED",
            Self::Open => "OPEN",
        }
    }
}
#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct DecisionReading {
    pub revision: String,
    pub payload_sha256: String,
    pub requirement_id: String,
    pub explanation: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Implementation {
    pub requirement_id: String,
    pub implemented_scope: String,
    pub issue_ownership: String,
    pub limitations: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct Evidence {
    pub id: String,
    pub title: String,
    pub source: String,
    pub command: String,
    pub result: Outcome,
    pub observation: String,
    pub boundary: Boundary,
    pub boundary_detail: String,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Outcome {
    Passed,
    Failed,
    NotRun,
    Mixed,
    Unsupported,
}

impl Outcome {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Passed => "PASS",
            Self::Failed => "FAIL",
            Self::NotRun => "NOT_RUN",
            Self::Mixed => "Một phần",
            Self::Unsupported => "UNSUPPORTED",
        }
    }
}
#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(super) enum Boundary {
    Unit,
    Model,
    Proof,
    Lint,
    Suite,
    Compile,
    Browser,
    Postgres,
    Native,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub(super) struct DependencyBoundary {
    pub id: String,
    pub title: String,
    pub rationale: String,
    pub package: String,
    pub forbidden_dependencies: Vec<String>,
}

fn require_text(values: &[&str]) -> Result<(), String> {
    if values.iter().any(|v| v.trim().is_empty()) {
        Err("missing descriptive metadata".into())
    } else {
        Ok(())
    }
}

fn insert_id(ids: &mut BTreeSet<String>, id: &str) -> Result<(), String> {
    record::validate_id(id)?;
    if ids.insert(id.to_owned()) {
        Ok(())
    } else {
        Err(format!("duplicate ID {id}"))
    }
}

fn reference(root: &Path, folder: &Path, link: &str) -> Result<(), String> {
    let name = link.split('#').next().unwrap_or("");
    if name.is_empty() || Path::new(name).is_absolute() {
        return Err(format!("invalid local reference {link}"));
    }
    let file = folder
        .join(name)
        .canonicalize()
        .map_err(|e| format!("{link}: {e}"))?;
    if !file.starts_with(root) || !file.is_file() {
        return Err(format!("invalid source {link}"));
    }
    if let Some((_, fragment)) = link.split_once('#') {
        let text = record::read_file(&file)?;
        let found = !fragment.is_empty()
            && text.lines().any(|line| {
                let heading = line.trim_start_matches('#');
                if heading.len() == line.len() || !heading.starts_with(' ') {
                    return false;
                }
                let slug: String = heading
                    .trim()
                    .to_lowercase()
                    .chars()
                    .filter(|c| c.is_alphanumeric() || " _-".contains(*c))
                    .map(|c| if c == ' ' { '-' } else { c })
                    .collect();
                slug == fragment
            });
        if !found {
            return Err(format!("missing source heading {link}"));
        }
    }
    Ok(())
}

impl Specification {
    pub fn validate(
        &self,
        root: &Path,
        folder: &Path,
        registry: &Registry,
        ids: &mut BTreeSet<String>,
    ) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err(format!(
                "unsupported specification version {}",
                self.schema_version
            ));
        }
        require_text(&[&self.title, &self.scope])?;
        if self.section.is_empty() {
            return Err("missing specification sections".into());
        }
        let mut domains = BTreeSet::new();
        for domain in &self.decision_domains {
            if !domains.insert(domain)
                || !registry
                    .entries
                    .values()
                    .any(|e| e.content.domain == *domain)
            {
                return Err(format!("duplicate or unknown decision domain {domain}"));
            }
        }
        let mut owned = BTreeSet::new();
        let mut replaced = Vec::new();
        for section in &self.section {
            require_text(&[&section.title])?;
            reference(root, folder, &section.context)?;
            if section.requirement.is_empty() {
                return Err(format!("empty section {}", section.title));
            }
            for r in &section.requirement {
                insert_id(ids, &r.id)?;
                owned.insert(&r.id);
                require_text(&[&r.title])?;
                if r.statement.is_none() && r.acceptance.is_none() {
                    return Err(format!("{}: missing rule or acceptance", r.id));
                }
                for exception in &r.exceptions {
                    require_text(&[exception])?;
                }
                for v in [
                    &r.statement,
                    &r.acceptance,
                    &r.priority,
                    &r.priority_context,
                    &r.design_proposal,
                    &r.source_note,
                    &r.implementation_scope,
                    &r.verification_needed,
                ]
                .into_iter()
                .flatten()
                {
                    require_text(&[v])?;
                }
                if let Some(replacement) = &r.replaced {
                    if !valid_date(&replacement.since) || replacement.by.is_empty() {
                        return Err(format!("{}: invalid replacement", r.id));
                    }
                    require_text(&[&replacement.disposition])?;
                    replaced.push((&r.id, replacement));
                }
            }
        }
        // A replacement points at live requirements of this owner: never itself, never another
        // replaced one, so a reader reaches the current rule in one step.
        for (id, replacement) in &replaced {
            for target in &replacement.by {
                let live = owned.contains(target) && !replaced.iter().any(|(r, _)| *r == target);
                if target == *id || !live {
                    return Err(format!("{id}: invalid replacement target {target}"));
                }
            }
        }
        let mut readings = BTreeSet::new();
        for reading in &self.decision_reading {
            let key = Key::parse(&reading.revision)?;
            let entry = registry
                .entries
                .get(&key)
                .ok_or_else(|| format!("invalid decision reading {key}"))?;
            if reading.payload_sha256 != entry.hash {
                return Err(format!("{key}: decision reading digest mismatch"));
            }
            if !owned.contains(&reading.requirement_id)
                || !readings.insert((&reading.requirement_id, key))
            {
                return Err(format!(
                    "invalid decision reading {} for {}",
                    reading.revision, reading.requirement_id
                ));
            }
            require_text(&[&reading.explanation])?;
        }
        let mut implemented = BTreeSet::new();
        for item in &self.implementation {
            if !owned.contains(&item.requirement_id) || !implemented.insert(&item.requirement_id) {
                return Err(format!(
                    "invalid implementation reference {}",
                    item.requirement_id
                ));
            }
            require_text(&[
                &item.implemented_scope,
                &item.issue_ownership,
                &item.limitations,
            ])?;
        }
        for item in &self.evidence {
            insert_id(ids, &item.id)?;
            require_text(&[
                &item.title,
                &item.command,
                &item.observation,
                &item.boundary_detail,
            ])?;
            reference(root, folder, &item.source)?;
        }
        for rule in &self.dependency_boundary {
            insert_id(ids, &rule.id)?;
            require_text(&[&rule.title, &rule.rationale, &rule.package])?;
            if rule.forbidden_dependencies.is_empty() {
                return Err(format!("{}: empty dependency boundary", rule.id));
            }
        }
        Ok(())
    }
}
