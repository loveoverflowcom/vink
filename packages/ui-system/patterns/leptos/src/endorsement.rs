//! Literary endorsement (LVE #73): “Thấm” for a work, “Ưng” for a comment. Copy and projection only.

use leptos::prelude::*;
use vink_ui::{
    ActionSurface, CountFact, IconName, RecoveryIntent, ToggleAction, ToggleCopy, TogglePhase,
    ToggleValue,
};

/// What a literary endorsement (LVE #73) is about. Copy only: one positive signal per viewer and
/// target, decided by the App's `domain::endorsement` through its adapter, never here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndorsementKind {
    /// One published revision of a work: “Thấm”.
    Work,
    /// A root comment or a flat reply, each its own target: “Ưng” (heart). The 20/11/2026
    /// rename of “Hữu ích” (#359) changes copy and glyph only, never the signal's semantics.
    Comment,
}

/// Why the viewer cannot endorse here, as the adapter learned it (`blocked_reason`, `401`,
/// `404`); advisory only, every write decides again at its durable boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndorsementBlock {
    OwnContent,
    NotPermitted,
    SignedOut,
    Unavailable,
}

impl EndorsementKind {
    pub fn copy(self) -> ToggleCopy {
        let (label, selected, unit, on, off, failed, unknown) = match self {
            Self::Work => (
                "Thấm",
                "Bỏ Thấm",
                "lượt Thấm",
                "Đang gửi Thấm…",
                "Đang bỏ Thấm…",
                "Không thể Thấm lúc này.",
                "Chưa rõ bạn đã Thấm chưa.",
            ),
            Self::Comment => (
                "Ưng",
                "Bỏ Ưng",
                "lượt Ưng",
                "Đang gửi Ưng…",
                "Đang bỏ Ưng…",
                "Không thể Ưng lúc này.",
                "Chưa rõ bạn đã Ưng chưa.",
            ),
        };
        ToggleCopy {
            count_unit: unit.into(),
            pending_on: on.into(),
            pending_off: off.into(),
            failed: failed.into(),
            unknown: unknown.into(),
            ..ToggleCopy::new(label, selected)
        }
    }

    /// Decorative glyph. The trailing check marks a confirmed selection.
    pub const fn icon(self) -> IconName {
        match self {
            Self::Work => IconName::PenFlight,
            Self::Comment => IconName::HeartOutline,
        }
    }

    /// Description for a blocked action, or visible feedback after a refused write.
    pub const fn reason(self, block: EndorsementBlock) -> &'static str {
        match (self, block) {
            (Self::Work, EndorsementBlock::OwnContent) => {
                "Bạn không thể tự Thấm tác phẩm của mình."
            }
            (Self::Comment, EndorsementBlock::OwnContent) => {
                "Bạn không thể tự Ưng nhận xét của mình."
            }
            (Self::Work, EndorsementBlock::NotPermitted) => "Tài khoản này chưa thể Thấm.",
            (Self::Comment, EndorsementBlock::NotPermitted) => "Tài khoản này chưa thể Ưng.",
            (Self::Work, EndorsementBlock::SignedOut) => "Cần đăng nhập để Thấm.",
            (Self::Comment, EndorsementBlock::SignedOut) => "Cần đăng nhập để Ưng.",
            (Self::Work, EndorsementBlock::Unavailable) => "Không thể Thấm lúc này.",
            (Self::Comment, EndorsementBlock::Unavailable) => "Tạm chưa thể Ưng.",
        }
    }
}

/// View facts an adapter projects from summary/own-state reads and its own command reducer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EndorsementFacts {
    /// Confirmed own state; `Unknown` for a guest, an unread or unavailable own state.
    pub value: ToggleValue,
    pub phase: TogglePhase,
    /// Public count of this target only; never summed into a root or work.
    pub count: CountFact,
    pub block: Option<EndorsementBlock>,
}

