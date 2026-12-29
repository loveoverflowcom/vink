use super::patterns::{Author, ProfileLink};
use crate::contract::{AuthorProjection, Publication, WorkCard};

pub fn author_name(
    legacy_name: &str,
    author: Option<&AuthorProjection>,
) -> (String, Option<ProfileLink>) {
    match author {
        Some(AuthorProjection::Linked(author)) => (
            author.pen_name.clone(),
            author.valid_href().map(|href| ProfileLink {
                href: href.to_owned(),
                handle: author.handle.clone(),
            }),
        ),
        Some(AuthorProjection::Deleted { .. }) => ("Tài khoản đã xóa".into(), None),
        Some(AuthorProjection::Unavailable { label, .. }) => (label.clone(), None),
        Some(AuthorProjection::Unsupported) => ("Chưa xác nhận được tác giả".into(), None),
        None => (legacy_name.to_owned(), None),
    }
}

pub(crate) fn author_image(author: Option<&AuthorProjection>) -> vink_ui::ImageState {
    match author {
        Some(AuthorProjection::Linked(person)) => person.avatar_image(false),
        _ => vink_ui::ImageState::Absent,
    }
}

fn byline(
    name: &str,
    author: Option<&AuthorProjection>,
    instant: &str,
    unverified: bool,
    is_moderator: bool,
) -> Author {
    // A cached, unverified linked author needs a fresh read before showing the identity
    // and role. An unlinked public label keeps the same READ-02 freshness as the card.
    let (name, profile) = if unverified && matches!(author, Some(AuthorProjection::Linked(_))) {
        author_name("", Some(&AuthorProjection::Unsupported))
    } else {
        author_name(name, author)
    };
    Author {
        image: if unverified {
            Default::default()
        } else {
            author_image(author)
        },
        name,
        key: None,
        published_at: instant.to_owned(),
        is_moderator: is_moderator && !unverified && profile.is_some(),
        profile,
        neutral: neutral_label(author, unverified),
    }
}

/// A shown pen name (linked and verified, unavailable text, legacy) gets initials; a deleted,
/// unsupported or not-yet-verified projection is a label and keeps the neutral mark (#352).
pub fn neutral_label(author: Option<&AuthorProjection>, unverified: bool) -> bool {
    match author {
        None | Some(AuthorProjection::Unavailable { .. }) => false,
        Some(AuthorProjection::Linked(_)) => unverified,
        Some(AuthorProjection::Deleted { .. } | AuthorProjection::Unsupported) => true,
    }
}

/// An unlinked name can still have a confirmed kind. Never infer it from the label or avatar.
pub fn work_bot(author: Option<&AuthorProjection>, unverified: bool) -> bool {
    if unverified {
        return false;
    }
    let (name, kind) = match author {
        Some(AuthorProjection::Linked(person)) => (&person.pen_name, person.account_kind),
        Some(AuthorProjection::Unavailable {
            label,
            account_kind,
        }) => (label, *account_kind),
        _ => return false,
    };
    kind == Some(crate::contract::AccountKind::Bot) && !name.trim().is_empty()
}

fn work_moderator(author: Option<&AuthorProjection>) -> bool {
    matches!(author, Some(AuthorProjection::Linked(author)) if author.is_moderator == Some(true))
}

/// Thấm, Nhận xét and, once counted, Lượt xem with its display day, as `PublicWorkStats` takes them.
pub type CardStats = (i64, i64, Option<(i64, Option<String>)>);

/// The card's numbers for `PublicWorkStats` (DISC-CARD-01): Thấm, Nhận xét and, once counted,
/// Lượt xem with its “tính từ” day as dd/mm/yyyy. A cached card that the server has not
/// confirmed for this viewer shows none: a work that lost its read right never shows its numbers
/// (VIEW-07).
pub fn card_stats(
    stats: Option<&crate::contract::PublicWorkStatsDto>,
    unverified: bool,
) -> Option<CardStats> {
    let stats = stats.filter(|_| !unverified)?;
    let views = stats.views.as_ref().map(|views| {
        let since = views.counted_since.as_deref().and_then(|day| {
            let mut parts = day.splitn(3, '-');
            let (y, m, d) = (parts.next()?, parts.next()?, parts.next()?);
            let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
            (digits(y, 4) && digits(m, 2) && digits(d, 2)).then(|| format!("{d}/{m}/{y}"))
        });
        (views.count, since)
    });
    Some((stats.tham, stats.comments, views))
}

