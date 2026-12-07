//! Independent sample facts for the Web and Preview fixture, serialized by the Gateway.
use super::*;
use crate::application::handle::AuthorRef;
use time::macros::datetime;

pub(in crate::http) fn serialized() -> Value {
    let session = PrivateSession {
        actor: PrincipalId::from_uuid(Uuid::from_u128(1)),
        digest: [7; 32],
    };
    let work = WorkId::parse("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa").unwrap();
    let revision = RevisionId::parse("eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee").unwrap();
    let reviewed = WorkId::parse("ffffffff-ffff-4fff-8fff-ffffffffffff").unwrap();
    let reviewed_revision = RevisionId::parse("99999999-9999-4999-8999-999999999999").unwrap();
    let actors: Vec<_> = (1..=3)
        .map(|i| PrincipalId::from_uuid(Uuid::from_u128(i)))
        .collect();
    let identities = HashMap::from([
        (
            actors[0],
            AuthorAttribution::Linked(AuthorRef::new("Lan Phương".into(), "lan-phuong-12".into())),
        ),
        (
            actors[1],
            AuthorAttribution::Linked(AuthorRef::new("Minh Khôi".into(), "minh-khoi-08".into())),
        ),
        (actors[2], AuthorAttribution::Deleted),
    ]);
    let endorsement = Shown {
        target: InboxTarget::Endorsement { work, revision },
        work_title: Some("Chiều qua bến cũ".into()),
        actors_preview: actors,
        actor_count: 4,
        item_count: 0,
        excerpt: None,
        outcome: None,
    };
    let rejected = Shown {
        target: InboxTarget::WorkDecision {
            work: reviewed,
            revision: reviewed_revision,
            decision_version: 3,
        },
        work_title: Some("Mùa gió chướng".into()),
        actors_preview: vec![],
        actor_count: 0,
        item_count: 1,
        excerpt: None,
        outcome: Some("rejected"),
    };
    let group = WireGroup {
        group_id: Uuid::parse_str("019a9b20-1111-7000-8000-000000000001").unwrap(),
        event_type: GroupKind::Tham.code().into(),
        target: endorsement.target.json(),
        group_version: 5,
        signal_version: 45,
        unread: true,
        unseen: true,
        item_count: 0,
        actor_count: 4,
        actors_preview: vec![],
        contributions: None,
        action_required: false,
        publication_epoch: Some(1),
        created_at: datetime!(2026-11-18 10:00 UTC),
        last_signal_at: datetime!(2026-11-20 02:15 UTC),
        expires_at: datetime!(2027-05-17 10:00 UTC),
    };
    let first = item_view(&group, GroupKind::Tham, &endorsement, &identities);
    let group = WireGroup {
        group_id: Uuid::parse_str("019a9b20-1111-7000-8000-000000000002").unwrap(),
        event_type: GroupKind::WorkDecision.code().into(),
        target: rejected.target.json(),
        group_version: 1,
        signal_version: 40,
        unseen: false,
        item_count: 1,
        actor_count: 0,
        action_required: true,
        created_at: datetime!(2026-11-20 02:05 UTC),
        last_signal_at: datetime!(2026-11-20 02:05 UTC),
        expires_at: datetime!(2027-05-19 02:05 UTC),
        ..group
    };
    let second = item_view(&group, GroupKind::WorkDecision, &rejected, &identities);
    let work_detail = |version, outcome, action_required, code: &str, message: &str, decided_at| {
        work_decision_json(
            reviewed,
            reviewed_revision,
            version,
            &WorkDecisionDetail {
                title: "Mùa gió chướng".into(),
                outcome,
                action_required,
                reason_code: Some(code.into()),
                reason_message: Some(message.into()),
                can_appeal: action_required,
                appeal: None,
                is_current: true,
                decided_at,
            },
        )
    };
    let comment_detail = comment_decision_json(
        CommentId::parse("77777777-7777-4777-8777-777777777777").unwrap(),
        4,
        &CommentDecisionDetail {
            work,
            work_title: None,
            outcome: "removed",
            reason_message: Some(
                "Bình luận chứa lời lẽ công kích cá nhân không phù hợp tiêu chuẩn cộng đồng."
                    .into(),
            ),
            comment_body: None,
            body_format: None,
            is_current: true,
            decided_at: datetime!(2026-11-20 02:12 UTC),
        },
    );
    let snapshot = snapshot_token(&session, 42);
    let known = Known {
        count: 3,
        lower_bound: false,
        snapshot: 42,
        at: Instant::now(),
    };
    json!({
        "counts": [fresh_count(3, false, snapshot.clone()), stale_count(known, snapshot, Duration::from_secs(35)), ApiError::DependencyUnavailable.envelope()],
        "inbox": inbox_page(&session, 45, vec![first, second], Some((40,group.group_id)), Some("more_items")).json(),
        "decisions": [
            work_detail(3, "rejected", true, "safety_policy", "Nội dung vi phạm chính sách an toàn cộng đồng ở khổ thứ ba.", datetime!(2026-11-20 02:05 UTC)),
            work_detail(4, "approved", false, "appeal_reversed", "Phản đối được chấp nhận; phiên bản đã được duyệt lại.", datetime!(2026-11-20 02:20 UTC)),
            comment_detail,
        ],
    })
}
