//! Discussion of a work: the controlled composer, the two-tier thread and removing one's own
//! comment. The adapter owns requests, order, sessions and moderation.

use leptos::prelude::*;
use vink_ui::{
    ActionState, ActionSurface, AvatarSize, Button, ButtonVariant, FieldMode, FieldVariant, Icon,
    IconName, IconSize, Link, RecoveryIntent, Text, TextArea, TextInput, TypeRole,
};

use crate::author::{Author, AuthorIdentity, ProfileLink, ProfileName};
use crate::endorsement::{EndorsementAction, EndorsementFacts, EndorsementKind};
use crate::timestamp::Timestamp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedbackIntent {
    Unspecified,
    Sharing,
    Impressions,
    Technique,
}

impl FeedbackIntent {
    /// `Unspecified` has no label of its own: the host heading already names the form, and the
    /// field label ("Nhận xét của bạn") would otherwise repeat the same word a third time.
    pub const fn label(self) -> Option<&'static str> {
        match self {
            Self::Unspecified => None,
            Self::Sharing => Some("Chỉ chia sẻ"),
            Self::Impressions => Some("Muốn nghe cảm nhận"),
            Self::Technique => Some("Xin góp ý kỹ thuật"),
        }
    }
}

/// Controlled input: a pending/error/reauth transition never replaces the caller's text.
/// The caller owns request identity and acknowledgment; no fake success lives here.
#[component]
pub fn FeedbackComposer(
    #[prop(optional, into)] field: Option<ViewFn>,
    #[prop(into)] id: String,
    intent: FeedbackIntent,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] on_input: Callback<TextInput>,
    #[prop(into)] state: Signal<ActionState>,
    #[prop(into)] on_submit: Callback<()>,
    /// Author intent never decides the per-work comments policy.
    #[prop(optional, into)]
    comments_closed: Signal<bool>,
    /// Optional reactive field mode. Closing keeps the native field and its draft.
    #[prop(optional, into)]
    field_mode: Signal<FieldMode>,
    /// Reader-only tonal recipe; other feedback consumers retain their current form.
    #[prop(optional)]
    tonal: bool,
    /// Group the field and actions on one surface for the Reader.
    #[prop(optional)]
    compact: bool,
    #[prop(optional, into)] field_label: Option<String>,
    /// The caller may describe the active reply target without changing the editor's name.
    #[prop(optional_no_strip)]
    field_description: Option<String>,
    /// Replace only the action (e.g. read-only recovery), not the editor or its selection.
    #[prop(optional, into)]
    show_alternative: Signal<bool>,
    #[prop(optional)] alternative: Option<ViewFn>,
    /// Emphasis only (R4: tonal while empty, filled with text); `state` still gates presses.
    #[prop(optional, into)]
    send_variant: Option<Signal<ButtonVariant>>,
    /// Decorative leading glyph for the tonal send action. The action state owns its reason.
    #[prop(optional, into)]
    send_icon: Option<Signal<IconName>>,
    #[prop(optional)] children: Option<Children>,
) -> impl IntoView {
    let submit_id = format!("{id}-send");
    let send_variant = send_variant.unwrap_or_else(|| Signal::stored(ButtonVariant::Filled));
    let send_icon = Memo::new(move |_| send_icon.map_or(IconName::Send, |icon| icon.get()));
    let submit_state = Signal::derive(move || {
        if matches!(state.get(), ActionState::Pending { .. }) {
            state.get()
        } else if comments_closed.get() {
            ActionState::disabled("Tác giả đã tắt bình luận. Bản đang soạn được giữ lại.")
        } else {
            state.get()
        }
    });
    let label = field_label.unwrap_or_else(|| {
        if intent == FeedbackIntent::Technique {
            "Góp ý kỹ thuật có ngữ cảnh"
        } else {
            "Nhận xét của bạn"
        }
        .into()
    });
    let field = field.map(|field| field.run()).unwrap_or_else(|| {
        view! {
            <TextArea id label described_by=field_description value on_input mode=field_mode
                variant=if tonal { FieldVariant::FloatingTonal } else { FieldVariant::ExternalLabel }
                rows=if tonal { 2 } else { 4 }
                help=if tonal { "" } else { "Tối đa 4.000 ký tự, 200 dòng. Enter xuống dòng; chỉ gửi khi bấm nút." } />
        }.into_any()
    });
    let footer = view! {
        <div class=if compact { "vk-feedback-composer__footer" } else {
            "vk-feedback-composer__footer flex flex-wrap items-center justify-end gap-vk-2 [padding-inline:4px] min-w-0"
        }>
            <Show when=move || show_alternative.get() fallback=move || {
                if tonal {
                    let id = submit_id.clone();
                    view! { {move || view! {
                        <Button id=id.clone() variant=send_variant state=submit_state on_press=on_submit leading=send_icon.get()>"Gửi"</Button>
                    }} }.into_any()
                } else {
                    view! { <Button id=submit_id.clone() variant=send_variant state=submit_state on_press=on_submit>"Gửi nhận xét"</Button> }.into_any()
                }
            }>
                {alternative.as_ref().map(ViewFn::run)}
            </Show>
        </div>
    };
    view! {
        <section class="vk-feedback-composer grid" class:vk-feedback-composer--tonal=tonal>
            {children.map(|header| header())}
            {intent.label().map(|label| view! { <Text role=TypeRole::Label>{label}</Text> })}
            {if compact {
                view! { <div class="vk-feedback-composer__compact" tabindex="-1">{field}{footer}</div> }.into_any()
            } else {
                (field, footer).into_any()
            }}
        </section>
    }
}