pub fn card_author(card: &WorkCard, unverified: bool) -> Author {
    byline(
        &card.author_display_name,
        card.author.as_ref(),
        &card.published_at,
        unverified,
        work_moderator(card.author.as_ref()),
    )
}

pub fn publication_author(publication: &Publication, unverified: bool) -> Author {
    byline(
        &publication.author_display_name,
        publication.author.as_ref(),
        &publication.published_at,
        unverified,
        work_moderator(publication.author.as_ref()),
    )
}

pub fn discussion_thread(
    root: &crate::contract::RootThread,
    replies: &[crate::contract::CommentDto],
) -> super::patterns::DiscussionThreadFacts {
    use crate::contract::RootView;
    super::patterns::DiscussionThreadFacts {
        root_id: root_id(root).to_owned(),
        root: match &root.root {
            RootView::Comment { comment } => discussion_comment(comment, replies),
            RootView::Anchor { .. } => None,
        },
        replies: replies
            .iter()
            .filter_map(|comment| discussion_comment(comment, replies))
            .collect(),
    }
}

pub fn root_id(root: &crate::contract::RootThread) -> &str {
    match &root.root {
        crate::contract::RootView::Comment { comment } => &comment.comment_id,
        crate::contract::RootView::Anchor { comment_id, .. } => comment_id,
    }
}

fn discussion_comment(
    comment: &crate::contract::CommentDto,
    loaded: &[crate::contract::CommentDto],
) -> Option<super::patterns::DiscussionComment> {
    use super::patterns::{DiscussionComment, DiscussionContext};
    use crate::contract::ReplyTo;
    // A future visibility value has no known privacy contract. Fail closed, not as public.
    let status = match comment.visibility.as_str() {
        "public" => None,
        "own_pending" => Some("Chờ duyệt · Chưa công khai".into()),
        "own_rejected" => Some(format!(
            "Không được duyệt · {}",
            comment
                .rejection_reason
                .as_deref()
                .unwrap_or("Chưa có lý do được cấp")
        )),
        _ => return None,
    };
    Some(DiscussionComment {
        id: comment.comment_id.clone(),
        author: byline(
            &comment.author_display_name,
            comment.author.as_ref().map(|author| &author.attribution),
            &comment.created_at,
            false,
            comment.visibility == "public"
                && comment
                    .author
                    .as_ref()
                    .and_then(|author| author.is_moderator)
                    == Some(true),
        ),
        markdown: comment.body_format == crate::contract::CommentFormat::Markdown,
        body: comment.body.clone(),
        status,
        can_reply: comment.visibility == "public",
        can_remove: comment.can_remove,
        context: comment.reply_to.as_ref().map(|target| match target {
            ReplyTo::Root => DiscussionContext::Root,
            ReplyTo::Unavailable => DiscussionContext::Unavailable,
            ReplyTo::Reply {
                comment_id,
                author_display_name,
                author,
            } => {
                let href = loaded
                    .iter()
                    .any(|c| c.comment_id == *comment_id && c.visibility == "public")
                    .then(|| format!("#comment-{comment_id}"));
                let (name, profile) = author_name(author_display_name, author.as_ref());
                DiscussionContext::Reply {
                    name,
                    href,
                    profile,
                }
            }
        }),
    })
}

/// What this tab has read about tags (draft tags, the catalog list, suggestions): labels for the
/// IDs a selection or a conflict carries. A view cache only, never an authority: an unread ID
/// is shown as such, not guessed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TagLabels(std::collections::BTreeMap<String, crate::contract::TagDto>);

