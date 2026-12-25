//! #226 regression baseline at the composition boundary. These exercise the real pattern
//! and ToggleAction together; a future presentation prop must preserve the supplied facts.
use leptos::prelude::*;
use vink_patterns::{
    Author, DiscussionComment, DiscussionThread, DiscussionThreadFacts, EndorsementAction,
    EndorsementBlock, EndorsementFacts, EndorsementKind,
};
use vink_ui::{CountFact, RecoveryIntent, TogglePhase, ToggleValue};

fn render_endorsement(kind: EndorsementKind, facts: EndorsementFacts) -> String {
    Owner::new().with(|| {
        view! {
            <EndorsementAction id="target" kind facts on_set=|_: bool| {}
                on_recover=|_: RecoveryIntent| {} />
        }
        .to_html()
    })
}

fn opening_tag<'a>(html: &'a str, marker: &str) -> &'a str {
    let at = html.find(marker).unwrap();
    let start = html[..at].rfind('<').unwrap();
    let end = at + html[at..].find('>').unwrap();
    &html[start..=end]
}

#[test]
fn reader_actions_keep_confirmed_values_and_counts_in_every_mutation_phase() {
    for kind in [EndorsementKind::Work, EndorsementKind::Comment] {
        for (value, phase, count, pressed, disabled, recovery) in [
            (
                ToggleValue::Off,
                TogglePhase::Pending { desired: true },
                CountFact::Known(0),
                "false",
                true,
                false,
            ),
            (
                ToggleValue::On,
                TogglePhase::Pending { desired: false },
                CountFact::Known(999_999),
                "true",
                true,
                false,
            ),
            (
                ToggleValue::On,
                TogglePhase::Uncertain { desired: false },
                CountFact::Known(7),
                "true",
                true,
                true,
            ),
            (
                ToggleValue::Off,
                TogglePhase::Failed,
                CountFact::Known(0),
                "false",
                false,
                false,
            ),
            (
                ToggleValue::Unknown,
                TogglePhase::Idle,
                CountFact::Unavailable,
                "unknown",
                true,
                true,
            ),
            (
                ToggleValue::Unknown,
                TogglePhase::Idle,
                CountFact::Hidden,
                "unknown",
                true,
                true,
            ),
        ] {
            let html = render_endorsement(
                kind,
                EndorsementFacts {
                    value,
                    phase,
                    count,
                    block: None,
                },
            );
            let control = opening_tag(&html, "id=\"target\"");
            assert!(
                control.contains(&format!("data-pressed=\"{pressed}\"")),
                "{html}"
            );
            if pressed == "unknown" {
                assert!(!control.contains("aria-pressed"), "{html}");
            } else {
                assert!(
                    control.contains(&format!("aria-pressed=\"{pressed}\"")),
                    "{html}"
                );
            }
            assert_eq!(
                control.contains("aria-disabled=\"true\""),
                disabled,
                "{html}"
            );
            assert_eq!(html.contains("Kiểm tra lại"), recovery, "{html}");
            // One decorative glyph that follows only the confirmed value (#359: “Ưng” heart).
            let glyph = format!("data-icon=\"{}\"", kind.icon(pressed == "true").id());
            let other = format!("data-icon=\"{}\"", kind.icon(pressed != "true").id());
            assert_eq!(html.matches(glyph.as_str()).count(), 1, "{html}");
            assert!(glyph == other || !html.contains(&other), "{html}");
            assert!(
                opening_tag(&html, &glyph).contains("aria-hidden=\"true\""),
                "{html}"
            );
            match count {
                CountFact::Known(999_999) => assert!(html.contains(">999.999</span>"), "{html}"),
                CountFact::Known(n) => assert!(html.contains(&format!(">{n}</span>")), "{html}"),
                CountFact::Unavailable => assert!(
                    html.contains("data-count=\"unavailable\"") && !html.contains(">0</span>"),
                    "{html}"
                ),
                CountFact::Hidden => assert!(!html.contains("target-count"), "{html}"),
            }
            // Count belongs to the one endorsement control; recovery is a sibling command.
            let control_body = html
                .split("id=\"target\"")
                .nth(1)
                .unwrap()
                .split("</button>")
                .next()
                .unwrap();
            assert!(
                !control_body.contains("<button"),
                "nested interactive count: {html}"
            );
            assert_eq!(
                html.matches("<button").count(),
                if recovery { 2 } else { 1 },
                "{html}"
            );
        }
    }
}