/// The endorsement control for one target. A press emits the desired selection; the adapter
/// owns `command_key`, `expected_order`, session fencing and late answers. “Thấm” and “Ưng” keep
/// their outlined glyph and show a trailing check only after confirmation.
#[component]
pub fn EndorsementAction(
    /// Presentation only; confirmed facts and authority remain with the adapter.
    #[prop(optional, into)]
    surface: Signal<ActionSurface>,
    #[prop(into)] id: String,
    kind: EndorsementKind,
    #[prop(optional, into)] count_action: Option<ViewFn>,
    #[prop(into)] facts: Signal<EndorsementFacts>,
    #[prop(into)] on_set: Callback<bool>,
    #[prop(into)] on_recover: Callback<RecoveryIntent>,
    #[prop(optional, into)] auth_available: Signal<bool>,
    #[prop(optional, into)] auth_pending: Signal<bool>,
    #[prop(optional, into)] signed_out_reason: Signal<Option<String>>,
    #[prop(optional_no_strip)] on_auth: Option<Callback<()>>,
) -> impl IntoView {
    let auth_intent = Signal::derive(move || {
        auth_available.get()
            && on_auth.is_some()
            && facts.get().block == Some(EndorsementBlock::SignedOut)
            && facts.get().phase == TogglePhase::Idle
    });
    let blocked = Signal::derive(move || {
        facts.get().block.map(|block| {
            if block == EndorsementBlock::SignedOut {
                signed_out_reason
                    .get()
                    .unwrap_or_else(|| kind.reason(block).to_string())
            } else {
                kind.reason(block).to_string()
            }
        })
    });
    let auth_waiting = Signal::derive(move || {
        auth_pending.get() && facts.get().block == Some(EndorsementBlock::SignedOut)
    });
    let reason_id = StoredValue::new(format!("{id}-blocked"));
    let idle_reason = Signal::derive(move || {
        let facts = facts.get();
        if facts.phase == TogglePhase::Idle
            && matches!(
                facts.block,
                Some(EndorsementBlock::OwnContent | EndorsementBlock::Unavailable)
            )
        {
            blocked.get()
        } else {
            None
        }
    });
    let blocked_description = Signal::derive(move || {
        idle_reason.with(|reason| reason.as_ref().map(|_| reason_id.get_value()))
    });
    let kind_id = match kind {
        EndorsementKind::Work => "work",
        EndorsementKind::Comment => "comment",
    };
    view! {
        <span class="vk-endorsement inline-flex [max-inline-size:100%]" data-kind=kind_id>
            <ToggleAction
                surface
                id
                copy=kind.copy()
                pressed_semantics=true
                icon=kind.icon()
                value=Signal::derive(move || facts.get().value)
                phase=Signal::derive(move || facts.get().phase)
                count=Signal::derive(move || facts.get().count)
                count_action
                off_tooltip=matches!(kind, EndorsementKind::Work)
                    .then_some("Tên bạn sẽ hiện trong danh sách người đã Thấm")
                blocked
                blocked_description
                on_set
                on_recover
                alternative_intent=auth_intent
                quiet_blocked=auth_waiting
                on_alternative=on_auth
            />
            {move || idle_reason.get().map(|reason| view! {
                <span hidden id=reason_id.get_value()>{reason}</span>
            })}
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endorsement_exposes_idle_blocks_as_descriptions_and_write_refusals_as_feedback() {
        let render = |phase| {
            Owner::new().with(|| {
                view! {
                    <EndorsementAction id="comment" kind=EndorsementKind::Comment
                        facts=EndorsementFacts {
                            block: Some(EndorsementBlock::Unavailable),
                            count: CountFact::Unavailable,
                            phase,
                            ..Default::default()
                        }
                        on_set=|_: bool| {} on_recover=|_: RecoveryIntent| {} />
                }
                .to_html()
            })
        };
        let idle = render(TogglePhase::Idle);
        assert!(
            idle.contains("aria-describedby=\"comment-count comment-blocked\""),
            "{idle}"
        );
        assert!(
            idle.contains("hidden") && !idle.contains("data-active"),
            "{idle}"
        );
        let failed = render(TogglePhase::Failed);
        assert!(
            failed.contains("aria-describedby=\"comment-count comment-note\""),
            "{failed}"
        );
        assert!(
            failed.contains("data-active") && failed.contains("data-note=\"disabled\""),
            "{failed}"
        );
    }

    #[test]
    fn authentication_intent_keeps_unknown_value_and_other_blocks() {
        let render = |block| {
            Owner::new().with(|| {
            view! {
                <EndorsementAction id="intent" kind=EndorsementKind::Work
                    facts=EndorsementFacts { block: Some(block), count: CountFact::Known(3), ..Default::default() }
                    auth_available=true on_auth=Some(Callback::new(|()| {}))
                    on_set=|_: bool| {} on_recover=|_: RecoveryIntent| {} />
            }.to_html()
        })
        };
        let guest = render(EndorsementBlock::SignedOut);
        assert!(
            guest.contains("data-state=\"enabled\"")
                && guest.contains("data-pressed=\"unknown\"")
                && guest.contains(">3<"),
            "{guest}"
        );
        assert!(
            !guest.contains("Cần đăng nhập") && !guest.contains("aria-pressed=\"true\""),
            "{guest}"
        );
        let own = render(EndorsementBlock::OwnContent);
        assert!(
            own.contains("aria-disabled=\"true\"") && own.contains("Bạn không thể tự Thấm"),
            "{own}"
        );
    }

    #[test]
    fn endorsement_copy_names_its_target_and_keeps_counts_apart() {
        let render = |kind, facts: EndorsementFacts| {
            Owner::new().with(|| {
                view! {
                    <EndorsementAction id="e" kind facts on_set=|_: bool| {} on_recover=|_: RecoveryIntent| {} />
                }
                .to_html()
            })
        };
        let work = render(
            EndorsementKind::Work,
            EndorsementFacts {
                value: ToggleValue::On,
                count: CountFact::Known(12),
                ..Default::default()
            },
        );
        assert!(
            work.contains("aria-label=\"Thấm\"")
                && work.contains("aria-pressed=\"true\"")
                && work.contains(">Thấm<")
                && work.contains("data-icon=\"pen-flight\"")
                && work.contains("data-icon=\"check\""),
            "{work}"
        );
        assert!(
            work.contains("lượt Thấm") && work.contains("data-kind=\"work\""),
            "{work}"
        );
        let comment = render(
            EndorsementKind::Comment,
            EndorsementFacts {
                value: ToggleValue::Off,
                block: Some(EndorsementBlock::OwnContent),
                ..Default::default()
            },
        );
        assert!(
            comment.contains("aria-label=\"Ưng\"")
                && comment.contains(">Ưng<")
                && comment.contains("Bạn không thể tự Ưng nhận xét của mình."),
            "{comment}"
        );
        assert!(
            comment.contains("data-icon=\"heart-outline\"") && !comment.contains("pen-flight"),
            "outline heart while off: {comment}"
        );
        assert!(!comment.contains("e-count"), "hidden count: {comment}");
        let liked = render(
            EndorsementKind::Comment,
            EndorsementFacts {
                value: ToggleValue::On,
                count: CountFact::Known(3),
                ..Default::default()
            },
        );
        assert!(
            liked.contains("aria-label=\"Ưng\"")
                && liked.contains("aria-pressed=\"true\"")
                && liked.contains("lượt Ưng")
                && liked.contains("data-icon=\"heart-outline\""),
            "outlined heart once confirmed: {liked}"
        );
        let pressing = render(
            EndorsementKind::Comment,
            EndorsementFacts {
                value: ToggleValue::Off,
                phase: TogglePhase::Pending { desired: true },
                ..Default::default()
            },
        );
        assert!(
            pressing.contains("data-icon=\"heart-outline\"") && pressing.contains("Đang gửi Ưng…"),
            "no optimistic heart: {pressing}"
        );
        for copy in [
            EndorsementKind::Comment.copy(),
            EndorsementKind::Work.copy(),
        ] {
            let all = format!("{copy:?}").to_lowercase();
            assert!(!all.contains("hữu ích"), "{all}");
        }
        let guest = render(
            EndorsementKind::Work,
            EndorsementFacts {
                block: Some(EndorsementBlock::SignedOut),
                ..Default::default()
            },
        );
        assert!(
            guest.contains("Cần đăng nhập để Thấm.") && !guest.contains("<a "),
            "no fake login: {guest}"
        );
        for kind in [EndorsementKind::Work, EndorsementKind::Comment] {
            let copy = kind.copy();
            let label = copy.label.to_lowercase();
            assert!(
                copy.selected_name.to_lowercase().contains(&label),
                "label in name: {copy:?}"
            );
        }
    }

    #[test]
    fn endorsement_forwards_surface_without_selecting_an_unknown_value() {
        let html = Owner::new().with(|| {
            view! {
                <EndorsementAction id="tonal-endorse" kind=EndorsementKind::Work
                    surface=ActionSurface::Tonal facts=EndorsementFacts::default()
                    on_set=|_: bool| {} on_recover=|_: RecoveryIntent| {} />
            }
            .to_html()
        });
        assert!(
            html.contains("data-surface=\"tonal\"") && html.contains("data-pressed=\"unknown\""),
            "{html}"
        );
        assert!(
            html.contains("aria-label=\"Thấm\"")
                && html.contains("pen-flight")
                && html.contains("Kiểm tra lại"),
            "{html}"
        );
    }
}
