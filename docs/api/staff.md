# Staff HTTP

<!-- Sinh bằng cargo xtask api-reference. -->

[Danh mục API](README.md)

## `GET /api/v1/staff/analytics/overview`

Phiên Staff và ghế Admin hiện hành.

- `staff.analytics.overview` · analytics · NEW · [mã nguồn](../../services/vink-app/src/http/staff_analytics/mod.rs)
- Bộ lọc test: `staff_analytics_overview`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.analytics.overview.json](../../services/vink-app/contracts/http/v1/fixtures/staff.analytics.overview.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/analytics/v1/analytics.proto) · Request `không có body` · Success `vink.staff.analytics.v1.Overview` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.analytics.overview.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.analytics.overview.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/auth/login`

Email hoặc tên cũ và mật khẩu, chưa cấp phiên · 202 vink.staff.factor.v1.ChallengeSent có methods khi đã bật.

- `staff.auth.login` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_sign_in_needs_both_factors_and_revokes_what_it_does_not_deliver`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.factor.challenge.json](../../services/vink-app/contracts/http/v1/fixtures/staff.factor.challenge.json), [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [auth.login.request.email.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.email.json), [staff.login.second_factor.json](../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/auth/v1/auth.proto) · Request `vink.staff.auth.v1.LoginRequest` · Success `vink.staff.auth.v1.ChallengeSent` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.factor.challenge.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.factor.challenge.pb), [staff.auth.login.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.login.request.pb), [auth.login.request.email.pb](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.email.pb), [staff.auth.challenge.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.challenge.pb), [staff.error.invalid_credentials.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.invalid_credentials.pb)

## `POST /api/v1/staff/auth/reauthentication`

Phiên Staff đang có ghế Admin và mật khẩu của chính phiên đó · 202 vink.staff.factor.v1.ChallengeSent có methods khi đã bật.

- `staff.auth.reauthentication` · auth · NEW · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_auth_protobuf_matches_the_provider_contract`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.factor.challenge.json](../../services/vink-app/contracts/http/v1/fixtures/staff.factor.challenge.json), [staff.auth.reauthentication.json](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.reauthentication.json), [staff.login.second_factor.json](../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/auth/v1/auth.proto) · Request `vink.staff.auth.v1.ReauthenticationRequest` · Success `vink.staff.auth.v1.ChallengeSent` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.factor.challenge.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.factor.challenge.pb), [staff.auth.reauthentication.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.reauthentication.pb), [staff.auth.challenge.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.challenge.pb), [staff.error.invalid_credentials.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.invalid_credentials.pb), [staff.error.unauthenticated.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.unauthenticated.pb)

## `DELETE /api/v1/staff/auth/session`

Thu hồi phiên Staff được trình.

- `staff.auth.logout` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_logout_ends_only_the_staff_session`
- Điều kiện mount: `staff_origin`
- Fixture: [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/common/v1/common.proto) · Request `không có body` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.error.dependency_unavailable.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.dependency_unavailable.pb)

## `GET /api/v1/staff/auth/session`

Cookie Staff khi có, đọc lại trạng thái hiện hành.

