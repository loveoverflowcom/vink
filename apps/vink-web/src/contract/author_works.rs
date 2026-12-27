//! Browser-owned private author summaries, never a public cache representation.
use super::publication::{Audience, Decision, Lifecycle};
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorWorkList {
    pub works: Vec<AuthorWorkCard>,
    pub next_cursor: Option<String>,
    /// Bàn viết tab totals on a tabbed head read (VDR-DESK-TABS@r1). `None` = not asked or
    /// not reported, never zero.
    #[serde(default)]
    pub tab_counts: Option<AuthorTabCounts>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorTabCounts {
    pub published: u64,
    pub drafts: u64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorWorkCard {
    pub work_id: String,
    pub title: String,
    /// The draft's label while untitled (#1106); `None` = unknown, `Some("")` = no visible text.
    #[serde(default)]
    pub label: Option<String>,
    pub draft_version: Option<i64>,
    pub updated_at: String,
    #[serde(default)]
    pub publication: Option<PublicationSummary>,
    #[serde(default, deserialize_with = "read_views")]
    pub views: Option<WorkViewsSummary>,
    /// The author's draft excerpt (VDR-DESK-TABS@r1); `None` = no visible text or unknown.
    #[serde(default)]
    pub excerpt: Option<String>,
}
impl AuthorWorkCard {
    pub(crate) fn shows_review_action(&self) -> bool {
        self.publication.as_ref().and_then(|p| p.has_review_context) != Some(false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkViewsSummary {
    pub state: WorkViewsState,
    #[serde(default)]
    pub count: Option<i64>,
    #[serde(default)]
    pub counted_since: Option<String>,
}
// A malformed metric must not invalidate the rest of this private author-work card.
fn read_views<'de, D: serde::Deserializer<'de>>(
    input: D,
) -> Result<Option<WorkViewsSummary>, D::Error> {
    let value = Option::<serde_json::Value>::deserialize(input)?;
    Ok(value.and_then(|value| {
        // Preserve the visibility rule as soon as the provider identifies a never-public work.
        if value.get("state").and_then(serde_json::Value::as_str) == Some("never_public") {
            Some(WorkViewsSummary {
                state: WorkViewsState::NeverPublic,
                count: None,
                counted_since: None,
            })
        } else {
            serde_json::from_value(value).ok()
        }
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkViewsState {
    Counted,
    NotStarted,
    NeverPublic,
    Unavailable,
    #[serde(other)]
    Unknown,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicationSummary {
    pub audience: Audience,
    pub lifecycle: Lifecycle,
    pub generation: i64,
    pub intent_revision_id: Option<String>,
    pub intent_moderation: Option<Decision>,
    pub latest_revision_id: Option<String>,
    pub latest_moderation: Option<Decision>,
    pub review_withdrawn: bool,
    /// Older projections omit this fact. Keep review reachable until absence is confirmed.
    #[serde(default)]
    pub has_review_context: Option<bool>,
    pub has_draft_changes: Option<bool>,
    pub current_public: Option<CurrentPublicSummary>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CurrentPublicSummary {
    pub revision_id: String,
    pub title: String,
    pub tham: Option<i64>,
    pub comments: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn labels(summary: &crate::ui::patterns::AuthorWorkSummary) -> Vec<&'static str> {
        summary.status.iter().map(|label| label.short).collect()
    }

    #[test]
    fn malformed_view_facts_do_not_hide_the_author_card_or_invent_a_number() {
        use crate::ui::patterns::AuthorWorkViews;
        use serde_json::{Value, json};

        let fixture: Value = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.views.json"
        ))
        .unwrap();
        for invalid in [
            json!({"state": "counted"}),
            json!({"state": "counted", "count": "0"}),
            json!({"state": "counted", "count": 0, "counted_since": "yesterday"}),
            json!({"state": "not_started", "count": 17}),
            json!({"state": "pending_rollout", "count": 0}),
            json!({"count": 0}),
            json!("counted"),
        ] {
            let mut wire = fixture["works"][0].clone();
            wire["views"] = invalid;
            let card: AuthorWorkCard = serde_json::from_value(wire).unwrap();
            let summary = crate::ui::adapters::author_work_summary(&card);
            assert_eq!(summary.views, AuthorWorkViews::Unavailable);
            assert!(summary.editor_href.is_some());
            assert!(summary.public.is_some());
        }

        let mut wire = fixture["works"][0].clone();
        wire["views"] = json!({"state": "never_public", "count": "sai kiểu"});
        let card: AuthorWorkCard = serde_json::from_value(wire).unwrap();
        assert_eq!(
            crate::ui::adapters::author_work_summary(&card).views,
            AuthorWorkViews::NeverPublic
        );
    }

    #[test]
    fn author_work_review_action_hides_only_confirmed_absence() {
        let page: AuthorWorkList = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.views.json"
        ))
        .unwrap();
        assert!(page.works[0].shows_review_action()); // public
        assert!(page.works[2].shows_review_action()); // private with history
        assert!(page.works[3].shows_review_action()); // withdrawn
        let mut draft = page.works[4].clone();
        assert!(!draft.shows_review_action());
        draft.publication.as_mut().unwrap().has_review_context = None;
        assert!(draft.shows_review_action()); // older provider
        draft.publication = None;
        assert!(draft.shows_review_action()); // unknown projection
    }

    #[test]
    fn author_work_fixture_and_unknowns_never_invent_private_published_or_zero() {
        let raw = include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.page.json"
        );
        let page: AuthorWorkList = serde_json::from_str(raw).unwrap();
        assert_eq!(
            page.works[0]
                .publication
                .as_ref()
                .unwrap()
                .current_public
                .as_ref()
                .unwrap()
                .tham,
            Some(0)
        );
        let facts = crate::ui::adapters::author_work_summary(&page.works[0]);
        // VDR-DESK-TABS@r1 Q1: the pending edit of a published work reads in the foot strip
        // (and on the shield), not as a third badge; the strip names the readers' version.
        assert_eq!(labels(&facts), ["Đã đăng", "Có bản sửa"]);
        assert_eq!(facts.review, crate::ui::patterns::AuthorWorkReview::Waiting);
        let note = facts.note.clone().expect("pending edit strip");
        assert_eq!(note.tone, crate::ui::patterns::AuthorWorkNoteTone::Waiting);
        assert_eq!(
            note.text,
            "Bản sửa đang chờ duyệt · Đang đăng: “Tên bản đang công khai”"
        );
        assert_eq!(
            note.detail.as_deref(),
            Some("Người đọc vẫn thấy bản đang đăng.")
        );
        let wid = &page.works[0].work_id;
        assert_eq!(
            note.id.as_deref(),
            Some(crate::pages::desk_review::note_trigger_id(wid).as_str())
        );
        assert_eq!(
            note.href.as_deref(),
            Some(crate::routes::desk_review_href(wid).as_str())
        );
        assert!(facts.has_review_link());
        let public = facts.public.unwrap();
        assert_eq!((public.tham, public.comments), (Some(0), Some(12)));
        assert_eq!(public.title.as_deref(), Some("Tên bản đang công khai"));
        let unknown = raw
            .replace("\"public\"", "\"future-audience\"")
            .replace("\"pending\"", "\"future-decision\"");
        let page: AuthorWorkList = serde_json::from_str(&unknown).unwrap();
        let facts = crate::ui::adapters::author_work_summary(&page.works[0]);
        assert_eq!(labels(&facts), ["Chưa rõ"]);
        assert!(facts.public.is_none());
    }

    #[test]
    fn author_work_review_strip_covers_all_tones_and_respects_review_context() {
        use crate::ui::adapters::author_work_summary;
        use crate::ui::patterns::AuthorWorkNoteTone;

        let page: AuthorWorkList = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.page.json"
        ))
        .unwrap();

        // 1. Published + waiting edit (different public title) -> linked Waiting strip.
        let waiting = author_work_summary(&page.works[0]);
        let note = waiting.note.as_ref().unwrap();
        assert_eq!(note.tone, AuthorWorkNoteTone::Waiting);
        assert!(waiting.has_review_link());

        // 2. Published + rejected edit (different public title) -> linked Rejected strip.
        let mut rejected_edit = page.works[0].clone();
        let p = rejected_edit.publication.as_mut().unwrap();
        p.intent_moderation = Some(Decision::Rejected);
        p.latest_moderation = Some(Decision::Rejected);
        let rej = author_work_summary(&rejected_edit);
        let note = rej.note.as_ref().unwrap();
        assert_eq!(note.tone, AuthorWorkNoteTone::Rejected);
        assert_eq!(
            note.text,
            "Không được duyệt · Đang đăng: “Tên bản đang công khai”"
        );
        assert_eq!(
            note.detail.as_deref(),
            Some("Bản sửa không được duyệt. Người đọc vẫn thấy bản đang đăng.")
        );
        assert!(rej.has_review_link());

        // 3. Published + different title only (no pending/rejected edit) -> Quiet non-linked strip.
        let mut quiet_title = page.works[0].clone();
        let p = quiet_title.publication.as_mut().unwrap();
        p.intent_revision_id = None;
        p.intent_moderation = None;
        p.latest_moderation = Some(Decision::Approved);
        let quiet = author_work_summary(&quiet_title);
        let note = quiet.note.as_ref().unwrap();
        assert_eq!(note.tone, AuthorWorkNoteTone::Quiet);
        assert_eq!(note.text, "Người đọc đang thấy “Tên bản đang công khai”.");
        assert_eq!(note.detail, None);
        assert_eq!(note.href, None);
        assert_eq!(note.id, None);
        assert!(!quiet.has_review_link());

        // 4. Withdrawn (review_withdrawn) -> Hidden linked strip when review context exists.
        let mut hidden = page.works[0].clone();
        let p = hidden.publication.as_mut().unwrap();
        p.current_public = None;
        p.audience = Audience::Private;
        p.review_withdrawn = true;
        let hid = author_work_summary(&hidden);
        let note = hid.note.as_ref().unwrap();
        assert_eq!(note.tone, AuthorWorkNoteTone::Hidden);
        assert_eq!(note.text, "Đang ẩn khỏi Khám phá và hồ sơ");
        assert_eq!(note.detail.as_deref(), Some("Chỉ bạn thấy tác phẩm này."));
        assert!(hid.has_review_link());

        // 5. Unpublished + rejected -> Rejected linked strip.
        let mut rejected_new = page.works[0].clone();
        let p = rejected_new.publication.as_mut().unwrap();
        p.current_public = None;
        p.audience = Audience::Private;
        p.review_withdrawn = false;
        p.intent_moderation = Some(Decision::Rejected);
        p.latest_moderation = Some(Decision::Rejected);
        let rnew = author_work_summary(&rejected_new);
        let note = rnew.note.as_ref().unwrap();
        assert_eq!(note.tone, AuthorWorkNoteTone::Rejected);
        assert_eq!(note.text, "Không được duyệt");
        assert_eq!(
            note.detail.as_deref(),
            Some("Bản gửi không được duyệt. Sửa rồi gửi lại được.")
        );
        assert!(rnew.has_review_link());

        // Without review context, the strip keeps its text/detail without id or href.
        let mut no_ctx = page.works[0].clone();
        no_ctx.publication.as_mut().unwrap().has_review_context = Some(false);
        let unlinked = author_work_summary(&no_ctx);
        let note = unlinked.note.as_ref().unwrap();
        assert_eq!(note.href, None);
        assert_eq!(note.id, None);
        assert!(!unlinked.has_review_link());
    }
    #[test]
    fn author_work_status_icons_follow_the_server_audience_and_lifecycle() {
        use crate::ui::adapters::author_work_summary;
        use vink_ui::IconName;

        let page: AuthorWorkList = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.views.json"
        ))
        .unwrap();
        let mut new_draft = page.works[4].clone();
        new_draft.draft_version = Some(1);
        let facts = new_draft.publication.as_ref().unwrap();
        assert_eq!(
            (facts.audience, facts.lifecycle, facts.generation),
            (Audience::Private, Lifecycle::Active, 1)
        );
        assert!(facts.latest_revision_id.is_none());

        for (work, label, icon) in [
            (&new_draft, "Chỉ mình tôi", IconName::Lock),
            (&page.works[2], "Chỉ mình tôi", IconName::Lock),
            (&page.works[0], "Đã đăng", IconName::Check),
            (&page.works[3], "Đã ẩn", IconName::VisibilityOff),
        ] {
            let status = author_work_summary(work).status[0];
            assert_eq!((status.short, status.icon), (label, icon));
            let private = status.kind == vink_patterns::AuthorWorkLabelKind::Private;
            assert_eq!(private, label == "Chỉ mình tôi");
        }

        for (lifecycle, label, icon) in [
            (Lifecycle::AuthorDeleted, "Đã xóa", IconName::Cancel),
            (Lifecycle::Removed, "Đã gỡ", IconName::Block),
            (Lifecycle::Unknown, "Chưa rõ", IconName::Help),
        ] {
            let mut work = new_draft.clone();
            work.publication.as_mut().unwrap().lifecycle = lifecycle;
            let status = author_work_summary(&work).status[0];
            assert_eq!((status.short, status.icon), (label, icon));
        }
    }

    #[test]
    fn author_work_axes_unavailable_private_and_missing_draft_are_distinct() {
        let mut page: AuthorWorkList = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.page.json"
        ))
        .unwrap();
        let w = &mut page.works[0];
        w.publication
            .as_mut()
            .unwrap()
            .current_public
            .as_mut()
            .unwrap()
            .tham = None;
        let facts = crate::ui::adapters::author_work_summary(w);
        let public = facts.public.unwrap();
        assert_eq!((public.tham, public.comments), (None, Some(12)));
        w.publication.as_mut().unwrap().audience = Audience::Private;
        w.publication.as_mut().unwrap().current_public = None;
        w.publication.as_mut().unwrap().intent_revision_id = None;
        w.publication.as_mut().unwrap().latest_moderation = Some(Decision::Rejected);
        let facts = crate::ui::adapters::author_work_summary(w);
        assert_eq!(labels(&facts), ["Chỉ mình tôi", "Bản mới không được duyệt"]);
        assert!(facts.public.is_none());
        w.draft_version = None;
        let p = w.publication.as_mut().unwrap();
        p.generation = 1;
        p.latest_revision_id = None;
        p.latest_moderation = None;
        let facts = crate::ui::adapters::author_work_summary(w);
        assert_eq!(labels(&facts), ["Chỉ mình tôi"]);
        assert!(facts.editor_href.is_none() && facts.public.is_none());
        w.publication = None;
        let facts = crate::ui::adapters::author_work_summary(w);
        assert!(facts.editor_href.is_none() && facts.public.is_none());
        assert_eq!(labels(&facts), ["Chưa rõ"]);
        assert_eq!(
            facts.views,
            crate::ui::patterns::AuthorWorkViews::Counted {
                count: 8,
                counted_since: None,
            }
        );
        w.views = None;
        let facts = crate::ui::adapters::author_work_summary(w);
        assert_eq!(
            facts.views,
            crate::ui::patterns::AuthorWorkViews::Unavailable
        );
    }

    #[test]
    fn author_work_views_fixtures_cover_counted_zero_historical_not_started_never_public_and_unavailable()
     {
        use crate::ui::patterns::AuthorWorkViews;
        let counted_page: AuthorWorkList = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.views.json"
        ))
        .unwrap();
        assert_eq!(counted_page.works.len(), 6);

        let pub_with_since = crate::ui::adapters::author_work_summary(&counted_page.works[0]);
        assert_eq!(
            pub_with_since.views,
            AuthorWorkViews::Counted {
                count: 1234,
                counted_since: Some("01/12/2026".into()),
            }
        );

        let pub_zero = crate::ui::adapters::author_work_summary(&counted_page.works[1]);
        assert_eq!(
            pub_zero.views,
            AuthorWorkViews::Counted {
                count: 0,
                counted_since: None,
            }
        );

        let private_historical = crate::ui::adapters::author_work_summary(&counted_page.works[2]);
        assert!(private_historical.public.is_none());
        assert_eq!(
            private_historical.views,
            AuthorWorkViews::Counted {
                count: 3,
                counted_since: Some("01/12/2026".into()),
            }
        );

        let withdrawn_historical = crate::ui::adapters::author_work_summary(&counted_page.works[3]);
        assert!(withdrawn_historical.public.is_none());
        assert_eq!(
            withdrawn_historical.views,
            AuthorWorkViews::Counted {
                count: 5,
                counted_since: None,
            }
        );

        let never_public = crate::ui::adapters::author_work_summary(&counted_page.works[4]);
        assert!(never_public.public.is_none());
        assert_eq!(never_public.views, AuthorWorkViews::NeverPublic);

        let unavailable = crate::ui::adapters::author_work_summary(&counted_page.works[5]);
        assert!(unavailable.public.is_some());
        assert_eq!(unavailable.views, AuthorWorkViews::Unavailable);

        let not_started_page: AuthorWorkList = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.views-not-started.json"
        ))
        .unwrap();
        let not_started = crate::ui::adapters::author_work_summary(&not_started_page.works[0]);
        assert_eq!(not_started.views, AuthorWorkViews::NotStarted);

        // Unknown future state, missing views, or negative count all degrade safely to Unavailable.
        let future_json = include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/author.works.views-not-started.json"
        )
        .replace("\"not_started\"", "\"future_state\"");
        let future_page: AuthorWorkList = serde_json::from_str(&future_json).unwrap();
        assert_eq!(
            crate::ui::adapters::author_work_summary(&future_page.works[0]).views,
            AuthorWorkViews::Unavailable
        );
        let mut negative = counted_page.works[0].clone();
        negative.views.as_mut().unwrap().count = Some(-1);
        assert_eq!(
            crate::ui::adapters::author_work_summary(&negative).views,
            AuthorWorkViews::Unavailable
        );
    }
}
