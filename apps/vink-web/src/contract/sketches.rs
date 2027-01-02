//! Public Nét fields used by the Web. No operator or revision history.
use super::{proto::vink::product::sketches::v1 as pb, wire::WireDecode};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Tag {
    pub slug: String,
    pub label: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Link {
    pub id: String,
    pub slug: String,
    pub title: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Summary {
    #[serde(flatten)]
    pub link: Link,
    pub description: String,
    pub lang: String,
    pub opening: String,
    pub frame_count: i32,
    pub tags: Vec<Tag>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct List {
    pub sketches: Vec<Summary>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Detail {
    #[serde(flatten)]
    pub link: Link,
    pub description: String,
    pub lang: String,
    pub tags: Vec<Tag>,
    pub schema_version: i32,
    pub frames: Vec<Frame>,
    pub sources: Vec<Source>,
    pub ai_assistance: String,
    pub ending: Ending,
    pub corrected_on: Option<String>,
}

pub type Page = (Detail, Vec<Link>);

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Frame {
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Block {
    pub voice: String,
    pub verse: bool,
    pub text: String,
    pub source: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Source {
    pub id: String,
    pub credit: String,
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Ending {
    pub kind: String,
    pub text: String,
}

impl From<pb::Summary> for Link {
    fn from(s: pb::Summary) -> Self {
        Self {
            id: s.id,
            slug: s.slug,
            title: s.title,
        }
    }
}
impl From<pb::Summary> for Summary {
    fn from(s: pb::Summary) -> Self {
        Self {
            description: s.description,
            lang: s.lang,
            opening: s.opening,
            frame_count: s.frame_count,
            tags: s
                .tags
                .into_iter()
                .map(|t| Tag {
                    slug: t.slug,
                    label: t.label,
                })
                .collect(),
            link: Link {
                id: s.id,
                slug: s.slug,
                title: s.title,
            },
        }
    }
}

impl WireDecode for List {
    type Proto = pb::List;
}
impl From<pb::List> for List {
    fn from(list: pb::List) -> Self {
        Self {
            sketches: list.sketches.into_iter().map(Into::into).collect(),
        }
    }
}

impl WireDecode for Detail {
    type Proto = pb::Detail;
}
impl TryFrom<pb::Detail> for Detail {
    type Error = ();
    fn try_from(d: pb::Detail) -> Result<Self, ()> {
        let s = Summary::from(d.summary.ok_or(())?);
        let ending = d.ending.ok_or(())?;
        Ok(Self {
            description: s.description,
            lang: s.lang,
            tags: s.tags,
            link: s.link,
            schema_version: d.schema_version,
            frames: d
                .frames
                .into_iter()
                .map(|f| Frame {
                    blocks: f
                        .blocks
                        .into_iter()
                        .map(|b| Block {
                            voice: b.voice,
                            verse: b.verse,
                            text: b.text,
                            source: b.source,
                        })
                        .collect(),
                })
                .collect(),
            sources: d
                .sources
                .into_iter()
                .map(|s| Source {
                    id: s.id,
                    credit: s.credit,
                    url: s.url,
                })
                .collect(),
            ai_assistance: d.ai_assistance,
            ending: Ending {
                kind: ending.kind,
                text: ending.text,
            },
            corrected_on: d.corrected_on,
        })
    }
}

#[test]
fn sketches_wire_formats_render_identical_fields() {
    use prost::Message;
    let json: Detail = serde_json::from_str(include_str!(
        "../../../../services/vink-app/contracts/http/v1/fixtures/sketches.detail.json"
    ))
    .unwrap();
    let proto = pb::Detail::decode(
        include_bytes!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/sketches.detail.pb"
        )
        .as_slice(),
    )
    .unwrap();
    assert_eq!(Detail::try_from(proto).unwrap(), json);
    let list: List = serde_json::from_str(include_str!(
        "../../../../services/vink-app/contracts/http/v1/fixtures/sketches.list.json"
    ))
    .unwrap();
    let proto = pb::List::decode(
        include_bytes!("../../../../services/vink-app/contracts/http/v1/fixtures/sketches.list.pb")
            .as_slice(),
    )
    .unwrap();
    assert_eq!(List::from(proto), list);
    assert_eq!(list.sketches[0].link, json.link);
    assert_eq!(list.sketches[0].tags, json.tags);
}