- `staff.auth.session` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_admission_follows_identity_and_app_state_now`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.active.json), [staff.session.anonymous.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.anonymous.json), [staff.session.ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/auth/v1/auth.proto) · Request `không có body` · Success `vink.staff.auth.v1.SessionResponse` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.auth.session.active.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.session.active.pb), [staff.auth.session.anonymous.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.session.anonymous.pb), [staff.auth.session.ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.session.ineligible.pb), [staff.error.dependency_unavailable.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.dependency_unavailable.pb)

## `POST /api/v1/staff/auth/sign-in/complete`

Cookie challenge Staff và mã ứng dụng hoặc dự phòng khi đã bật, mã email khi chưa bật, kiểm ghế Admin.

- `staff.auth.complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_sign_in_needs_both_factors_and_revokes_what_it_does_not_deliver`
- Điều kiện mount: `staff_origin`
- Fixture: [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [staff.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/staff.session.active.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/auth/v1/auth.proto) · Request `vink.staff.auth.v1.CompleteSignInRequest` · Success `vink.staff.auth.v1.SessionResponse` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.auth.complete.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.complete.request.pb), [staff.auth.session.active.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.session.active.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.code_rejected.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.code_rejected.pb)

## `GET /api/v1/staff/admin-seats`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.seats` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.admin_seats.json](../../services/vink-app/contracts/http/v1/fixtures/staff.admin_seats.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.Seats` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.admin_seats.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.admin_seats.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/admin-seats`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.seat_add` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.SeatAdd` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.seat.add.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.seat.add.request.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `DELETE /api/v1/staff/admin-seats/{principal_id}`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút, xác thực hai yếu tố riêng cho đích thu hồi ghế cuối · nhận mã ứng dụng hoặc dự phòng khi đã bật, mã email khi chưa bật.

- `staff.moderation.seat_remove` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json), [error.last_seat_confirmation_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.last_seat_confirmation_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.SeatRemove` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.seat.remove.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.seat.remove.request.pb), [staff.error.last_seat_confirmation_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.last_seat_confirmation_required.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `POST /api/v1/staff/admin-seats/{principal_id}/reauth`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút, xác thực hai yếu tố riêng cho đích thu hồi ghế cuối · 202 vink.staff.factor.v1.ChallengeSent có methods khi đã bật.

- `staff.moderation.seat_reauth` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/auth/staff.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.factor.challenge.json](../../services/vink-app/contracts/http/v1/fixtures/staff.factor.challenge.json), [staff.auth.last_seat.json](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.last_seat.json), [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [auth.login.request.email.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.email.json), [staff.login.second_factor.json](../../services/vink-app/contracts/http/v1/fixtures/staff.login.second_factor.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/auth/v1/auth.proto) · Request `vink.staff.auth.v1.LoginRequest` · Success `vink.staff.auth.v1.ChallengeSent` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.factor.challenge.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.factor.challenge.pb), [staff.auth.last_seat.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.last_seat.pb), [staff.auth.login.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.login.request.pb), [auth.login.request.email.pb](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.email.pb), [staff.auth.challenge.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.auth.challenge.pb), [staff.error.invalid_credentials.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.invalid_credentials.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `GET /api/v1/staff/members`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.members` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.members.page.json](../../services/vink-app/contracts/http/v1/fixtures/staff.members.page.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.MemberPage` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.members.page.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.members.page.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/members/{principal_id}`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.member` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.member.json](../../services/vink-app/contracts/http/v1/fixtures/staff.member.json), [staff.member.deleted.json](../../services/vink-app/contracts/http/v1/fixtures/staff.member.deleted.json), [staff.member.bot.json](../../services/vink-app/contracts/http/v1/fixtures/staff.member.bot.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.Member` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.member.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.member.pb), [staff.member.deleted.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.member.deleted.pb), [staff.member.bot.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.member.bot.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `DELETE /api/v1/staff/members/{principal_id}/moderator`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.revoke_appointment` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.Reason` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderator.revoke.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.revoke.request.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `PATCH /api/v1/staff/members/{principal_id}/moderator`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.renew` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderator.appointed.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.appointed.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.AppointmentTerm` · Success `vink.staff.moderation.v1.AppointmentId` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderator.term.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.term.request.pb), [staff.moderator.appointed.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.appointed.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `POST /api/v1/staff/members/{principal_id}/moderator`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.appoint` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderator.appointed.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.appointed.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.AppointmentTerm` · Success `vink.staff.moderation.v1.AppointmentId` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderator.term.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.term.request.pb), [staff.moderator.appointed.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderator.appointed.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `GET /api/v1/staff/moderation/appeals`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.appeals` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `moderation_queue_admin_appeal_paging_recusal_and_seat_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeals.queue.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeals.queue.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.Appeals` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.appeals.queue.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeals.queue.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/moderation/appeals/page`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.appeal_page` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `moderation_queue_admin_appeal_paging_recusal_and_seat_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeals.page.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeals.page.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.AppealPage` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.appeals.page.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeals.page.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/moderation/appeals/{id}`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.appeal` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `moderation_queue_admin_appeal_paging_recusal_and_seat_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeal.detail.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.detail.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.AppealDetail` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.appeal.detail.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.detail.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `POST /api/v1/staff/moderation/appeals/{id}/conclude`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút. Bot bị đình chỉ thì mọi lần duyệt nhận 409 author_suspended, từ chối vẫn được.

- `staff.moderation.conclude_appeal` · moderation · REPAIR · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `work_appeal_deduplicates_and_only_admin_concludes_with_history`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.appeal.conclude.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.conclude.request.json), [moderation.appeal.conclude.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.conclude.response.json), [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json), [error.author_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.author_suspended.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.ConcludeAppeal` · Success `vink.staff.moderation.v1.Appeal` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.appeal.conclude.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.conclude.request.pb), [moderation.appeal.conclude.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.appeal.conclude.response.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb), [staff.error.author_suspended.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.author_suspended.pb)

