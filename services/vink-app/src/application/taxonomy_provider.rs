//! Local taxonomy qualification contract. It has no transport and cannot dispatch externally.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use vink_markdown_text::{Event, Tag, TagEnd, commonmark};

use crate::domain::document::{Document, DocumentFormat};
use crate::domain::taxonomy::MAX_AI_REFS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    InputBudget,
    Contract,
    OutputBudget,
    Schema,
    TooManyRefs,
    OutsideSnapshot,
    Timeout,
    RateLimited,
    Document,
    InvalidChildren,
}
impl Failure {
    pub fn code(self) -> &'static str {
        match self {
            Self::InputBudget => "input_budget",
            Self::Contract => "contract",
            Self::OutputBudget => "output_budget",
            Self::Schema => "schema",
            Self::TooManyRefs => "too_many_refs",
            Self::OutsideSnapshot => "outside_snapshot",
            Self::Timeout => "timeout",
            Self::RateLimited => "rate_limited",
            Self::Document => "document",
            Self::InvalidChildren => "invalid_children",
        }
    }
    pub fn retryable(self) -> bool {
        matches!(self, Self::Timeout | Self::RateLimited)
    }
}

pub const POLICY: &str = "taxonomy-v1";
pub const MODEL: &str = "loopback-v1";
const INSTRUCTIONS: &str = include_str!("taxonomy-policy-v1.txt");
const SCHEMA: &str = include_str!("taxonomy-output-v1.json");
const MAX_BYTES: usize = 128 * 1024;
// Conservative version-1 estimate: one possible token per UTF-8 byte.
const TOKEN_BUDGET: usize = 64 * 1024;
pub const MAX_CATALOG: i64 = 2048;

