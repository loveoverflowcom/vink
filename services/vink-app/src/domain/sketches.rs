//! SKT-02, SKT-03, SKT-07. The JSON input is a closed schema. No operator notes
//! or private provenance can become part of a revision or its public projection.
use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_segmentation::UnicodeSegmentation;
use uuid::Uuid;

pub const MAX_BYTES: usize = 32 * 1024;
pub const PUBLIC_LIMIT: i64 = 6;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Voice {
    Work,
    Editor,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Block {
    pub voice: Voice,
    pub verse: bool,
    pub text: String,
    pub source: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    pub id: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub credit: String,
    pub url: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EndingKind {
    WritePrompt,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Ending {
    pub kind: EndingKind,
    pub text: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Document {
    pub schema_version: u8,
    pub frames: Vec<Frame>,
    pub sources: Vec<Source>,
    pub ai_assistance: String,
    pub ending: Ending,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Input {
    pub id: Uuid,
    pub revision: i32,
    pub title: String,
    pub description: String,
    pub lang: String,
    pub slug: String,
    pub tags: Vec<Uuid>,
    pub document: Document,
}

/// Constructed only after structural validation. The digest binds identity,
/// metadata and ordered tag IDs as well as the original Unicode text.
#[derive(Debug)]
pub struct Revision(Input);

fn text(value: &str, max: usize) -> bool {
    !value.trim().is_empty()
        && !value.contains(['<', '>', '\0'])
        && !value
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        && value.graphemes(true).count() <= max
}

fn key(value: &str) -> bool {
    (1..=64).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

// An optional public credit link, never an arbitrary navigation target.
fn credit_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    text(url, 2048)
        && !url.contains(['\\', '"', '\''])
        && !url.contains(char::is_whitespace)
        && host.contains('.')
        && host.split('.').all(|s| {
            !s.is_empty()
                && !s.starts_with('-')
                && !s.ends_with('-')
                && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

impl Document {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != 1
            || !(2..=8).contains(&self.frames.len())
            || !text(&self.ending.text, 600)
            || !text(&self.ai_assistance, 600)
            || self.sources.len() > 8
        {
            return Err("invalid document, ending or limits");
        }
        let mut sources = HashSet::new();
        for source in &self.sources {
            if !key(&source.id)
                || !sources.insert(&source.id)
                || !text(&source.credit, 600)
                || source.url.as_ref().is_some_and(|url| !credit_url(url))
            {
                return Err("invalid or duplicate source");
            }
        }
        let mut frames = HashSet::new();
        for frame in &self.frames {
            if !key(&frame.id) || !frames.insert(&frame.id) || frame.blocks.is_empty() {
                return Err("invalid or duplicate frame");
            }
            let mut length = 0;
            for block in &frame.blocks {
                length += block.text.graphemes(true).count();
                if length > 600 || !text(&block.text, 600) {
                    return Err("invalid text or frame too long");
                }
                if block
                    .source
                    .as_ref()
                    .map_or(block.voice == Voice::Work, |s| !sources.contains(s))
                {
                    return Err("missing or unknown source");
                }
            }
        }
        Ok(())
    }
}

impl Revision {
    pub fn parse(bytes: &[u8]) -> Result<Self, &'static str> {
        if bytes.len() > MAX_BYTES {
            return Err("file exceeds 32 KiB");
        }
        let input: Input =
            serde_json::from_slice(bytes).map_err(|_| "invalid UTF-8 or JSON schema")?;
        if input.id.is_nil()
            || input.revision <= 0
            || !text(&input.title, 120)
            || !text(&input.description, 200)
            || input.slug.len() > 160
            || !input.slug.split('-').all(|s| {
                !s.is_empty()
                    && s.bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
            || !(2..=8).contains(&input.lang.len())
            || !input.lang.bytes().all(|b| b.is_ascii_lowercase())
        {
            return Err("invalid identity or metadata");
        }
        if !(1..=4).contains(&input.tags.len())
            || input.tags.iter().any(Uuid::is_nil)
            || input.tags.iter().collect::<HashSet<_>>().len() != input.tags.len()
        {
            return Err("expected 1–4 distinct tags");
        }
        input.document.validate()?;
        Ok(Self(input))
    }

    pub(crate) fn input(&self) -> &Input {
        &self.0
    }
    pub fn digest(&self) -> String {
        let bytes = serde_json::to_vec(&self.0).expect("only structs, strings and integers");
        use std::fmt::Write;
        let mut digest = String::with_capacity(64);
        for byte in Sha256::digest(bytes) {
            write!(digest, "{byte:02x}").expect("String");
        }
        digest
    }
    pub(crate) fn opening(&self) -> String {
        self.0.document.frames[0].blocks[0]
            .text
            .graphemes(true)
            .take(160)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Never,
    Public(i32),
    Withdrawn(i32),
}

#[derive(Debug)]
pub struct Approval {
    pub id: Uuid,
    pub revision: i32,
    pub digest: String,
    pub replaces: Pointer,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    Publish,
    AlreadyPublic,
}

impl Approval {
    /// A withdrawal is distinct from a first publication. Require a fresh
    /// submission after withdrawal, so neither a lost reply nor a delayed
    /// withdrawal can apply to another lifetime of the same revision.
    pub(crate) fn decide(
        &self,
        latest: i32,
        digest: &str,
        pointer: Pointer,
        count: i64,
    ) -> Result<Decision, &'static str> {
        if latest != self.revision || digest != self.digest {
            return Err("revision or digest changed");
        }
        if pointer == Pointer::Public(latest) {
            return Ok(Decision::AlreadyPublic);
        }
        if self.replaces != pointer || matches!(pointer, Pointer::Withdrawn(old) if old >= latest) {
            return Err("publication changed or resubmission required");
        }
        if !matches!(pointer, Pointer::Public(_)) && count >= PUBLIC_LIMIT {
            return Err("six sketches already public");
        }
        Ok(Decision::Publish)
    }
}

#[cfg(test)]
mod tests;