## `GET /api/v1/staff/moderation/appeals/{id}/images/{asset_id}/content`

Phiên Staff và ghế Admin hiện hành. Chỉ ảnh gắn đúng bản gửi còn quyền đọc. Kiểm lại sau khi đọc tệp, no-store.

- `staff.moderation.appeal_image` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- Kết quả là byte thô `image/webp`. `Accept` chỉ chọn cách ghi lỗi.

## `GET /api/v1/staff/moderation/automation`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.automation` · moderation · EXTEND · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.automation.response.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.response.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.AutomationState` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.automation.response.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.response.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/moderation/automation/mode`

Phiên Staff và ghế Admin hiện hành, xác thực lại khi bật tự động hoặc chọn AI/Hybrid.

- `staff.moderation.automation_mode` · moderation · EXTEND · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.automation.pause.request.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.pause.request.json), [staff.automation.paused.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.paused.json), [staff.automation.policy.request.json](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.policy.request.json), [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.AutomationChange` · Success `vink.staff.moderation.v1.AutomationState` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.automation.pause.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.pause.request.pb), [staff.automation.paused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.paused.pb), [staff.automation.policy.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.automation.policy.request.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `GET /api/v1/staff/moderation/comments`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.comments` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.queue.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.queue.json), [moderation.queue.empty.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.queue.empty.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.product.moderation.v1.CommentModerationQueue` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.queue.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.queue.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/moderation/comments/{comment_id}`

Phiên Staff và ghế Admin hiện hành, tự né, no-store. Trả nguyên văn một nhận xét đang hiển thị hoặc đang ẩn do hậu kiểm dưới tác phẩm còn đọc được. Mọi trường hợp khác là cùng một `404`.

- `staff.moderation.comment` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_comment.rs)
- Bộ lọc test: `staff_comment_read::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.comment.hidden.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.comment.hidden.json), [staff.moderation.comment.visible.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.comment.visible.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.StaffComment` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.comment.hidden.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.comment.hidden.pb), [staff.moderation.comment.visible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.comment.visible.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/moderation/comments/{comment_id}/decisions`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.comment_decision` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.decision.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.request.json), [moderation.decision.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.response.json), [error.moderation_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderation_conflict.json), [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.ModerationDecisionRequest` · Success `vink.product.moderation.v1.ModerationDecision` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.decision.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.request.pb), [moderation.decision.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.response.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb), [staff.error.comment_removed.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.comment_removed.pb)

## `POST /api/v1/staff/moderation/comments/{comment_id}/hide`

Phiên Staff, Origin Staff và ghế Admin còn hiệu lực. Tự né, yêu cầu lý do và CAS, cùng hạn mức theo người thực hiện.

- `staff.moderation.hide` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.hide.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.request.json), [moderation.hide.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.response.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.PostCommentReviewRequest` · Success `vink.product.moderation.v1.ModerationDecision` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.hide.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.request.pb), [moderation.hide.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.response.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb), [staff.error.comment_removed.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.comment_removed.pb)