impl TagLabels {
    pub fn learn<'a>(&mut self, tags: impl IntoIterator<Item = &'a crate::contract::TagDto>) {
        for tag in tags {
            self.0.insert(tag.tag_id.clone(), tag.clone());
        }
    }

    pub fn label(&self, id: &str) -> Option<&str> {
        self.0.get(id).map(|tag| tag.label.as_str())
    }

    /// The chip facts of a selected tag; `refusal` marks it when the server refused this tag.
    pub fn facts(
        &self,
        id: &str,
        refusal: Option<&crate::contract::TagRefusal>,
    ) -> super::patterns::TagFacts {
        use super::patterns::{TagFacts, TagLink};
        use crate::contract::TagRefusalCode;
        let refused = refusal.filter(|r| r.tag_id.as_deref() == Some(id));
        let mut facts = match self.0.get(id) {
            Some(tag) => TagFacts {
                id: tag.tag_id.clone(),
                label: tag.label.clone(),
                description: tag.description.clone(),
                retired: tag.status == "retired",
                successor: tag.successor.as_ref().map(|s| TagLink {
                    id: s.tag_id.clone(),
                    label: s.label.clone(),
                }),
                problem: None,
            },
            None => TagFacts::active(id, "Thẻ chưa tải được tên"),
        };
        if let Some(refusal) = refused {
            facts.problem = Some(tag_refusal_text(refusal));
            if refusal.code == TagRefusalCode::Retired {
                facts.retired = true;
                if let Some(successor) = refusal.successor_id.as_deref() {
                    facts.successor = Some(TagLink {
                        id: successor.to_string(),
                        label: self.label(successor).unwrap_or("thẻ kế nhiệm").to_string(),
                    });
                }
            }
        }
        facts
    }

    pub fn names(&self, selection: &crate::tag_state::Selection) -> String {
        let mut names: Vec<&str> = selection
            .form
            .iter()
            .chain(selection.themes.iter())
            .map(|id| self.label(id).unwrap_or("thẻ chưa tải được tên"))
            .collect();
        if names.is_empty() {
            names.push("không có thẻ");
        }
        names.join(", ")
    }
}

pub fn tag_selection(tags: &crate::contract::DraftTags) -> crate::tag_state::Selection {
    crate::tag_state::Selection::new(
        tags.form.as_ref().map(|f| f.tag_id.clone()),
        tags.themes.iter().map(|t| t.tag_id.clone()),
    )
}

/// Active catalog tags as choices; the list carries only active tags already.
pub fn tag_catalog(list: &crate::contract::TagList) -> super::patterns::CatalogFacts {
    let mut labels = TagLabels::default();
    labels.learn(list.tags.iter());
    let pick = |facet: &str| {
        list.tags
            .iter()
            .filter(|t| t.facet == facet && t.status == "active")
            .map(|t| labels.facts(&t.tag_id, None))
            .collect()
    };
    super::patterns::CatalogFacts::Ready {
        forms: pick("form"),
        themes: pick("theme"),
        truncated: list.truncated,
    }
}

/// `query` marks the part of each label it matched; the rows themselves are the server's answer.
pub fn tag_options(
    phase: &crate::tag_state::QueryPhase<crate::contract::TagSuggestion>,
    query: &str,
) -> super::patterns::TagOptions {
    use super::patterns::{TagOption, TagOptions};
    use crate::tag_state::QueryPhase;
    match phase {
        QueryPhase::Idle => TagOptions::Idle,
        QueryPhase::Loading => TagOptions::Loading,
        QueryPhase::Invalid => TagOptions::Invalid,
        QueryPhase::Unavailable => TagOptions::Unavailable,
        QueryPhase::Ready(found) => {
            let mut labels = TagLabels::default();
            labels.learn(found.iter().map(|s| &s.tag));
            TagOptions::Ready(
                found
                    .iter()
                    .map(|s| TagOption {
                        spans: crate::search::highlight_spans(&s.tag.label, query),
                        tag: labels.facts(&s.tag.tag_id, None),
                        via_alias: s.via_alias.clone(),
                    })
                    .collect(),
            )
        }
    }
}

/// A refusal in words: what happened, that nothing was written, what to do.
pub fn tag_refusal_text(refusal: &crate::contract::TagRefusal) -> String {
    use crate::contract::TagRefusalCode;
    match refusal.code {
        TagRefusalCode::UnknownTag => {
            "Thẻ này không có trong danh mục. Chưa lưu thay đổi nào; bỏ thẻ này rồi lưu lại."
        }
        TagRefusalCode::Retired => {
            "Thẻ này vừa ngừng dùng nên không thể thêm. Chưa lưu thay đổi nào; bỏ hoặc thay thẻ này."
        }
        TagRefusalCode::WrongFacet => {
            "Thẻ này thuộc nhóm khác. Chưa lưu thay đổi nào; bỏ thẻ này rồi chọn lại."
        }
        TagRefusalCode::TooManyThemes => {
            "Mỗi tác phẩm có tối đa 3 chủ đề. Chưa lưu thay đổi nào; bỏ bớt chủ đề rồi lưu lại."
        }
    }
    .into()
}

