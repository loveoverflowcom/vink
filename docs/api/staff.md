# Staff HTTP

<!-- Sinh bằng cargo xtask api-reference. -->

[Danh mục API](README.md)

## `POST /api/v1/staff/auth/login`

Cửa đăng nhập Staff mở, tài khoản hiện có và mật khẩu.

- `staff.auth.login` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_sign_in_needs_both_factors_and_revokes_what_it_does_not_deliver`
- Điều kiện mount: `staff_origin`
- Fixture: [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [staff.login.second_factor.json](../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json)

## `DELETE /api/v1/staff/auth/session`

Thu hồi phiên Staff được trình.

- `staff.auth.logout` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_logout_ends_only_the_staff_session`
- Điều kiện mount: `staff_origin`
- Fixture: [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `GET /api/v1/staff/auth/session`

Cookie Staff khi có, đọc lại trạng thái hiện hành.

- `staff.auth.session` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_admission_follows_identity_and_app_state_now`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.active.json), [staff.session.anonymous.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.anonymous.json), [staff.session.ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.ineligible.json)

## `POST /api/v1/staff/auth/sign-in/complete`

Cookie challenge Staff và mã email, kiểm ghế Admin.

- `staff.auth.complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_sign_in_needs_both_factors_and_revokes_what_it_does_not_deliver`
- Điều kiện mount: `staff_origin`
- Fixture: [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [staff.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.active.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json)

## `GET /api/v1/staff/admin-seats`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.seats` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.admin_seats.json](../../services/vink-app/contracts/http/v1/fixtures/staff.admin_seats.json)

## `POST /api/v1/staff/admin-seats`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.seat_add` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `DELETE /api/v1/staff/admin-seats/{principal_id}`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút, xác thực hai yếu tố riêng cho đích thu hồi ghế cuối.

- `staff.moderation.seat_remove` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json), [error.last_seat_confirmation_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.last_seat_confirmation_required.json)

## `POST /api/v1/staff/admin-seats/{principal_id}/reauth`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút, xác thực hai yếu tố riêng cho đích thu hồi ghế cuối.

- `staff.moderation.seat_reauth` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.login.second_factor.json](../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json)

## `GET /api/v1/staff/members`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.members` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.members.page.json](../../services/vink-app/contracts/http/v1/fixtures/staff.members.page.json)

## `DELETE /api/v1/staff/members/{principal_id}/moderator`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.revoke_appointment` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `PATCH /api/v1/staff/members/{principal_id}/moderator`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.renew` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderator.appointed.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.appointed.json)

## `POST /api/v1/staff/members/{principal_id}/moderator`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.appoint` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderator.appointed.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.appointed.json)

## `GET /api/v1/staff/moderation/appeals`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.appeals` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `moderation_queue_admin_appeal_paging_recusal_and_seat_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeals.queue.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeals.queue.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `GET /api/v1/staff/moderation/appeals/page`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.appeal_page` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `moderation_queue_admin_appeal_paging_recusal_and_seat_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeals.page.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeals.page.json)

## `GET /api/v1/staff/moderation/appeals/{id}`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.appeal` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `moderation_queue_admin_appeal_paging_recusal_and_seat_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeal.detail.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.detail.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `POST /api/v1/staff/moderation/appeals/{id}/conclude`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.conclude_appeal` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `work_appeal_deduplicates_and_only_admin_concludes_with_history`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeal.conclude.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.conclude.request.json), [moderation.appeal.conclude.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.conclude.response.json), [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `GET /api/v1/staff/moderation/automation`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.automation` · moderation · EXTEND · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.automation.response.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.response.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `POST /api/v1/staff/moderation/automation/mode`

Phiên Staff và ghế Admin hiện hành, xác thực lại khi bật tự động hoặc chọn AI/Hybrid.

- `staff.moderation.automation_mode` · moderation · EXTEND · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.automation.pause.request.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.pause.request.json), [staff.automation.paused.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.paused.json), [staff.automation.policy.request.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.policy.request.json), [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `GET /api/v1/staff/moderation/collection-metadata`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.collection_metadata` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `POST /api/v1/staff/moderation/collection-metadata/decisions`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.collection_decision` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `GET /api/v1/staff/moderation/comments`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.comments` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.queue.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.queue.json), [moderation.queue.empty.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.queue.empty.json)

## `POST /api/v1/staff/moderation/comments/{comment_id}/decisions`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.comment_decision` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.decision.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.request.json), [moderation.decision.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.response.json), [error.moderation_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderation_conflict.json), [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/comments/{comment_id}/hide`

Phiên Staff, Origin Staff và ghế Admin còn hiệu lực. Tự né, yêu cầu lý do và CAS, cùng hạn mức theo người thực hiện.

- `staff.moderation.hide` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.hide.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.request.json), [moderation.hide.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.response.json)

## `GET /api/v1/staff/moderation/comments/{comment_id}/post-review`

Phiên Staff có quyền hậu kiểm, tự né, no-store. Chỉ trả phiên bản để gửi lại khi ghi.

- `staff.moderation.comment_post_review` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.comment.post_review.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.comment.post_review.json)

## `POST /api/v1/staff/moderation/comments/{comment_id}/restore`

Phiên Staff, Origin Staff và ghế Admin còn hiệu lực. Khôi phục đúng bản đã ẩn theo version và lý do, kể cả do người khác ẩn. Tự né khi là tác giả bài hoặc nhận xét.

- `staff.moderation.restore` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.restore.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.request.json), [moderation.restore.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.response.json)

## `GET /api/v1/staff/moderation/grants`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.grants` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `POST /api/v1/staff/moderation/grants`

Staff Admin, xác thực lại trong 5 phút. Yêu cầu cấp Works/Comments riêng trả 422; #796 sở hữu API bổ nhiệm..

- `staff.moderation.create_grant` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `POST /api/v1/staff/moderation/grants/{grant_id}/revoke`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.revoke_grant` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `GET /api/v1/staff/moderation/groups`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.groups` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.groups.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.groups.json)