## `GET /api/v1/staff/moderation/comments/{comment_id}/post-review`

Phiên Staff có quyền hậu kiểm, tự né, no-store. Chỉ trả phiên bản để gửi lại khi ghi.

- `staff.moderation.comment_post_review` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.comment.post_review.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.comment.post_review.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.product.moderation.v1.CommentPostReview` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.comment.post_review.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.comment.post_review.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/moderation/comments/{comment_id}/restore`

Phiên Staff, Origin Staff và ghế Admin còn hiệu lực. Khôi phục đúng bản đã ẩn theo version và lý do, kể cả do người khác ẩn. Tự né khi là tác giả bài hoặc nhận xét.

- `staff.moderation.restore` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.restore.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.request.json), [moderation.restore.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.response.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.PostCommentReviewRequest` · Success `vink.product.moderation.v1.ModerationDecision` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.restore.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.request.pb), [moderation.restore.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.response.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb)

## `GET /api/v1/staff/moderation/grants`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.grants` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.Grants` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.grants.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.grants.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/moderation/grants`

Staff Admin, xác thực lại trong 5 phút. Yêu cầu cấp Works/Comments riêng trả 422; #796 sở hữu API bổ nhiệm.

- `staff.moderation.create_grant` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.CreateGrantRequest` · Success `vink.staff.moderation.v1.AppointmentId` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.grants.create.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.grants.create.request.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb), [staff.error.moderator_appointment_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_appointment_required.pb)

## `POST /api/v1/staff/moderation/grants/{grant_id}/revoke`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.revoke_grant` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/common/v1/common.proto) · Request `vink.staff.common.v1.Empty` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `GET /api/v1/staff/moderation/groups`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.groups` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.groups.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.groups.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.Groups` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.groups.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.groups.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `POST /api/v1/staff/moderation/groups`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.create_group` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.GroupName` · Success `vink.staff.moderation.v1.GroupId` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.group.create.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.group.create.request.pb), [staff.moderation.group.created.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.group.created.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `GET /api/v1/staff/moderation/groups/{group_id}`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.group` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_members.rs)
- Bộ lọc test: `staff_session::`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.group.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.group.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.Group` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.group.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.group.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `POST /api/v1/staff/moderation/groups/{group_id}/members`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.add_member` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.GroupMember` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.group.member.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.group.member.request.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb)

## `DELETE /api/v1/staff/moderation/groups/{group_id}/members/{principal_id}`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút.

- `staff.moderation.remove_member` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `sensitive_staff_operations_need_a_recent_sign_in`
- Điều kiện mount: `staff_origin`
- Fixture: [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.common.v1.Empty` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `GET /api/v1/staff/moderation/history/comments/{comment_id}`

Phiên Staff và ghế Admin hiện hành. Lịch sử theo moderation_version. Che lý do tự do khi tác giả gỡ nhận xét hoặc tác phẩm riêng tư, đã xóa.

- `staff.moderation.comment_history` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation_history.rs)
- Bộ lọc test: `post_moderation_history_keeps_the_actor_after_handle_change_and_grant_revocation`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.history.comment.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.history.comment.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.History` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.history.comment.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.history.comment.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `GET /api/v1/staff/moderation/history/works/{work_id}`

Phiên Staff và ghế Admin hiện hành. Lịch sử theo revision và phiên bản quyết định. Che lời nhắn và lý do tự do khi tác phẩm riêng tư hoặc đã xóa. reason_kind ghi đúng loại khi từ chối, không suy từ lời nhắn cũ.

- `staff.moderation.work_history` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation_history.rs)
- Bộ lọc test: `work_moderation_history_and_proactive_correction_preserve_newer_pointer`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.history.work.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.history.work.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.History` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.history.work.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.history.work.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `GET /api/v1/staff/moderation/works/cases/{case_id}`

Phiên Staff và ghế Admin hiện hành. Xử lý cả hai mức, trả review_level, author_kind và author_standing, không trả lý do đình chỉ.

- `staff.moderation.work_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.work_case.detail.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.work_case.detail.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.product.moderation.v1.CaseDetail` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.work_case.detail.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.work_case.detail.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/claim`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.claim_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.CaseExpectedVersionRequest` · Success `vink.product.moderation.v1.CaseStatus` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work_case.expected_version.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.expected_version.request.pb), [moderation.work_case.status.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.status.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/conclude`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né. Bot bị đình chỉ thì mọi lần duyệt nhận 409 author_suspended, từ chối vẫn được. reason_kind tùy chọn khi từ chối, policy hoặc editorial. Chỉ bản bot đang chờ được dùng editorial, sai trả 422.