/// DTO-free, viewer-authorized projection. No identity key is invented from a name/ID.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscussionComment {
    pub id: String,
    pub author: Author,
    pub markdown: bool,
    pub body: String,
    pub status: Option<String>,
    pub context: Option<DiscussionContext>,
    pub can_reply: bool,
    pub can_remove: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscussionContext {
    Root,
    Reply {
        name: String,
        href: Option<String>,
        profile: Option<ProfileLink>,
    },
    Unavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscussionThreadFacts {
    pub root_id: String,
    pub root: Option<DiscussionComment>,
    pub replies: Vec<DiscussionComment>,
}

/// Literary endorsement (LVE #73) of each comment in a thread: the root and every flat reply
/// are separate targets, never summed into each other or the work. `facts(id)` is `None` when
/// that comment has no endorsement target (a hidden root, the viewer's pending or rejected
/// comment), and then nothing renders. The adapter owns command keys, order and sessions.
#[derive(Clone, Copy)]
pub struct CommentEndorsements {
    pub facts: Callback<String, Option<EndorsementFacts>>,
    /// `(comment_id, desired)`.
    pub on_set: Callback<(String, bool)>,
    pub on_recover: Callback<String>,
    /// Authentication is a presentation intent, separate from a write.
    pub auth_available: Signal<bool>,
    pub auth_pending: Signal<bool>,
    pub signed_out_reason: Signal<Option<String>>,
    pub on_auth: Option<Callback<String>>,
}

/// Inline confirmation of “Gỡ nhận xét của tôi” (VDR-DISCUSSION-R4@r1). The adapter owns which
/// comment is confirming and whether removal is still allowed; `on_remove` asks, `on_confirm`
/// is the only path to a removal request.
#[derive(Clone, Copy)]
pub struct RemoveConfirmation {
    pub confirming: Callback<String, bool>,
    pub on_confirm: Callback<String>,
    pub on_cancel: Callback<String>,
}

/// “Gỡ nhận xét của tôi” and, once asked, its confirmation in the same place: a destructive
/// “Gỡ” and “Giữ lại”. Nothing is sent until “Gỡ”; the adapter moves focus between the two.
#[component]
pub fn OwnRemoveAction(
    #[prop(into)] comment_id: String,
    #[prop(into)] confirming: Signal<bool>,
    #[prop(optional, into)] state: Signal<ActionState>,
    #[prop(into)] on_ask: Callback<()>,
    #[prop(into)] on_confirm: Callback<()>,
    #[prop(into)] on_cancel: Callback<()>,
    /// A trash icon and the short “Gỡ” for a status row; the name stays “Gỡ nhận xét của tôi”.
    #[prop(optional)]
    compact: bool,
) -> impl IntoView {
    let ask_id = format!("remove-comment-{comment_id}");
    let confirm_id = format!("confirm-remove-comment-{comment_id}");
    let cancel_id = format!("cancel-remove-comment-{comment_id}");
    let prompt_id = format!("remove-comment-{comment_id}-prompt");
    move || {
        if confirming.get() {
            view! {
                <div class="vk-discussion-remove-confirm [inline-size:100%] box-border grid gap-vk-2 min-w-0" role="group" aria-labelledby=prompt_id.clone()>
                    <p id=prompt_id.clone()>
                        <Icon name=IconName::Warning size=IconSize::Small />
                        <span>"Gỡ nhận xét này? Sau khi gỡ, bạn không thể khôi phục."</span>
                    </p>
                    <div class="vk-discussion-remove-actions flex flex-wrap justify-end gap-vk-2">
                        <Button id=cancel_id.clone() variant=ButtonVariant::Text on_press=on_cancel>"Giữ lại"</Button>
                        <Button id=confirm_id.clone() variant=ButtonVariant::Danger state on_press=on_confirm>"Gỡ"</Button>
                    </div>
                </div>
            }
            .into_any()
        } else {
            if compact {
                view! {
                    <Button id=ask_id.clone() variant=ButtonVariant::Text state on_press=on_ask
                        leading=IconName::DeleteOutline
                        accessible_label=Signal::stored("Gỡ nhận xét của tôi".to_string())>"Gỡ"</Button>
                }
                .into_any()
            } else {
                view! { <Button id=ask_id.clone() variant=ButtonVariant::Text state on_press=on_ask>"Gỡ nhận xét của tôi"</Button> }
                    .into_any()
            }
        }
    }
}

/// Exactly two levels. A contextual reply is still rendered in the same flat reply list.
/// Endorsements never reorder roots or replies: the provider's order is kept as given.
#[component]
pub fn DiscussionThread(
    #[prop(optional, into)] markdown_body: Option<Callback<String, AnyView>>,
    #[prop(into)] facts: Signal<DiscussionThreadFacts>,
    #[prop(into)] on_reply: Callback<String>,
    #[prop(into)] on_remove: Callback<String>,
    #[prop(optional, into)] action_state: Signal<ActionState>,
    #[prop(optional_no_strip)] endorsements: Option<CommentEndorsements>,
    #[prop(optional, into)] has_more_replies: Signal<bool>,
    /// Read-only work page (#360 ảnh 10): hides reply actions and shows the static Ưng label without a count.
    #[prop(optional, into)]
    read_only: Signal<bool>,
    /// Whether this thread's reply composer is expanded (`aria-expanded` on root Trả lời).
    #[prop(optional, into)]
    reply_expanded: Signal<bool>,
    /// Currently targeted reply/root comment ID inside this thread.
    #[prop(optional, into)]
    reply_target_id: Signal<Option<String>>,
    #[prop(optional)] reply_footer: Option<ChildrenFn>,
    /// Caller-owned composer and kept-draft UI, mounted once in the flat reply lane.
    #[prop(optional)]
    reply_draft: Option<ChildrenFn>,
    /// Without it, `on_remove` is the removal itself (samples and previews).
    #[prop(optional)]
    removal: Option<RemoveConfirmation>,
) -> impl IntoView {
    let root = Memo::new(move |_| facts.with(|facts| facts.root.clone()));
    let ctx = ThreadCommentCtx {
        markdown_body,
        on_reply,
        on_remove,
        removal,
        state: action_state,
        endorsements,
        read_only,
        reply_target_id,
    };
    view! {
        <div class="vk-discussion-thread grid gap-vk-3 min-w-0">
            {move || root.get().map(|comment| discussion_comment(comment, true, reply_expanded, ctx))
                .unwrap_or_else(|| view! { <p class="vk-muted">"Bình luận gốc không còn hiển thị."</p> }.into_any())}
            <div class="vk-discussion-reply-lane">
                <div class="vk-discussion-reply-group min-w-0" hidden=move || facts.with(|facts| facts.replies.is_empty()) && !has_more_replies.get()>
                    <ul class="vk-discussion-replies grid gap-[calc(var(--vk-space-4)+var(--vk-space-1))] [list-style:none] p-0 m-0 [border:0]" aria-label="Phản hồi theo thứ tự cũ đến mới">
                        <For each=move || facts.with(|facts| facts.replies.iter().map(|comment| comment.id.clone()).collect::<Vec<_>>()) key=|id| id.clone()
                            children=move |id| {
                                let comment = Memo::new(move |_| facts.with(|facts| facts.replies.iter().find(|comment| comment.id == id).cloned()));
                                view! { <li class="min-w-0">{move || comment.get().map(|comment| discussion_comment(comment, false, Signal::stored(false), ctx))}</li> }
                            } />
                    </ul>
                    {reply_footer.map(|footer| footer())}
                </div>
                {reply_draft.map(|draft| draft())}
            </div>
        </div>
    }
}

/// One comment's endorsement. It mounts once per presence change, so state updates keep the
/// same button (and its focus) instead of replacing it.
fn comment_endorsement(
    id: String,
    surface: ActionSurface,
    endorsements: CommentEndorsements,
) -> impl IntoView {
    let facts = {
        let id = id.clone();
        Memo::new(move |_| endorsements.facts.run(id.clone()))
    };
    let present = Memo::new(move |_| facts.with(Option::is_some));
    move || {
        present.get().then(|| {
            let (set_id, recover_id, auth_id) = (id.clone(), id.clone(), id.clone());
            view! {
                <EndorsementAction
                    id=format!("endorse-comment-{id}")
                    surface
                    kind=EndorsementKind::Comment
                    facts=Signal::derive(move || facts.get().unwrap_or_default())
                    on_set=move |desired: bool| endorsements.on_set.run((set_id.clone(), desired))
                    on_recover=move |_: RecoveryIntent| endorsements.on_recover.run(recover_id.clone())
                    auth_available=endorsements.auth_available
                    auth_pending=endorsements.auth_pending
                    signed_out_reason=endorsements.signed_out_reason
                    on_auth=endorsements.on_auth.map(|auth| Callback::new(move |()| auth.run(auth_id.clone())))
                />
            }
        })
    }
}

#[derive(Clone, Copy)]
struct ThreadCommentCtx {
    markdown_body: Option<Callback<String, AnyView>>,
    on_reply: Callback<String>,
    on_remove: Callback<String>,
    removal: Option<RemoveConfirmation>,
    state: Signal<ActionState>,
    endorsements: Option<CommentEndorsements>,
    read_only: Signal<bool>,
    reply_target_id: Signal<Option<String>>,
}

const DISCUSSION_CONTEXT_CLASS: &str =
    "vk-discussion-context flex flex-wrap items-baseline gap-y-vk-1 gap-x-vk-2";

fn discussion_comment(
    comment: DiscussionComment,
    is_root: bool,
    reply_expanded: Signal<bool>,
    ctx: ThreadCommentCtx,
) -> AnyView {
    let ThreadCommentCtx {
        markdown_body,
        on_reply,
        on_remove,
        removal,
        state,
        endorsements,
        read_only,
        reply_target_id,
    } = ctx;
    let reply_id = comment.id.clone();
    let remove_id = comment.id.clone();
    let target_match_id = comment.id.clone();
    let endorsement_id = comment.id.clone();
    let reply_button_id = format!("reply-to-{}", comment.id);
    let remove_button_id = format!("remove-comment-{}", comment.id);
    let author_id = format!("comment-{}-author", comment.id);
    let context_id = format!("comment-{}-context-author", comment.id);
    let author_label = comment.author.name.clone();
    // #976: the root keeps the Reader avatar; the flat reply tier steps down to 32px.
    let size = if is_root {
        AvatarSize::Reader
    } else {
        AvatarSize::Small
    };
    // #976: both tiers use quiet text actions; only the open root Trả lời gains a fill.
    let surface = ActionSurface::Standard;
    let published_at = comment.author.published_at.clone();
    let is_target = Signal::derive(move || {
        !is_root
            && !read_only.get()
            && reply_target_id.get().as_deref() == Some(target_match_id.as_str())
    });
    view! {
        <article id=format!("comment-{}", comment.id) class="vk-discussion-comment grid gap-vk-2 min-w-0" tabindex="-1"
            data-reply-target=move || is_target.get().then_some("true")>
            <div class="vk-discussion-byline">
                <AuthorIdentity author=comment.author id=Some(author_id) size />
                // Outside the profile link.
                <Timestamp instant=published_at disclosure=true />
            </div>
            {comment.context.map(|context| match context {
                DiscussionContext::Root => ().into_any(),
                DiscussionContext::Unavailable => view! { <p class=DISCUSSION_CONTEXT_CLASS>"Bình luận được trả lời không còn hiển thị"</p> }.into_any(),
                DiscussionContext::Reply { name, href, profile } => view! {
                    <p class=DISCUSSION_CONTEXT_CLASS>
                        <span class="vk-discussion-context__prefix">"Đang trả lời"</span>{" "}
                        <ProfileName name profile id=context_id />
                        {href.map(|href| view! { <Link href>"Đến bình luận"</Link> })}
                    </p>
                }.into_any(),
            })}
            {comment.status.map(|status| view! { <p class="vk-discussion-status">{status}</p> })}
            {match markdown_body.filter(|_| comment.markdown) {
                Some(render) => render.run(comment.body),
                None => view! { <p class="vk-discussion-body">{comment.body}</p> }.into_any(),
            }}
            <div class="vk-discussion-actions flex flex-wrap items-center gap-vk-2 min-w-0">
                <div class="vk-discussion-action-segment inline-flex flex-wrap items-center [max-inline-size:100%] min-w-0" data-root=is_root.then_some("true")
                    role=move || (!read_only.get()).then_some("group")
                    aria-label=move || (!read_only.get()).then(|| format!("Thao tác với nhận xét của {author_label}"))>
                    {move || {
                        if read_only.get() {
                            view! {
                                <span class="vk-discussion-static-endorsement inline-flex items-center gap-[6px]" data-endorsement-readonly=endorsement_id.clone()>
                                    <Icon name=IconName::HeartOutline size=IconSize::Small />
                                    <span>"Ưng"</span>
                                </span>
                            }.into_any()
                        } else {
                            endorsements.map(|endorsements| {
                                comment_endorsement(endorsement_id.clone(), surface, endorsements)
                            }).into_any()
                        }
                    }}
                    {move || (comment.can_reply && !read_only.get()).then(|| {
                        let reply_id = reply_id.clone();
                        let reply_button_id = reply_button_id.clone();
                        if is_root {
                            view! {
                                <Button id=reply_button_id variant=ButtonVariant::Text leading=IconName::Reply
                                    expanded=reply_expanded on_press=move |_| on_reply.run(reply_id.clone())>"Trả lời"</Button>
                            }.into_any()
                        } else {
                            view! {
                                <Button id=reply_button_id variant=ButtonVariant::Text leading=IconName::Reply
                                    on_press=move |_| on_reply.run(reply_id.clone())>"Trả lời"</Button>
                            }.into_any()
                        }
                    })}
                </div>
                {comment.can_remove.then(|| match removal {
                    Some(removal) => {
                        let (ask, confirm, cancel, shown) = (remove_id.clone(), remove_id.clone(), remove_id.clone(), remove_id.clone());
                        view! {
                            <OwnRemoveAction comment_id=remove_id.clone() state
                                confirming=Signal::derive(move || removal.confirming.run(shown.clone()))
                                on_ask=move |_| on_remove.run(ask.clone())
                                on_confirm=move |_| removal.on_confirm.run(confirm.clone())
                                on_cancel=move |_| removal.on_cancel.run(cancel.clone()) />
                        }.into_any()
                    }
                    None => view! { <Button id=remove_button_id variant=ButtonVariant::Text state on_press=move |_| on_remove.run(remove_id.clone())>"Gỡ nhận xét của tôi"</Button> }.into_any(),
                })}
            </div>
        </article>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use vink_ui::{CountFact, TogglePhase, ToggleValue};

    fn person(name: &str, handle: Option<&str>, neutral: bool) -> Author {
        Author {
            image: Default::default(),
            name: name.into(),
            key: None,
            published_at: "2026-11-20T02:00:00Z".into(),
            profile: handle.map(|h| ProfileLink {
                href: format!("/@{h}"),
                handle: h.into(),
            }),
            neutral,
            is_moderator: false,
        }
    }

    #[test]
    fn comment_byline_keeps_time_outside_the_profile_link() {
        let comment = |id: &str, context| DiscussionComment {
            markdown: false,
            id: id.into(),
            author: person("An Nhiên", Some("an-nhien"), false),
            body: "Nhận xét".into(),
            status: None,
            context,
            can_reply: true,
            can_remove: false,
        };
        let html = Owner::new().with(|| {
            let facts = DiscussionThreadFacts {
                root_id: "root".into(),
                root: Some(comment("root", None)),
                replies: vec![comment(
                    "reply",
                    Some(DiscussionContext::Reply {
                        name: "An Nhiên".into(),
                        href: Some("#comment-root".into()),
                        profile: Some(ProfileLink {
                            href: "/@an-nhien".into(),
                            handle: "an-nhien".into(),
                        }),
                    }),
                )],
            };
            view! {
                <DiscussionThread facts=Signal::stored(facts) on_reply=|_: String| {} on_remove=|_: String| {} />
            }
            .to_html()
        });
        for (id, size) in [("root", "reader"), ("reply", "sm")] {
            let start = html
                .find(&format!(r#"id="comment-{id}-author""#))
                .expect("linked author");
            let link = &html[start..start + html[start..].find("</a>").unwrap()];
            assert!(
                link.contains(&format!("vk-ui-avatar--{size}")) && link.contains("@an-nhien"),
                "{link}"
            );
            assert!(!link.contains("<time"), "time stays outside: {link}");
        }
        assert!(
            html.contains(r#"id="comment-reply-context-author""#)
                && html.contains(r##"href="#comment-root""##),
            "reply context keeps two distinct targets: {html}"
        );
    }

    #[test]
    fn an_unspecified_composer_adds_no_intent_label_while_named_intents_keep_theirs() {
        let render = |intent| {
            Owner::new().with(|| {
                view! {
                    <FeedbackComposer id="composer" intent value="" on_input=|_| {}
                        state=ActionState::Enabled on_submit=|_| {} />
                }
                .to_html()
            })
        };
        let plain = render(FeedbackIntent::Unspecified);
        assert!(
            !plain.contains(">Nhận xét<") && plain.contains("Nhận xét của bạn"),
            "{plain}"
        );
        assert!(
            !plain.contains("vk-ui-text"),
            "no empty label element: {plain}"
        );
        let named = render(FeedbackIntent::Sharing);
        assert!(named.contains("Chỉ chia sẻ"), "{named}");
        assert!(
            named.contains("vk-ui-text"),
            "oracle: a label renders a text element: {named}"
        );
    }

    #[test]
    fn sharing_and_comments_mode_are_independent_and_keep_the_controlled_text() {
        let html = Owner::new().with(|| {
            view! {
                <FeedbackComposer id="feedback" intent=FeedbackIntent::Sharing value="giữ chữ"
                    on_input=|_| {} state=ActionState::Enabled on_submit=|_| {} />
            }
            .to_html()
        });
        assert!(
            html.contains("textarea") && html.contains("Gửi nhận xét"),
            "{html}"
        );
        assert!(html.contains("giữ chữ"), "{html}");
        let closed = Owner::new().with(|| {
            view! {
            <FeedbackComposer id="closed" intent=FeedbackIntent::Sharing value="giữ chữ"
                on_input=|_| {} state=ActionState::Enabled comments_closed=true on_submit=|_| {} />
        }.to_html()
        });
        assert!(
            closed.contains("textarea")
                && closed.contains("giữ chữ")
                && closed.contains("aria-disabled=\"true\"")
                && closed.contains("Tác giả đã tắt"),
            "{closed}"
        );
        let pending = Owner::new().with(|| view! {
            <FeedbackComposer id="pending-closed" intent=FeedbackIntent::Sharing value="giữ chữ"
                on_input=|_| {} state=ActionState::pending("Đang gửi nhận xét…") comments_closed=true on_submit=|_| {} />
        }.to_html());
        assert!(
            pending.contains("Đang gửi nhận xét…") && pending.contains("data-state=\"pending\""),
            "{pending}"
        );
    }

    #[test]
    fn r4_removal_asks_in_place_and_only_confirm_reaches_the_adapter() {
        let comment = |id: &str, can_remove| DiscussionComment {
            markdown: false,
            id: id.into(),
            author: Author {
                image: Default::default(),
                name: "Người viết".into(),
                key: None,
                profile: None,
                published_at: "2026-11-20T02:00:00Z".into(),
                neutral: false,
                is_moderator: false,
            },
            body: format!("Bình luận {id}"),
            status: None,
            context: None,
            can_reply: false,
            can_remove,
        };
        let render = |confirming: &'static str| {
            Owner::new().with(|| {
                let facts = DiscussionThreadFacts {
                    root_id: "root".into(),
                    root: Some(comment("root", true)),
                    replies: vec![comment("other", false)],
                };
                let removal = RemoveConfirmation {
                    confirming: Callback::new(move |id: String| id == confirming),
                    on_confirm: Callback::new(|_: String| {}),
                    on_cancel: Callback::new(|_: String| {}),
                };
                view! {
                    <DiscussionThread facts on_reply=|_: String| {} on_remove=|_: String| {} removal />
                }
                .to_html()
            })
        };
        let idle = render("none");
        assert!(
            idle.contains("id=\"remove-comment-root\"") && !idle.contains("confirm-remove"),
            "{idle}"
        );
        assert!(
            !idle.contains("remove-comment-other"),
            "only can_remove: {idle}"
        );
        let asking = render("root");
        assert!(
            !asking.contains("id=\"remove-comment-root\""),
            "the ask control is replaced in place: {asking}"
        );
        assert!(
            asking.contains("role=\"group\"")
                && asking.contains("aria-labelledby=\"remove-comment-root-prompt\"")
                && asking.contains("không thể khôi phục"),
            "{asking}"
        );
        let cancel = asking.find("id=\"cancel-remove-comment-root\"").unwrap();
        let confirm = asking.find("id=\"confirm-remove-comment-root\"").unwrap();
        assert!(cancel < confirm, "Giữ lại comes first: {asking}");
        assert!(asking.contains("vk-ui-button--danger"), "{asking}");
    }

    #[test]
    fn r4_send_emphasis_is_presentation_and_never_unlocks_a_blocked_send() {
        let render = |variant: ButtonVariant, state: ActionState| {
            Owner::new().with(|| {
                view! {
                <FeedbackComposer id="c" intent=FeedbackIntent::Unspecified value="" tonal=true
                    on_input=|_| {} state send_variant=Signal::stored(variant) on_submit=|_| {} />
            }.to_html()
            })
        };
        let empty = render(
            ButtonVariant::Tonal,
            ActionState::disabled("Viết nhận xét trước khi gửi."),
        );
        assert!(
            empty.contains("vk-ui-button--tonal") && empty.contains("aria-disabled=\"true\""),
            "{empty}"
        );
        let typed = render(ButtonVariant::Filled, ActionState::Enabled);
        assert!(typed.contains("vk-ui-button--filled"), "{typed}");
    }

    #[test]
    fn thread_endorsements_render_one_action_per_target_in_provider_order() {
        let comment = |id: &str| DiscussionComment {
            markdown: false,
            id: id.into(),
            author: Author {
                image: Default::default(),
                name: "Người đọc".into(),
                key: None,
                profile: None,
                published_at: "2026-11-06T02:00:00Z".into(),
                neutral: false,
                is_moderator: false,
            },
            body: format!("Bình luận {id}"),
            status: None,
            context: None,
            can_reply: true,
            can_remove: false,
        };
        let html = Owner::new().with(|| {
            let facts = DiscussionThreadFacts {
                root_id: "root".into(),
                root: Some(comment("root")),
                replies: vec![comment("z-late"), comment("a-early"), comment("pending")],
            };
            let endorsements = CommentEndorsements {
                facts: Callback::new(|id: String| {
                    (id != "pending").then(|| EndorsementFacts {
                        value: ToggleValue::Off,
                        phase: TogglePhase::Idle,
                        count: CountFact::Known(if id == "z-late" { 7 } else { 0 }),
                        block: None,
                    })
                }),
                on_set: Callback::new(|_: (String, bool)| {}),
                on_recover: Callback::new(|_: String| {}),
                auth_available: Signal::stored(false),
                auth_pending: Signal::stored(false),
                signed_out_reason: Signal::stored(None),
                on_auth: None,
            };
            view! {
                <DiscussionThread facts=Signal::stored(facts) on_reply=|_: String| {}
                    on_remove=|_: String| {} endorsements=Some(endorsements) />
            }
            .to_html()
        });
        let ids: Vec<usize> = [
            "endorse-comment-root\"",
            "endorse-comment-z-late\"",
            "endorse-comment-a-early\"",
        ]
        .iter()
        .map(|id| html.find(id).unwrap_or_else(|| panic!("{id}: {html}")))
        .collect();
        assert!(
            ids.windows(2).all(|w| w[0] < w[1]),
            "provider order kept: {html}"
        );
        assert!(
            !html.contains("endorse-comment-pending"),
            "no target, no action: {html}"
        );
        assert_eq!(html.matches("vk-ui-toggle__label").count(), 3, "{html}");
    }
}
