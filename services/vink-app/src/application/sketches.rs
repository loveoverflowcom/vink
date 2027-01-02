//! The operator and guest both enter here. Only the operator path can
//! request a write. Role names are claims until checked under DB locks.
use std::future::Future;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Vink, ports::StoreError};
use crate::domain::ids::PrincipalId;
use crate::domain::sketches::{Approval, Document, Revision};
use crate::domain::taxonomy::TagLabel;

#[derive(Clone, Copy)]
pub enum Editor {
    Admin(PrincipalId),
    Moderator(PrincipalId),
}

pub enum Change {
    Import(Revision),
    Publish(Approval),
    Withdraw {
        id: Uuid,
        current: i32,
        reason: String,
    },
    CreateTag(TagLabel),
    RenameTag(Uuid, TagLabel),
    RetireTag(Uuid),
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Refused(&'static str),
    #[error("storage failure")]
    Storage(#[from] StoreError),
}

#[derive(Debug)]
pub struct Receipt {
    pub id: Uuid,
    pub revision: Option<i32>,
    pub digest: Option<String>,
    pub unchanged: bool,
    pub similar_label: bool,
}

pub struct Status {
    pub id: Uuid,
    pub revision: i32,
    pub digest: String,
    pub published: Option<i32>,
    pub withdrawn: bool,
}

#[derive(Serialize, Deserialize)]
pub struct Tag {
    pub id: Uuid,
    pub slug: String,
    pub label: String,
}

#[derive(Serialize, Deserialize)]
pub struct Summary {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub lang: String,
    pub opening: String,
    pub frame_count: i16,
    pub tags: Vec<Tag>,
}

#[derive(Serialize, Deserialize)]
pub struct List {
    pub sketches: Vec<Summary>,
}

#[derive(Serialize, Deserialize)]
pub struct Detail {
    #[serde(flatten)]
    pub summary: Summary,
    pub revision: i32,
    pub published_on: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corrected_on: Option<String>,
    #[serde(flatten)]
    pub document: Document,
}

/// At most two other public links, read in the same snapshot as the document.
#[derive(Serialize, Deserialize)]
pub struct Related {
    pub id: Uuid,
    pub slug: String,
    pub title: String,
}

pub trait SketchStore: Send + Sync {
    fn public_sketches(&self) -> impl Future<Output = Result<Vec<Summary>, StoreError>> + Send;
    fn public_sketch(
        &self,
        id: Uuid,
        related: bool,
    ) -> impl Future<Output = Result<Option<(Detail, Vec<Related>)>, StoreError>> + Send;
    fn sketch_status(&self) -> impl Future<Output = Result<Vec<Status>, StoreError>> + Send;
    fn sketch_tags(&self) -> impl Future<Output = Result<Vec<(Tag, bool)>, StoreError>> + Send;
    fn commit_sketch(
        &self,
        actor: Editor,
        change: Change,
    ) -> impl Future<Output = Result<Receipt, Error>> + Send;
}

impl<S: SketchStore> Vink<S> {
    pub async fn sketches(&self) -> Result<List, StoreError> {
        Ok(List {
            sketches: self.store.public_sketches().await?,
        })
    }
    pub async fn sketch(&self, id: Uuid) -> Result<Option<Detail>, StoreError> {
        Ok(self
            .store
            .public_sketch(id, false)
            .await?
            .map(|(detail, _)| detail))
    }
    pub async fn sketch_page(
        &self,
        id: Uuid,
    ) -> Result<Option<(Detail, Vec<Related>)>, StoreError> {
        self.store.public_sketch(id, true).await
    }
    pub async fn sketch_status(&self) -> Result<Vec<Status>, StoreError> {
        self.store.sketch_status().await
    }
    pub async fn sketch_tags(&self) -> Result<Vec<(Tag, bool)>, StoreError> {
        self.store.sketch_tags().await
    }
    pub async fn edit_sketch(&self, actor: Editor, change: Change) -> Result<Receipt, Error> {
        if let Change::Withdraw { reason, .. } = &change
            && (reason.trim().is_empty()
                || reason.chars().count() > 200
                || reason.contains(char::is_control))
        {
            return Err(Error::Refused(
                "one-line reason of 1–200 characters required",
            ));
        }
        self.store.commit_sketch(actor, change).await
    }
}