- `staff.moderation.conclude_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json), [error.author_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.author_suspended.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.ConcludeCaseRequest` · Success `vink.product.moderation.v1.ConcludeCaseOutcome` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work_case.conclude.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.conclude.request.pb), [moderation.work_case.conclude.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.conclude.response.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb), [staff.error.author_suspended.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.author_suspended.pb)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/escalate`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.escalate_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.CaseExpectedVersionRequest` · Success `vink.product.moderation.v1.CaseStatus` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work_case.expected_version.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.expected_version.request.pb), [moderation.work_case.status.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.status.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb)

## `GET /api/v1/staff/moderation/works/cases/{case_id}/images/{asset_id}/content`

Phiên Staff và ghế Admin hiện hành. Chỉ ảnh gắn đúng bản gửi còn quyền đọc. Kiểm lại sau khi đọc tệp, no-store.

- `staff.moderation.case_image` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- Kết quả là byte thô `image/webp`. `Accept` chỉ chọn cách ghi lỗi.

## `POST /api/v1/staff/moderation/works/cases/{case_id}/note`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.note_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.AddCaseNoteRequest` · Success `vink.product.moderation.v1.CaseStatus` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work_case.note.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.note.request.pb), [moderation.work_case.status.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.status.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/release`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.release_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.CaseExpectedVersionRequest` · Success `vink.product.moderation.v1.CaseStatus` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work_case.expected_version.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.expected_version.request.pb), [moderation.work_case.status.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.status.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb)

## `POST /api/v1/staff/moderation/works/cases/{case_id}/takeover`

Phiên Staff và ghế Admin hiện hành, kiểm ca, phiên bản và tự né.

- `staff.moderation.takeover_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.TakeoverRequest` · Success `vink.product.moderation.v1.CaseStatus` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.takeover.request.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.takeover.request.pb), [moderation.work_case.status.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.status.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb)

## `GET /api/v1/staff/moderation/works/queue`

Phiên Staff và ghế Admin hiện hành. Xử lý cả hai mức, trả review_level, author_kind và author_standing, không trả lý do đình chỉ. Nhận tham số lọc tuỳ chọn review_level (admin | moderator; admin gồm cả ca escalated) và author_kind (bot | member), gắn vào cursor.

- `staff.moderation.work_queue` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.product.moderation.v1.WorkModerationQueue` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.works.queue.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.works.queue.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/moderation/works/queue/page`

Phiên Staff và ghế Admin hiện hành. Xử lý cả hai mức, trả review_level, author_kind và author_standing, không trả lý do đình chỉ. Nhận tham số lọc tuỳ chọn review_level (admin | moderator; admin gồm cả ca escalated) và author_kind (bot | member), gắn vào cursor.

