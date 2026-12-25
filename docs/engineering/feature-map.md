# Bản đồ tính năng và đường kiểm chứng Vink

Bản đồ này nối hành trình người dùng với route, owner tài liệu và phép kiểm hiện có. Nó là chỉ mục
vào source và test, không phải bảng PASS. Sự tồn tại của test là ý định coverage; chỉ một lượt chạy
trên input đã xác định mới là bằng chứng. Lệnh và phạm vi chạy do
[scoped workflows](scoped-workflows.md) sở hữu; quy tắc chọn bằng chứng ở
[verification guide](../../.agents/skills/vink-engineering/references/verification.md). Lịch sử từng
PR nằm trên GitHub.

## Điều kiện để đi qua các luồng

- Dùng đúng `VINK_PUBLIC_ORIGIN` của môi trường local ([development](README.md)). POST/PUT từ origin
  khác bị từ chối; mở được trang chưa chứng minh thao tác ghi hoạt động.
- [dev_seed.rs](../../services/vink-app/src/dev_seed.rs) có tác phẩm `[Mẫu] Mưa trên phố cũ`
  (`SAMPLE_WORK = 33333333-3333-4333-8333-333333333333`). Seed chỉ nạp khi gọi rõ ràng và giữ hàng
  đã tồn tại; dùng dữ liệu riêng cho thử nghiệm ghi.
- Bàn viết cần hydration và principal phía server. `VINK_DEV_PRINCIPAL` chỉ là fixture loopback;
  [Auth Web](../domains/accounts/web-authentication.md) dùng Identity thật. Không có authority thì API riêng trả `401`.
- Định tuyến Web ở [lib.rs](../../apps/vink-web/src/lib.rs), API ở
  [router](../../services/vink-app/src/http/api.rs); phương thức và lỗi do
  [contract v1](../../services/vink-app/contracts/http/v1/README.md) sở hữu. Đường dẫn chuẩn,
  URL cũ và redirect do [đặc tả URL](../architecture/canonical-urls.md) sở hữu.

## Hành trình trên Web

