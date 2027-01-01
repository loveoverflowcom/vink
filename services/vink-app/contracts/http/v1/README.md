# Vink HTTP API v1 (bootstrap)

App sở hữu wire types và [fixture HTTP](fixtures/). Web và Vink Admin giữ decoder riêng. Khi thay đổi hợp đồng, đối chiếu dữ liệu provider tuần tự hóa với fixture và chạy các test consumer liên quan.

[Danh mục API](../../../../../docs/api/README.md) tra theo method, đường dẫn, owner và fixture. [Social Graph](social-graph.md) sở hữu chi tiết về địa chỉ tác giả, theo dõi và quyền hiển thị.

Web Reader dùng các route [thảo luận](#discussion-d2t-02b) và [biểu cảm văn học](#literary-endorsement-lve-73). [Các route kiểm duyệt bình luận](#comment-moderation-d2t-02c) kiểm quyền theo bề mặt. Bàn viết dùng danh mục và gợi ý nhãn. Khám phá đọc `GET /api/v1/tags/slugs/{slug}` để phân giải liên kết theo nhãn. [Hợp đồng nhãn](#work-tags-tag-pr-03)

[Notifications v1](notifications.md) mô tả envelope liên dịch vụ và các route Gateway đã triển khai cho badge, hộp thư, Seen/Read, chi tiết quyết định riêng và danh sách Thấm có phân trang.

## Hồ sơ, ảnh đại diện và tìm tác giả

Các route của chủ tài khoản nhận credential Product (cookie phiên hoặc Bearer) và trả `no-store`. Lệnh ghi yêu cầu Origin Product và `principal_id` khớp với phiên hiện hành; `expected_version` bảo vệ hồ sơ khi có thay đổi đồng thời.

| Thao tác | Hợp đồng |
| --- | --- |
| `GET /api/v1/me/profile` | Hồ sơ riêng gồm bút danh, bio, handle, version, chính sách hiển thị và trạng thái chọn avatar. [Hồ sơ](fixtures/author.profile.own.json) |
| `PUT /api/v1/me/profile` | Trả hồ sơ sau khi lưu. `bio: null` xóa bio, thiếu trường bio bị từ chối. Chỉ gửi `following_visibility` để xác nhận thay đổi mức hiển thị của cặp danh sách và số người đang theo dõi. Version cũ trả `409 version_conflict`. [Lệnh lưu](fixtures/profile.save.request.json) |
| `GET /api/v1/me/profile/avatar/catalogue` | Danh sách preset có thể chọn, gồm nhãn và URL bất biến theo hash. [Danh sách](fixtures/profile.avatar.catalogue.json) |
| `PUT /api/v1/me/profile/avatar` | `avatar_id: null` gỡ ảnh. Gửi cùng `command_id` và payload để lấy lại biên nhận. Dùng lại ID với payload khác trả `422 idempotency_key_reused`. [Lệnh](fixtures/profile.avatar.request.json), [biên nhận](fixtures/profile.avatar.receipt.json) |
| `GET /api/v1/me/profile/avatar/receipts/{command_id}` | Tra biên nhận theo chủ phiên; `accepted_version` thuộc lệnh, `profile` là hồ sơ hiện hành. [Biên nhận](fixtures/profile.avatar.receipt.json) |
| `GET /api/v1/authors/{name}` | Giải địa chỉ hiện hành hoặc alias, phân trang bài đang công khai bằng cursor. Chỉ xét validator sau khi kiểm khả năng đọc hiện hành. [Hồ sơ](fixtures/author.profile.current.json), [trang bài](fixtures/author.profile.works.json) |
| `GET /api/v1/authors` | Đọc công khai, `no-store`. Nhận `q`, `limit` và cursor cùng bộ lọc; `@handle` tra địa chỉ đầy đủ, tên/bí danh tìm theo bút danh hoặc tiền tố handle hợp lệ. Trả `authors`, có `next_cursor` khi còn trang. [Trang tác giả](fixtures/authors.search.json) |

## Following Feed

`GET /api/v1/me/following-feed` luôn mount. Khi `VINK_FOLLOWING_FEED=disabled` route trả `404 not_found`. Khi bật, route yêu cầu phiên Product và trả `private, no-store`. Thứ tự cố định, có thể gửi `around` cho trang đầu (hoặc để trống), `cursor` cho trang tiếp theo, hoặc `seen` để đối chiếu các mã tác phẩm đã thấy. Tham số lạ, trùng hay kết hợp sai trả `422 validation_failed`. Cursor gắn với phiên và trạng thái theo dõi, trả `restart` nếu cần đọc lại từ đầu. Header `X-Vink-Feed-Return-Scope` gắn gợi ý quay lại Reader với phiên đang dùng. [Trang](fixtures/following-feed.page.json), [đối chiếu](fixtures/following-feed.checked.json), [đọc lại](fixtures/following-feed.restart.json)

## Xóa tác phẩm

`POST /api/v1/works/{work_id}/delete` yêu cầu chủ tác phẩm, Origin Product, `command_key` và `expected_generation`. Thành công chuyển tác phẩm sang trạng thái đã gỡ, dừng quyền đọc công khai và trả biên nhận `deleted` với generation mới, `no-store`. Replay cùng lệnh trả biên nhận với `replayed: true`; dùng lại key với lệnh khác trả `422`; generation cũ trả `409`. [Lệnh](fixtures/publication.delete.request.json), [biên nhận](fixtures/publication.delete.response.json), [replay](fixtures/publication.delete.response.replayed.json)

## Ấn · API đọc

Điểm hiện hành theo handle và các bảng Rating/Growth theo kỳ dùng hợp đồng riêng. [Ấn v1](reputation.md)

## Lưu bài · API riêng

`GET /api/v1/me/saved-works` đọc danh sách; `GET/PUT/DELETE /api/v1/me/saved-works/{work_id}` đọc hoặc đặt trạng thái của chính mình. [Hợp đồng Lưu bài](saved-works.md) quy định tham số, ACK, cursor, fence, quyền, lỗi và cache riêng của các route. Mức triển khai là `persistence-api` (#387).

## Tuyển tập cá nhân

[Hợp đồng Tuyển tập](collections.md) mô tả lệnh owner, trang công khai, ngữ cảnh Reader
và hàng chờ metadata Moderation của App.

## User Report V1 (#800)

Theo [OP-05 A](../../../../../docs/domains/moderation/README.md#mod-16), chỉ thành viên có phiên Product và standing Active được gửi báo cáo V1. Các phản hồi đều dùng `no-store`. Lệnh ghi yêu cầu đúng Origin trên từng bề mặt. Phân loại nội dung dùng `content_work` hoặc `content_comment` và một UUID đích. Mã lý do gồm `spam`, `harassment`, `policy_violation`, `other`. Phản hồi `account_privacy_tech` dùng lý do `account`, `privacy` hoặc `technical`, kèm chi tiết và không có UUID đích.

`command_key` có 8–128 ký tự ASCII chữ, số, `-` hoặc `_`. Gửi lại cùng payload sau chuẩn hóa trả cùng `report_id`. Dùng lại key với payload khác trả `409 idempotency_key_reused`. Key mới cùng người gửi và cùng phiên bản nội dung đang mở/chuyển cấp trả ID cũ. Hạn mức cố định 5 yêu cầu mới/10 phút theo tài khoản và 30/10 phút theo mạng đã quy thuộc. Vượt giới hạn trả `429` với `Retry-After`. Tác phẩm riêng tư và đích không tồn tại dùng cùng `404 not_found`. Product chỉ trả biên nhận khi gửi, không có API đọc phản hồi của Member.

Riêng `GET /api/v1/staff/moderation/reports` nhận `status` tùy chọn. Bỏ qua hoặc gửi `all` để xem mọi trạng thái. `open` chọn báo cáo đang chờ Admin (trạng thái lưu là `escalated`). Các giá trị còn lại là `actioned`, `content_changed` và `dismissed`. Giá trị khác, tham số lặp, hoặc `status` trên Product và phản hồi tài khoản trả `422 validation_failed`. App lọc và tự né trước khi lấy trang, trả `supports_status_filter: true` trên hàng chuyển cấp. Nếu thiếu cờ, Admin chỉ lọc trong các mục đã tải và nói rõ phạm vi khi còn trang.

Xếp `report_id` giảm dần theo lần gửi, mới nhất trước. Mỗi trang đọc trạng thái hiện hành với ID nhỏ hơn cursor, kể cả khi báo cáo mang ID của cursor vừa đóng. Đổi bộ lọc thì bỏ cursor. Đọc lại từ đầu để thấy thay đổi ở phần đã đi qua.

Chi tiết chuyển cấp bổ sung `staff.work_author_email` và `staff.comment_author_email` theo đúng người được phép hiện trong `target`. Mỗi mục có `status` (`verified`, `absent`, `deleted`, `unavailable`), `is_bot` và chỉ có `address` khi đã xác minh. Bot có `is_bot: true` và `status: absent`. App tra một lô ở Identity cho các thành viên có liên kết. `staff.new_revision_published_at` là thời điểm RFC 3339 của con trỏ công khai hiện hành khi khác bản tác phẩm bị báo cáo, kể cả khi trạng thái vẫn ghi bản cũ bị thu hồi. Không trả các trường này cho đối tượng bị che theo MOD-15, danh sách hay Product.

Hàng chờ nhận `limit` từ 1 đến 50, mặc định 20, và `cursor` từ `next_cursor`. Product thấy metadata của báo cáo nội dung còn mở sau khi loại báo cáo do mình gửi, tác phẩm của mình và nhận xét do mình viết. Staff xem chi tiết người gửi (UUID Vink), lời gửi, lịch sử và `resolution_options` (`allowed_dispositions`, `eligible_decisions` tính trong cùng snapshot đọc) theo đúng hàng chờ. Các trang danh sách chỉ trả metadata. Lệnh xử lý có `expected_version`, `disposition` (`dismissed`, `actioned`, `content_changed`, và `escalated` chỉ trên Product) và lý do 1–240 ký tự. Chỉ Moderator chuyển cấp. Theo `VDR-REPORT-RESOLUTION@r2`, `actioned` cho nội dung cần `related_decision_version` trỏ đúng quyết định của người kiểm duyệt đã rút đúng bản công khai bị báo cáo (kể cả quyết định sửa sai của Admin) hoặc ẩn/gỡ đúng nhận xét sau `observed_version`; sai trả `409 report_decision_mismatch`. `content_changed` chỉ dùng cho báo cáo nội dung (cả Product Moderator và Staff Admin), không kèm `related_decision_version`, khi bản bị báo cáo không còn công khai hoặc nhận xét đã do người viết tự gỡ và chưa có quyết định đủ điều kiện `actioned`; không đủ điều kiện tại commit trả `409 report_content_changed_ineligible`. Lệnh đóng hoặc chuyển cấp không tự thay đổi nội dung.

| Thao tác | Hợp đồng |
| --- | --- |
| `POST /api/v1/reports` | Gửi và nhận biên nhận riêng. [1](fixtures/reports.submit.work.json), [2](fixtures/reports.submit.comment.json), [3](fixtures/reports.submit.feedback.json), [4](fixtures/reports.receipt.json) |
| `GET /api/v1/moderation/reports` | Hàng chờ nội dung Product. [1](fixtures/reports.product.page.json) |
| `GET /api/v1/moderation/reports/{report_id}` | Metadata báo cáo đang mở. [1](fixtures/reports.product.detail.json) |
| `POST /api/v1/moderation/reports/{report_id}/resolve` | Đóng hoặc chuyển cấp. [1](fixtures/reports.resolve.request.json), [2](fixtures/reports.resolve.response.json) |
| `GET /api/v1/staff/feedback` | Hàng phản hồi Staff. [1](fixtures/reports.staff.feedback.page.json) |
| `GET /api/v1/staff/feedback/{report_id}` | Chi tiết phản hồi và lịch sử. [1](fixtures/reports.staff.feedback.detail.json) |
| `POST /api/v1/staff/feedback/{report_id}/resolve` | Kết luận phản hồi. [1](fixtures/reports.staff.feedback.resolve.request.json), [2](fixtures/reports.staff.feedback.resolve.response.json) |
| `GET /api/v1/staff/moderation/reports` | Hàng chuyển cấp Staff. [1](fixtures/reports.staff.escalated.page.json) |
| `GET /api/v1/staff/moderation/reports/{report_id}` | Chi tiết báo cáo chuyển cấp và lịch sử. [1](fixtures/reports.staff.escalated.detail.json) |
| `POST /api/v1/staff/moderation/reports/{report_id}/resolve` | Kết luận báo cáo chuyển cấp. [1](fixtures/reports.staff.escalated.resolve.request.json), [2](fixtures/reports.staff.escalated.resolve.response.json) |

## Conventions

- JSON, UTF-8. Identifiers are UUID strings; timestamps are RFC 3339 in UTC.
- #1141 writes only `{"format":"markdown","source":"…"}`. The tag is fixed. Historical
  revisions can still return `default`. Opening an old draft projects escaped Markdown without
  writing. Only a successful versioned save replaces it. No AST is stored or synced.
  `source` is the author's exact text: Unicode form (NFD stays NFD), emoji sequences, tabs,
  indentation, blank and whitespace-only lines and line endings are stored and returned byte for
  byte. Refused: control characters other than tab/LF/CR, U+2028/U+2029, more than 200 000
  characters (counted after NFC, line breaks excluded) or 2 097 152 bytes. Unknown tags, extra keys and ASTs are refused.
- A separate `title` must be absent
  or `null`: the title is the leading top-level H1 of the CommonMark source (core dialect, no extensions),
  flattened to text; without a title clients use the derived label or “Bản nháp mới” for private lists.
  Neither fallback is written into the manuscript. Subsequent headings remain body text. An invalid first H1 returns 422
  `validation_failed` at `title`. Its message points to the first H1 in `document.source`,
  where the author can correct it. Every `title` in responses is the effective title.
  Snapshots keep the title of the captured source.
- Existing immutable revisions remain eligible for `POST …/publication/request-public` (#264). The request
  still names an exact revision and generation. Moderation and current public intent determine which
  revision appears in the public read models.
- A new public request validates the named immutable revision after owner/standing, receipt
  and generation checks. Both public request routes return 422 `submission_validation_failed`
  for missing content. The ordered `error.issues` list contains `{field, code}`: title /
  `missing_title`, then body / `missing_body_text`, when applicable. No manuscript is echoed.
  Standalone snapshot capture still accepts a titled revision with an empty body. When its
  required title is empty, capture returns the same list. Private draft save keeps its own
  technical validation. Taxonomy Form is independent of document format; neither is a missing
  content field. [Complete error fixture](fixtures/error.submission_validation_failed.json).
- Unknown request fields are rejected.
- Unsafe methods (`POST`, `PUT`, `DELETE`) require an `Origin` header equal to the server's
  `VINK_PUBLIC_ORIGIN`; otherwise `403 forbidden` before any use case runs. Only a bot token that
  Identity confirmed for `automation` in the same request may omit it.
- **Bot tokens (#1280):** `Authorization: Bearer vink_a1_…`, without any `Cookie`, on twelve
  operations while `VINK_AUTOMATION=enabled` (default `disabled`). Everywhere else, public routes
  included, a request carrying one is refused before its handler. The operations and answers are in
  [bot accounts](../../../../../docs/domains/accounts/bot-accounts.md#app-xử-lý-token-bot).
- Draft endpoints act for the principal resolved **by the server**. No authority is
  configured in production yet (D-05), so they answer `401` there. Nothing in the request
  body or a header such as `x-user-id` selects the actor. Draft responses carry
  `Cache-Control: no-store`.
- **Session carrier (D-05/S-03 spike):** when the App is configured with the Identity process
  (`VINK_IDENTITY_SOCKET`), a request presents a session credential either as the
  `__Host-vink_session` cookie (Web; set only by [Sign-in](#sign-in-d-05)) or as
  `Authorization: Bearer <credential>` (non-browser clients; an `Authorization` header, even a
  malformed one, takes precedence; two session cookies are no credential). The App asks Identity
  (private contract `vink.identity.v1`) to verify it on every request, then reads its own
  `principal_bindings` and `principal_suspensions`. Without an authority, a rejected, expired or
  revoked credential, an authenticated subject without a principal, or a suspended principal, the
  answer is `401`. Only when a credential is presented and Identity or the App database cannot
  decide (down, timeout, malformed answer, untrusted server) is it `503 dependency_unavailable`.
  No credential is always `401`, never `503`.

## Endpoints

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `GET /api/v1/works?q=&tag=&tag=&limit=&cursor=` | `200` one page of current publications, newest first (default and home page: the first 12); `304` on a matching `If-None-Match` | `422` (`q`, `tag`, `limit`, `cursor`, `query`), `503` | [default](fixtures/works.list.json), [search](fixtures/works.search.json), [unmatched filters](fixtures/works.search.unmatched.json), [child chips](fixtures/works.search.children.json) |
| `GET /api/v1/works/{work_id}/publication` | `200` the public snapshot (never the draft) with its public `tags` and, when any, `child_tags`; `304` on a matching `If-None-Match` | `404`, `503` | [publication.get.json](fixtures/publication.get.json), [child chips](fixtures/publication.children.json) |
| `GET /api/v1/works/{work_id}/reader` | `200` `{"status":"published", …publication}` (conditional like `/publication`) or, after a moderator/admin rejected the public revision (`O-17@r2`), `{"status":"review_withdrawn","work_id","author_name"}` with `no-store` and no validator; a public work made private returns `{"status":"hidden","work_id"}` (PUB-07), also `no-store`, with no author, title, body or tags ; author deletion with a replacement page returns `{"status":"author_deleted","work_id"}` with `no-store` and no validator | `404` (never public, private without a hidden page, author deletion without a replacement page, legacy Removed), `503` | — |
| `POST /api/v1/works/{work_id}/views` | `204` (`no-store`; sets `__Host-vink_guest` if unauthenticated without a valid guest cookie; `Counted`/`Skipped`/`Replayed`/`Ignored` including `work_not_found`/`not_public` answer identically; speculative headers and over-limit bursts silently `204` without DB writes) | `403` (Origin), `404` (invalid `work_id`), `422` (`event_id`/body), `503` (`dependency_unavailable`) | — |
| `GET /api/v1/drafts` | `200` trang nháp của actor; `q`, `sort`, `limit`, `cursor` | `401`, `422`, `503` | [legacy/end](fixtures/drafts.list.json), [còn trang](fixtures/drafts.page.json) |
| `POST /api/v1/drafts` | `201` tạo nháp có chữ ở phiên bản 1, hoặc nhận lại đúng lần tạo | `401`, `403`, `404`, `422`, `503` | [Lệnh](fixtures/draft.create.request.json), [kết quả](fixtures/draft.get.json) |
| `GET /api/v1/drafts/{work_id}` | `200` the actor's draft | `401`, `404`, `503` | [draft.get.json](fixtures/draft.get.json), [có ảnh](fixtures/draft.get.images.json) |
| `PUT /api/v1/drafts/{work_id}` | `200` new version | `401`, `403`, `404`, `409`, `422`, `503` | [request](fixtures/draft.save.request.json), [response](fixtures/draft.save.response.json), [có ảnh](fixtures/draft.save.images.response.json), [ảnh không dùng được](fixtures/error.image_reference_unusable.json) |
| `POST /api/v1/drafts/{work_id}/images` | `201` giữ chỗ cho một ảnh riêng tư, `200` khi gửi lại đúng lệnh. `state` là `awaiting_bytes` hoặc `ready` | `401`, `403`, `404`, `409`, `413`, `415`, `422`, `503` | [Lệnh](fixtures/draft.image.reserve.request.json), [đang chờ byte](fixtures/draft.image.awaiting.json), [đã sẵn sàng](fixtures/draft.image.ready.json) |
| `PUT /api/v1/drafts/{work_id}/images/{asset_id}/content` | `200` biên nhận của ảnh đã chuẩn hóa. Body là byte thô đúng lệnh đã giữ chỗ | `401`, `403`, `404`, `408`, `409`, `413`, `415`, `422`, `503` | [Biên nhận](fixtures/draft.image.ready.json) |
| `GET /api/v1/drafts/{work_id}/images/{asset_id}/content` | `200` byte `image/webp` của ảnh đang gắn vào nháp, `304` khi khớp `If-None-Match` | `401`, `404`, `500`, `503` | — |
| `GET /api/v1/works/{work_id}/publication/state` | `200` the author's own state, `no-store`: `audience`, `lifecycle`, `generation`, `intent`, `pointer`, `revisions` (oldest first, each with `moderation`, `decision_version`, `decision_reason`, `can_appeal`), `open_ticket` | `401`, `403`, `404`, `503` | [public r1 + pending r2](fixtures/publication.state.public_r1_pending_r2.json), [rejected](fixtures/publication.state.public_rejected.json), [private](fixtures/publication.state.private.json) |
| `GET /api/v1/works/{work_id}/publication/review` | `200` owner-only `{state, decisions, appeals}` from one snapshot, `no-store`. `state` has the shape of `/publication/state` and `appeals` has the shape of `/works/{work_id}/appeals`. Concluded `decisions` are sorted by revision ID then descending decision version and carry `revision_id`, `decision_version`, `outcome` (`approved` or `rejected`), `is_current`, `action_required`, `can_appeal`, author-visible `reason` (nullable), `decided_at` (RFC 3339) and the source `decided_by` + `reviewer` ([Nguồn của quyết định tác phẩm](#nguồn-của-quyết-định-tác-phẩm)) | `401`, `404`, `503` | [review](fixtures/publication.review.json) |
| `GET /api/v1/works/{work_id}/revisions/{revision_id}` | `200` owner-only, `no-store`: the immutable content of a revision the author submitted for review (PUB-SUBMITTED-READ-01), exactly `work_id`, `revision_id`, `title`, `document {format, source}` (same stored-content reader as `/publication`), `tags` (the bound metadata snapshot's public tags, as `/publication` projects them) and `created_at` (RFC 3339). Any decision, pointer or status: never; read `/publication/review` for those | `401`; `404` for a malformed id, not the owner, deleted account, inactive lifecycle, another work's revision or an unsubmitted snapshot (one indistinguishable body); `503` | [submitted revision](fixtures/publication.submitted_revision.json) |
| `POST /api/v1/works/{work_id}/snapshots` | `201` (`200` on replay) a revision frozen at exactly `expected_draft_version` + `expected_metadata_version`; a replay with the same `command_key` and versions returns the first revision even after the draft moved on | `401`, `403`, `404`, `409` `version_conflict` (`field`: `expected_draft_version` or `expected_metadata_version`, with `current_version`), `422` (`idempotency_key_reused`, `submission_validation_failed` for an untitled draft, `images_not_reviewable`, or `bot_images_forbidden`), `503` | [request](fixtures/snapshot.capture.request.json), [response](fixtures/snapshot.capture.response.json), [draft moved](fixtures/error.snapshot_draft_conflict.json), [tags moved](fixtures/error.snapshot_metadata_conflict.json), [names images](fixtures/error.images_not_reviewable.json) |
| `POST /api/v1/works/{work_id}/publication/request-public` | `200` `submitted`/`waiting`/`published`/`reaffirmed` with the new `generation`; a replay (`replayed: true`) may omit `ticket_id`: read the state | `401`, `403`, `404` (`unknown_revision`), `409` (`version_conflict` with `field: expected_generation`, `revision_rejected`, `work_unavailable`, `review_level_requires_new_revision` when the public revision was approved below the level now required: create a new revision), `422`, `429`, `503` · [Bot nộp bài](#bot-nộp-bài) | [request](fixtures/publication.request_public.request.json), [response](fixtures/publication.request_public.response.json), [replayed](fixtures/publication.request_public.response.replayed.json), [stale](fixtures/error.generation_conflict.json), [rejected](fixtures/error.revision_rejected.json), [level raised](fixtures/error.review_level_requires_new_revision.json), [unknown](fixtures/error.unknown_revision.json), [inactive](fixtures/error.work_unavailable.json), [key reused](fixtures/error.publication_key_reused.json), [names images](fixtures/error.images_not_reviewable.json) |
| `POST /api/v1/works/{work_id}/publication/set-private` | `200` `made_private` with the new `generation` | as above | [request](fixtures/publication.set_private.request.json), [response](fixtures/publication.set_private.response.json) |
| POST /api/v1/works/{work_id}/delete | 200 with outcome deleted, the committed generation and replayed. The work owner submits command_key and expected_generation. | 401 unauthenticated, 403 principal_suspended/Origin, 404 unknown or non-owned work, 409 version_conflict or work_unavailable, 422 idempotency_key_reused or invalid request, 503 dependency_unavailable | [request](fixtures/publication.delete.request.json), [response](fixtures/publication.delete.response.json), [retry](fixtures/publication.delete.response.replayed.json) |

Khi xóa từ màn xem nháp, JSON gửi thêm `draft_version`. Protobuf gửi cặp `draft_version` và `draft_generation` thay cho `expected_generation` để máy chủ cũ từ chối. Giao dịch chỉ nhận phiên bản đã xem nếu bài vẫn thuộc tab Bản nháp. Generation và phiên bản nháp đều thuộc nội dung lệnh khi đối chiếu biên nhận.

Sau lỗi kết nối, gửi lại cùng khóa và cùng generation để lấy receipt đã commit.
Version conflict yêu cầu đọc lại trạng thái tác giả trước khi tạo lệnh mới. Khi xóa thành công,
xóa nháp và thẻ tác phẩm khỏi cache giao diện. Đọc Reader để lấy trang thay thế nếu có.

### Danh sách nháp riêng (#201)

`GET /api/v1/drafts` luôn xác thực actor từ session; không nhận owner từ URL/cursor.
Mọi response API (kể cả lỗi) là `Cache-Control: no-store`, không có body bản thảo.
Chỉ trả `work_id`, `title`, `label`, `version`, `updated_at` trong `drafts`; thêm `next_cursor`
khi còn trang. Thiếu/null `next_cursor` là đã hết; không có tổng đếm. Decoder cũ bỏ qua
field thêm, decoder mới nhận cả fixture cũ. Không tham số vẫn Recent, tối đa 100 nháp.

- `q`: tối đa 200 ký tự sau NFC, 3200 byte UTF-8 thô, không NUL. Mặc định/rỗng là tất cả.
  Tìm **chuỗi con nguyên văn** của tiêu đề hiển thị sau NFD, bỏ combining marks, lowercase
  từng ký tự, Đ/đ → d, trim/gộp Unicode whitespace. Giữ dấu câu, `%` và `_` là ký tự thường.
  Tên hiển thị là tiêu đề; khi tiêu đề rỗng là `label` đã lưu (#1106), khi nhãn rỗng hoặc chưa
  biết là “Bản nháp mới”. `label` là nhãn tự suy từ đúng phiên bản nháp, `""` khi nguồn không có
  chữ. Thẻ đã có tên hoặc chưa biết nhãn (lưu trước #1106) trả `null` để tránh đưa câu mở đầu
  vào danh sách khi đã có tên. Không tìm nội
  dung; không dùng semantics word-prefix hoặc bỏ dấu câu của discovery công khai. Chuỗi tác giả lưu
  không bị thay bởi khóa so sánh. Nhãn không phải tiêu đề và không được gửi lại khi lưu.
- `sort`: `recent` (mặc định): `updated_at DESC, work_id ASC`; `title`:
  folded display-title ASC theo byte UTF-8 (`COLLATE "C"`), rồi `work_id ASC`.
- `limit`: số nguyên ASCII `1..=100`, mặc định 100. Web mới gửi giới hạn tường minh.
- `cursor`: chuyển nguyên `next_cursor` của trang trước. Lowercase hex v1, tối đa 6500 byte;
  chứa vị trí và SHA-256 scope (principal, folded query, sort, limit), không chứa credential.
  Một query có cùng khóa gập vẫn cùng scope; đổi owner/sort/limit/query-key phải bắt đầu lại.
  Cursor không ký và không cấp quyền: sửa vị trí hợp lệ chỉ di chuyển trong corpus của actor.
  Server không bảo đảm cursor là token đã phát hành. Version/scope/shape/UTF-8 sai bị từ chối.
- Không chấp nhận field lạ hoặc tham số lặp, thiếu `=`, `%` hỏng/UTF-8 không hợp lệ;
  raw query tối đa 32768 byte. Lỗi `422 validation_failed`, `field` là `query/q/sort/limit/cursor`.
  Không echo dữ liệu đầu vào trong lỗi hoặc ghi query/cursor vào request trace. Thứ tự:
  xác thực actor → decode URL → q → sort → limit → cursor → PostgreSQL.

SQL filter owner + query + keyset và sort **trước** `LIMIT limit+1`, chỉ một statement,
không đọc từng card riêng. Trang là snapshot của một statement; nhiều trang là **live keyset**,
không snapshot toàn danh sách. Draft sửa tiêu đề/thời gian có thể di chuyển qua cursor;
refresh bắt đầu chain mới, không ghép đầu mới với đuôi cũ. “Viết tiếp” đọc Recent của owner
(`q` rỗng, `limit=1`) độc lập filter/sort đang xem. Đọc nháp không đi vào SSR payload,
public cache hoặc READ-02. [Owner triển khai và query plan](../../../../../docs/domains/writing/desk-pagination-implementation.md).

### Xóa tài khoản

Ba `POST /api/v1/auth/account-deletion/…` cùng origin, `Cache-Control: no-store`. Dùng chính sách
Origin và giới hạn request của Auth. Phiên hiện hành giới hạn proof vào account đang dùng. Luồng
này cũng nhận khách và tài khoản bị đình chỉ đang xác minh bằng credential của họ.

| Path cuối | Body | Thành công |
| --- | --- | --- |
| `challenges` | `{"email":"tac-gia@example.test"}` | `202` với `challenge_id`, `expires_at` và cookie HttpOnly riêng. |
| `confirm` | Có phiên: `{"method":"password","operation_id":"<UUID ngẫu nhiên>","password":"…"}`. Khách: thêm `"email":"tac-gia@example.test"` (hoặc `username` cũ). Bằng mã: `{"method":"email_code","operation_id":"<UUID ngẫu nhiên>","challenge_id":"<UUID>","code":"…"}` | `202 {"state":"accepted"}` khi Identity đã thu hồi tài khoản và App còn đang xử lý, hoặc `200 {"state":"deleted"}` khi hàng rào App đã commit. |
| `status` | `{"operation_id":"<cùng UUID>"}` | Đọc lại kết quả bằng cùng UUID sau mất ACK. Cùng hai trạng thái trên. |

Request sai bằng chứng trả `401 invalid_credentials`, `422 code_rejected`, `409 challenge_closed`
hoặc `429 rate_limited`. Có phiên mà gửi email, tên hoặc mật khẩu của người khác cũng nhận `401`.
Khách không gửi email lẫn tên, hoặc ai đó gửi cả hai, nhận `422 validation_failed` (`field: email`). Hết thời gian có thể đã commit. Đọc trạng thái trước khi gửi yêu cầu mới.
Xác nhận chỉ trả trạng thái. Cookie phiên và mã cũ được xóa khi có biên nhận; tất cả phiên khác đã
mất hiệu lực tại Identity. Sau xóa, Reader của bài có tombstone trả `{"status":"author_deleted","work_id":"<UUID>"}`,
`no-store`, còn đường đọc publication trả 404. [Owner Account](../../../../../docs/domains/accounts/account-deletion.md).

### Public discovery (TAG-PR-04)

`GET /api/v1/works` searches the whole public library; there is no other discovery route. No
actor is resolved (an Identity outage never hides it) and only publications are read: a working
draft, private draft tags, an unpublished or a withdrawn work never matches, appears or changes a
page. Choices, plans and measurements: [discovery](../../../../../docs/domains/discovery/discovery-api.md).

- **Parameters** (all optional; a blank value is absent, as an empty native form field submits it):
  - `q`: text, at most 100 characters after NFC. It matches a **word prefix** of the public title
    or of the author's current display name after folding (NFC/NFD, `đ`/`Đ`, marks and case:
    `hoi uc` finds “Hồi ức tuổi thơ”, `ma` finds “Má” and “Mẫu”, `oi` finds neither). It is a
    literal: `%` and `_` are separators, never wildcards. A NUL character or text without a letter
    or digit gives `422` (`field: q`).
  - `tag`: a tag slug, repeatable (`tag=ký-ức&tag=thơ`), at most 4 distinct after NFC/lowercase
    (8 raw values). **Every** selected tag must select the work (AND, also with `q`). Taxonomy V2
    (#737): a form selects the works whose bound snapshot has it; a **root theme** selects the works
    whose author chose it **or** whose served revision has an effective child of it (Admin today,
    AI from #739); a **child theme** selects only the works it classifies. A work matching through
    several paths is listed once. A root together with one of its own children is the child's
    search (same list, same cursor); two children of one root both have to match. An alias, a
    former slug or a merged slug filters the canonical identity (merged identities included); a
    slug that names no tag, or a retired tag, matches no work and says so in `filters` (not an
    error, never its successor). A malformed slug is `422` (`field: tag`).
  - `limit`: `1..=24`, default 12. `cursor`: the previous page's `next_cursor`, unchanged.
  - Anything else, or `q`/`limit`/`cursor` twice, is `422` with `field: query`. Validation order:
    `query` (while reading the URL), then `q`, `tag`, `limit`, `cursor`, before any database read.
- **Answer.** `works`: cards (`work_id`, `title`, `excerpt`, `author_display_name`, `published_at`, `tags`; `excerpt` is `null` or a bounded plain-text snippet derived from the published revision body).
  `tags` on a card or a publication are the **active** tags of the bound snapshot, form first, with
  current labels (`tag_id`, `facet`, `label`, `slug`); a retired tag stays in the snapshot but is
  not shown; a publication without a snapshot shows `[]`. `tags` stays the author's choice only.
  Taxonomy V2 adds `child_tags` (same item shape) to cards — here and in the Following feed — and
  to `/publication` and `/reader`: at most three effective child themes of the **served revision**,
  canonical and active, in catalog order (folded label, slug, id), never an inferred parent or a
  source badge. Every effective child filters, shown or not. The field is absent when there is
  none, so older answers and V1 decoders are unchanged ([search](fixtures/works.search.children.json),
  [publication](fixtures/publication.children.json)). Child themes of a pending or rejected
  revision never appear; a pointer move changes cards, lists and the Reader together. `filters.q` echoes the query exactly as
  received (or `null`); `filters.tags` has one entry per distinct requested slug, in request order:
  `requested` (normalized), `resolution` (`canonical`, `redirect`, `retired`, `not_found`) and the
  catalog `tag` (with `description`, when retired the `successor` hint, and for a child theme its
  root in `parent`, as `GET /api/v1/tags/slugs/{slug}` answers; `null` for `not_found`). A merged
  slug answers `redirect` to the active end of its chain, or `retired` when that end is retired. A client moves a `redirect` URL to `tag.slug`. `next_cursor` is present only when
  another matching work was read after this page; `null` is the end. There is **no total count**.
- `first_published_at` is the immutable RFC 3339 first-public instant, present only when the
  publication history establishes it. `published_at` still dates the current pointer on this endpoint.
- **Order and pages.** Newest `published_at` first, then `work_id` ascending. A page is one
  database snapshot; the list across pages is not: a work published after page 1 is not inserted
  into later pages, a withdrawn one disappears, a republished one moves to the top (it may be
  missed by a client already past it). Nothing is repeated or skipped for works that did not
  change. A cursor carries its position and a digest of the folded query used for matching and the
  canonical tag identities. Another spelling with the same folded key or an alias of the same tag
  continues the search; membership is checked again on every page. A merge that changes a filter's
  canonical identity, a different scope or an older cursor version answers `422`
  (`field: cursor`). Restart from the first page in that case. A forged cursor still moves only
  within the public results.
- **Caching.** As READ-01: strong `ETag` over the exact body (cards, labels, filters, cursor),
  `Cache-Control: private, no-cache`, `304` only after the search succeeded. Each distinct URL is
  its own representation. A label rename, a retirement, a merge, an override of the served
  revision, a pointer move, a withdrawal or a republish changes the body; a private draft-tag edit
  or an override of an unserved revision cannot. Errors are `no-store`; an outage is `503`, never an empty
  page, a zero or a `304`.
- **Not provided:** total counts, sort choices, full-text search of manuscripts, ranking,
  personalization, tag search by `q` (use `GET /api/v1/tags/suggestions`), snapshot-consistent
  paging across pages.

`PUT` writes only if the stored version equals `expected_version` and the actor owns the work;
the check and the write are one statement. Otherwise nothing is written. A draft that does not
exist and a draft owned by someone else both answer `404`. A malformed `work_id` is `404`.

`POST /api/v1/drafts` (#1189) nhận `work_id` UUID ổn định và `document` Markdown. Web gửi thêm `expected_author` để từ chối khi phiên đổi chủ. App chỉ nhận lại cùng chủ, cùng nguồn ở phiên bản 1 còn hoạt động. Va chạm khác trả `404`, kể cả sau xóa. POST và PUT trả `422` khi cả tiêu đề lẫn thân đều không có chữ hiển thị. Nháp rỗng cũ vẫn đọc được. Lưu không gửi duyệt.

Draft-content `POST` and `PUT` accept bodies up to **8,388,608 bytes (8 MiB)**, including JSON
framing and `expected_version`. An anonymous draft save returns `401` before the App reads
its body. Draft tags retain Axum's default 2 MiB cap. Auth routes keep their own 32 KiB cap.
The conservative compact UTF-8 JSON budget of 4,199,232 bytes still covers the escaped
2 MiB source, fixed Markdown tag and framing. The old allowance for a separate title is
unused. Web sends the source verbatim. Extra whitespace or alternative escaping must fit the
cap. Oversize (declared length or chunked) and malformed bodies keep the existing error shape:
`422 validation_failed`, `field: body`, `Cache-Control: no-store`, without changing durable
content/version. This is not a smaller product-content limit or a global body-cap expansion.
See [bound, resource measurements and #285 integration](../../../../../docs/domains/writing/draft-http-budget.md).

`POST` is not idempotent: a retried request after a lost response may create a second empty
draft. Clients disable the button while a request is pending.

### Ảnh riêng tư của nháp (#1215)

Mặc định cả hai route trả `404`. Máy chủ mở bằng `VINK_MEDIA_UPLOADS=enabled` và `VINK_MEDIA_ROOT`.
Quy tắc, hạn mức thử và lý do tách hai lượt gọi nằm ở
[WR-08](../../../../../docs/domains/writing/editor-images.md#tiếp-nhận-tại-app-1215). Phản hồi mang
`private, no-store`. Lượt sai Origin bị chặn trước route và mang `no-store`.

- **Giữ chỗ.** `command_key` theo ngữ pháp chung 8–128 ký tự `A-Za-z0-9_-`, `mime` là `image/jpeg`,
  `image/png` hoặc `image/webp`, `bytes` là độ dài chính xác, `sha256` gồm 64 chữ số hex thường. Body
  tối đa 4.096 byte. JSON từ chối trường lạ như tên tệp. Protobuf bỏ qua trường chưa biết.
- **Gửi byte.** `Content-Type` đúng `mime` đã khai báo. Có `Content-Length` thì phải khớp `bytes`,
  chunked bị dừng khi vượt `bytes`. Khách, người khác, phiên Staff, nháp chưa có, tác phẩm đã xóa hoặc
  `asset_id` của bài khác bị từ chối trước khi đọc byte đầu tiên.
- **Thử lại.** Mất phản hồi thì gửi lại đúng lệnh giữ chỗ. `ready` là biên nhận đầu tiên, không cần gửi
  byte nữa. `awaiting_bytes` thì gửi lại byte. Nếu gửi lại `PUT` khi đã `ready`, App vẫn kiểm loại,
  độ dài và digest trước khi trả biên nhận cũ. Không ghi thêm ảnh. `503` và `408` không hủy chỗ đã giữ. `409 image_upload_closed`
  khi lượt giữ chỗ đã hết hạn: gửi lại lệnh cũ để gia hạn. Nếu lệnh cũ cũng trả mã này thì dùng khóa mới.
  Khi từ chối giữa lúc đang gửi, máy chủ đóng kết nối nên client có thể chỉ thấy lỗi mạng. Lệnh giữ chỗ
  nhỏ giúp kiểm tra lại trạng thái sau khi kết nối trở lại.
- **Biên nhận.** Chỉ có `asset_id`, `state` và dữ kiện của ảnh đã chuẩn hóa (`mime`, `width`, `height`,
  `bytes`). Ảnh `ready` chưa thuộc nội dung nháp và chưa đọc được cho tới khi một lượt lưu gắn nó.

### Ảnh gắn vào nháp (#1216)

Nguồn gọi ảnh bằng `![Mô tả](vink-media:<asset_id>)`. Luật đọc cú pháp và lý do nằm ở
[WR-08](../../../../../docs/domains/writing/editor-images.md#gắn-vào-nháp-và-đọc-riêng-1216).

- **Lưu.** `image_ids` trong phản hồi là ảnh đã gắn đúng phiên bản vừa ghi. Vắng mặt nghĩa là không có
  ảnh nào. Client chỉ coi một ảnh đã lưu khi ID của nó nằm ở đây.
- **Từ chối.** `422 image_reference_unusable`, `field: document`, `asset_ids` liệt kê tối đa 60 ảnh mới
  thêm mà không gắn được. Thiếu `asset_ids` khi chỉ có tham chiếu viết sai. Không ghi gì. Mã này không cho
  biết ảnh lạ, đang tải hay thuộc bài khác. `POST /api/v1/drafts` cũng trả mã này khi nguồn nhắc tới ảnh.
- **Mở nháp.** `images` có cùng hình dạng với biên nhận, luôn `ready`, xếp theo ID. Chỉ hiện ảnh khi nguồn
  có nút ảnh **và** ID nằm trong danh sách. Còn lại hiện chữ mô tả.
- **Đọc byte.** Phiên của chính tác giả, `private, no-store`, `ETag` là ID ảnh. Quyền được kiểm trước cả
  `304`. Gỡ ảnh khỏi nháp, xóa bài hoặc đổi phiên thì cùng địa chỉ trả `404` hoặc `401`. `Accept` chỉ chọn
  JSON hay Protobuf cho phản hồi lỗi. Trả `404` khi máy chủ chưa đặt `VINK_MEDIA_ROOT`.
- **Gửi duyệt.** Với thành viên, khi chưa mở duyệt ảnh hoặc ảnh không khớp liên kết của bản,
  `snapshots`, `request-public` và `submit` trả `422 images_not_reviewable`. Bản có ảnh hợp lệ
  khi mở duyệt ảnh đi vào hàng chờ người.

### Ngữ cảnh tài khoản

`GET /api/v1/auth/session/account` trả `Cache-Control: no-store`. [Thành viên](fixtures/auth.session.account.json)
nhận thêm `account_kind=member`, kể cả trong `account` của phiên. Trường 1–6 của Protobuf giữ nguyên.
[Bot](fixtures/auth.session.account.bot.json) nhận `account_kind=bot` và `automation`. Bot không có
`moderation`, `notification_scope` hay `web_push_available`. Không có token, mã token hoặc mã phiên trong thân.

| Trường trong `automation` | Ý nghĩa |
| --- | --- |
| `token_expires_at` (`token_expires_at_rfc3339` trong Protobuf) | Hạn chính xác của token vừa được Identity xác minh. Đọc không gia hạn |
| `new_works_remaining_today` | Số tác phẩm còn được nộp lần đầu trong ngày theo `Asia/Ho_Chi_Minh`. Rút bài không hoàn suất |
| `pending_reviews` | Số tác phẩm của bot đang chờ duyệt |
| `max_pending_reviews` | Trần tác phẩm chờ duyệt của bot |

Ba số dùng chung cho mọi token của bot. Phản hồi thành công luôn có cả ba, kể cả khi giá trị bằng 0.
Trường đếm Protobuf có `optional` để client nhận ra dữ liệu thiếu. Không đọc được số thì trả
`503 dependency_unavailable`. Bot bị đình chỉ nhận `403 principal_suspended`. Kết quả chỉ đúng lúc đọc.
Lệnh nộp kiểm lại trong giao dịch. Client cũ bỏ qua trường mới. Khi đọc từ App cũ, thiếu loại tài khoản
hoặc số đếm có nghĩa là chưa biết.

Với tác phẩm của bot, `GET …/publication/state` trả `review_level`, còn `GET /api/v1/author/works`
trả `works[].publication.review_level`. Đây là mức thấp nhất cho lần nộp tiếp theo của cùng tác phẩm.
Tác phẩm mới có mức `moderator`. Sau khi nâng lên `admin`, đổi bản hoặc rút bài vẫn giữ mức đó.
Phản hồi tác phẩm thành viên không có trường này.

### Bot nộp bài

Theo [Q2](../../../../../docs/domains/accounts/bot-accounts.md#4-hạn-mức),
`POST …/publication/request-public` yêu cầu bot gửi [`review_level`](fixtures/publication.request_public.bot.request.json)
là `moderator` hoặc `admin`. Thiếu mức trả [`422 review_level_required`](fixtures/error.review_level_required.json),
giá trị khác trả `422`. Thành viên gửi trường này nhận `403`, bỏ trường thì giữ hợp đồng cũ.
Bot có tham chiếu ảnh nội bộ, kể cả tham chiếu sai, nhận [`422 bot_images_forbidden`](fixtures/error.bot_images_forbidden.json)
ở cả `snapshots` và `request-public`.

[Biên nhận](fixtures/publication.request_public.bot.response.json) của bot trả `review_level` có hiệu lực
khi nhận lệnh. Mức này không thấp hơn mức đã lưu theo tác phẩm. Khi mất phản hồi, gửi lại cùng khóa,
revision, generation và mức yêu cầu. App trả kết quả đã lưu với `replayed=true` kể cả khi hết suất.
Biên nhận cũ không có mức vẫn giữ nguyên. Đổi payload cùng khóa nhận `422 idempotency_key_reused`.

| Lỗi | Khi thử lại |
| --- | --- |
| [`429 bot_daily_submission_limit`](fixtures/error.bot_daily_submission_limit.json) | Từ nửa đêm tiếp theo ở Việt Nam. `Retry-After` tính bằng giây, làm tròn lên |
| [`409 bot_pending_submission_limit`](fixtures/error.bot_pending_submission_limit.json) | Cần một bản được xử lý hoặc rút. Có thể kiểm tra lại sau một phút, không bảo đảm đã có chỗ |

Cả hai lỗi có `error.retry_at` theo RFC 3339 (`retry_at_rfc3339` trong Protobuf). Đây là các
giới hạn theo bot, độc lập với `429 rate_limited` của giới hạn tần suất ghi.

### Conditional public reads (READ-01)

Only the public reads above are conditional (the reader's `review_withdrawn` and `hidden` answers are not); `HEAD` answers like `GET` without content.
Rationale, evidence and rollback: [public conditional reads](../../../../../docs/domains/public-reading/conditional-reads.md).

- **Validator.** `ETag` is a **strong** tag: `"` + the first 128 bits of SHA-256 of the exact
  response body, as 32 lowercase hex digits + `"`. It covers every byte the client gets (title,
  byline, document, revision, order and membership). Responses are not content-coded; the tag is
  opaque and its derivation may change. No request header selects a variant, so there is no
  `Vary`.
- **Order.** The resource is resolved first: `404`, `503` and `500` are returned as usual whatever
  `If-None-Match` says. Only an existing representation is compared, never a guess.
- **`If-None-Match`.** Parsed as RFC 9110 list (`*`, or entity tags with optional `W/`, OWS and
  empty elements, several field lines) with weak comparison. A match, or `*`, is `304` with no
  content and the same `ETag` and `Cache-Control`; otherwise `200` with the body. A malformed field
  (unquoted tag, `*` inside a list, illegal byte), more than 32 tags or more than 4096 bytes is
  ignored: the answer is the full `200`, never a `304`.
- **Cache policy.** `200`/`304`: `Cache-Control: private, no-cache` — a browser may store the bytes
  but must revalidate before each reuse; no shared cache. Errors of these routes: `no-store`.
  Drafts and discussion stay `no-store` and have no validator.
- **Consistency.** Each response is read from one database snapshot and serialized once. The tag
  is computed from those bytes. A `304` still reads the snapshot and serializes the response body
  before comparing validators.
- **Withdrawal.** A request whose read starts after a withdrawal commits gets `404`, not `304`.
  Copies a client already received are not recalled by this endpoint.
- **Consumers.** The web app sends no `If-None-Match` itself and treats a raw `304` as an
  unexpected status; the browser's HTTP cache adds the validator and hands the application the
  stored `200`. A client that sends `If-None-Match` itself must handle `304`.

## Discussion (D2T-02b)

Two tiers: roots, and ONE flat list of replies per root. `reply_to` is context, never a third
level. New comments are **pending** until a moderator approves them through
[Comment moderation](#comment-moderation-d2t-02c). The initial status is decided at commit by
the versioned admission of #120; its only effective policy, `premoderation.v1`, always answers
`pending`, and `status` echoes the stored state rather than a constant. The policy and reason
codes are stored for audit and are not part of any response. Writes act for
the server-resolved principal (`401` without one), require the same `Origin` as other unsafe
methods, and never accept an actor, root, role or display name from the client. Every
discussion response carries `Cache-Control: no-store`, errors included: the composed read and the
overlay contain viewer-specific state, and the public projection has no validator yet, so no
cache may keep a body (or a `404`/`503`) past a removal, revocation or recovery.

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `GET /api/v1/works/{work_id}/discussion?cursor=&limit=` | `200` root page of a public work | `404`, `422` (`cursor`, `limit`, `query`), `503` | [discussion.get.json](fixtures/discussion.get.json) |
| `GET /api/v1/works/{work_id}/discussion/roots/{root_id}/replies?cursor=&limit=` | `200` replies of one root | `404`, `422`, `503` | [discussion.replies.json](fixtures/discussion.replies.json) |
| `GET /api/v1/works/{work_id}/discussion/public?cursor=&limit=` | `200` public projection of the root page (#120 DISC-02/03) | `404`, `422` (`cursor`, `limit`, `query`), `503` | [discussion.public.get.json](fixtures/discussion.public.get.json) |
| `GET /api/v1/works/{work_id}/discussion/public/comments/{comment_id}` | `200` one public thread with the linked comment in the root or reply preview, `no-store` | `404`, `503` | [Notifications Web targets](notifications.md#24-typed-target--chi-tiết-quyết-định-riêng-p-12a-p-14a) |
| `GET /api/v1/works/{work_id}/discussion/public/roots/{root_id}/replies?cursor=&limit=` | `200` public replies of one root | `404`, `422`, `503` | [discussion.public.replies.json](fixtures/discussion.public.replies.json) |
| `GET /api/v1/works/{work_id}/discussion/me?cursor=&limit=` or `?ids=` | `200` the viewer's private overlay (#120 DISC-02/03) | `401`, `404`, `422` (`cursor`, `limit`, `ids`, `query`), `503` | [list](fixtures/discussion.me.get.json), [exact](fixtures/discussion.me.ids.json) |
| `POST /api/v1/works/{work_id}/discussion/comments` | `201` new pending comment; `200` with `replayed: true` for a retry | `401`, `403` (`forbidden`, `principal_suspended`), `404`, `409` (`comments_closed`, `target_unavailable`), `422` (`body`, `command_key`, `target_id`, `idempotency_key_reused`), `503` | [request](fixtures/discussion.comment.submit.request.json), [response](fixtures/discussion.comment.submit.response.json) |
| `DELETE /api/v1/works/{work_id}/discussion/comments/{comment_id}` | `200` the writer removed their own comment (repeatable) | `401`, `403` (`forbidden`, `not_comment_writer`), `404`, `503` | [discussion.comment.remove.response.json](fixtures/discussion.comment.remove.response.json) |
| `PUT /api/v1/works/{work_id}/discussion/settings` | `200` the work's author opened/closed comments | `401`, `403`, `404`, `409` (`version_conflict`), `422`, `503` | [request](fixtures/discussion.settings.request.json), [response](fixtures/discussion.settings.response.json) |

- **Reading.** Anyone may read the discussion of a work with a current publication; otherwise
  `404`. Others see only approved comments. A signed-in writer also sees their own pending
  (`own_pending`) and rejected (`own_rejected`) comments. `can_remove` is true only on the
  viewer's own comments: the work's author gets no power over other people's comments.
  A hidden root that still has public replies is an `anchor` without text or author.
  `rejection_reason` is the moderator's reason and is non-null only on the viewer's own
  `own_rejected` comment; a comment removed by moderation disappears for everyone, its writer
  included (no notification exists yet).
  `reply_to` is `null` on roots; on replies it is `{"kind": "root"}`, a public
  `{"kind": "reply", "comment_id", "author_display_name"}`, or `{"kind": "unavailable"}` when the
  context was hidden or removed (never shown as “deleted by its writer”).
- **Public projection** (`…/discussion/public`, #120 DISC-02/03). The same public comments,
  anchors, `public_replies`, order, previews and `c1.` cursors as the composed read gives a guest,
  without any viewer field: no `visibility`, `can_remove`, `rejection_reason` or
  `viewer_is_work_author`. It resolves no actor, so an Identity outage or a stale session cookie
  never hides it, and a request that names a principal gets the same body as a guest. The server
  refuses to build it if a viewer fact reaches it (`500`, never a partial body). The composed
  `…/discussion` read is unchanged and still resolves the actor (`503` while Identity cannot
  answer).
- **Private overlay** (`…/discussion/me`, #120 DISC-02/03). Only the authenticated viewer's own
  comments of a public work; `401` for a guest before any input is checked; `404` like the other
  reads. Two forms, never mixed (`422 ids`):
  - `?cursor=&limit=`: the viewer's present, unpublished (`pending` or `rejected`) comments,
    oldest first, wherever they sit in the public lists — a root on a later page, or a reply
    under a root that is no longer listed (`placement.root_listed: false`). `limit` 1–50
    (default 20); `next_cursor` is an `o1.` cursor that no public list accepts, and vice versa.
  - `?ids=` 1–20 comma-separated comment IDs (duplicates count once): the current `status`
    (`pending`, `approved`, `rejected`, `removed`) of those the viewer wrote in this work, read
    from the comment row at this request — not from a submit receipt. Other people's or unknown
    IDs are omitted, indistinguishable from each other. `next_cursor` is `null`.

  Each item: `status`, `body` (`null` once removed), `created_at`, `placement`
  (`{"kind": "root"}` or `{"kind": "reply", "root_id", "root_listed", "reply_to"}` with the same
  `reply_to` rules as above), `rejection_reason` (only while `rejected`) and `can_remove`
  (while present). A root's text or writer is never part of the overlay. A client composes
  overlay and public lists by `comment_id`: an approved comment leaves the overlay list and
  appears once in the public list. Drop the overlay on sign-out or actor change and ignore late
  answers of an earlier actor; an overlay error is not a lost comment.
- **Paging.** Roots and replies are ordered `created_at ASC, comment_id ASC`. `limit` is 1–50
  (default 20). Cursors are opaque; pass `next_cursor` back unchanged. Each root previews up to
  three replies; `preview_next_cursor` continues that root's replies endpoint after the preview.
  Paging is not a snapshot: a comment approved later can appear before an issued cursor.
  A cursor is accepted only exactly as issued: at most 56 bytes, the list's own prefix (`c1.`
  thread lists, `o1.` overlay) and the canonical spelling (no `+`, leading zeros, `-0` or
  upper-case hex); anything else is `422 cursor`, never clamped or ignored. A repeated query
  parameter is `422 query`. A cursor is a position, not a permission: every page re-applies its
  visibility and viewer filters.
- **Submitting.** `target_id` is `null` for a root, or a root/reply ID of the same work to reply.
  `command_key` (8–128 of `A-Z a-z 0-9 - _`) is the idempotency key, scoped to the actor: after a
  timeout, retry with the **same** key and body; the same key with a different payload is
  `422 idempotency_key_reused`. `body` is NFC-normalized, trimmed, at most 4000 characters and
  200 lines; emoji are kept; control and bidi override characters are refused. A malformed
  `target_id` is `422`, a missing, foreign or non-public target is `409 target_unavailable`.
- **Removing.** Only a comment's writer removes it; the text is deleted. For a comment the actor
  can see but did not write the answer is `403 not_comment_writer`; for one they cannot see,
  `404`. Repeating a removal returns `200` again.
- **Settings.** Only the work's author changes `comments_open`; anyone else gets `404`.
  `comments_open` is the desired state and `expected_generation` the generation the client last
  saw; the generation is compared first, so a stale tab cannot undo a newer choice:
  - `expected_generation` equal to the stored one: **accepted**, `200` with `generation` + 1,
    also when `comments_open` already holds. That advance fences every older request still in
    flight (a request for the current state is a real intent, not a no-op).
  - another generation and `comments_open` already holds: `200` with the stored settings,
    nothing written (a retry after a lost response, or a duplicate).
  - another generation and the other state: `409 version_conflict` with the stored generation in
    `current_version`; nothing written. Show the stored state; never resend the old intent.

  Closing stops new comments and replies; approved comments stay readable. Comments start open
  on a public work.
- **Not provided:** editing (blocked by D-08), reports, appeals, reactions, ranking,
  notifications or rate limits.

## Work moderation (#159)

The paths for work review below are mounted under Product (`/api/v1`) for explicit V1 Moderator appointments, and under Staff (`/api/v1/staff`) for active admin seats. Takeover, directory management
and automation are Staff-only. The [route inventory](../../../../../docs/domains/moderation/staff-router.md)
covers both entrances, callers and rollback.

The operator appoints a principal across Works and Comments for a fixed or unlimited term.
Historical groups and single-domain grants remain available for Staff audit. Every command runs in one transaction behind the standing fence and is audited; every
response is `no-store`. A reviewer never reads or takes a case on their own work (`403` code
`recused`). Details and lock order: [moderation runtime](../../../../../docs/domains/moderation/implementation.md).

Theo [MOD-17](../../../../../docs/domains/moderation/README.md#mod-17), ca chờ mức `admin` chỉ
hiện trên Staff với ghế Admin hợp lệ. Product lọc trước khi phân trang. Đọc trực tiếp, đọc ảnh,
ghi lệnh và mở can thiệp vào bản chờ này đều trả cùng `404` như ID không tồn tại.
Moderator vẫn có thể mở can thiệp để thu hồi đúng bản đang công khai. Nếu mức có hiệu lực
là `admin`, kết luận duy nhất Moderator được phép ghi là `rejected` có lý do.
Product trả `review_level` của bản đang công khai theo mức riêng của bản đó, không theo mức mà
một bản nộp sau đã nâng. Staff luôn nhận mức có hiệu lực của tác phẩm.

Tóm tắt và [chi tiết ca](fixtures/moderation.work_case.detail.json) ở cả hai cửa có thêm
`review_level` (`automatic`, `moderator`, `admin`) và `author_kind` (`member`, `bot`).
Máy khách cũ bỏ qua hai trường này. Máy khách mới coi trường thiếu là chưa biết và luôn
để máy chủ kiểm quyền.

Riêng Staff có thêm `author_standing` (`active`, `suspended`) trong
[tóm tắt](fixtures/staff.moderation.works.page.json) và
[chi tiết ca](fixtures/staff.moderation.work_case.detail.json). Product không có trường này, và không cửa nào
trả lý do đình chỉ. Khi tác giả là bot đang bị đình chỉ, `verdict: approved` nhận
[`409 author_suspended`](fixtures/error.author_suspended.json) ở cả hai cửa và không ghi gì. Sửa quyết định sang
Duyệt và kết luận phản đối theo hướng công khai cũng vậy. Từ chối và thu hồi vẫn chạy.

| Method and path | Who | Success | Errors |
| --- | --- | --- | --- |
| `GET /api/v1/moderation/works/queue` | Product Moderator or Staff admin | `200` open cases the caller may review | `401`, `403` |
| `GET /api/v1/moderation/works/cases/{case_id}` | same | `200` case, notes and the exact submitted snapshot (`content_digest`, `title`, `document`) plus caller-scoped `viewer_is_admin` | `401`, `403` (`recused`, `not_authorized`), `404` |
| `POST /api/v1/moderation/works/{work_id}/revisions/{revision_id}/cases` | authority on the work | `201` `{case_id, version: 1}` intervention case at the current decision version (MOD-13) | `401`, `403`, `404`, `409` `case_already_open` |
| `POST …/cases/{case_id}/claim` · `release` · `escalate` `{expected_version}` | claimant rules of `ReviewCase` | `200` `{status, version}` | `401`, `403` (`not_claimant`, `escalated_to_admin`, authority codes), `404`, `409` (`case_version_stale`, `already_claimed`, `case_closed`) |
| `POST …/cases/{case_id}/note` `{expected_version, note}` | claimant or admin | `200`; the note is stored only with the version change | same |
| `POST /api/v1/staff/moderation/works/cases/{case_id}/takeover` `{expected_version, reason}` | admin | `200` | same, `422` |
| `POST …/cases/{case_id}/conclude` `{expected_version, verdict: approved\|rejected, reason}` | claimant | `200` `{status, verdict}`; decision, history, pointer and jobs in one commit | same, `403` `insufficient_review_level` when a Moderator approves at level `admin`, `409` `stale_decision`; a claimant who lost every basis gets `403` and the case returns to the queue |
| `GET /api/v1/staff/moderation/grants` · `POST` `{grantee_kind, grantee_id, capability, scope_kind, scope_work_id?, expires_at?}` | admin | `200` list · single-domain creation returns `422` | `401`, `403`, `409`, `422` |
| `POST /api/v1/staff/moderation/grants/{grant_id}/revoke` | admin | `204`; claims resting on it are revalidated in the same commit | `401`, `403`, `404`, `409` |
| `POST /api/v1/staff/moderation/groups` `{name}` · `POST …/groups/{group_id}/members` `{principal_id}` · `DELETE …/members/{principal_id}` | admin | `201` `{group_id}` · `204` · `204` (removed member's claims revalidated) | `401`, `403`, `404`, `409`, `422` |
| `GET /api/v1/staff/moderation/automation` · `POST …/automation/mode` | Staff Admin | `200` [automation state](fixtures/staff.automation.response.json). | `401`, `403`, `409 automation_version_stale`, `422` |
| `GET /api/v1/staff/system/audit` | Staff Admin | `200` [audit page](fixtures/staff.system.audit.json). | `401`, `403`, `422`, `503` |
| `GET /api/v1/staff/system/status` | Staff Admin | `200` [safe system status](fixtures/staff.system.status.json). | `401`, `403`, `503` |
| `GET /api/v1/staff/analytics/overview?period=today\|7d\|30d` | Staff Admin | `200` [analytics overview](fixtures/staff.analytics.overview.json), `no-store`; mỗi số có đúng một trạng thái, chỉ `observed`/`partial`/`stale` mang giá trị. | `401`, `403`, `422` (kỳ ngoài allowlist hoặc tham số khác), `503` |

### Thống kê Staff (#1029)

`GET /api/v1/staff/analytics/overview` trả `vink.staff.analytics.v1.Overview` (JSON tương thích cùng giá trị). Query chỉ nhận `period=today`, `7d` hoặc `30d`; thiếu, sai hay thêm tham số khác (ID tác phẩm, người đọc, định dạng xuất) đều là `422 validation_failed`. Không có export hay drill-down.

- Mỗi số (`Count`, `Rate`, `Table`) mang một `Status`: `observed`, `partial`, `stale`, `not_collected`, `suppressed`, `unavailable`, `disabled`, `not_implemented`. Chỉ ba trạng thái đầu có giá trị; số thiếu, bị ẩn hay lỗi không bao giờ là 0. `reason` là tập hữu hạn (`source_timeout`, `source_lock`, `source_storage`, `read_timeout`, `read_failed`, `read_capacity`, `inconsistent`, `serving_disabled`, `job_disabled`, `not_computed`, `collection_disabled`), không phải thông điệp lỗi. `not_computed` (#1031): lượt tổng hợp gần nhất chưa tính cửa sổ của kỳ này. `collection_disabled` (#1035): App đang tắt thu mẫu tìm kiếm.
- Ngày là ngày Việt Nam `YYYY-MM-DD`; `as_of`, `coverage_from`, `covered_from`, `covered_until` là RFC 3339 UTC, khoảng phủ nửa mở `[covered_from, covered_until)`. Response không có giờ tạo.
- `views.days` hiện đủ mọi ngày hoặc ẩn (`suppressed`) mọi ngày khi có ngày dưới ngưỡng ANL-03; tổng vẫn hiện nếu qua ngưỡng.
- `change` giữ chênh lệch tuyệt đối và tử/mẫu của tỷ lệ, không làm tròn; `comparison` nói vì sao không so (`provisional`, `suppressed`, `unavailable`, `current_incomplete`, `previous_incomplete`).
- Khối lượt xem toàn site đọc rollup của #1028 và đã qua luật công bố của #1027; tài khoản mới đọc từ nguồn riêng `identity_accounts` (#1034).
- `views.by_form` và `views.by_theme` (#1031) là `Table` có `groups`: mỗi `GroupRow` có `kind` (`tag`, `unclassified`, `hidden`), `tag_id` và `label` khi `kind = tag`, và một `Count` lượt xem có chênh lệch khi nhóm hiện ở cả hai kỳ. Bảng nhóm chính cộng lại đúng tổng site: các nhóm dưới ngưỡng gộp thành một hàng `hidden`, không có chênh lệch. Bảng chủ đề gốc chồng nhau, không có hàng `hidden` và không cộng được. Hàng xếp theo lượt giảm dần, hòa theo slug; `hidden` luôn cuối. Bảng không có hàng khi `Status` không cho số; nhóm mâu thuẫn với tổng site là `unavailable` (`inconsistent`).
- `content` (#1031): `new_works`, `new_authors` (số toàn site, không ẩn), `old_works_viewed`, `old_works_views` (tác phẩm công khai lần đầu từ 90 ngày trước đầu kỳ trở về trước, ẩn khi tập đó hoặc phần còn lại dưới ngưỡng) và `excluded_works` (thêm field 5): số tác phẩm mốc công khai không chính xác (`legacy`, `unknown`) có thể rơi vào kỳ nên không tính là mới; không có `change`. `traffic.dashboard_url` là cấu hình server (`VINK_STAFF_ANALYTICS_TRAFFIC_URL`), không phải số nên không có trạng thái.
- `responses` (#1032) có nguồn riêng (`analytics_source_state.source = 'responses'`): `top_endorsed` và `top_commented` là `Table` có `top` (thêm field 3): tối đa 10 `TopRow` gồm `rank`, `work_id`, `title` (tiêu đề công khai hiện hành), `value` (Thấm trên revision đang công khai, hoặc nhận xét gốc + phản hồi công khai) và, chỉ ở `top_commented`, `root_comments`/`replies`. Hàng xếp theo `value` giảm dần, hòa theo `work_id`; không có lượt xem, tác giả, người Thấm hay nhận xét. Bảng Top là số hiện tại tại watermark: giống nhau ở mọi kỳ, không có `change`; `partial` không có khoảng phủ khi ứng viên của job cạn trước khi đủ 10 tác phẩm còn đủ điều kiện. Danh sách rỗng ở trạng thái `observed` là “chưa tác phẩm nào có”. `root_comments`/`replies` đếm nhận xét tạo trong kỳ còn công khai tới nay, có `change`; số toàn site không ẩn.
- `members` (#1033) có nguồn riêng (`analytics_source_state.source = 'contributors'`): `contributors_day`/`_week`/`_month` là số người khác nhau đóng góp nội dung công khai (lần công khai đầu `exact` hoặc nhận xét, phản hồi còn công khai) trong cửa sổ 1/7/30 ngày kết thúc ở ngày cuối của kỳ (hôm nay: tới watermark); không ẩn, không có `change`. `return_day_1`/`_7`/`_30` là `Rate`: tử là số người-ngày quay lại đúng ngày D + n, mẫu là số người-ngày của các cohort D có ngày D + n thuộc kỳ. Mẫu dưới 10 người, hoặc phần của kỳ 7 ngày làm lộ phần còn lại của kỳ 30 ngày, là `suppressed`; mẫu 0 là `observed` 0/0; cohort cũ hơn 35 ngày giữ theo người không đọc được nên tỷ lệ là `partial` từ ngày quay lại đầu tiên còn phủ; hôm nay chưa có ngày quay lại nào đã kết thúc nên là `not_collected`. `new_accounts` đếm đăng ký theo ngày Việt Nam, gồm cả tài khoản về sau bị vô hiệu hóa hoặc xóa. So sánh với kỳ liền trước, trừ hôm nay. Lỗi RPC ở lượt gần nhất cho `unavailable` với lý do `identity_unavailable`, giữ mốc thành công trước đó. Không cộng với người đóng góp.
- `search` (#1035) có nguồn riêng (`analytics_search_state`, do `vink-app serve` ghi): `empty_results` là `Rate` trang đầu rỗng trên số mẫu quan sát được (mỗi mẫu là một lần `GET /api/v1/works` trang đầu thành công có `q`, tại origin); `dropped_samples` là số mẫu bị bỏ vì bộ đếm đầy, không gộp vào tỷ lệ; `groups` (thêm field 3) là các `SearchGroup` có `tag_id`, `label` và `Rate` riêng, chỉ nhóm có từ 20 mẫu, nhiều mẫu trước, hòa theo `tag_id`. Nhóm là tag lọc của request (chủ đề con tính dưới chủ đề gốc); một request lọc nhiều nhóm tính ở mỗi nhóm nên các hàng không cộng thành tổng. Kỳ chạm khoảng thiếu phủ (tiến trình dừng trước flush cuối, hoặc thu mẫu đang tắt) là `partial` không khoảng phủ. Search không có `change`; không có từ khóa, hash, URL hay Referer ở bất kỳ đâu.
- Lỗi quyền chặn cả response. Đã qua quyền thì lỗi một nguồn chỉ đổi khối của nó; response vẫn `200`.

### Trạng thái kiểm duyệt và hệ thống Staff

Lệnh thay trạng thái cần `expected_version`, lý do và đúng một trường. `mode` nhận
`paused` hoặc `enabled`. `work_review_policy` nhận `ai`, `human` hoặc `hybrid`. Pause
dùng phiên Staff hiện hành và không cần xác thực lại. Resume và chọn AI/Hybrid yêu cầu đăng nhập
đủ hai yếu tố trong 5 phút. Chuyển Human hoặc Pause mở hàng chờ người cho các job chưa quyết định.
Một thao tác thay đổi không làm chạy lại job đã chuyển.

`evaluator_readiness` nhận `not_configured`, `mock_#536` hoặc `openai_moderation_unqualified`
(OpenAI omni-moderation do operator bật, chưa đạt MOD-06). `qualified_#182` dành cho evaluator đã
đạt MOD-06. `work_routing` nhận `scripted_mock`, `openai_moderation` hoặc `human_queue`. Comments V1 duyệt thủ công và hậu kiểm.

Audit mới nhất trước, với khóa phụ ổn định cho sự kiện trùng thời điểm. Query nhận `actor`
(UUID principal), `action_kind`, `target_type`, `from` (gồm) và `until` (không gồm)
theo RFC 3339 với tối đa 6 chữ số thập phân, `limit` (mặc định 50, tối đa 100), `cursor`.
Giữ nguyên bộ lọc và limit khi gửi `next_cursor` của trang trước. `null` báo hết trang.
Cursor theo người đọc và truy vấn, có thể bị từ chối với `422` khi dùng sai truy vấn.
`target_type` gồm `grant`, `group`, `seat`, `automation`, `work_revision`, `appeal`, `comment`.
Các hành động gồm `grant_created`, `grant_revoked`, `group_created`, `group_member_added`,
`group_member_removed`, `moderator_appointed`, `moderator_renewed`, `moderator_revoked`,
`seat_added`, `seat_removed`, `automation_paused`, `automation_resumed`, `work_policy_changed`,
`work_approved`, `work_rejected`, `work_escalated`, `appeal_filed`, `appeal_closed`,
`appeal_upheld`, `appeal_reversed`, `unpublish`, `correction`, `comment_approved`,
`comment_rejected`, `comment_removed`, `hide` và `restore`.
Các sự kiện CLI hoặc lịch sử thiếu actor Staff có `actor_id: null`. Audit chỉ trả ID, thời điểm,
loại hành động và kết quả theo tập giá trị của nghiệp vụ. Lý do tự do, nội dung bài,
token, cookie, OTP và nhãn operator đều vắng khỏi phản hồi.

Status trả automation, số delivery ở trạng thái `dead` từ hai outbox của App (discussion và
notifications) và trạng thái cấu hình cho phép đăng nhập Staff kèm số giây xác thực lại.
Evaluator readiness là cấu hình của App, không phải phép đo worker đang sống.
Cả hai route đọc cùng bề mặt Staff có `Cache-Control: no-store`.

### Work/appeal queue continuation (#205)

- `GET /api/v1/moderation/works/queue/page`, bản Staff `GET /api/v1/staff/moderation/works/queue/page` và `GET /api/v1/staff/moderation/appeals/page`
  trả `{items, next_cursor, authority_key}`. Query chung: `limit` (mặc định 50, 1–100) và `cursor`.
  Riêng hai route Staff tác phẩm (`queue` và `queue/page`) nhận thêm `review_level` (`admin` | `moderator`;
  `admin` gồm cả ca `state = escalated` của bot và thành viên, `moderator` gồm phần còn lại) và `author_kind`
  (`bot` | `member`). Hai bộ lọc chạy trước `LIMIT + 1` và gắn vào dấu vân `cursor`/`authority_key` khi có mặt
  (bỏ cả hai tham số sẽ giữ nguyên `cursor` và `authority_key` v1). Đổi bộ lọc phải bắt đầu lại từ trang đầu;
  dùng lại cursor sang bộ lọc khác trả `422` (`field: cursor`). Product và Appeals từ chối hai tham số này
  với `422` (`field: query`). Giá trị lọc sai/rỗng trả `422` đúng `field` (`review_level` hoặc `author_kind`).
  `next_cursor: null` chỉ có nghĩa hết trang sau response 200. Không có total.
- Từ #1283, hàng chờ tác phẩm của Staff có phạm vi cursor và `authority_key` riêng. Staff
  nhận `422` cho cursor cũ và cần tải lại từ đầu. Product vẫn nhận cursor v1 kể cả khi ca
  đánh dấu vị trí vừa lên mức Admin.
- Cursor v1 hex chính tắc, ràng buộc actor + loại queue + limit + thứ tự cố định
  `created_at ASC, id ASC`; chỉ chứa vị trí của mục cuối được phép trả về. Không chứa lookahead
  bị từ chối. Không phải chữ ký hay quyền; sửa vị trí không bỏ được bất kỳ kiểm tra quyền nào.
- Query lạ/trùng/malformed UTF-8/percent: `422 validation_failed`, field `query`;
  limit sai: field `limit`; cursor sai version/actor/endpoint/limit: field `cursor`.
  Lỗi không echo cursor. Success/error đều `no-store`.
- Quyền/admin/standing/nhóm/expiry và rows cùng một repeatable-read snapshot mỗi request;
  recusal và public-active lọc trước LIMIT + 1. Queue sống, không snapshot quyền xuyên trang.
  Anchor đã đóng không chặn đi tiếp. Refresh bắt đầu chuỗi mới; detail/command kiểm quyền riêng.
- `authority_key` là fingerprint opaque của phạm vi quyền hiệu lực, không phải grant. Khi đổi
  (kể cả 200 sau mất một phần grant), Web bỏ chuỗi cũ và bắt đầu lại. Không suy diễn total hay ID từ key.
- Tương thích dạng body: route array `/moderation/works/queue` (cả hai cửa) và `/staff/moderation/appeals` vẫn
  nhận cùng query, nay hữu hạn 50/100 và gửi `Link: <...>; rel="next"` nếu còn trang.
  Web mới chỉ dùng `/page`; client cũ vẫn parse được array, cần theo Link để duyệt hết.
  Bundle Web trước #205 bỏ qua Link, nên chỉ hiển thị trang đầu (tối đa 50), không thể duyệt hết
  queue lớn. Đây không phải tương thích chức năng đầy đủ giữa hai phiên bản. Rollout phải có
  server `/page` và migration trước bundle mới, rồi yêu cầu tải lại các tab kiểm duyệt cũ trước
  khi tiếp tục duyệt; nếu cần giữ nguyên tab cũ thì chưa đáp ứng điều kiện rollout.
  Không silently fallback từ lỗi `/page` sang empty hay route cũ.
- Fixtures: [trang tác phẩm](fixtures/moderation.works.page.json),
  [trang cuối](fixtures/moderation.works.end.json), [rỗng](fixtures/moderation.queue.empty.json),
  [phản đối](fixtures/moderation.appeals.page.json). Author appeal history `/works/{id}/appeals`
  và revision history giữ contract riêng, chưa được phân trang trong #205.

## Comment moderation (D2T-02c)

Product requires a live V1 appointment. Staff requires an active admin seat.
Work ownership conveys no moderation authority. Each queue read checks the appointment, expiry and
standing in its snapshot. Each decision resolves against locked authority rows and checks standing
and expiry after waiting on the comment and principal locks. A moderator recuses from comments
they wrote and comments on works they own (`403 moderator_recused`). Missing Product authority
returns `403 not_moderator`. An authorized reviewer receives `404` for a missing comment ID.
Both routes send `Cache-Control: no-store`. Staff has the same two
operations at `/api/v1/staff/moderation/comments…` and uses the live seat.

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `GET /api/v1/moderation/comments?cursor=&limit=` | `200` pending comments in the caller's scope (excluding recused items), oldest first, with `pending_total` | `401`, `403` (`not_moderator`, `principal_suspended`), `422`, `503` | [moderation.queue.json](fixtures/moderation.queue.json) |
| `POST /api/v1/moderation/comments/{comment_id}/decisions` | `200` the comment's updated review state | `401`, `403` (`forbidden`, `not_moderator`, `moderator_recused`, `principal_suspended`), `404`, `409` (`version_conflict`, `comment_removed`), `422` (`expected_version`, `reason`, `body`), `503` | [request](fixtures/moderation.decision.request.json), [response](fixtures/moderation.decision.response.json) |

- `action` is `approve`, `reject` or `remove`. `reason` (1–500 characters, NFC, newlines
  allowed) is **required** for `reject` and `remove` and is what the writer reads (MOD-04).
- `expected_version` is the queue item's `version`. Another decision since then is
  `409 version_conflict` with `current_version`; repeating the current review decision still commits
  an audit entry and increments `version` by 1 (`200`). A removed comment accepts no decision
  (`409 comment_removed`): removal is terminal.
- `can_decide` is `true` for every item returned by the queue, because out-of-scope works and
  recused comments (comments written by the moderator or on works they own) are filtered before
  `pending_total` and pagination. A cursor sets the starting position in the current authorized
  scope. `work_title` is the current public snapshot's title, or `null`
  when the work is not publicly served (private, author-hidden, or review-withdrawn).
- Every decision is recorded append-only with the moderator, the verified authority provenance
  (`legacy_grant` with `grant_id`, `governance_grant` with `governance_grant_id`, or `admin`), and
  the reason. **Not provided:** reports, comment cases/appeals, hide/restore, reopening a removed
  comment, queue age alerts.

## Literary endorsement (LVE #73)

One positive signal per actor and target: “Đánh giá cao” on one published **revision** of a work,
“Hữu ích” on a root comment or a flat reply. Semantics are owned by the
[decision record](../../../../../docs/domains/literary-endorsement/architecture.md) (`decide_endorsement`),
data flow and operations by [the runtime guide](../../../../../docs/domains/literary-endorsement/implementation.md).
Every endorsement response, success or error, carries `Cache-Control: no-store`. Writes act for
the server-resolved principal (`401` without one, so production answers `401` until D-05), need
the same `Origin` as other unsafe methods, and never accept an actor, count, role, root or work
from the body: unknown fields are `422`.

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `GET /api/v1/works/{work_id}/endorsements?comment_ids=` | `200` public summaries of the current revision and of the listed comments | `404`, `422` (`comment_ids`, `query`), `503` | [endorsements.get.json](fixtures/endorsements.get.json) |
| `GET /api/v1/works/{work_id}/endorsements/me?comment_ids=` | `200` the actor's own states | `401`, `404`, `422`, `503` | [endorsements.me.get.json](fixtures/endorsements.me.get.json) |
| `PUT /api/v1/works/{work_id}/endorsement/me` | `200` accepted or replayed | `401`, `403` (`forbidden`, `self_endorsement`, `endorsement_not_permitted`), `404`, `409` (`version_conflict`, `revision_changed`), `422` (incl. `idempotency_key_reused`), `503`, `500` | [request](fixtures/endorsement.work.put.request.json), [response](fixtures/endorsement.work.put.response.json) |
| `PUT /api/v1/works/{work_id}/discussion/comments/{comment_id}/endorsement/me` | `200` accepted or replayed | `401`, `403`, `404`, `409` (`version_conflict`), `422`, `503`, `500` | [request](fixtures/endorsement.comment.put.request.json), [response](fixtures/endorsement.comment.put.response.json) |

- **Command.** `endorsed` is the desired selection; `expected_order` the `order` the client last
  saw for that target (`1` before any action); `command_key` a UUID the client chooses, scoped to
  the actor across **all** targets. A work command also names `revision_id`, the revision the page
  rendered: each revision is its own target, and the server checks it belongs to the work.
- **Outcomes.**
  - `expected_order` equal to the stored order and the target eligible: **accepted** (`outcome:
    "accepted"`), `order` + 1 — also when the selection already held (that advance fences every
    older command). `version` + 1 only when `selected` changes.
  - The same `command_key` and the same body again (a retry after a lost response): `200`
    `outcome: "replayed"`, nothing written. `committed` is what that command committed (history);
    `endorsement` is the **current** state — show that one.
  - The same key with another body: `422 idempotency_key_reused` (`field: command_key`).
  - Another order: `409 version_conflict` with `current_version` (the current order) and
    `endorsement` (the current state). Show it; never resend the old intent with the new order.
  - Selecting a revision that is no longer the public one: `409 revision_changed` with
    `current_revision_id`. Nothing written; that revision's selections stay stored, uncounted.
  - `403 self_endorsement`: the work's author selecting their work, or a writer their comment.
    `403 endorsement_not_permitted`: the actor has no current capability (no such mechanism exists
    yet besides having a principal).
  - `404`: missing, of another work, or not visible (draft, withdrawn, pending, rejected, removed,
    hidden root) — except **removing the actor's own retained record**, which stays possible while
    the target is hidden or withdrawn (no count is returned then). Replies under a hidden root stay
    selectable while they are public. Closing comments does not affect endorsements.
- **Result.** `work_id`, `revision_id` (works) or `comment_id` name the target; `endorsement` is
  `{selected, version, order}`; `summary` is the target's public count read in the same transaction
  (`unavailable` when the target is hidden). A client applies a result only when its `order` is
  greater than the one it shows for that (session, target), so a late answer never moves the UI back.
- **Ordering scope.** The order serializes one actor's commands on one target; the key namespace
  is the actor's. Nothing orders different targets or actors, and two devices of one actor are not
  told which intent was “last”: the first accepted at an order wins, the other gets `409`.
- **Reads.** `comment_ids` is a comma-separated list of comment IDs of that work, at most 100
  (duplicates count; each distinct ID is answered once, in request order). Unknown query parameters
  are `422`. A work that is not public is `404` for both reads. `work` describes the **current**
  publication's revision (`revision_id`). A missing, foreign or hidden comment is `{"status":
  "unavailable", "count": null}` in summaries and `{"state": "unavailable", "version": null,
  "order": null}` in own state: never zero, never a stored token. Own state is `not_selected` with
  version/order `1` before any action, `401` for a guest. `can_endorse`/`blocked_reason`
  (`own_content`, `not_permitted`) are advisory: each write decides again on the facts it locks.
  Summaries never resolve the actor, so an identity outage cannot hide them. Each read is one
  snapshot; summaries and own state are separate snapshots.
- **Not provided:** voter lists or attribution, ranking by endorsements, counts on the works list
  or the publication read (READ-01 bodies and validators are unchanged), reasons or facets, rate
  limits, receipt expiry.
  *(R3 update #305/#345: runtime above remains unchanged today; the proposed public paginated
  “Thấm” list for works is specified in [notifications.md](notifications.md) and
  `LVE-PR-02-03-CHOICE-12@r2` (`PENDING`), while comment “Hữu ích” stays excluded from Epic #305.)*

## Work tags (TAG-PR-03)

Semantics are owned by the [decision record](../../../../../docs/domains/discovery/taxonomy.md)
(`decide_tag_change`, `rank_matches`, `resolve_slug`); choices, data flow and the operator runbook by
[the API guide](../../../../../docs/domains/discovery/taxonomy-api.md). A tag describes a work: one
optional **form** (`facet: "form"`, dạng bài) and up to three distinct **themes** (`"theme"`, chủ
đề) chosen from a curated catalog. Labels keep case and Vietnamese marks; `slug` is lowercase with
marks kept (`ký-ức`), never reassigned; accent folding only finds candidates (`ma`, `má`, `mà` are
three tags). Every response of these routes, success or error, carries `Cache-Control: no-store`.

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `GET /api/v1/tags?facet=&parent=&cursor=` | `200` one page of active forms and root themes (default) or of the children of one active root (`parent`), forms first, then by accent-folded label; at most 200 (`truncated: true` and `next_cursor` when more exist) | `404` (`parent` names no active root), `422` (`facet`, `parent`, `cursor`, `query`), `503` | [tags.list.json](fixtures/tags.list.json), [branch page](fixtures/tags.list.children.json) |
| `GET /api/v1/tags/suggestions?q=&facet=&limit=&parent=` | `200` ranked suggestions of active forms and root themes (default) or of one branch (`parent`) for `q` | `404` (`parent`), `422` (`q`, `facet`, `limit`, `parent`, `query`), `503` | [tags.suggestions.json](fixtures/tags.suggestions.json) |
| `GET /api/v1/tags/slugs/{slug}` | `200` what the slug names: `canonical`, `redirect` or `retired` | `404`, `503` | [redirect](fixtures/tag.resolve.redirect.json), [retired](fixtures/tag.resolve.retired.json), [child](fixtures/tag.resolve.child.json) |
| `GET /api/v1/drafts/{work_id}/tags` | `200` the actor's draft tags with `version` | `401`, `404`, `503` | [draft.tags.get.json](fixtures/draft.tags.get.json) |
| `PUT /api/v1/drafts/{work_id}/tags` | `200` new `version` and the saved identities | `401`, `403` (`forbidden`, `principal_suspended`), `404`, `409` (`version_conflict`, `tag_retired`), `422` (`validation_failed`, `unknown_tag`, `wrong_facet`, `too_many_themes`), `503` | [request](fixtures/draft.tags.put.request.json), [response](fixtures/draft.tags.put.response.json) |

- **A tag.** `{tag_id, facet, label, slug, description, status, successor, parent}`. `status` is
  `active` (selectable) or `retired` (kept where it already is, never added); `successor` is
  `{tag_id, label, slug}` of the curator's hint on a retired tag, or `null`. `description` is the
  curator's one-paragraph note or `null`. `parent` (additive, Taxonomy V2 #736) is
  `{tag_id, label, slug}` of the root theme a child theme sits under, given where the answer knows
  it (branch pages and lookups, slug resolution), otherwise `null`. A tag merged into another one
  (Q21) never appears in a list; on a draft it answers `retired` with its merge target as
  `successor`.
- **Theme tree (Taxonomy V2, #736).** A theme is a root or the child of exactly one root; forms
  are flat. Authors choose forms and roots only: the default list, the desk's `facet=theme` list
  and default suggestions never contain a child, and a child sent in `themes` is
  `422 wrong_facet`. Children are attached by operators to one public revision; this contract
  serves them only through `parent` reads (public projection: #737).
- **Catalog reads are public.** They never resolve an actor, so an Identity outage does not affect
  them; a database outage is `503`, never an empty list. Only active tags are listed or suggested;
  aliases, former names, retired tags, audit and usage counts are never listed. Unknown query
  parameters are `422` (`field: query`).
- **Branches and pages.** `parent` is a slug (canonical, alias, former name or merged) of an active
  root theme; it resolves to that root, whose active children are listed. A slug naming nothing, a
  retired tag, a form or a child is `404`; `facet=form` with `parent` is `422 facet`. A page holds
  at most 200 tags; `next_cursor` (opaque) continues the same list, `null` marks the end of the
  data (a backend failure is never an empty page: `503`). A cursor from another list or a malformed
  one is `422 cursor`. `truncated` keeps its V1 meaning ("more follow").
- **Suggestions.** `q` is required: 1–40 characters after NFC with at least one letter or digit.
  `limit` is 1–10 (default 10); `facet` is `form` or `theme`. `query` echoes `q`, so a client drops
  answers to an older input. `match` is `exact` (same slug: same letters and marks, any case or
  NFC/NFD), `folded` (same accent-folded key, e.g. `ma` for `má`) or `prefix` (the folded query
  starts the name or one of its words). `via_alias` is the alias spelling that matched (`Hồi ức`
  for `Ký ức`), or `null`; the suggestion is always the canonical tag, once.
- **Slugs.** The path segment is percent-decoded and normalized (NFD and uppercase spell the same
  slug); a malformed slug is `404`. `canonical`: the tag's own slug. `redirect`: an alias or a
  former name (after a rename) of an active tag; use `tag.slug` from now on. `retired`: any slug of
  a retired tag, with `tag.successor` when the curator named one. Any slug of a merged tag (also
  through a chain of merges) answers with where the chain ends: `redirect` to it when active,
  `retired` (with that tag's own hint) when it was retired. A child carries `tag.parent`, so a deep
  link can open its branch. Unknown: `404`.
- **Draft tags are private** and act for the server-resolved principal (`401` without one; production
  answers `401` until D-05). Another owner's work and a missing work are both `404`. They have their
  own `version`, separate from the draft text's: `PUT /api/v1/drafts/{work_id}` neither carries nor
  clears tags, and a tag save does not change the text version. Saving tags publishes nothing: the
  public reads above and `GET …/publication` are unchanged.
- **Saving.** The body is the whole desired state and **every field is required**:
  `{"expected_version", "form", "themes"}`. `form` is a form tag ID or `null` (clears it); `themes`
  is a list of theme tag IDs (`[]` clears them), at most 6 references, deduplicated in first-seen
  order, at most 3 distinct. An omitted field, an unknown field (`actor_id`, `owner_id`…) or a
  malformed body is `422 validation_failed` (`field: body`), so a client that does not know a field
  cannot clear it by omission. A malformed ID is `422` with `field: form` or `themes`.
- **Outcomes.**
  - `expected_version` equal to the stored one and every tag admissible: **accepted**, `200` with
    `version` + 1 and the saved `form`/`themes` IDs — also when nothing changed (`changed: false`):
    that advance fences every older request still in flight.
  - Another version: `409 version_conflict` with `current_version` and `tags` (`{form, themes}`, the
    stored IDs); nothing written. If `tags` equal what the client wanted, its desired state holds:
    adopt `current_version` (this is how a lost acknowledgement is reconciled; it does not say
    which request committed). Otherwise show the stored tags; never resend the old intent with the
    new version.
  - `422 unknown_tag` (“chưa có thẻ này”; no proposal exists), `422 wrong_facet` (a theme as `form`
    or a form in `themes`), `409 tag_retired` (`successor_id` when hinted; a retired tag already on
    the draft may stay, never be added) and `422 too_many_themes`. `field` names `form` or `themes`
    and `tag_id` the refused tag. Nothing is written.
  - `403 principal_suspended`: the author was suspended before the save committed.
- **Not provided:** catalog writes and per-revision overrides over HTTP (the operator command
  `vink-app tag …` is the only entrypoint), tag proposals by authors, validators/`304` for
  catalog reads, rate limits. Discovery
  by tag and public tags on cards/publications: [Public discovery](#public-discovery-tag-pr-04).

## Sign-in (D-05)

The App facade for native email-code and password authentication is governed by
[D-05](../../../../../docs/domains/accounts/authentication-authority.md), which is Provisional. In the production
profile, sign-in, registration and verified email reads answer `501 authority_not_configured`
until `VINK_AUTH_SIGN_IN=enabled`. The local profile defaults to enabled. Session reads and
logout work independently of that switch. Identity queues codes on `202` and delivers them
asynchronously. [Web `/toi`](../../../../../docs/domains/accounts/web-authentication.md) uses the password routes
with a separate email-code option.
Every answer is `Cache-Control: no-store`. Unsafe methods
need the same-origin `Origin` like every other route. Bodies never contain the challenge handle or
the session credential: they travel only in `__Host-` cookies (`Path=/; Secure; HttpOnly`).

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `POST /api/v1/auth/sign-in/challenges` `{email}` | `202 {expires_at}` + `Set-Cookie: __Host-vink_sign_in=…; SameSite=Strict` | `403`, `422` (`field: email`), `429 rate_limited` (+ `Retry-After` when the App's network window refused), `501 authority_not_configured`, `503` | [request](fixtures/auth.challenge.request.json), [response](fixtures/auth.challenge.response.json) |
| `POST /api/v1/auth/sign-in/complete` `{code}` + challenge cookie | `200 {state}` (`needs_principal`, `active` + `principal_id`, or `anonymous` + `registration_required: {expires_at, masked_email}` with `Set-Cookie: __Host-vink_reg_session=…; SameSite=Strict` for a new email on password-enabled deployments) + `Set-Cookie: __Host-vink_session=…; SameSite=Lax` when signed in, challenge cookie cleared | `403`, `422 validation_failed` (`field: code`), `422 code_rejected`, `409 challenge_closed`, `403 account_disabled`, `403 principal_suspended`, `429 rate_limited` + `Retry-After`, `501`, `503` | [request](fixtures/auth.complete.request.json), [needs principal](fixtures/auth.session.needs_principal.json), [active](fixtures/auth.session.active.json) |
| `POST /api/v1/auth/password/register/challenges` with `{email}` | `202 {expires_at}` and private `__Host-vink_register` proof cookie (uniform response regardless of whether the email is already registered) | `403`, `409 already_signed_in`, `422`, `429`, `501`, `503` | [response](fixtures/auth.challenge.response.json) |
| `POST /api/v1/auth/password/register/verify` `{code}` + registration proof cookie | `200 {expires_at, masked_email}` + `Set-Cookie: __Host-vink_reg_session=…; SameSite=Strict` (fixed 30-min registration session), proof cookie cleared | `403`, `422 validation_failed` (`field: code`), `422 code_rejected`, `409 challenge_closed`, `409 email_already_registered`, `409 already_signed_in`, `429 rate_limited`, `501`, `503` | [response](fixtures/auth.registration.verified.json), [email already registered](fixtures/error.email_already_registered.json) |
| `DELETE /api/v1/auth/password/register/session` (+ optional registration session cookie) | `204`, registration session cookie cleared and revoked server-side | `403`, `501`, `503` | — |
| `POST /api/v1/auth/register` or `/api/v1/auth/password/register` `{password, email?, username?}` + `__Host-vink_reg_session` cookie (or legacy `{email, code, password, username?}` + `__Host-vink_register`) | `200 {state: "needs_principal"}` + session cookie, registration session cookie cleared | `403`, `422 validation_failed` (email, code, username, password, body or session), `422 code_rejected`, `409 challenge_closed`, `409 registration_session_expired`, `409 email_already_registered`, `409 username_taken`, `409 already_signed_in`, `429 rate_limited`, `501`, `503` | [password only](fixtures/auth.register.request.password_only.json), [old Web](fixtures/auth.register.request.json), [response](fixtures/auth.session.needs_principal.json), [code rejected](fixtures/error.code_rejected.json), [challenge closed](fixtures/error.challenge_closed.json), [registration session expired](fixtures/error.registration_session_expired.json), [already signed in](fixtures/error.already_signed_in.json) |
| `POST /api/v1/auth/login` `{email, password}`, or `{username, password}` while the old name is accepted | `200 {state}` (`needs_principal` or `active` + `principal_id`) + `Set-Cookie: __Host-vink_session=…; SameSite=Lax` | `401 invalid_credentials`, `403`, `422 validation_failed` (`field: email` for both or neither identifier), `429 rate_limited`, `501`, `503` | [email](fixtures/auth.login.request.email.json), [old username](fixtures/auth.login.request.json), [needs principal](fixtures/auth.session.needs_principal.json), [active](fixtures/auth.session.active.json) |
| `POST /api/v1/auth/password/login` | Cùng handler và phản hồi như `POST /api/v1/auth/login` | Cùng Origin, gate và giới hạn đăng nhập Product | [Cửa sổ tương thích Web cũ](../../../../../infra/production/cloudflare-edge.md#tương-thích-đăng-nhập-khi-phát-hành-và-rollback-824) |
| `POST /api/v1/auth/google/start` `{next?}` | `200 {authorize_url}` + `Set-Cookie: __Host-vink_google=…; SameSite=Lax`, at most 10 minutes. An unsafe `next` is dropped | `403`, `409 already_signed_in`, `422`, `429 rate_limited` + `Retry-After`, `501`, `503` | [request](fixtures/auth.google.start.request.json), [response](fixtures/auth.google.start.response.json) |
| `GET /api/v1/auth/google/callback?state&code` or `?state&error` + Google cookie | Always `303 /me?google=<result>` with the stored `next` when it applies: `ok` (+ session cookie), `confirm` (+ `__Host-vink_google_confirm`, `SameSite=Strict`), `cancelled`, `closed`, `unverified`, `disabled`, `suspended`, `limited`, `unavailable`. A hint for the page, never proof of a session | `405` for any method but `GET` | Browser redirect outside content negotiation, no body |
| `POST /api/v1/auth/google/link/complete` `{code}` + both Google cookies | `200 {state}` + session cookie, both Google cookies cleared | `403`, `403 account_disabled`, `403 principal_suspended`, `409 challenge_closed`, `409 google_already_linked`, `409 already_signed_in`, `422 validation_failed` (`field: code`), `422 code_rejected`, `429`, `501`, `503` | [request](fixtures/auth.complete.request.json), [already linked](fixtures/error.google_already_linked.json) |
| `DELETE /api/v1/auth/google` (+ optional Google cookie) | `204`, the pending attempt cancelled and both Google cookies cleared. Never unlinks an account | `403`, `422` (repeated cookie), `429`, `501`, `503` (cookie kept, retry) | — |
| `GET /api/v1/auth/email` | `200 {principal_id, session_id, verified_email}` | `401`, `403`, `501`, `503` | Private, verified address of the active browser session. |
| `GET /api/v1/auth/session` | `200 {state, principal_id?, account?}`: `anonymous`, `needs_principal`, `suspended` or `active`. For `active`, `account` is the `/auth/session/account` body from the same resolution (#492), so a page needs one read; it is absent when the account could not be read, and the client then reads `/auth/session/account`. For `anonymous`, `google_available: true` means Google sign-in can be offered; otherwise the field is absent | `503` | [guest with Google](fixtures/auth.session.anonymous.google_available.json), [active with account](fixtures/auth.session.active_account.json), [with notification scope](fixtures/auth.session.active_account_notifications.json), other shapes as above |
| `GET /api/v1/auth/session/account` | `200 {principal_id, display_name, avatar?, notification_scope?, moderation?}` for the current active Vink principal, `Cache-Control: no-store`. [Notifications scope](notifications.md#21-hai-ranh-giới-xác-thực--bộ-nhớ-đệm-tách-biệt) | `401` without an active principal, `503` if the account cannot be read | [account](fixtures/auth.session.account.json) |
| `POST /api/v1/auth/principal` `{pen_name}` | `201 {principal_id, created: true}`; `200 … created: false` when already bound (pen name unchanged) | `401`, `403`, `403 principal_suspended`, `422` (`field: pen_name`), `503` | [request](fixtures/auth.principal.request.json), [response](fixtures/auth.principal.response.json) |
| `DELETE /api/v1/auth/session` | `204`, session cookie cleared | `403`, `503` (cookie kept, retry) | — |

Projection Product (#795, ADM-01@r3). Một lượt GET session trả
`account.moderation: {"works":true,"comments":true}` cho Moderator được bổ nhiệm còn hiệu lực.
Các tài khoản khác không có trường này. Hồ sơ hiện tại có `is_moderator`; nhận xét và phản hồi
trả `author.is_moderator` của người viết. Tác giả đã xóa giữ nhãn tombstone. Mỗi lần đọc xét lại
standing, hạn và thu hồi trước khi so ETag. Danh tính người xử lý ca thuộc lịch sử nội bộ.

- The code may contain spaces (`"042 917"`); it must be six digits. A wrong code keeps the
  challenge cookie (`code_rejected`); a closed challenge, a disabled account or a suspended
  principal clears it.
- Completing a challenge is **authentication only**. A subject without a principal gets a session
  but no literary permissions (`needs_principal`) until `POST
  /auth/principal` creates exactly one principal for it — concurrent or repeated calls return the
  same principal. A suspended principal, or a binding lookup that cannot be decided, revokes the
  fresh session in Identity and sets no cookie.
- Logout succeeds only after Identity revoked the session (or nothing was presented). If Identity
  is down the answer is `503` and the cookie stays, so logout can be retried; meanwhile the session
  cannot be verified and grants nothing.
- **Rate limits.** Before Identity is called, the App counts the request for the client network
  (IPv4 address or IPv6 /64) in PostgreSQL, shared by every App process: 10 code requests and 30
  code answers per 15 minutes. The network is the TCP peer, or — only when the peer is in
  `VINK_TRUSTED_PROXIES` — the right-most untrusted `X-Forwarded-For` hop. A refused request gets
  `429` with `Retry-After` and never reaches Identity; a counter that cannot be reached is `503`,
  never an unlimited request. Identity's own ceilings (per address, per account, global) also answer
  `429`, without `Retry-After`. Every limit answers the same for existing and new addresses.
- **Google sign-in** (`VINK_AUTH_GOOGLE`, off in every profile) follows
  [google-sign-in.md §6](../../../../../docs/domains/accounts/google-sign-in.md#6-hợp-đồng-đề-xuất). Every other
  successful sign-in, a new start and logout first cancel the attempt this browser holds. When the
  cancel cannot be confirmed, the answer is an error, no cookie is delivered or cleared, and a
  session issued meanwhile is revoked. Availability is cached for at most 10 s; every start,
  callback and confirmation still asks Identity. Its answers also carry `Referrer-Policy: no-referrer`.
- A successful completion revokes the session the browser presented before (if any), so signing in
  again never leaves an orphaned session behind.
- Registration is for guests. An active session supplied as a cookie or Bearer receives
  `409 already_signed_in`. The refusal creates no account and sends no `Set-Cookie`.
- Auth request bodies are bounded at 32 KiB. Password fields may contain at most 4096 bytes before NFKC normalization.
- Registration separates email verification (Stage 2: `POST /api/v1/auth/password/register/verify`) from account setup (Stage 3: `POST /api/v1/auth/password/register`). Stage 1 always returns a uniform `202` to prevent email enumeration. Stage 2 verifies and immediately consumes the 10-minute OTP, returning `409 email_already_registered` only after mailbox ownership is proved, or setting the fixed 30-minute `__Host-vink_reg_session` cookie (`Path=/; Secure; HttpOnly; SameSite=Strict`). Stage 3 requires a live registration session (or legacy challenge proof), validates the password (10–128 NFKC code points under `O-12@r5`) and the optional username, and atomically creates the subject, credential, consumes the registration session and mints the login session. Web sends the displayed email for comparison with the verified address. A mismatch across tabs returns `409 registration_session_expired` without spending the other proof. Requests with a code always use the legacy challenge. A taken username (`409 username_taken`) preserves the live registration session for retry; an expired registration session returns `409 registration_session_expired` so the UI can re-verify email in place without discarding typed credentials. `DELETE /api/v1/auth/password/register/session` revokes the registration session when changing email. A verified address owned by another subject never transfers.
- The private email read requires an active App principal and browser session. The address comes from Identity. The response carries `Cache-Control: no-store`.
- End-user email change remains in the Identity contract. Profile and pen-name edits use the
  [App Profile routes](social-graph.md#hồ-sơ-và-bút-danh-292293).

## Staff entrance (#744)

Platform administration's own sign-in and session, separate from Product. Contract, matrix,
rollout and gates: [Phiên Product và Staff](../../../../../docs/domains/accounts/staff-session.md).
The routes exist only when `VINK_STAFF_ORIGIN` names an origin on another host than
`VINK_PUBLIC_ORIGIN` (otherwise `404`). New Staff sessions also need `VINK_STAFF_SIGN_IN`
(local default `enabled`, production default `disabled`: `501 authority_not_configured`);
session reads and logout never depend on it.

- **Origin.** A request that carries `Origin` must carry exactly one value, the Staff origin
  (reads included). An unsafe request must carry it. Otherwise `403 forbidden`. Product writes check the Product origin.
- **Carrier.** Only the `__Host-vink_staff_session` cookie (`Path=/; Secure; HttpOnly;
  SameSite=Strict`, no `Domain`). An `Authorization` header, a cookie plus a Bearer, two Staff
  cookies or a malformed value is `422 validation_failed` (`field: session`); no other method is
  tried. A Product cookie is not a Staff credential, and a Staff credential is not a Product one
  (Product routes answer as for an unknown credential).
- **Admission, every request.** Identity verifies the `staff` purpose; the App then requires a bound,
  unsuspended, undeleted principal holding an admin seat now. A moderation grant alone is not a seat.
- **Two factors (#747 Q14).** Sign-in is the password (`login`), then the code Identity mails to the
  account's verified address (`sign-in/complete`). Identity issues the Staff session only after the
  second factor and confirms both (`factors`); a Staff session lasts eight hours, no sliding renewal.
  There is no email-only Staff sign-in, and an account without a password cannot sign in.
- **Recent authentication.** Sensitive commands answer `403 reauthentication_required` when the
  session signed in more than five minutes ago: changing grants or groups, resuming automation and
  concluding an appeal. Reads, pausing automation (MOD-14), claim/release/takeover and ordinary review
  do not. Signing in again with both factors issues a new session and revokes the presented one.

| Method and path | Success | Errors | Fixture |
| --- | --- | --- | --- |
| `POST /api/v1/staff/auth/login` `{email, password}` or legacy `{username, password}` | `202 {expires_at}` + `Set-Cookie: __Host-vink_staff_sign_in=…; SameSite=Strict` (the code went to the account's verified address; no session yet) | `401 invalid_credentials`, `403`, `403 account_disabled`, `422`, `429 rate_limited`, `501`, `503` | [email](fixtures/auth.login.request.email.json), [legacy](fixtures/auth.login.request.json), [response](fixtures/staff.login.second_factor.json) |
| `POST /api/v1/staff/auth/reauthentication` `{password}` + active Staff cookie | `202` same challenge cookie, bound to that session | `401 invalid_credentials` (keep session), `401 unauthenticated`, `403`, `422`, `429`, `501`, `503` | [request](fixtures/staff.auth.reauthentication.json), [response](fixtures/staff.login.second_factor.json) |
| `POST /api/v1/staff/auth/sign-in/complete` `{code}` + Staff challenge cookie | `200` active projection + Staff session cookie, challenge cookie cleared | `403`, `403 account_disabled`, `403 staff_ineligible` (not an active admin now), `409 challenge_closed` (also for a Product email-code challenge), `422`, `422 code_rejected`, `429`, `501`, `503` | [request](fixtures/auth.complete.request.json), [ineligible](fixtures/error.staff_ineligible.json) |
| `GET /api/v1/staff/auth/session` | `200 {state, staff?, session?}`: `anonymous`, `ineligible` or `active` with `staff: {principal_id, display_name}` and `session: {authenticated_at, recent_until, expires_at}` | `403`, `422`, `503` | [anonymous](fixtures/staff.session.anonymous.json), [ineligible](fixtures/staff.session.ineligible.json), [active](fixtures/staff.session.active.json) |
| `DELETE /api/v1/staff/auth/session` | `204`, Staff cookie cleared (the Product session is untouched) | `403`, `422`, `503` (cookie kept, retry) | — |

- Logout and replacement of a previous session are scoped to the purpose of the current route.
- Sign-in never registers an account or creates a principal, and never exchanges a Product session:
  a request with `Authorization` is `422`. A session Identity issued for an account that may not
  administer is revoked before the answer, and no cookie is set.
- An Identity that does not confirm the `staff` purpose or both factors (a build before #744 or
  #747) is `503`, and anything it issued is revoked. Identity, the App directory or PostgreSQL not answering is `503`, never
  `anonymous` or `ineligible`.
- Rate limits per client network, apart from Product: 10 password attempts and 15 code answers
  per 15 minutes (buckets `staff.password.login`, `staff.sign_in.complete`). Identity's own
  password throttle and its Staff code ceiling (10 second-factor codes per account per 15 minutes,
  apart from the per-address ceiling of the other purposes) also apply.
- The projection is for display; it authorizes nothing later. Admin routes (#745) take the
  `StaffAdmin` extractor and still check the seat at their own commit. Business routes use
  `401 unauthenticated` for rejected or absent credentials and `403 staff_ineligible` for an
  authenticated account without a live seat. See the [inventory](../../../../../docs/domains/moderation/staff-router.md).

### Staff members and admin seats

Đường dẫn dưới đây tính từ `/api/v1/staff`. Mọi phản hồi, kể cả lỗi, mang `Cache-Control: no-store`.
Các phép ghi dùng cookie Staff cùng Origin Staff, xét lại ghế và standing của người thực hiện.
Ghế Admin và bổ nhiệm Moderator có vòng đời riêng.

| Method và đường dẫn | Đầu vào và kết quả |
| --- | --- |
| `GET /members` | `q` tìm theo handle, tên hiển thị hoặc email đầy đủ đã xác minh. Identity tra email chính xác qua RPC riêng. Trả `items` và `next_cursor`, theo UUID principal tăng dần. `limit` mặc định 30, từ 1 đến 100. Cursor dùng cho cùng query, người gọi và limit. |
| `GET /moderation/groups`, `GET /moderation/groups/{group_id}` | Danh sách nhóm hoặc chi tiết một nhóm, gồm ID, tên và các ID thành viên. Nhóm chưa tồn tại trả 404. |
| `POST /members/{principal_id}/moderator`, `PATCH /members/{principal_id}/moderator` | `{reason,expires_at?}`. POST bổ nhiệm trên cả Works và Comments (201). PATCH kéo dài hạn hoặc chuyển thành vô hạn (200). Hạn là RFC 3339, null là vô hạn. Cả hai trả `grant_id`. |
| `DELETE /members/{principal_id}/moderator` | `{reason}`, thu hồi bổ nhiệm hiện hành (204). Các dòng grant lịch sử còn tra được qua `GET /moderation/grants`. |
| `GET /admin-seats`, `POST /admin-seats` | GET trả danh sách ghế. POST nhận `{principal_id,reason}` và trả 201 khi cấp ghế mới. |
| `DELETE /admin-seats/{principal_id}` | Ghế thường nhận `{reason}` và trả 204. Ghế cuối trả 409 `last_seat_confirmation_required` nếu thiếu xác nhận và 403 `reauthentication_required` nếu thiếu xác thực riêng. |
| `POST /admin-seats/{principal_id}/reauth` | Với ghế cuối, cùng phiên Staff gửi `{password}` (client cũ có thể thêm `username` hoặc `email` của chính mình, sai nhận `401 invalid_credentials`), nhận 202 và `expires_at`. Sau khi nhận mã email, gửi DELETE với `{reason,confirm_last_seat_revocation:true,code}`. Hai yếu tố này chỉ xác nhận thao tác trên đúng ghế. |

Khi đã thu hồi ghế cuối, lần gọi Staff nghiệp vụ tiếp theo trả 403 `staff_ineligible`. Operator
khôi phục qua `vink-app admin list` và `vink-app admin add <principal> <reason>` trên DB App.
Ghế, audit và việc trả ca về hàng chờ thay đổi cùng giao dịch. Xem [gate Q14](../../../../../docs/domains/accounts/staff-session.md#7-gate-trước-production-q14).

## Errors

Every error body is `{"error": {"code", "message", "current_version"?, "field"?}}`, plus the
code-specific members named below. Branch on `code`; `message` is developer text.

| Status | `code` | Meaning | Fixture |
| --- | --- | --- | --- |
| 422 | `validation_failed` | Body, title, document or `expected_version` invalid; `field` names it | [error.validation_failed.json](fixtures/error.validation_failed.json) |
| 401 | `unauthenticated` | No authenticated Vink principal | [error.unauthenticated.json](fixtures/error.unauthenticated.json) |
| 403 | `forbidden` | Origin check failed for an unsafe method | [error.forbidden.json](fixtures/error.forbidden.json) |
| 403 | `reauthentication_required` | A sensitive Staff command needs a sign-in within five minutes (#747 Q14); the session stays valid for everything else | [error.reauthentication_required.json](fixtures/error.reauthentication_required.json) |
| 404 | `not_found` | Missing, private to someone else, or not published | [error.not_found.json](fixtures/error.not_found.json) |
| 409 | `version_conflict` | Draft changed since `expected_version`, comments settings set to the other state since `expected_generation`, a comment's moderation state since `expected_version`, an endorsement's order moved past `expected_order`, or draft tags changed since `expected_version`; `current_version` is the stored one (endorsements also carry `endorsement` and `field: expected_order`; draft tags carry `tags` and `field: expected_version`) | [draft](fixtures/error.version_conflict.json), [settings](fixtures/error.discussion_conflict.json), [moderation](fixtures/error.moderation_conflict.json), [endorsement](fixtures/error.endorsement_conflict.json), [tags](fixtures/error.tag_version_conflict.json) |
| 422 | `unknown_tag` | A draft tag that is not in the curated catalog; `field` (`form`/`themes`) and `tag_id` | [error.unknown_tag.json](fixtures/error.unknown_tag.json) |
| 409 | `tag_retired` | A retired tag that is not already on the draft; `field`, `tag_id`, `successor_id` when hinted | [error.tag_retired.json](fixtures/error.tag_retired.json) |
| 422 | `wrong_facet` | A theme tag as `form` or a form tag in `themes`; `field`, `tag_id` | [error.wrong_facet.json](fixtures/error.wrong_facet.json) |
| 422 | `too_many_themes` | More than three distinct themes; `field: themes` | [error.too_many_themes.json](fixtures/error.too_many_themes.json) |
| 409 | `revision_changed` | Selecting a revision that is no longer the public one; `current_revision_id` names the public revision | [error.revision_changed.json](fixtures/error.revision_changed.json) |
| 403 | `self_endorsement` | The work's author or the comment's writer tried to endorse their own content | [error.self_endorsement.json](fixtures/error.self_endorsement.json) |
| 403 | `endorsement_not_permitted` | The actor has no current endorsement capability | [error.endorsement_not_permitted.json](fixtures/error.endorsement_not_permitted.json) |
| 409 | `comments_closed` | The work's author closed comments (new comments and replies) | [error.comments_closed.json](fixtures/error.comments_closed.json) |
| 409 | `target_unavailable` | Reply target missing, of another work or not public | [error.target_unavailable.json](fixtures/error.target_unavailable.json) |
| 422 | `idempotency_key_reused` | Same `command_key`, different payload (comment submission, endorsement command or image reservation); `field` is `command_key` | [comment](fixtures/error.idempotency_key_reused.json), [endorsement](fixtures/error.endorsement_key_reused.json), [image](fixtures/error.image_key_reused.json) |
| 403 | `not_comment_writer` | Removing a visible comment written by someone else | [error.not_comment_writer.json](fixtures/error.not_comment_writer.json) |
| 403 | `not_moderator` | No active moderator grant | [error.not_moderator.json](fixtures/error.not_moderator.json) |
| 403 | `moderator_recused` | The moderator wrote the comment or owns the work | [error.moderator_recused.json](fixtures/error.moderator_recused.json) |
| 409 | `comment_removed` | A decision on a removed comment | [error.comment_removed.json](fixtures/error.comment_removed.json) |
| 415 | `image_type_unsupported` | Không phải JPEG, PNG hoặc WebP tĩnh, kể cả khi byte trái với `mime`. Kết quả cuối của lệnh này | [error.image_type_unsupported.json](fixtures/error.image_type_unsupported.json) |
| 413 | `image_too_large` | Ảnh khai báo hoặc kích thước giải mã vượt trần | [error.image_too_large.json](fixtures/error.image_too_large.json) |
| 422 | `image_unreadable` | Tệp ảnh hỏng hoặc thiếu. Kết quả cuối của lệnh này | [error.image_unreadable.json](fixtures/error.image_unreadable.json) |
| 422 | `image_content_mismatch` | Byte nhận được không đúng độ dài hoặc digest đã khai báo. Chưa ghi gì, gửi lại được | [error.image_content_mismatch.json](fixtures/error.image_content_mismatch.json) |
| 409 | `image_quota_exceeded` | Tác giả hoặc tác phẩm hết hạn mức ảnh, tính cả chỗ đang giữ | [error.image_quota_exceeded.json](fixtures/error.image_quota_exceeded.json) |
| 409 | `image_upload_closed` | Lượt giữ chỗ hết hạn hoặc cần đối soát | [error.image_upload_closed.json](fixtures/error.image_upload_closed.json) |
| 503 | `image_upload_busy` | Quá nhiều ảnh đang xử lý, hoặc tác giả vừa gửi quá nhiều tệp bị từ chối. Có `Retry-After` | [error.image_upload_busy.json](fixtures/error.image_upload_busy.json) |
| 408 | `image_upload_timeout` | Byte không tới đủ trong thời hạn. Chưa ghi gì | [error.image_upload_timeout.json](fixtures/error.image_upload_timeout.json) |
| 501 | `authority_not_configured` | Sign-in routes when no Identity authority resolves requests | [error.authority_not_configured.json](fixtures/error.authority_not_configured.json) |
| 429 | `rate_limited` | A sign-in ceiling refused the request (this network, or Identity's per-address/account/global ceiling); `Retry-After` when known | [error.rate_limited.json](fixtures/error.rate_limited.json) |
| 422 | `code_rejected` | Wrong sign-in code; `field` is `code`; retry allowed | [error.code_rejected.json](fixtures/error.code_rejected.json) |
| 409 | `challenge_closed` | Code proof expired, used, exhausted, mismatched or missing | [error.challenge_closed.json](fixtures/error.challenge_closed.json) |
| 409 | `registration_session_expired` | Fixed 30-minute registration session expired, missing, or already consumed; re-verify email in place to continue | [error.registration_session_expired.json](fixtures/error.registration_session_expired.json) |
| 409 | `email_already_registered` | Mailbox verified via OTP at Stage 2 already belongs to an existing account; guide user to sign in | [error.email_already_registered.json](fixtures/error.email_already_registered.json) |
| 403 | `account_disabled` | The mailbox was proven but the Identity account is disabled | [error.account_disabled.json](fixtures/error.account_disabled.json) |
| 403 | `staff_ineligible` | Staff entrance: the account has no active admin seat now | [error.staff_ineligible.json](fixtures/error.staff_ineligible.json) |
| 403 | `principal_suspended` | The Vink principal is suspended (sign-in, provisioning, and any protected write — draft create/save, draft tags, comment submission/removal, comments mode, moderation decision, endorsement — that commits after the suspension; a suspended writer's exact retry is refused too) | [error.principal_suspended.json](fixtures/error.principal_suspended.json) |
| 503 | `dependency_unavailable` | PostgreSQL or Identity unreachable; retry later | [error.dependency_unavailable.json](fixtures/error.dependency_unavailable.json) |
| 500 | `internal` | Stored data failed validation, an unexpected database error, or an exhausted endorsement token | — |

## Health (not versioned)

`GET /health/live` answers `200` while the process serves HTTP. `GET /health/ready` answers
`200` only when PostgreSQL is reachable and its migration history equals the embedded
migrations, otherwise `503` with `checks.database` (`ok`/`unavailable`) and `checks.schema`
(`current`/`pending_migrations`/`diverged`/`unknown`; `diverged` means an unfinished, edited or
unknown applied migration). `checks.role` is `restricted`, `privileged` (the database role can
change schema or roles) or `unknown`; in the production profile `privileged` is `503`. It also
reports `integrations.ai_moderation` as `not_implemented` (or `openai_moderation_unqualified` when
that evaluator is configured; the App does not probe the key or the provider),
`integrations.jobs` as `none` and `integrations.identity` as `not_configured`, `no_authority`,
`available` or `unavailable` — informational: public reading does not depend on Identity, so
Identity never makes the App not ready.

### Human reaffirmation và hậu kiểm operator

Approve/reject tại expected moderation version hiện hành luôn tăng version và ghi audit, kể cả
trạng thái đã đúng. Retry expected version cũ trả `409` theo contract xung đột; không chấp nhận nó
như intent mới. Gỡ đã gỡ vẫn idempotent. Operator hậu kiểm không có HTTP route hay DTO mới: hold
trả comment về `pending`, own overlay/moderator queue và public/endorsement reads áp cùng quyền
hiện có. Internal reason/digest/policy/audit không ra public DTO. Xem
[runbook](../../../../../docs/domains/discussion/post-review.md).

### Phản đối quyết định tác phẩm (MOD-10, ADM-04)

Mọi response `no-store`; Origin và principal do server xác thực như lệnh ca duyệt.

| Method / path | Quyền và dữ liệu |
| --- | --- |
| `POST /works/{work_id}/revisions/{revision_id}/appeals` | Tác giả; `{"expected_decision_version": N, "author_reason": "…"}`. `author_reason` có thể bỏ, null hoặc trống; tối đa 2.000 ký tự Unicode sau khi trim. Trả hồ sơ `200` cùng `replayed`; replay trả payload đầu tiên theo đúng phiên bản. |
| `GET /works/{work_id}/appeals` | Tác giả xem lịch sử của mình, không có ghi chú nội bộ hoặc danh tính người nhận. |
| `GET /staff/moderation/appeals` | Admin; chỉ hồ sơ mở, tự né bài của mình. |
| `GET /staff/moderation/appeals/{id}` | Admin không xung đột; snapshot chỉ trả khi hồ sơ mở và tác phẩm chưa chuyển riêng tư. |
| `POST /staff/moderation/appeals/{id}/conclude` | Admin; `{"expected_decision_version": N, "verdict": "uphold" hoặc "reverse", "reason": "…"}`. Kết luận và quyết định mới cùng commit; đọc lại hồ sơ khi mất ACK. |

Hồ sơ: `id`, `work_id`, `revision_id`, `decision_version`, `state` (`open`, `upheld`, `reversed`, `closed`),
`notice: "not_sent"`, `resolution_reason`, `created_at`. `author_reason` (khi có) và
`resulting_decision_version` (khi kết luận) là trường bổ sung trong phép chiếu riêng tư.
`notice` là trường tương thích cho bước nộp hồ sơ, không phải trạng thái giao kết luận.
Cả `uphold` và `reverse` xếp một event cùng giao dịch. Một phản đối mở
buộc người duyệt giải quyết qua luồng phản đối; lệnh kết luận ca thường trả `409 appeal_open`.
`409 stale_decision`, `final_decision`, `nothing_to_appeal`, `withdrawn`, `already_resolved`;
`403 recused`/`not_admin`; `422` khi thiếu lý do/phiên bản; `404` đối tượng không thuộc tác giả.
Chuyển riêng tư hoặc xóa đóng hồ sơ cùng ca/job. Kết luận bản cũ không đổi ý định công khai bản mới.

A receipt is history of one command, never the work's state: after every command the client reads
`…/publication/state` again. Owner state preserves the complete oldest-first history (ties by
revision ID), including legacy null metadata bindings. It reads stored content-hash bindings and
validated publication/moderation metadata without loading historical bodies; it is not a body
integrity audit or approval capability. Commands revalidate full content and current authority;
public body reads validate the exact pointed content. No response field or fixture changes in #230.

Web consumer: the desk's publication region
([publication-author-web](../../../../../docs/domains/publication/author-web.md)); it decodes the
fixtures above on its side (`contract/publication.rs`).

Owner publication state includes `can_appeal` and `decision_reason` per revision. These are display facts; the appeal command rechecks owner, standing, audience, provenance and decision version at commit. Case queue rows include the submitted `title`; case detail includes `viewer_is_admin` for rendering controls.


## Author work summaries (#214)

`GET /api/v1/author/works?q=&status=…&sort=recent|title&limit=1..100&cursor=…` là read-model riêng tư
của session hiện hành; query/parser/cursor kế thừa `/drafts` (owner/query/sort/limit scoped),
`Cache-Control: no-store` cả lỗi. Không nhận owner ID từ client. `/drafts` cũ không đổi.

Bỏ `status` để xem tất cả và dùng được cursor cũ. Nếu có, gửi đúng một giá trị trong bảng.
Máy chủ kết hợp với tìm tên trước khi cắt trang. Cursor gắn cả trạng thái, đổi hoặc bỏ lọc
phải đọc lại từ đầu. Giá trị rỗng, lạ, tham số lặp hoặc cursor khác phạm vi trả 422
`validation_failed`. Khách chưa đăng nhập nhận 401. Triển khai App trước Web vì App cũ
từ chối khóa lạ. Không đổi biểu diễn JSON hoặc Protobuf.

| `status` | Điều kiện khớp nhãn trên thẻ |
| --- | --- |
| `published` | Đã đăng, có bản đang công khai |
| `private` | Chỉ mình tôi, gồm tác phẩm mới mặc định riêng tư, trừ bài đã ẩn |
| `unpublished` | Chọn công khai nhưng chưa có bản công khai và không bị ẩn |
| `hidden` | Đã ẩn sau kiểm duyệt, không còn bản công khai |
| `changed` | Đã đăng và xác nhận có bản sửa |
| `pending` | Bản mới đang chờ kiểm duyệt (gồm cả `pending` và `needs_admin`) |
| `needs_admin`, `rejected` | Bản mới cần người duyệt hoặc không được duyệt, tương ứng |

Ưu tiên revision của ý định hiện tại, nếu vắng mới xét revision mới nhất. Không tính
quyết định của chính bản đang đăng là trạng thái bản mới. Một bài đã đăng có thể khớp
thêm bộ lọc bản sửa và kiểm duyệt. Dữ kiện xuất bản bất nhất chỉ hiện trong danh sách
không lọc trạng thái. Không suy ra có bản sửa từ giá trị chưa biết.

Response `works` + `next_cursor` (null ở cuối); [fixture](fixtures/author.works.page.json).
Mỗi work có title, `label` nullable (#1106, cùng nghĩa với `/drafts`; null khi đã có tên,
không có nháp hoặc chưa biết nhãn), draft_version nullable, updated_at và publication summary nullable (unknown). Tìm,
sắp xếp và cursor dùng tên hiển thị của `/drafts`.
`created_at` là ngày tạo tác phẩm. `first_published_at` là lần công khai đầu được ghi chính xác, cùng mốc Khám phá dùng;
vắng khi chưa từng công khai hoặc không còn mốc chính xác (#1421). Provider cũ không gửi cả hai, consumer không tự đoán.
Sắp xếp `recent` và cursor vẫn theo `updated_at`.
Summary giữ audience/lifecycle/generation, intent/latest revision + moderation,
`review_withdrawn`, `has_draft_changes` nullable và `current_public` nullable.
`has_review_context` cho biết có ý định gửi duyệt, pointer, revision bị rút hoặc một lần gửi duyệt
trong lịch sử. Chụp snapshot riêng chưa gửi không tạo ngữ cảnh. Summary null hoặc field vắng
ở provider cũ nghĩa là chưa biết. Chi tiết kiểm duyệt được tra riêng khi mở.
Current public có revision_id/title và hai số `tham`, `comments` nullable: zero thật khác
unavailable/null. Không phải tổng Thấm lịch sử, không Hữu ích comment, không manuscript/voter IDs.
Trang và các nhóm chỉ số dùng SELECT batch trong cùng read snapshot. Lỗi đọc chỉ số có thể giữ title/status với counters null.
Chi tiết semantics, fallback work không draft và giới hạn: [registry](../../../../../docs/domains/writing/author-feedback-implementation.md).

### Lượt xem của tác giả (#342, VIEW-07..09, VIEW-12)

Mỗi work có thêm `views` (luôn có, đủ ba key), ở cấp work chứ không trong `current_public`: số
theo `WorkId`, đọc được cả khi bài riêng tư, bị ẩn hay bị rút sau duyệt và khi `publication` là
null. Không có ở API, HTML hay cache công khai nào; route giữ `no-store`, không validator.

| `state` | `count` | `counted_since` | Nghĩa |
| --- | --- | --- | --- |
| `counted` | số nguyên ≥ 0 | RFC 3339 hoặc null | Số đo được. `0` chỉ ở đây. `counted_since` là mốc bắt đầu đếm khi bài có thể đã công khai trước mốc (“Tính từ dd/mm/yyyy”, ngày theo `Asia/Ho_Chi_Minh`); null khi bài công khai lần đầu từ mốc trở đi. |
| `not_started` | null | null | Chưa từng có sự kiện nào được quyết định trên hệ thống: chưa đo, không phải 0. |
| `never_public` | null | null | Bài chưa từng công khai nên không thể có lượt: không phải 0. |
| `unavailable` | null | null | Không đọc được số (lỗi nguồn số liệu hoặc dữ liệu không nhất quán). Tên, trạng thái và Thấm/Nhận xét vẫn có thể có. |

Consumer coi `state` lạ là `unavailable`. Ví dụ: [sau mốc đếm](fixtures/author.works.views.json)
(“Tính từ”, 0 thật, bài riêng tư và bài bị rút giữ số cũ, bài chưa công khai, lỗi đọc số) và
[trước mốc đếm](fixtures/author.works.views-not-started.json). Số đọc trong cùng snapshot với
trang bằng một câu lệnh batch trong savepoint riêng. Luật đọc và bằng chứng:
[registry Lượt xem §9](../../../../../docs/domains/work-views/implementation.md#9-đọc-theo-quyền-342).

### Ghi nhận lượt xem của độc giả (#343, `VIEW-01..06`, `VIEW-08`, `VIEW-10..11`)

`POST /api/v1/works/{work_id}/views` là đường thu nhận sự kiện lượt xem sau khi trình duyệt xác
nhận thân bài công khai đã hiển thị ở tab foreground tối thiểu theo ngưỡng cấu hình dùng chung
`WORK_VIEW_MIN_VISIBLE_MS` (`5.000 ms` mặc định trong `packages/work-view-policy`). Endpoint chịu
layer `Origin == VINK_PUBLIC_ORIGIN` (`403 forbidden`), luôn trả `Cache-Control: no-store` và
không đưa `views` hay `Set-Cookie` sang đường `GET` công khai (`READ-01`/`READ-02` giữ nguyên).

- **Request body:** `{"event_id": "<UUIDv7>"}` (`deny_unknown_fields`). `work_id` không phải UUID
  → `404`; JSON sai/dư field hoặc `event_id` không phải RFC 9562 UUIDv7 → `422 validation_failed`
  (`field: "event_id"`).
- **Speculative / Prefetch:** header `Sec-Purpose`, `Purpose` hoặc `X-Purpose` mang `prefetch` hoặc
  `prerender` (`is_speculative`) trả ngay `204` không ghi DB, không trừ `INGEST_LIMIT` và không cấp
  cookie khách.
- **Định danh & Privacy (`CHOICE-03`):** phiên gắn `PrincipalId` (`Principal` hoặc `Suspended`, vì
  đọc không phải ghi có thẩm quyền) → `Viewer::Member(id)` (không cấp/gia hạn cookie khách, giữ
  loại tự xem `VIEW-05` và chống trùng 24 giờ theo `PrincipalId`). Nếu client mang credential phiên
  nhưng `IdentityResolver` trả `Unavailable` → fail-closed `503 dependency_unavailable` để client
  giữ nguyên `event_id` và thử lại sau (tránh đếm nhầm thành viên/tác giả thành khách). Khách hoặc
  phiên chưa gắn principal (`Anonymous` / `Unbound`) dùng cookie `__Host-vink_guest` (UUIDv4,
  `Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=86400`, cố định theo `GUEST_TOKEN_TTL`, không làm
  mới khi cookie hiện có còn hợp lệ; thiếu, trùng hoặc hỏng thì cấp token mới kèm `Set-Cookie` khi
  trả `204`).
- **Rate limit & Digest key (`CHOICE-06 A`):** quá `INGEST_LIMIT` (120 request / 600 giây / `Network`
  trong bộ nhớ theo `abuse::client_address`) trả lặng lẽ `204` trước khi chạm DB. Trong
  `VINK_PROFILE=production`, nếu chưa cấu hình `VINK_WORK_VIEW_DIGEST_KEY` (64 chữ số hex), route
  trả `503 dependency_unavailable`.
- **Idempotency & ẩn riêng tư:** mọi `Ok` (`Counted`, `Skipped(not_public|own_work|within_window)`,
  `Replayed`, `Ignored(outside_horizon|event_reused|work_not_found)`) đều trả `204 No Content` giống
  hệt nhau để không lộ tồn tại hay trạng thái riêng tư của bài. Lỗi phụ thuộc (`Unavailable`) trả
  `503` cho phép browser thử lại hữu hạn trong cùng tab với cùng `event_id` (`VIEW-10`). Chi tiết:
  [registry Lượt xem §10](../../../../../docs/domains/work-views/implementation.md#10-thu-nhận-http-và-tín-hiệu-reader-343--pr1).
- **Tác giả đã xóa tài khoản (`OQ-2`, #550):** giao dịch xóa tài khoản đã xóa mọi số liệu của các
  tác phẩm đó; sự kiện đến sau, kể cả gửi lại `event_id` cũ, được quyết định như
  `work_not_found`, trả cùng `204` và không ghi hàng nào.

### Định dạng nhận xét

POST nhận body_format là plain hoặc markdown. Client bỏ field dùng plain. Cả hai giữ giới hạn 4.000 scalar, 200 dòng sau NFC và chuẩn hóa newline. Projection comment trả source và body_format. Queue đã kiểm quyền còn trả body_text từ chữ hiển thị, gồm nhãn link/ảnh, code, HTML dưới dạng chữ và xuống dòng. Premoderation quyết định quyền hiển thị như trước.

Receipt plain giữ encoding submit.v1, Markdown dùng submit.markdown.v1. Phát lại cùng key, nguồn chuẩn hóa và đích giữ nguyên kết quả. Đổi format với cùng key trả idempotency_key_reused. Migration 20261206000000 gán plain cho dữ liệu có trước, kể cả hàng đã gỡ có body NULL.

### Lời nhắn kiểm duyệt riêng tư cho tác phẩm

`publication/state` và `publication/review` cung cấp `reason_message` và `reason_code` trên revision hoặc decision tương ứng. Giá trị thiếu là null hoặc trường vắng. Hai alias cũ `decision_reason` (state) và `reason` (history) ưu tiên message rồi tới code. Client mới giữ code riêng khi diễn giải việc thiếu lời nhắn. Quyết định do người kiểm duyệt giữ nguyên lý do đã ghi. Cả hai API giữ owner fence và `no-store`.

### Lý do từ chối bài bot

Cả Product và Staff nhận `reason_kind` tùy chọn khi kết luận ca tác phẩm với `verdict=rejected`.
`policy` chỉ lý do chính sách. `editorial` chỉ lý do biên tập và chỉ hợp lệ với bản bot đang chờ.
Thu hồi qua `unpublish` hoặc qua ca can thiệp chỉ nhận `policy` nếu gửi loại. Loại sai, không rõ hoặc
kèm quyết định duyệt trả `422`. Lời nhắn `reason` khi bác vẫn bắt buộc và dài tối đa 240 ký tự.

`publication/state`, `publication/review` và lịch sử tác phẩm Staff trả `reason_kind` khi đã ghi.
Protobuf dùng `optional WorkRejectionKind`. Không gửi trường này giữ nguyên hành vi cũ, không phân loại
lại dữ liệu. Lý do biên tập không có `reason_code`. Tác giả bot không nhận `reviewer`, nhận
`can_appeal=false` ở cả hai nơi và không được tạo phản đối (`403 bot_cannot_appeal` tại lệnh
ghi, cổng automation chặn từ trước theo danh sách thao tác). Bot có thể sửa và nộp revision mới.

### Nguồn của quyết định tác phẩm

Mỗi mục `decisions` của `publication/review` có thêm hai trường tùy chọn (MOD-04, #1372). Client cũ bỏ qua cả hai.

| Trường | Giá trị | Khi vắng |
| --- | --- | --- |
| `decided_by` | `bot`, `moderator` hoặc `admin` | Quyết định `legacy_bootstrap` không ghi nguồn. Client không đoán là bot; giá trị lạ cũng đọc là không rõ |
| `reviewer` | `{pen_name, avatar?}` của Moderator, đọc từ hồ sơ công khai hiện tại mỗi lần gọi | Tác giả là bot, không phải quyết định của Moderator, tài khoản đã xóa hoặc không còn hồ sơ công khai |

`reviewer` không có ID tài khoản, @handle hay liên kết hồ sơ. Quyết định của Admin chỉ có nguồn. `publication/state`, chi tiết
quyết định nhận xét và các API Thông báo không có hai trường này.

### Hợp đồng fixture đặt lại mật khẩu (#329)

Gate sản phẩm đóng trong khi O-11@r3 chờ duyệt. Cả ba route trả `501 authority_not_configured` trong App mặc định. Fixture dùng cùng kiểm Origin, giới hạn body, hạn mức mạng và `Cache-Control: no-store` của Auth.

| Phương thức và route dưới `/api/v1/auth/password/reset` | Yêu cầu | Kết quả |
| --- | --- | --- |
| POST `/challenges` | `{email, previous_request_id?}`, ID cũ phải khớp cookie khi gửi lại | `202 {request_id, expires_at}` và cookie `__Host-vink_reset` Secure/HttpOnly/Strict/Path=/. Cùng shape cho địa chỉ hợp lệ. |
| POST `/complete` | `{request_id, operation_id, code, password}` và cookie | `204` khi commit, không cấp session; `422` cho mã/mật khẩu sai, `409` khi proof đóng hoặc context đổi. |
| GET `/status` | Cookie và hai header `X-Vink-Request-Id`, `X-Vink-Operation-Id` | `200 {completed: boolean}` cho đúng context còn hạn. Cookie lệch form trả `409 recovery_context_changed`. |

Mất phản hồi completion thì đọc status cho đúng operation. Timeout/503 là kết quả chưa rõ. Người dùng quyết định gửi lại. Handle không đi qua JSON công khai, query hoặc URL.

## Xác thực hai bước (#1468)

Dùng JSON hoặc Protobuf theo [schema Product](proto/vink/product/factor/v1/factor.proto)
và [schema Staff](proto/vink/staff/factor/v1/factor.proto). Hỗ trợ Web dự kiến ở #1452 và #1453.
Mọi phản hồi ở đây có `Cache-Control: no-store`. Không lưu request, response, khóa, mã hoặc cookie trong log.

**Bước một.** Chọn kiểu trả về theo HTTP status. Với mật khẩu (cả hai đường), mã email hoặc
liên kết Google lần đầu, `202` trả [Required](fixtures/auth.factor.required.json). Hai phương thức
là `totp` và `recovery_code`. Google callback trả `303` về `/me?google=second_factor_required`
với `next` nội bộ đã kiểm tra. Hạn tối đa 5 phút. Trình duyệt giữ `__Host-vink_second_factor`
(`Secure`, `HttpOnly`, `SameSite=Strict`, `Path=/`). Phiên cũ vẫn dùng được đến khi đổi thành công.
Kết quả đã đăng nhập và nhánh chưa có tài khoản giữ hợp đồng cũ.

**Product.** Các đường dưới `/api/v1/auth/two-factor` chỉ nhận Origin Product. Lệnh ghi phải gửi
đúng một giá trị. GET được bỏ trống vì trình duyệt không gửi `Origin` khi đọc cùng nguồn. Origin
lạ hoặc lặp trả `403` với mọi method. Không nhận Authorization. Bảy đường quản lý yêu cầu cookie
phiên Product. Hai đường cuối dùng cookie chờ, độc lập với mã email đăng nhập. Giới hạn theo mạng
tính riêng từng dòng trong 15 phút.

| Method và hậu tố | Dữ liệu vào | Khi thành công | Lượt |
| --- | --- | --- | ---: |
| GET gốc | Không | 200 Status, `enabled_at` có thể null, `remaining`, `has_password`, `setup_available` | 30 |
| POST `/verification/challenges` | Không | 202 ChallengeSent và cookie `__Host-vink_factor_verification` | 10 |
| POST `/setup` | ManagementProof | 200 Setup, chỉ lần này trả khóa Base32 và hạn | 15 |
| POST `/setup/confirm` | CompleteSignInRequest, mã ứng dụng mới | 200 Codes khi bật lần đầu, 204 khi đổi ứng dụng | 30 |
| DELETE `/setup` | Không | 204, hủy thiết lập dang dở | 30 |
| POST `/disable` | ManagementProof | 204, hủy cả bộ mã | 15 |
| POST `/recovery-codes/regenerate` | ManagementProof | 200 Codes, mười mã mới chỉ hiện một lần | 15 |
| POST `/sign-in/complete` | Proof | 200, phiên Product như đăng nhập thường | 30 |
| DELETE `/sign-in` | Không | 204, bỏ lượt chờ | 30 |

[ManagementProof](fixtures/auth.factor.management.json) cần `password` hoặc
[`email_code`](fixtures/auth.factor.email.json) kèm cookie xác minh của tài khoản không có mật khẩu.
Thêm [factor](fixtures/auth.factor.proof.json) khi đã bật, kể cả đổi ứng dụng. Gửi `method`
và `code` dưới dạng chuỗi, giữ số 0 đầu mã ứng dụng 6 chữ số. Mã dự phòng có 10 ký tự, có thể
ngăn bằng dấu gạch ngang, bỏ khoảng trắng và không phân biệt hoa thường. Xóa tài khoản dùng
[DeletionRequest](fixtures/auth.factor.deletion.json) giữ tag 1 và 2, thêm `factor` ở tag 3
cho cả hai cách chứng minh. Đặt lại mật khẩu giữ nguyên hợp đồng và TOTP.

**Staff.** Sau mật khẩu, cả `/auth/login`, `/auth/reauthentication` và
`/admin-seats/{principal_id}/reauth` dưới `/api/v1/staff` trả `202`.
[ChallengeSent](fixtures/staff.factor.challenge.json) giữ tag 1, thêm `methods` khi đã bật.
Nếu thiếu trường này thì dùng mã email như cũ. Với hai phương thức mới, gửi mã ứng dụng
hoặc mã dự phòng trong `code` tới `/auth/sign-in/complete` hoặc lệnh DELETE ghế cuối.
Mỗi lượt chỉ đi một đường xác minh. Giới hạn 5 phút cho thao tác nhạy cảm tính từ xác thực
thành công áp dụng như nhau. Quá hạn trả `403 reauthentication_required`.

**Dùng lại mã email.** Mã email đúng mà bước hai bị từ chối thì mã email vẫn dùng được tới khi hết hạn,
khi quản lý bước hai và khi xóa tài khoản. Giữ cookie và gửi lại cùng mã email với mã bước hai khác.
Mã email chỉ bị tiêu khi cả hai cùng đúng.

**Lỗi.** Sai mã trả `422 code_rejected`, mã ứng dụng đã dùng trả `409 already_used`,
hết lượt chờ trả `409 challenge_closed`, vượt giới hạn trả `429 rate_limited`,
Identity không khả dụng hoặc không xác minh được kết quả trả `503 dependency_unavailable`.
Giữ cookie chờ khi lỗi tạm thời. Nếu lần thử lại trả `challenge_closed`, bắt đầu lại từ bước một.
Hủy, đóng hoặc hoàn thành sẽ xóa cookie. Người bị đình chỉ nhận `403 suspended` và phiên vừa
cấp bị thu hồi. App tắt thiết lập trả `404` cho hai POST setup, Identity cũ trả `404` qua App
cho RPC chưa có. Xem [thứ tự cập nhật](../../../../../docs/domains/accounts/authentication-operations.md)
và [ví dụ curl](../../../../../docs/api/curl-examples.md).

## Khôi phục bước hai (#1470)

Năm thao tác `/api/v1/auth/two-factor/recovery` có [hợp đồng](proto/vink/product/factor/v1/factor.proto)
và [mẫu hai codec](catalog.toml). Origin theo quy tắc Product ở mục trên. Mọi yêu cầu có giới hạn
theo mạng và trả `Cache-Control: no-store`. Không nhận bearer hay query. Mã dùng cookie Strict,
Secure, HttpOnly `__Host-vink_factor_recovery` cùng lượt chờ `__Host-vink_second_factor`.
Khi hoàn tất trả 204, không có cookie phiên mới. Cần đăng nhập lại.