## `POST /api/v1/staff/moderation/groups`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.create_group` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `GET /api/v1/staff/moderation/groups/{group_id}`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.group` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.group.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.group.json)

## `POST /api/v1/staff/moderation/groups/{group_id}/members`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.add_member` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `DELETE /api/v1/staff/moderation/groups/{group_id}/members/{principal_id}`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.remove_member` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `GET /api/v1/staff/moderation/history/comments/{comment_id}`

Phiên Staff và ghế Admin hiện hành. Lịch sử theo moderation_version. Che lý do tự do khi tác giả gỡ nhận xét hoặc tác phẩm riêng tư, đã xóa..

- `staff.moderation.comment_history` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation_history.rs)
- Bộ lọc test: `post_moderation_history_keeps_the_actor_after_handle_change_and_grant_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.history.comment.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.history.comment.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `GET /api/v1/staff/moderation/history/works/{work_id}`

Phiên Staff và ghế Admin hiện hành. Lịch sử theo revision và phiên bản quyết định. Che lời nhắn và lý do tự do khi tác phẩm riêng tư hoặc đã xóa..

- `staff.moderation.work_history` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation_history.rs)
- Bộ lọc test: `work_moderation_history_and_proactive_correction_preserve_newer_pointer`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.history.work.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.history.work.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)

## `GET /api/v1/staff/moderation/works/cases/{case_id}`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.work_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/claim`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.claim_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/conclude`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.conclude_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/escalate`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.escalate_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/note`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.note_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/release`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.release_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/takeover`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.takeover_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `GET /api/v1/staff/moderation/works/queue`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.work_queue` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `GET /api/v1/staff/moderation/works/queue/page`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.work_page` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.works.page.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.works.page.json), [moderation.works.end.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.works.end.json)

## `GET /api/v1/staff/moderation/works/{work_id}/post-review`

Phiên Staff có quyền hậu kiểm, tự né, no-store. Chỉ trả phiên bản để gửi lại khi ghi.

- `staff.moderation.work_post_review` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.work.post_review.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.work.post_review.json)

## `POST /api/v1/staff/moderation/works/{work_id}/revisions/{revision_id}/cases`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.open_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)

## `POST /api/v1/staff/moderation/works/{work_id}/revisions/{revision_id}/corrections`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút, tự né, lý do bắt buộc và CAS phiên bản quyết định. Hồ sơ phản đối đang mở đi qua luồng kết luận phản đối..

- `staff.moderation.correct_work` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation_history.rs)
- Bộ lọc test: `work_moderation_history_and_proactive_correction_preserve_newer_pointer`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.correction.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.correction.request.json), [moderation.correction.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.correction.response.json), [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)

## `POST /api/v1/staff/moderation/works/{work_id}/unpublish`

Phiên Staff, Origin Staff và ghế Admin còn hiệu lực. Tự né, yêu cầu lý do và CAS, cùng hạn mức theo người thực hiện.

- `staff.moderation.unpublish` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.unpublish.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.request.json), [moderation.unpublish.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.response.json)

## `GET /api/v1/staff/system/audit`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.system_audit` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_system.rs)
- Bộ lọc test: `staff_system_audit_is_authorized_paginated_and_redacted`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.system.audit.json](../../services/vink-app/contracts/http/v1/fixtures/staff.system.audit.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `GET /api/v1/staff/system/status`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.system_status` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_system.rs)
- Bộ lọc test: `staff_system_status_reports_only_safe_operational_facts`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.system.status.json](../../services/vink-app/contracts/http/v1/fixtures/staff.system.status.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)

## `GET /api/v1/staff/feedback`

Staff Admin. Hàng phản hồi tài khoản, quyền riêng tư và kỹ thuật.

- `staff.reports.feedback.queue` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.feedback.page.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.page.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `GET /api/v1/staff/feedback/{report_id}`

Staff Admin. Chi tiết và lịch sử của phản hồi.

- `staff.reports.feedback.detail` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.feedback.detail.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.detail.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)

## `POST /api/v1/staff/feedback/{report_id}/resolve`

Staff Admin và Origin Staff. Kết luận phiên bản hiện hành.

- `staff.reports.feedback.resolve` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.feedback.resolve.request.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.resolve.request.json), [reports.staff.feedback.resolve.response.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.resolve.response.json), [error.report_version_stale.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_version_stale.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)

## `GET /api/v1/staff/moderation/reports`

Staff Admin. Báo cáo nội dung đã được chuyển cấp.

- `staff.reports.queue` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.escalated.page.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.page.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `GET /api/v1/staff/moderation/reports/{report_id}`

Staff Admin. Chi tiết và lịch sử của báo cáo đã chuyển cấp.

- `staff.reports.detail` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.escalated.detail.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.detail.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)

## `POST /api/v1/staff/moderation/reports/{report_id}/resolve`

Staff Admin, Origin Staff và tự né. Kết luận báo cáo đã chuyển cấp.

- `staff.reports.resolve` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_resolution_checks_revocation_expiry_and_exact_moderation_action`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.escalated.resolve.request.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.resolve.request.json), [reports.staff.escalated.resolve.response.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.resolve.response.json), [error.report_version_stale.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_version_stale.json), [error.report_decision_mismatch.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_decision_mismatch.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