#[test]
fn reader_actions_explain_every_block_without_inventing_own_state_or_zero() {
    for kind in [EndorsementKind::Work, EndorsementKind::Comment] {
        for block in [
            EndorsementBlock::OwnContent,
            EndorsementBlock::SignedOut,
            EndorsementBlock::NotPermitted,
            EndorsementBlock::Unavailable,
        ] {
            let html = render_endorsement(
                kind,
                EndorsementFacts {
                    value: ToggleValue::Unknown,
                    phase: TogglePhase::Idle,
                    count: CountFact::Unavailable,
                    block: Some(block),
                },
            );
            assert!(
                html.contains(kind.reason(block)),
                "accessible reason: {html}"
            );
            assert!(
                html.contains(
                    if matches!(
                        block,
                        EndorsementBlock::OwnContent | EndorsementBlock::Unavailable
                    ) {
                        "aria-describedby=\"target-count target-blocked\""
                    } else {
                        "aria-describedby=\"target-count target-note\""
                    }
                ),
                "{html}"
            );
            assert!(
                html.contains("data-pressed=\"unknown\"")
                    && html.contains("aria-disabled=\"true\""),
                "{html}"
            );
            assert!(
                !html.contains(">0</span>") && !html.contains("Kiểm tra lại"),
                "{html}"
            );
        }
    }
}

#[test]
fn reader_actions_render_only_the_supplied_reply_and_removal_capabilities() {
    for (can_reply, can_remove) in [(false, false), (true, false), (false, true), (true, true)] {
        let html = Owner::new().with(|| {
            let comment = |id: &str| DiscussionComment {
                markdown: false,
                id: id.into(),
                author: Author {
                    image: Default::default(),
                    name: "Người đọc".into(),
                    key: None,
                    profile: None,
                    published_at: "2026-11-16T00:00:00Z".into(),
                    neutral: false,
                    is_moderator: false,
                },
                body: "Giữ nguyên chữ Việt và thứ tự nhà cung cấp.".into(),
                status: None,
                context: None,
                can_reply,
                can_remove,
            };
            let facts = DiscussionThreadFacts {
                root_id: "root".into(),
                root: Some(comment("root")),
                replies: vec![comment("z-first"), comment("a-second")],
            };
            view! { <DiscussionThread facts on_reply=|_: String| {} on_remove=|_: String| {} /> }
                .to_html()
        });
        for id in ["root", "z-first", "a-second"] {
            assert_eq!(
                html.contains(&format!("id=\"reply-to-{id}\"")),
                can_reply,
                "{html}"
            );
            assert_eq!(
                html.contains(&format!("id=\"remove-comment-{id}\"")),
                can_remove,
                "{html}"
            );
        }
        assert!(
            html.find("id=\"comment-z-first\"").unwrap()
                < html.find("id=\"comment-a-second\"").unwrap(),
            "provider order: {html}"
        );
        assert_eq!(
            html.matches("<ul").count(),
            1,
            "one flat reply list: {html}"
        );
        assert!(
            !html.contains("endorse-comment"),
            "no supplied endorsement target: {html}"
        );
    }
}

