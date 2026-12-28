//! Private work summaries: one row per owned work, independent of draft existence.
use super::{DraftError, Vink, drafts::SearchDrafts, ports::AuthorWorkStore};
use crate::domain::{
    document::{Label, Title},
    draft::DraftVersion,
    draft_query::{DraftSearch, name_key},
    ids::{PrincipalId, RevisionId, WorkId},
    work_view::count::ViewCount,
};
use time::OffsetDateTime;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorWorkSummary {
    pub work_id: WorkId,
    pub title: Title,
    /// The draft's stored label (#1106); `None` when unknown (no draft, or a row saved before
    /// labels were stored).
    pub label: Option<Label>,
    pub draft_version: Option<DraftVersion>,
    pub updated_at: OffsetDateTime,
    pub created_at: OffsetDateTime,
    /// The first time the work was public, the instant Khám phá dates it by. None means never
    /// public or no exact record of it; it is never taken from a later revision.
    pub first_published_at: Option<OffsetDateTime>,
    /// None means inconsistent/unknown state, never a guessed private/public state.
    pub publication: Option<PublicationSummary>,
    /// Work views (#342, VIEW-07): per `WorkId`, independent of `publication` and of
    /// `current_public`, so a private, hidden or withdrawn work keeps its number (VIEW-08).
    /// None means unavailable (the statistics read failed or its facts are inconsistent); it is
    /// never shown as zero.
    pub views: Option<ViewCount>,
    /// The working draft's excerpt for its author (VDR-DESK-TABS@r1). None when there is no
    /// draft, no visible text or the stored draft could not be read.
    pub excerpt: Option<String>,
}
/// Active works per Bàn viết tab. Both counts come from one snapshot of the owner's corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuthorTabCounts {
    pub published: u64,
    pub drafts: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationSummary {
    pub review_level: Option<crate::domain::moderation::ReviewLevel>,
    pub audience: String,
    pub lifecycle: String,
    pub generation: i64,
    pub intent_revision_id: Option<RevisionId>,
    pub intent_moderation: Option<String>,
    pub latest_revision_id: Option<RevisionId>,
    pub latest_moderation: Option<String>,
    pub review_withdrawn: bool,
    pub has_review_context: bool,
    /// Content/title and tag identity comparison against the current public revision.
    /// None when there is no draft/public revision or legacy metadata is unknown.
    pub has_draft_changes: Option<bool>,
    pub current_public: Option<CurrentPublicSummary>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CurrentPublicSummary {
    pub revision_id: RevisionId,
    pub title: String,
    /// None means metrics unavailable; zero is an observed count in the read snapshot.
    pub tham: Option<i64>,
    pub comments: Option<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorWorkPage {
    pub works: Vec<AuthorWorkSummary>,
    pub next_cursor: Option<String>,
    /// Present on a tabbed head read (no cursor) only.
    pub tab_counts: Option<AuthorTabCounts>,
}
impl<S: AuthorWorkStore> Vink<S> {
    pub async fn search_author_works(
        &self,
        actor: Option<PrincipalId>,
        input: SearchDrafts,
    ) -> Result<AuthorWorkPage, DraftError> {
        let owner = actor.ok_or(DraftError::Unauthenticated)?;
        let search = DraftSearch::parse_author_works(
            owner,
            input.tab.as_deref(),
            input.status.as_deref(),
            input.query.as_deref().unwrap_or_default(),
            input.sort.as_deref(),
            input.limit.as_deref(),
            input.cursor.as_deref(),
        )
        .map_err(DraftError::Query)?;
        let mut works = self.store.search_author_works(owner, &search).await?;
        let more = works.len() > search.size();
        works.truncate(search.size());
        let next_cursor = more
            .then(|| {
                works.last().map(|w| {
                    search.cursor_after(
                        w.work_id,
                        &name_key(&w.title, w.label.as_ref()),
                        w.updated_at,
                    )
                })
            })
            .flatten();
        let tab_counts = if search.tab().is_some() && search.after().is_none() {
            Some(self.store.count_author_tabs(owner).await?)
        } else {
            None
        };
        Ok(AuthorWorkPage {
            works,
            next_cursor,
            tab_counts,
        })
    }
}