[Tài khoản theo #1117](../domains/accounts/personal-library.md) có Đọc gần đây, Đã lưu và
Cài đặt riêng. Hồ sơ tác giả không còn tab Đã lưu.

Cột “Kiểm” ghi scenario của `cargo xtask verify web --scenario <tên>` (browser), test PostgreSQL
(`services/vink-app/tests/postgres/<tên>.rs`, lane `postgres`) hoặc unit trong `verify quick`.

| Hành trình | Route / điểm vào | Owner | Kiểm |
| --- | --- | --- | --- |
| Khám phá tác phẩm theo chữ và thẻ | `/?q=…&tag=…&cursor=…`, `/tags/:tagId/:slug` (cũ `/the/:slug` → 301) | [discovery API](../domains/discovery/discovery-api.md), [discovery UI](../domains/discovery/discovery-interface.md), [LayoutSpec R4.3](../design-system/application-layout.md) | `discovery`, `reader`; PG `discovery`, `discovery_v2`, `taxonomy_api` |
| Quay lại đúng vị trí kết quả | Reader → Back | [LayoutSpec #236](../domains/discovery/return-position-design.md) | `return-position` |
| Khám phá tác giả, hồ sơ, Theo dõi | `/?search=authors` (hỗ trợ link cũ `/?mode=authors`), `/@handle`, `/@handle/{followers,following}` (đọc cả `nguoi-theo-doi`, `dang-theo-doi`), `/?mode=following` | [Social Graph](../domains/social-graph/implementation.md), [LayoutSpec](../domains/social-graph/social-profile-design.md) | `author-search` kiểm nhãn và xác nhận bỏ theo dõi, gồm hủy và đổi phiên. PG `author_discovery`, `follow`, `feed`, `handle` |
| Chọn ngôn ngữ đọc (chỉ kiểm chứng CSR) | Rail khách, `/me` hẹp, `/settings` thành viên | [Quy tắc và LayoutSpec V3](../domains/public-reading/reading-language.md) | Unit Web, `standalone` và đối chứng `password` |
| Đọc tác phẩm | `/w/:id/:slug` (cũ `/tac-pham/:id` → 301; giữ ngữ cảnh `q/tag/cursor/from_tag`) | [public reading](../domains/public-reading/design.md), [READ-01](../domains/public-reading/conditional-reads.md), [READ-02](../domains/public-reading/read-freshness.md), [SSR Reader](../domains/public-reading/server-rendering.md) | `reader`, `storage`; PG `conditional_reads` |
| Thấm / Hữu ích và danh sách Thấm | Cuối Reader, `/notifications/works/:id/endorsers/:revision` (cũ `/tac-pham/:id/tham/:revision` → 301) | [LVE runtime](../domains/literary-endorsement/implementation.md), [Pen Flight R2](../domains/literary-endorsement/endorsement-animation.md) | `endorsement`, `notifications`; PG `endorsement` |
| Nhận xét hai tầng | Reader → gửi nhận xét gốc/phản hồi. Với phiên người viết, mở “Nhận xét của bạn” để xem chờ duyệt và bị từ chối. Sau khi lưu không lặp biên nhận. Đã duyệt chỉ ở luồng công khai. | [discussion core](../domains/discussion/core.md), [Web reads](../domains/discussion/web-reads.md), [LayoutSpec](../domains/discussion/discussion-design.md) | Unit Web `discussion` (IME, lọc, đổi phiên), Web `discussion` (mất ACK, thu gọn, gỡ), `auth` (fixture riêng, lý do và duyệt ngoài trang). PG `discussion`, `discussion_reads`, `outbox` |
| Lưu bài, Đọc gần đây và Đã lưu | `#save-work` cuối Reader, `/me` (`#recent-works`, `#saved-preview`), `/me/saved`, liên kết cũ `/:author/da-luu` (xác minh chủ) | [registry](../domains/saved-works/implementation.md), [LayoutSpec Lưu](../domains/saved-works/design.md), [LayoutSpec Tài khoản](../domains/accounts/personal-library.md) | `standalone` (giữ 16, hiện 15, phân trang, hai tài khoản), `auth` (SSR), `reader` (ghi một lần sau hydrate), `password` (hồ sơ bị thu hồi); PG `saved_works` |
| Lượt xem (chỉ tác giả thấy) | Reader gửi ứng viên → Bàn viết | [registry](../domains/work-views/implementation.md), [LayoutSpec r3](../domains/work-views/design.md) | `reader`, `desk`; PG `work_view*` |
| Bàn viết: tìm, lọc trạng thái, sắp xếp, phân trang | `/desk` (cũ `/ban-viet` → 301) | [desk pagination](../domains/writing/desk-pagination-implementation.md), [feedback read-model](../domains/writing/author-feedback-implementation.md), [LayoutSpec R4.3](../design-system/application-layout.md) | `desk`; PG `author_works`, `drafts` |
| Tạo nháp khi mất phản hồi | “Tạo bản thảo” → đối soát bằng GET | [desk pagination](../domains/writing/desk-pagination-implementation.md) | `desk`, `main` |
| Tiếp nhận ảnh riêng tư của nháp (chỉ API, mặc định tắt) | `POST /api/v1/drafts/:id/images` → `PUT …/images/:asset/content`, cần `VINK_MEDIA_UPLOADS=enabled` | [Tiếp nhận tại App](../domains/writing/editor-images.md#tiếp-nhận-tại-app-1215), [kho và codec](../../services/vink-media/README.md) | PG `work_images` (HTTP thật, hai phiên, đua hạn mức, mất ACK, đổi byte khi gửi lại, hết hạn lúc chờ ghi, mất quyền giữa chừng, lỗi kho), unit `media`, unit App `work_images` |
| Gắn ảnh vào nháp và đọc riêng (chỉ API, mặc định tắt) | `PUT /api/v1/drafts/:id` với `![mô tả](vink-media:UUID)` → `GET …/images/:asset/content`, cần `VINK_MEDIA_ROOT` | [Gắn và đọc](../domains/writing/editor-images.md#gắn-vào-nháp-và-đọc-riêng-1216), [mẫu cú pháp](../../packages/markdown-text/fixtures/media-references.json) | Unit Markdown `media`. PG `draft_images` (hai tab, hai tác giả, ảnh lạ hoặc đang tải, tranh dọn, lỗi ghi liên kết, `304` sau khi gỡ, mất kho, chặn gửi duyệt) |
| Đối soát ảnh với kho và dọn tạm (mặc định chỉ báo cáo) | `vink-worker` với `VINK_MEDIA_ROOT`, `vink-worker media-audit` | [Đối soát](../domains/writing/editor-images.md#đối-soát-và-dọn-tạm-1217), [vận hành kho](../../services/vink-media/README.md#5-đối-soát-và-phục-hồi) | PG `media_reconcile` (thư mục thật, chạy thử so với xóa, lưu tranh dọn, hai worker, lỗi sau từng bước, nhầm volume, xóa tài khoản, `media-audit`), unit App `image_reclaim`, unit Worker `media_worker`, unit `media` |
| Chuẩn bị ảnh trong trình duyệt | `createImagePreparer` trong [src/images](../../apps/vink-web/editor/src/images) | [Chuẩn bị ảnh](../domains/writing/editor-images.md#chuẩn-bị-ảnh-tại-trình-duyệt-1218), [hợp đồng và mã lỗi](../../apps/vink-web/editor/README.md#chuẩn-bị-ảnh-1218) | `node --test apps/vink-web/e2e/image-prepare.test.mjs` (Chrome, Firefox thật, lỗi giả lập, CSP của Edge). Đo gõ khi có burst: `image-prepare-burst.mjs`. Safari chạy trong iOS Simulator với `VINK_IMAGE_BROWSER=ios` |
| Chèn ảnh trong Bàn viết (thử, mặc định tắt) | Dán, thả hoặc **Chèn ảnh** ở `/desk/:id` khi App đặt `VINK_MEDIA_UPLOADS=enabled` | [Chèn ảnh](../domains/writing/editor-images.md#chèn-ảnh-trong-editor-1219), [hàm của Editor](../../apps/vink-web/editor/README.md#chèn-ảnh-1219) | `test-images.mjs` trong mỗi lượt build Editor, unit Web `image_upload`, `verify web --scenario editor-chrome` (bật và tắt thử) và `--scenario editor-first-draft` |
| Ảnh trong tác phẩm · đích WR-08 | Dán ảnh → lưu nháp → duyệt đúng bản → đọc → rút bài | [Miền viết và media](../domains/writing/editor-images.md), [LayoutSpec](../domains/writing/editor-images-layout.md) | Web có đủ đường này trong thử nghiệm, mặc định tắt. `editor-first-draft` (hành trình ba ảnh), `editor-chrome` (mất kho, hết chỗ, tắt nhận ảnh), `publication` (bản B thay bản A), Safari qua `image-safari.mjs`. CMP có `core` và `shared` cho [đọc ảnh](../domains/writing/editor-images.md#đọc-ảnh-trên-android-và-ios-1224), chưa có host. [Chèn ảnh trên CMP](../domains/writing/editor-images.md#chèn-ảnh-trên-android-và-ios-1225) chờ trình viết |
| Viết và lưu nháp, xung đột | `/desk/new`, `/desk/:id`, `#save-slot`, `#editor-text-conflict` | [document format](../domains/writing/document-format-implementation.md), [editor runtime](../../apps/vink-web/editor/README.md), [Editor R4](../domains/writing/editor-layout.md), [unified save](../domains/writing/unified-save-design.md) | `editor`, `editor-chrome`, `editor-format`, `editor-first-draft`; PG `drafts`, `canonical_document`, `draft_http_budget` |
| Tuyển tập cá nhân | `/desk/collections`, `/collections/:id/:slug` (cũ `/bo-suu-tap/:id` → 301), Hồ sơ và Reader | [COL-01..06](../domains/collections/README.md#col-01), [Product Web](../domains/collections/specification.md#phạm-vi-triển-khai-và-bằng-chứng) | `collections` (opt-in) kiểm bìa chữ, biểu mẫu tạo và xác nhận bỏ nội dung. PG `collections` đối chiếu số tác phẩm riêng với số được đọc công khai. |
| Thẻ và tuỳ chọn bài viết | `#work-options` trong editor | [taxonomy editor](../domains/discovery/taxonomy-editor.md), [LayoutSpec thẻ](../domains/discovery/tag-selection-design.md) | `editor`; PG `taxonomy` |
| Công khai / riêng tư, gửi duyệt | Vùng “Công khai” trong `#work-options` | [author Web](../domains/publication/author-web.md), [runtime](../domains/publication/implementation.md), [LayoutSpec](../domains/publication/author-publication-design.md) | `publication`, `evaluator-message`; PG `publication*` |
| Trạng thái kiểm duyệt trong Bàn viết | `/desk?review=…` (`#desk-review`, `#review-appeal`), `/desk?review=…&revision=…&decision=…` (exact), `/ban-viet/:id/kiem-duyet` (301) | [moderation runtime](../domains/moderation/implementation.md), [LayoutSpec R4.4](../domains/moderation/desk-moderation-design.md), [LayoutSpec R8](../domains/publication/moderation-ux-r8.md) | `review`, `evaluator-message`; PG `work_moderation`, `moderation_queue` |
| Duyệt tác phẩm cho Moderator (#1298) | `/moderation` (`#mod-queue-list`), `/moderation/cases/:id` (`#mod-case-manuscript`, `#mod-decision-panel`), lối vào ở thanh bên và `#me-moderation-link` | [moderation runtime](../domains/moderation/implementation.md), [LayoutSpec R2](../domains/moderation/product-moderation-layout.md) | `moderator-review`; PG `moderation_queue` |
| Xem bản nháp của tác giả (#1153) | `/desk/:id/read`, `#draft-read-bar`, `#draft-read-meta`, `#draft-read-empty`, `#draft-read-content`, `#draft-read-actions-trigger`, `#delete-work-dialog` · Reader `#reader-author-menu-trigger`, `#reader-author-menu [data-key="edit"]` | [UX-03](../domains/writing/README.md), [LayoutSpec #1153](../domains/writing/author-feedback-design.md) | `desk`, `publication` |
| Bản đã gửi chỉ đọc của tác giả | `/desk/:id/revisions/:revision`, `#submitted-banner`, `#submitted-content` | [PUB-SUBMITTED-READ-01](../domains/publication/submitted-revision.md), [LayoutSpec R8](../domains/publication/moderation-ux-r8.md) | `review`; PG `submitted_revision` |
| Xóa tác phẩm và đọc trang thay thế | Bàn viết hoặc Editor → xác nhận xóa; Reader ở URL cũ | [PUB-04/05/07](../domains/publication/README.md#pub-04), [runtime](../domains/publication/implementation.md#tác-giả-xóa-tác-phẩm-691), [Product Web](../domains/publication/author-web.md) | `evaluator-message`, `review`; PG `author_delete` |
| Trang sau kiểm duyệt / đã ẩn | URL cũ của bài | [publication core](../domains/publication/core.md), [moderation runtime](../domains/moderation/implementation.md) | `review`; PG `publication_state` |
| Rời editor khi chưa lưu | Rail, Back/Forward khi còn chữ hoặc thẻ chưa xác nhận | [Editor R4](../domains/writing/editor-layout.md) | `main`, `editor-chrome` |
| Điều hướng thích ứng | Rail 220/96px, modal tablet, thanh dưới mobile | [navigation contract](../../packages/ui-system/shared/navigation.md), [NavigationBar R1](../design-system/mobile-navigation.md) | `appearance`, `main` |
| Tài khoản, Quản lý tài khoản, Quyền riêng tư, Giao diện, hồ sơ | `/me`, `/settings`, `/settings/account`, `/settings/privacy`, `/me/edit` (cũ `/toi*` → 301) | [account R5](../domains/accounts/account-profile-design.md), [Giao diện R1](../design-system/appearance-preferences.md), [handle #480](../domains/social-graph/author-address-design.md) | `appearance`, `password`, `standalone` |
| Chọn, đổi hoặc bỏ ảnh đại diện | `/me/edit` → ảnh đại diện | [LayoutSpec Compact](../domains/social-graph/avatar-picker-design.md), [hợp đồng](../../services/vink-app/contracts/http/v1/social-graph.md#chuyển-tiếp-avatar-preset-748) | `password`, `standalone`, PG `profile_avatar`, gói Pages `test_avatar_catalogue.py` |
| Đăng ký, đăng nhập (mật khẩu, Google, mã email) | `/me`, sheet đăng nhập trong Reader | [Auth Web](../domains/accounts/web-authentication.md), [LayoutSpec R3.3 Google](../domains/accounts/google-sign-in-design.md), [LayoutSpec mật khẩu](../domains/accounts/password-authentication-design.md), [Reader auth](../domains/accounts/reader-authentication-design.md) | `auth`, `password`, `google-sign-in` (chỉ `/me` và kiểm nút vắng trong Reader), `standalone` |
| Xóa tài khoản | `/me` → `/settings` → `/settings/account` → `/settings/account/delete` | [vòng đời](../domains/accounts/account-deletion.md), [LayoutSpec](../domains/accounts/account-deletion-design.md) | `account-deletion`; PG `account_deletion` |
| Chính sách, điều khoản và Về Vink (bản nháp, mặc định tắt) | `/privacy`, `/terms`, `#about-vink` ở `/`, `#settings-about`, `#auth-legal` ở `/me` | [LayoutSpec R3.3](../domains/accounts/legal-pages-design.md) | `appearance`, `standalone`; unit Web `legal` |
| Thông báo | Chuông, `/notifications`, `/notifications/comments/:id/:version` (cũ `/thong-bao*` → 301) | [registry](../domains/notifications/implementation.md), [LayoutSpec R4](../domains/notifications/design.md) | `notifications`; PG `notification*` |
| Làm mới và phục hồi | Loading/lỗi/thử lại trên mọi route | [product web refresh](product-web-refresh.md), [state & feedback](../design-system/state-and-feedback.md) | `main`, `desk`, `reader`. Hình học #860: `discussion` (wake luồng rỗng và retry), `endorsement` (wake và BroadcastChannel khi đang trả lời, summary và Thấm), `standalone` (Lưu) |
| Ngày giờ theo lịch người xem | Mọi `Timestamp` | [human time](../design-system/time-formatting.md) | unit `vink-patterns` |
| Hiệu năng Khám phá → Reader → Back và Reader nhiều đoạn (#274) | Opt-in release | [perf baseline](web-performance-baseline.md) · [Reader #274](web-performance-baseline.md#reader-nhiều-đoạn-274) | `perf-baseline`; PG opt-in `document_budget::reader_long_document_budget` |

Thứ tự scenario, các alias (`main` gồm `editor-first-draft`, `reader`, `discussion`, `appearance`,
`desk`, `editor-chrome`, `editor`, `editor-format`, `storage`) và scenario cần Identity thật nằm ở
[plan.rs](../../xtask/src/plan.rs). Browser smoke ghi capture và context vào
`target/verify-web/<run-id>/`; ảnh chưa mở không chứng minh bố cục.

## Dịch vụ và vận hành

| Khả năng | Điểm vào | Owner | Kiểm |
| --- | --- | --- | --- |
| Health/readiness | `/health/live`, `/health/ready` | [health.rs](../../services/vink-app/src/http/health.rs) | `quick` |
| Identity riêng, phiên, đình chỉ principal | `vink-identity serve`, `vink-app principal …`, `vink-identity account …` | [auth operations](../domains/accounts/authentication-operations.md), [ADR D-05](../domains/accounts/authentication-authority.md) | `postgres`, `quick` |
| PostgreSQL theo owner, backup/restore | `services/postgres/provision.sh`, `vink-app migrate` | [services/postgres](../../services/postgres/README.md), [ranh giới](../architecture/identity-database-boundaries.md) | `postgres` ([provision.rs](../../xtask/src/provision.rs)) |
| Điều hướng Staff | Host Admin riêng, `/members`, `/moderation`, `/feedback`, `/system` | [Router](../../apps/vink-admin-web/src/lib.rs), [bảng URL](../architecture/canonical-urls.md), [host kiểm thử](../../xtask/fixtures/admin-host/serve.mjs) | `verify web --scenario publication` gồm cả Members, thêm `admin-system`, `admin-analytics` |
| Quản trị kiểm duyệt, grant, ca, phản đối, lịch sử và sửa sai | `vink-app admin …`, `/api/v1/staff/moderation/*`, grant cộng đồng tại `/api/v1/moderation/*` | [Kiểm kê route](../domains/moderation/staff-router.md) | PG `work_moderation`, `comment_moderation_governance` |
| User Report V1 (#800, OP-05 A) | `/api/v1/reports`, `/api/v1/moderation/reports*`, `/api/v1/staff/{feedback,moderation/reports}*` | [Hợp đồng HTTP](../../services/vink-app/contracts/http/v1/README.md#user-report-v1-800) | `verify api contract --domain reports`, `verify api pg --domain reports` |
| Hậu kiểm bình luận do operator yêu cầu | `vink-app post-review …` | [post-review](../domains/discussion/post-review.md) | PG `post_review` |
| Playground phân loại nội bộ | `/taxonomy-playground/` trên App local được cấp quyền | [LayoutSpec và T01–T08](../domains/discovery/taxonomy-playground.md) | unit/PG `taxonomy`, PG `work_moderation`, Chrome `taxonomy-playground` và `evaluator-message` |
| Thẻ catalog (operator) | `vink-app tag …` (gồm `create-child`, `merge`, `overrides`, `override add\|exclude\|clear`) | [taxonomy API](../domains/discovery/taxonomy-api.md), [catalog V2](../domains/discovery/taxonomy-v2-catalog.md) | PG `taxonomy_api`, `taxonomy_v2` |
| Worker: outbox, đánh giá, retention | `vink-worker` | [outbox ADR](../domains/discussion/outbox.md), [moderation runtime](../domains/moderation/implementation.md) | PG `outbox`, `work_moderation` |
| Notification service | `services/vink-notifications` | [registry](../domains/notifications/implementation.md) | `postgres` |
| Ấn (Reputation #600) | Bật đọc trên fixture. Hồ sơ → Ấn mở trợ giúp, Hạng mở bảng Đánh giá cao tuần hiện hành. Ngoài top 100 hoặc thiếu dữ liệu bảng thì ẩn Hạng. Kịch bản `reputation` kiểm kỳ chưa đủ dữ liệu có hình lịch, không có nút thử lại. Mặc định tắt. Domain (#644), outbox (#645), worker/projection (#646), bảng kỳ (#647), recovery (#665), HTTP đọc mặc định tắt (#648) | [PRD §19](../product/requirements.md#19-điểm-vink-reputation-v1), [đặc tả](../domains/reputation/specification.md), [registry](../domains/reputation/implementation.md), [SR-01](../domains/reputation/scoring-research.md), [API đọc](../../services/vink-app/contracts/http/v1/reputation.md) | `decision validate`, [script SR-01](../../services/vink-app/bench/reputation-sr01/qualify.py), Web `reputation` (hạng, trợ giúp, retry), PG `reputation_http` (1, 100, ngoài top, ẩn tác giả và độ phủ), unit `domain::reputation`, model [`behavior/reputation`](../../services/vink-app/behavior/reputation/README.md) qua `verify discussion`, harness `verify kani` |
| Biểu cảm (Preview) | `/expressions.html` trên Preview host | [expressions](../domains/expressions/implementation.md) | `expressions`, `kani` |

## Phần việc còn lại của quyết định sản phẩm 10/11/2026

Nguồn và bằng chứng model ở [registry](../decisions/product-decision-coverage.md).

| Hành vi đích | Yêu cầu | Hiện có | Còn thiếu |
| --- | --- | --- | --- |
| Audience, gửi duyệt, đăng đúng bản | AUD-01/02, PUB-01/02 | API tác giả, worker đánh giá (mock bootstrap #536), vùng Công khai trên Web | Evaluator AI thật |
| Trợ lý AI duyệt, admin override | MOD-07..09 | Lõi + lease/claim/retry trong worker | AI provider thật (`ai_moderation: not_implemented`) |
| Quản trị kiểm duyệt | MOD-09..15 | [API Product/Staff](../domains/moderation/staff-router.md), phạm vi snapshot theo ca và quyền xóa của tác giả [#707](https://github.com/loveoverflowcom/vink/pull/707) | Tích hợp các nhóm Staff trong [#877](https://github.com/loveoverflowcom/vink/issues/877), sau qualification Protobuf |
| Xóa bài để lại tombstone; trang đã ẩn | PUB-04/05/07, COM-11 | Lệnh xóa của tác giả và tombstone API/SSR/Web ([#707](https://github.com/loveoverflowcom/vink/pull/707), [#757](https://github.com/loveoverflowcom/vink/pull/757)) | Bằng chứng nguồn và rehearsal cho [#691 AC-06](https://github.com/loveoverflowcom/vink/issues/691); kiểm thiết bị thật cho [#692 AC-07](https://github.com/loveoverflowcom/vink/issues/692) |
| Sửa bình luận, dấu “Đã sửa” | COM-10 | Model `comment_edit.qnt` | Runtime và UI |
| Tuyển tập cá nhân | COL-01..06 | [Model và replay](../../services/vink-app/behavior/collections/README.md), [PostgreSQL và HTTP v1](../../services/vink-app/contracts/http/v1/collections.md), Product Web đổi quyền trực tiếp không qua kiểm duyệt tuyển tập ([#1201](https://github.com/loveoverflowcom/vink/issues/1201)) | Signoff `O-01@r2` và `O-02@r2`; quy tắc lưu giữ bảng lịch sử duyệt cũ |
| Phân loại V2: chủ đề gốc/con, AI/Admin theo revision (thay hashtag HTG-01..06, lịch sử) | TAG-FR-11..15, TAG-INV-09/10 | Core thuần `domain::taxonomy::{tree, enrichment, listing}` (#735, [V2](../domains/discovery/taxonomy-v2.md)); schema, catalog có giới hạn, CLI ghi đè theo revision (#736, [catalog V2](../domains/discovery/taxonomy-v2-catalog.md)); lọc cha/con và `child_tags` theo revision đang phục vụ (#737, [khám phá V2](../domains/discovery/taxonomy-v2-discovery.md)), PG `discovery_v2`; sheet hai cấp, deep link con, footer Reader (#738, [LayoutSpec](../domains/discovery/tag-discovery-design.md#738--lọc-thẻ-hai-cấp-reader-footer)), `discovery::branch` unit, SSR `sheet_choices_…`, smoke `taxonomyBranches`, ledger `discovery-taxonomy-ledger.mjs`; worker mock/manual và [Playground #739](../domains/discovery/taxonomy-playground.md) (PG `taxonomy_jobs`, Chrome `taxonomy-playground`); nghiệm thu tích hợp #740 / [#790](https://github.com/loveoverflowcom/vink/pull/790) | Signoff r2 (`USER-11`, `D-15`, `O-13`, `CHOICE-04`); AI thật (`LUNA_GATE=PENDING`, `REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`); duyệt design r1 và kiểm IME/screen reader hệ điều hành (#738); p95 production |
| Đề xuất, Top 100 | RANK, TOP | Model `discovery.qnt` | Runtime; `/` vẫn sắp theo thời gian |
| Khôi phục mật khẩu | ACC-03, O-11 | Đăng ký/đăng nhập, phục hồi trong fixture | Reset ở production, đổi email qua Web, CMP auth |

## Giới hạn coverage cần giữ

- Browser lane dùng Chrome headless trên PostgreSQL scratch. Safari/Firefox, IME hệ điều hành,
  screen reader, thiết bị thật và zoom trình duyệt thật cần phiên kiểm riêng.
- CDP `Input.insertText`/`imeSetComposition` không phải IME hệ điều hành; chữ 200% thường được mô
  phỏng bằng root font-size.
- Không có idempotency key cho tạo/lưu nháp; GET đối soát không chứng minh POST nào đã ghi.
- Lane `discussion` kiểm model Quint và replay thuần, không kiểm locking, transaction hay I/O.
- Native UI (Android/iOS/Desktop) chỉ có host chẩn đoán; không có app native sản phẩm
  ([UI system](../../packages/ui-system/README.md)).
- Public IndexedDB (READ-02) nằm sau gate tắt; không có service worker hay lưu trữ riêng tư.