#[test]
fn r4_orders_endorsement_before_reply_and_keeps_read_only_static() {
    use vink_patterns::{CommentEndorsements, FeedbackComposer, FeedbackIntent};
    use vink_ui::{ActionState, CountFact, FieldMode, TogglePhase, ToggleValue};

    let author = Author {
        image: Default::default(),
        name: "Người đọc".into(),
        key: None,
        profile: None,
        published_at: "2026-11-20T00:00:00Z".into(),
        neutral: false,
        is_moderator: false,
    };
    let comment = |id: &str| DiscussionComment {
        markdown: false,
        id: id.into(),
        author: author.clone(),
        body: "Giữ nguyên chữ Việt.".into(),
        status: None,
        context: None,
        can_reply: true,
        can_remove: true,
    };
    let facts = DiscussionThreadFacts {
        root_id: "root".into(),
        root: Some(comment("root")),
        replies: vec![comment("reply-1")],
    };
    let endorsements = CommentEndorsements {
        facts: Callback::new(|id: String| {
            Some(EndorsementFacts {
                value: if id == "root" {
                    ToggleValue::On
                } else {
                    ToggleValue::Off
                },
                phase: TogglePhase::Idle,
                count: if id == "root" {
                    CountFact::Known(4)
                } else {
                    CountFact::Unavailable
                },
                block: None,
            })
        }),
        on_set: Callback::new(|_| {}),
        on_recover: Callback::new(|_| {}),
        auth_available: Signal::stored(false),
        auth_pending: Signal::stored(false),
        signed_out_reason: Signal::stored(None),
        on_auth: None,
    };
    let interactive = Owner::new().with(|| {
        view! {
            <DiscussionThread
                facts=facts.clone()
                endorsements=Some(endorsements)
                reply_expanded=true
                reply_target_id=Some("reply-1".to_string())
                on_reply=|_| {}
                on_remove=|_| {}
            />
        }
        .to_html()
    });
    assert_eq!(interactive.matches("data-root=\"true\"").count(), 1);
    assert!(
        interactive.find("id=\"endorse-comment-root\"").unwrap()
            < interactive.find("id=\"reply-to-root\"").unwrap(),
        "R4 puts Ưng before Trả lời: {interactive}"
    );
    assert!(
        interactive.find("id=\"reply-to-root\"").unwrap()
            < interactive.find("id=\"remove-comment-root\"").unwrap(),
        "Remove action stays after the Ưng|Trả lời segment: {interactive}"
    );
    let root_reply = interactive
        .split_once("id=\"reply-to-root\"")
        .and_then(|(_, rest)| rest.split_once('>'))
        .unwrap()
        .0;
    let selected_reply = interactive
        .split_once("<article id=\"comment-reply-1\"")
        .and_then(|(_, rest)| rest.split_once('>'))
        .unwrap()
        .0;
    assert!(
        root_reply.contains("aria-expanded=\"true\"")
            && selected_reply.contains("data-reply-target=\"true\""),
        "the branch is expanded and marks the selected reply: {interactive}"
    );
    assert_eq!(interactive.matches("data-reply-target=\"true\"").count(), 1);
    // #976: quiet text actions on both tiers; only the expanded root Trả lời is emphasized by CSS.
    assert!(
        root_reply.contains("vk-ui-button--text") && !interactive.contains("vk-ui-button--tonal"),
        "root Trả lời is a text action with aria-expanded: {interactive}"
    );
    assert!(
        !interactive.contains("data-surface=\"tonal\"")
            && interactive.matches("data-surface=\"standard\"").count() == 2,
        "root and reply Ưng share the standard surface: {interactive}"
    );
    let root_heart = interactive
        .split_once("id=\"endorse-comment-root\"")
        .map(|(_, rest)| rest.split_once("</button>").unwrap().0)
        .unwrap();
    assert!(
        root_heart.contains("aria-pressed=\"true\"") && root_heart.contains("data-icon=\"heart\""),
        "confirmed Ưng keeps its pressed state and filled heart: {root_heart}"
    );
    assert!(
        interactive.matches("vk-ui-avatar--reader").count() == 1
            && interactive.matches("vk-ui-avatar--sm").count() == 1,
        "root avatar 44, reply avatar 32: {interactive}"
    );

    let readonly = Owner::new().with(|| {
        view! {
            <DiscussionThread
                facts=facts.clone()
                endorsements=Some(endorsements)
                read_only=true
                on_reply=|_| {}
                on_remove=|_| {}
            />
        }
        .to_html()
    });
    assert!(
        !readonly.contains("reply-to-"),
        "no reply buttons when read_only: {readonly}"
    );
    assert!(
        !readonly.contains("endorse-comment-"),
        "no interactive endorse buttons when read_only: {readonly}"
    );
    assert!(
        readonly.matches(">Ưng<").count() == 2 && !readonly.contains("Ưng ·"),
        "both read-only labels omit the count even when the prior count is known: {readonly}"
    );
    assert!(
        readonly.contains("id=\"remove-comment-root\""),
        "own removal remains allowed when read_only: {readonly}"
    );

    let composer_locked = Owner::new().with(|| {
        view! {
            <FeedbackComposer
                id="cmp"
                intent=FeedbackIntent::Unspecified
                value="Nháp đang gửi"
                tonal=true
                field_mode=FieldMode::ReadOnly
                state=ActionState::pending("Đang gửi…")
                on_input=|_| {}
                on_submit=|_| {}
                alternative=ViewFn::from(|| view! { <span>"alt"</span> }.into_any())
            />
        }
        .to_html()
    });
    assert!(
        composer_locked.contains("readonly")
            && composer_locked.contains("aria-busy=\"true\"")
            && composer_locked.contains("data-slot=\"leading\"")
            && composer_locked.contains("vk-ui-arc")
            && !composer_locked.contains("data-icon=\"send\""),
        "tonal composer keeps its readonly textarea and shows progress in place of the Send icon: {composer_locked}"
    );
}