- `staff.moderation.work_page` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.moderation.works.page.json](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.works.page.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.product.moderation.v1.WorkModerationPage` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.moderation.works.page.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.moderation.works.page.pb), [moderation.queue.empty.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.queue.empty.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/moderation/works/{work_id}/post-review`

Phiên Staff có quyền hậu kiểm, tự né, no-store. Chỉ trả phiên bản để gửi lại khi ghi.

- `staff.moderation.work_post_review` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.work.post_review.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.work.post_review.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.product.moderation.v1.WorkPostReview` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work.post_review.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work.post_review.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb)

## `POST /api/v1/staff/moderation/works/{work_id}/revisions/{revision_id}/cases`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.open_case` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [error.moderator_recused.json](../../services/vink-app/contracts/http/v1/fixtures/error.moderator_recused.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.staff.common.v1.Empty` · Success `vink.product.moderation.v1.CaseOpened` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.work_case.opened.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.opened.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb)

## `POST /api/v1/staff/moderation/works/{work_id}/revisions/{revision_id}/corrections`

Phiên Staff và ghế Admin hiện hành, xác thực lại trong 5 phút, tự né, lý do bắt buộc và CAS phiên bản quyết định. Hồ sơ phản đối đang mở đi qua luồng kết luận phản đối. Bot bị đình chỉ thì mọi lần duyệt nhận 409 author_suspended, từ chối vẫn được.

- `staff.moderation.correct_work` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation_history.rs)
- Bộ lọc test: `work_moderation_history_and_proactive_correction_preserve_newer_pointer`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.correction.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.correction.request.json), [moderation.correction.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.correction.response.json), [error.reauthentication_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.reauthentication_required.json), [error.author_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.author_suspended.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `vink.staff.moderation.v1.CorrectWork` · Success `vink.staff.moderation.v1.WorkCorrection` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.correction.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.correction.request.pb), [moderation.correction.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.correction.response.pb), [staff.error.reauthentication_required.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.reauthentication_required.pb), [staff.error.author_suspended.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.author_suspended.pb)

## `POST /api/v1/staff/moderation/works/{work_id}/unpublish`

Phiên Staff, Origin Staff và ghế Admin còn hiệu lực. Tự né, yêu cầu lý do và CAS, cùng hạn mức theo người thực hiện. Chỉ chấp nhận policy nếu gửi reason_kind, editorial trả 422.

- `staff.moderation.unpublish` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Điều kiện mount: `staff_origin`
- Fixture: [moderation.unpublish.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.request.json), [moderation.unpublish.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.response.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/product/moderation/v1/moderation.proto) · Request `vink.product.moderation.v1.UnpublishWorkRequest` · Success `vink.product.moderation.v1.UnpublishedWork` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [moderation.unpublish.request.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.request.pb), [moderation.unpublish.response.pb](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.response.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb), [staff.error.moderation_conflict.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderation_conflict.pb), [staff.error.moderator_recused.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.moderator_recused.pb)

## `GET /api/v1/staff/system/audit`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.system_audit` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_system.rs)
- Bộ lọc test: `staff_system_audit_is_authorized_paginated_and_redacted`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.system.audit.json](../../services/vink-app/contracts/http/v1/fixtures/staff.system.audit.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.AuditPage` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.system.audit.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.system.audit.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/system/status`

Phiên Staff và ghế Admin hiện hành.

- `staff.moderation.system_status` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/staff_system.rs)
- Bộ lọc test: `staff_system_status_reports_only_safe_operational_facts`
- Điều kiện mount: `staff_origin`
- Fixture: [staff.system.status.json](../../services/vink-app/contracts/http/v1/fixtures/staff.system.status.json), [error.staff_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.staff_ineligible.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/moderation/v1/moderation.proto) · Request `không có body` · Success `vink.staff.moderation.v1.SystemStatus` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [staff.system.status.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.system.status.pb), [staff.error.staff_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.staff_ineligible.pb)

## `GET /api/v1/staff/feedback`