#[cfg(test)]
mod tag_tests {
    use super::*;
    use crate::contract::{DraftTags, TagList, TagRefusal, TagRefusalCode, TagSuggestions};

    fn fixture<T: serde::de::DeserializeOwned>(name: &str) -> T {
        let path = format!(
            "{}/../../services/vink-app/contracts/http/v1/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn draft_tags_project_retired_tags_with_their_successor_and_never_guess_unread_ids() {
        let draft: DraftTags = fixture("draft.tags.get.json");
        let mut labels = TagLabels::default();
        labels.learn(draft.form.iter().chain(draft.themes.iter()));
        let selection = tag_selection(&draft);
        assert_eq!(selection.themes.len(), 2);
        let retired = labels.facts(&selection.themes[1], None);
        assert!(retired.retired);
        assert_eq!(retired.successor.unwrap().label, "Mùa");
        let unread = labels.facts("a0000000-0000-4000-8000-000000000099", None);
        assert_eq!(unread.label, "Thẻ chưa tải được tên");
        assert_eq!(labels.names(&selection), "Tản văn, Ký ức, Đô thị");
    }

    #[test]
    fn a_refusal_marks_only_the_refused_tag_with_actionable_words() {
        let list: TagList = fixture("tags.list.json");
        let mut labels = TagLabels::default();
        labels.learn(list.tags.iter());
        let refusal = TagRefusal {
            code: TagRefusalCode::Retired,
            field: Some("themes".into()),
            tag_id: Some("a0000000-0000-4000-8000-000000000011".into()),
            successor_id: Some("a0000000-0000-4000-8000-000000000002".into()),
        };
        let refused = labels.facts("a0000000-0000-4000-8000-000000000011", Some(&refusal));
        assert!(refused.retired);
        assert!(refused.problem.unwrap().contains("Chưa lưu thay đổi nào"));
        assert_eq!(refused.successor.unwrap().label, "Thơ");
        let other = labels.facts("a0000000-0000-4000-8000-000000000001", Some(&refusal));
        assert!(other.problem.is_none() && !other.retired);
    }

    #[test]
    fn catalog_and_suggestions_become_choices_with_aliases() {
        let list: TagList = fixture("tags.list.json");
        match tag_catalog(&list) {
            super::super::patterns::CatalogFacts::Ready {
                forms,
                themes,
                truncated,
            } => {
                assert_eq!(forms.len(), 2);
                assert_eq!(themes.len(), 1);
                assert!(!truncated);
            }
            other => panic!("{other:?}"),
        }
        let answer: TagSuggestions = fixture("tags.suggestions.json");
        let mut query = crate::tag_state::QueryState::default();
        let request = query.input("hồi").unwrap();
        assert!(query.settle(
            &request,
            Ok((answer.query.clone(), answer.suggestions.clone()))
        ));
        match tag_options(query.phase(), "hoi") {
            super::super::patterns::TagOptions::Ready(found) => {
                assert_eq!(found[1].via_alias.as_deref(), Some("Hồi ức"));
                // The mark covers whole letters, accents included, and never rewrites the label.
                assert_eq!(found[0].spans[0], ("Hội".to_string(), true));
                let label: String = found[0]
                    .spans
                    .iter()
                    .map(|(text, _)| text.as_str())
                    .collect();
                assert_eq!(label, found[0].tag.label);
            }
            other => panic!("{other:?}"),
        }
    }
}

#[cfg(test)]
mod discussion_tests {
    use super::*;
    #[test]
    fn d2t_03_projection_keeps_anchor_private_states_and_context_scope_distinct() {
        use crate::contract::RootView;
        let page: crate::contract::DiscussionPage = serde_json::from_str(include_str!(
            "../../../../services/vink-app/contracts/http/v1/fixtures/discussion.get.json"
        ))
        .unwrap();
        let first = discussion_thread(&page.roots[0], &page.roots[0].preview);
        let root = &first.root.as_ref().unwrap().author;
        assert!(root.key.is_none());
        assert!(
            !root.is_moderator,
            "an unavailable attribution cannot show a badge"
        );
        assert!(!first.replies[2].author.is_moderator);
        let RootView::Comment { comment } = &page.roots[0].root else {
            panic!("comment fixture expected")
        };
        let mut linked = comment.clone();
        linked.author.as_mut().unwrap().attribution =
            AuthorProjection::Linked(Box::new(crate::contract::PublicAuthorRef {
                pen_name: "Lan Anh".into(),
                handle: "lan-anh".into(),
                href: "/@lan-anh".into(),
                avatar: None,
                is_moderator: None,
                account_kind: None,
            }));
        let mut linked: crate::contract::CommentDto =
            serde_json::from_value(serde_json::to_value(&linked).unwrap()).unwrap();
        assert!(
            discussion_comment(&linked, &[])
                .unwrap()
                .author
                .is_moderator
        );
        linked.author.as_mut().unwrap().is_moderator = None;
        assert!(
            !discussion_comment(&linked, &[])
                .unwrap()
                .author
                .is_moderator
        );
        assert!(
            first.replies[2]
                .status
                .as_deref()
                .unwrap()
                .contains("Chưa công khai")
        );
        assert!(!first.replies[2].can_reply);
        assert!(matches!(
            first.replies[1].context,
            Some(super::super::patterns::DiscussionContext::Reply { href: Some(_), .. })
        ));
        let anchor = discussion_thread(&page.roots[1], &page.roots[1].preview);
        assert!(anchor.root.is_none());
        assert_eq!(anchor.replies.len(), 1);
        let mut unknown = page.roots[0].preview[0].clone();
        unknown.visibility = "future".into();
        assert!(discussion_comment(&unknown, &[]).is_none());
    }
}

/// Private server facts → DTO-free row. Unknown axes never become published/zero.
/// Where a Bàn viết card opens first (#1153 CHOICE-01 A): the Reader for the revision readers
/// see now, else the author's private read of the draft, else the last submitted revision. A
/// newer draft or a pending revision never replaces the public one, and nothing is created.
fn author_work_view_href(
    work: &crate::contract::author_works::AuthorWorkCard,
    shows_public: bool,
) -> Option<String> {
    use crate::contract::publication::Decision;
    if shows_public {
        return Some(crate::routes::Page::Work.href(&work.work_id, None));
    }
    if work.draft_version.is_some_and(|v| v >= 1) {
        return Some(crate::routes::desk_draft_read_href(&work.work_id));
    }
    let p = work.publication.as_ref()?;
    let (revision, decision) = if p.intent_revision_id.is_some() {
        (p.intent_revision_id.as_ref(), p.intent_moderation)
    } else {
        (p.latest_revision_id.as_ref(), p.latest_moderation)
    };
    revision
        .filter(|_| !matches!(decision, None | Some(Decision::Unsubmitted)))
        .map(|revision| crate::routes::desk_submitted_revision_href(&work.work_id, revision))
}

pub fn author_work_summary(
    work: &crate::contract::author_works::AuthorWorkCard,
) -> super::patterns::AuthorWorkSummary {
    use super::patterns::{
        AuthorWorkLabel, AuthorWorkLabelTone, AuthorWorkNote, AuthorWorkNoteLink,
        AuthorWorkNoteTone, AuthorWorkPublic, AuthorWorkReview, AuthorWorkViews,
    };
    use crate::contract::author_works::WorkViewsState;
    use crate::contract::publication::{Audience, Decision, Lifecycle};
    use vink_ui::IconName;
    let label = AuthorWorkLabel::new;
    let mut status = vec![label(
        "Chưa rõ",
        "Chưa xác định trạng thái",
        IconName::Help,
        AuthorWorkLabelTone::Quiet,
    )];
    let mut public = None;
    let mut review = AuthorWorkReview::Quiet;
    // (tone, visible sentence, spoken explanation, spoken name of the way to the review)
    type Note = (
        AuthorWorkNoteTone,
        String,
        Option<&'static str>,
        Option<&'static str>,
    );
    let mut note: Option<Note> = None;
    if let Some(p) = &work.publication
        && p.audience != Audience::Unknown
        && p.lifecycle != Lifecycle::Unknown
    {
        let current_public = p
            .current_public
            .as_ref()
            .filter(|_| p.audience == Audience::Public);
        status[0] = match p.lifecycle {
            Lifecycle::AuthorDeleted => label(
                "Đã xóa",
                "Đã xóa bởi tác giả",
                IconName::Cancel,
                AuthorWorkLabelTone::Bad,
            ),
            Lifecycle::Removed => {
                label("Đã gỡ", "Đã gỡ", IconName::Block, AuthorWorkLabelTone::Bad)
            }
            Lifecycle::Active if current_public.is_some() => label(
                "Đã đăng",
                "Đã đăng",
                IconName::Check,
                AuthorWorkLabelTone::Ok,
            ),
            Lifecycle::Active if p.review_withdrawn => label(
                "Đã ẩn",
                "Đã ẩn sau kiểm duyệt",
                IconName::VisibilityOff,
                AuthorWorkLabelTone::Bad,
            ),
            Lifecycle::Active if p.audience == Audience::Private => label(
                "Chỉ mình tôi",
                "Chỉ mình tôi",
                IconName::Lock,
                AuthorWorkLabelTone::Quiet,
            )
            .private(),
            Lifecycle::Active => AuthorWorkLabel {
                kind: vink_patterns::AuthorWorkLabelKind::Unpublished,
                ..label(
                    "Chưa có bản công khai",
                    "Chưa có bản công khai",
                    IconName::VisibilityOff,
                    AuthorWorkLabelTone::Quiet,
                )
            },
            Lifecycle::Unknown => unreachable!(),
        };
        if p.lifecycle == Lifecycle::Active {
            if let Some(revision) = current_public {
                public = Some(AuthorWorkPublic {
                    title: (revision.title != work.title)
                        .then(|| crate::draft_list::display_title(&revision.title)),
                    tham: revision.tham.filter(|n| *n >= 0),
                    comments: revision.comments.filter(|n| *n >= 0),
                });
            }
            let (revision, decision) = if p.intent_revision_id.is_some() {
                (&p.intent_revision_id, p.intent_moderation)
            } else {
                (&p.latest_revision_id, p.latest_moderation)
            };
            // An on-record decision for the current public revision is not a newer revision.
            let newer = p
                .current_public
                .as_ref()
                .is_none_or(|published| revision.as_ref() != Some(&published.revision_id));
            review = match decision {
                Some(Decision::Pending | Decision::NeedsAdmin) if newer => {
                    AuthorWorkReview::Waiting
                }
                Some(Decision::Rejected) if newer => AuthorWorkReview::Rejected,
                _ => AuthorWorkReview::Quiet,
            };
            // VDR-DESK-TABS@r1 Q1: an edit of a published work reads in the foot strip, not as a
            // second badge; the readers' version is unchanged meanwhile.
            let public_now = current_public.is_some();
            let public_name = public
                .as_ref()
                .and_then(|p: &AuthorWorkPublic| p.title.clone());
            let with_public_name = |sentence: &str| match &public_name {
                Some(title) => format!("{sentence} · đang đăng “{title}”"),
                None => sentence.to_owned(),
            };
            const UNCHANGED: &str = "Người đọc vẫn thấy bản đang đăng";
            note = match (public_now, review) {
                (true, AuthorWorkReview::Waiting) => Some((
                    AuthorWorkNoteTone::Waiting,
                    with_public_name("Bản sửa đang chờ duyệt"),
                    Some(UNCHANGED),
                    Some("Xem kiểm duyệt"),
                )),
                (true, AuthorWorkReview::Rejected) => Some((
                    AuthorWorkNoteTone::Rejected,
                    with_public_name("Không được duyệt"),
                    Some(UNCHANGED),
                    Some("Xem lý do"),
                )),
                (true, _) => public_name.as_ref().map(|title| {
                    (
                        AuthorWorkNoteTone::Quiet,
                        format!("Người đọc đang thấy “{title}”"),
                        None,
                        None,
                    )
                }),
                (false, _) if p.review_withdrawn => Some((
                    AuthorWorkNoteTone::Hidden,
                    "Đang ẩn khỏi Khám phá và hồ sơ".to_owned(),
                    Some("Chỉ bạn thấy"),
                    Some("Xem kiểm duyệt"),
                )),
                (false, AuthorWorkReview::Rejected) => Some((
                    AuthorWorkNoteTone::Rejected,
                    "Không được duyệt".to_owned(),
                    Some("Sửa rồi gửi lại được"),
                    Some("Xem lý do"),
                )),
                _ => None,
            };
            if newer && !(public_now && review != AuthorWorkReview::Quiet) {
                status.extend(match decision {
                    Some(Decision::Pending) => Some(label(
                        "Bản mới chờ duyệt",
                        "Bản mới đang chờ duyệt",
                        IconName::Schedule,
                        AuthorWorkLabelTone::Attn,
                    )),
                    Some(Decision::NeedsAdmin) => Some(label(
                        "Bản mới cần người duyệt",
                        "Bản mới cần người duyệt",
                        IconName::Person,
                        AuthorWorkLabelTone::Attn,
                    )),
                    Some(Decision::Rejected) => Some(label(
                        "Bản mới không được duyệt",
                        "Bản mới không được duyệt",
                        IconName::Cancel,
                        AuthorWorkLabelTone::Bad,
                    )),
                    Some(Decision::Unknown) => Some(label(
                        "Chưa rõ bản mới",
                        "Chưa rõ trạng thái bản mới",
                        IconName::Help,
                        AuthorWorkLabelTone::Quiet,
                    )),
                    _ => None,
                });
            }
        }
    }
    let views = match work.views.as_ref() {
        Some(v) => match v.state {
            WorkViewsState::Counted => {
                let since = v
                    .counted_since
                    .as_deref()
                    .map(crate::work_view::work_view_date_hcm);
                match (v.count.filter(|n| *n >= 0), since) {
                    (Some(count), counted_since @ (None | Some(Some(_)))) => {
                        AuthorWorkViews::Counted {
                            count,
                            counted_since: counted_since.flatten(),
                        }
                    }
                    _ => AuthorWorkViews::Unavailable,
                }
            }
            WorkViewsState::NotStarted if v.count.is_none() && v.counted_since.is_none() => {
                AuthorWorkViews::NotStarted
            }
            WorkViewsState::NeverPublic => AuthorWorkViews::NeverPublic,
            WorkViewsState::NotStarted | WorkViewsState::Unavailable | WorkViewsState::Unknown => {
                AuthorWorkViews::Unavailable
            }
        },
        None => AuthorWorkViews::Unavailable,
    };
    let has_draft = work.draft_version.is_some_and(|v| v >= 1);
    let editor_href = has_draft.then(|| crate::routes::desk_draft_href(&work.work_id));
    // Without a draft `updated_at` is the work's creation by contract, so an older provider
    // still gives that date; with one, nothing stands in for it.
    let dates = vink_patterns::AuthorWorkDates {
        first_published_at: work.first_published_at.clone(),
        created_at: work
            .created_at
            .clone()
            .or_else(|| (!has_draft).then(|| work.updated_at.clone())),
        draft_saved_at: has_draft.then(|| work.updated_at.clone()),
    };
    let title = crate::draft_list::display_name(&work.title, work.label.as_deref());
    let excerpt = work
        .excerpt
        .as_deref()
        .map(|text| {
            // The first line/sentence of an untitled poem can already be its display name.
            if work.title.is_empty() {
                text.strip_prefix(&title).unwrap_or(text).trim_start()
            } else {
                text
            }
        })
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned);
    super::patterns::AuthorWorkSummary {
        title,
        untitled: work.title.is_empty(),
        dates,
        view_href: author_work_view_href(work, public.is_some()),
        editor_href,
        status,
        public,
        views,
        excerpt,
        // A linked strip replaces the shield, keeping a distinct id for focus recovery.
        note: note.map(|(tone, text, detail, label)| AuthorWorkNote {
            tone,
            text,
            detail,
            link: label
                .filter(|_| work.shows_review_action())
                .map(|label| AuthorWorkNoteLink {
                    id: crate::pages::desk_review::note_trigger_id(&work.work_id),
                    href: crate::routes::desk_review_href(&work.work_id),
                    label,
                }),
        }),
        review,
    }
}