#[derive(Clone, Serialize)]
pub struct Child {
    pub id: Uuid,
    pub label: String,
    pub parent: Uuid,
    pub parent_label: String,
    pub description: Option<String>,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Scenario {
    Success,
    Manual,
    Empty,
    Unknown,
    Six,
    Timeout,
    #[serde(rename = "429")]
    RateLimit,
    Late,
    Malformed,
}
impl Scenario {
    pub fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Manual => "manual",
            Self::Empty => "empty",
            Self::Unknown => "unknown",
            Self::Six => "six",
            Self::Timeout => "timeout",
            Self::RateLimit => "429",
            Self::Late => "late",
            Self::Malformed => "malformed",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DispatchId {
    pub job: Uuid,
    pub attempt: i32,
}

pub struct Request {
    dispatch: DispatchId,
    // Never implement Debug/Serialize on the complete request: the suffix contains manuscript data.
    pub catalog: Vec<Child>,
    prefix: String,
    suffix: String,
}
impl Request {
    pub fn bytes(&self) -> usize {
        self.prefix.len() + self.suffix.len()
    }
}

pub fn policy_digest() -> String {
    Sha256::digest([POLICY, INSTRUCTIONS, SCHEMA].join("\n"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn project(doc: &Document) -> String {
    if doc.format() == DocumentFormat::Default {
        return doc.source().to_owned();
    }
    let mut text = String::new();
    for event in commonmark(doc.source()) {
        match event {
            Event::Text(s) | Event::Code(s) | Event::Html(s) => text.push_str(&s),
            Event::SoftBreak | Event::HardBreak => text.push('\n'),
            Event::Start(Tag::BlockQuote(_)) => text.push_str("> "),
            Event::Start(Tag::Item) => text.push_str("• "),
            Event::End(
                TagEnd::Paragraph
                | TagEnd::Heading(_)
                | TagEnd::Item
                | TagEnd::CodeBlock
                | TagEnd::BlockQuote(_),
            )
            | Event::Rule => text.push_str("\n\n"),
            _ => {}
        }
    }
    text
}

pub fn prepare(
    dispatch: DispatchId,
    doc: &Document,
    title: &str,
    roots: &[Uuid],
    version: i64,
    catalog: Vec<Child>,
) -> Result<Request, Failure> {
    if doc.source().len() > MAX_BYTES || catalog.len() > MAX_CATALOG as usize {
        return Err(Failure::InputBudget);
    }
    let prefix = serde_json::to_string(&(POLICY, INSTRUCTIONS, SCHEMA, version, &catalog))
        .map_err(|_| Failure::Contract)?;
    let suffix =
        serde_json::to_string(&(roots, title, project(doc))).map_err(|_| Failure::Contract)?;
    let request = Request {
        dispatch,
        catalog,
        prefix,
        suffix,
    };
    if request.bytes() > TOKEN_BUDGET {
        Err(Failure::InputBudget)
    } else {
        Ok(request)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Output {
    children: Vec<Uuid>,
}

pub struct Candidates(Vec<Uuid>);
impl Candidates {
    pub(crate) fn into_ids(self) -> Vec<Uuid> {
        self.0
    }
}

pub fn parse_output(raw: &[u8], request: &Request) -> Result<Candidates, Failure> {
    if raw.len() > 1024 {
        return Err(Failure::OutputBudget);
    }
    let output: Output = serde_json::from_slice(raw).map_err(|_| Failure::Schema)?;
    if output.children.len() > MAX_AI_REFS {
        return Err(Failure::TooManyRefs);
    }
    if !output
        .children
        .iter()
        .all(|id| request.catalog.iter().any(|entry| entry.id == *id))
    {
        return Err(Failure::OutsideSnapshot);
    }
    Ok(Candidates(output.children))
}

pub struct Reply {
    pub(crate) dispatch: DispatchId,
    pub(crate) outcome: Result<Candidates, Failure>,
}
pub fn simulate(request: &Request, scenario: Scenario, manual: &[Uuid]) -> Reply {
    Reply {
        dispatch: request.dispatch,
        outcome: simulate_output(request, scenario, manual),
    }
}
fn simulate_output(
    request: &Request,
    scenario: Scenario,
    manual: &[Uuid],
) -> Result<Candidates, Failure> {
    use Scenario::*;
    let ids = match scenario {
        Timeout => return Err(Failure::Timeout),
        RateLimit => return Err(Failure::RateLimited),
        Malformed => return parse_output(b"{}", request),
        Manual => manual.to_vec(),
        Empty => vec![],
        Unknown => vec![Uuid::nil()],
        Six => {
            let mut ids: Vec<_> = request.catalog.iter().take(6).map(|c| c.id).collect();
            ids.resize(6, Uuid::nil());
            ids
        }
        Success | Late => request.catalog.iter().take(2).map(|c| c.id).collect(),
    };
    parse_output(
        &serde_json::to_vec(&Output { children: ids }).map_err(|_| Failure::Schema)?,
        request,
    )
}

#[cfg(test)]
mod taxonomy_contract_tests {
    use super::*;

    #[test]
    fn projection_preserves_lines_stanzas_quote_negation_and_source() {
        let raw = "# Đêm\n\n*Không* về\nđêm nay\n\n> “Đừng đi.”";
        let doc = Document::new(DocumentFormat::Markdown, raw).unwrap();
        assert_eq!(
            project(&doc),
            "Đêm\n\nKhông về\nđêm nay\n\n> “Đừng đi.”\n\n\n\n"
        );
        assert_eq!(doc.source(), raw);
        assert_eq!(
            project(&Document::new(DocumentFormat::Default, raw).unwrap()),
            raw
        );
    }
    #[test]
    fn complete_catalog_budget_and_strict_output() {
        let child = |i| Child {
            id: Uuid::from_u128(i),
            parent: Uuid::nil(),
            parent_label: "Gốc".into(),
            label: "Con".into(),
            description: None,
        };
        let doc = Document::new(DocumentFormat::Default, "không").unwrap();
        let dispatch = DispatchId {
            job: Uuid::nil(),
            attempt: 1,
        };
        let req = prepare(dispatch, &doc, "", &[], 1, (1..=210).map(child).collect()).unwrap();
        assert_eq!(req.catalog.len(), 210);
        let raw = serde_json::to_vec(&Output {
            children: vec![Uuid::from_u128(210)],
        })
        .unwrap();
        assert!(parse_output(&raw, &req).is_ok());
        assert!(parse_output(br#"{"children":[],"tool":"x"}"#, &req).is_err());
        assert!(prepare(dispatch, &doc, "", &[], 1, (1..=2000).map(child).collect()).is_err());
    }
}