Staff Admin. Hàng phản hồi tài khoản, quyền riêng tư và kỹ thuật.

- `staff.reports.feedback.queue` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.feedback.page.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.page.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/reports/v1/reports.proto) · Request `không có body` · Success `vink.staff.reports.v1.ReportQueue` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [reports.staff.feedback.page.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.page.pb), [staff.error.unauthenticated.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.unauthenticated.pb)

## `GET /api/v1/staff/feedback/{report_id}`

Staff Admin. Chi tiết và lịch sử của phản hồi.

- `staff.reports.feedback.detail` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.feedback.detail.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.detail.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/reports/v1/reports.proto) · Request `không có body` · Success `vink.staff.reports.v1.ReportDetail` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [reports.staff.feedback.detail.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.detail.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `POST /api/v1/staff/feedback/{report_id}/resolve`

Staff Admin và Origin Staff. Kết luận phiên bản hiện hành.

- `staff.reports.feedback.resolve` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.feedback.resolve.request.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.resolve.request.json), [reports.staff.feedback.resolve.response.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.resolve.response.json), [error.report_version_stale.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_version_stale.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/reports/v1/reports.proto) · Request `vink.staff.reports.v1.ResolveReportRequest` · Success `vink.staff.reports.v1.ReportResolution` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [reports.staff.feedback.resolve.request.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.resolve.request.pb), [reports.staff.feedback.resolve.response.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.feedback.resolve.response.pb), [staff.error.report_version_stale.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.report_version_stale.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `GET /api/v1/staff/moderation/reports`

Staff Admin. Báo cáo nội dung đã được chuyển cấp. Lọc trước phân trang với status tùy chọn (all, open, actioned, content_changed, dismissed).

- `staff.reports.queue` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.escalated.page.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.page.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/reports/v1/reports.proto) · Request `không có body` · Success `vink.staff.reports.v1.ReportQueue` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [reports.staff.escalated.page.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.page.pb), [staff.error.unauthenticated.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.unauthenticated.pb)

## `GET /api/v1/staff/moderation/reports/{report_id}`

Staff Admin. Chi tiết và lịch sử của báo cáo đã chuyển cấp.

- `staff.reports.detail` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.escalated.detail.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.detail.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/reports/v1/reports.proto) · Request `không có body` · Success `vink.staff.reports.v1.ReportDetail` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [reports.staff.escalated.detail.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.detail.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb)

## `POST /api/v1/staff/moderation/reports/{report_id}/resolve`

Staff Admin, Origin Staff và tự né. Kết luận báo cáo đã chuyển cấp.

- `staff.reports.resolve` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_resolution_checks_revocation_expiry_and_exact_moderation_action`
- Điều kiện mount: `staff_origin`
- Fixture: [reports.staff.escalated.resolve.request.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.resolve.request.json), [reports.staff.escalated.resolve.response.json](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.resolve.response.json), [error.report_version_stale.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_version_stale.json), [error.report_decision_mismatch.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_decision_mismatch.json), [error.report_content_changed_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_content_changed_ineligible.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
- [Schema](../../services/vink-app/contracts/http/v1/proto/vink/staff/reports/v1/reports.proto) · Request `vink.staff.reports.v1.ResolveReportRequest` · Success `vink.staff.reports.v1.ReportResolution` · Refusal `vink.staff.common.v1.ErrorEnvelope`
- Fixture Protobuf · [reports.staff.escalated.resolve.request.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.resolve.request.pb), [reports.staff.escalated.resolve.response.pb](../../services/vink-app/contracts/http/v1/fixtures/reports.staff.escalated.resolve.response.pb), [staff.error.report_version_stale.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.report_version_stale.pb), [staff.error.not_found.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.not_found.pb), [staff.error.report_decision_mismatch.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.report_decision_mismatch.pb), [staff.error.report_content_changed_ineligible.pb](../../services/vink-app/contracts/http/v1/fixtures/staff.error.report_content_changed_ineligible.pb)
