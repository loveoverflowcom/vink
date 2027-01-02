# Đặc tả kiến trúc URL lai của Vink

<!-- vdr: active VDR-CANONICAL-URLS@r1 -->
<!-- vdr: active VDR-RESERVED-HANDLE-MODERATION@r1 -->

Tài liệu này là nguồn đặc tả dùng chung cho cấu trúc URL, quyền riêng tư tài liệu, quy tắc chuyển
hướng 301, danh sách tên dành riêng và bộ fixture đối chiếu của Product Web, Cloudflare Edge,
legacy SSR, Vink Admin và CMP Mobile theo chuỗi issue [#1123](https://github.com/loveoverflowcom/vink/issues/1123)–[#1126](https://github.com/loveoverflowcom/vink/issues/1126).

## Bốn chiều trạng thái

| Chiều | Trạng thái hiện hành | Nguồn và phạm vi |
| --- | --- | --- |
| Quyết định sản phẩm | `PRODUCT_CONFIRMED` | [`VDR-CANONICAL-URLS@r1`](../decisions/proposals/platform/VDR-CANONICAL-URLS.r1.toml) · [signoff](../decisions/signoffs/platform/VDR-CANONICAL-URLS.r1.toml) ngày 15/12/2026 |
| Quyết định kiến trúc | `Provisional` | CHOICE-01 phương án B (matcher có kiểu ở từng host đối chiếu cùng một fixture JSON) |
| Mức triển khai | PR 1/4 ([#1130](https://github.com/loveoverflowcom/vink/pull/1130)): Product Web (`apps/vink-web`), legacy SSR (`services/vink-app/src/http/ssr.rs`), Edge Worker (`infra/cloudflare/production/worker.mjs`) và `APPROVED_ROUTES` cho các trang riêng Product · PR 2/4 ([#1133](https://github.com/loveoverflowcom/vink/pull/1133)): public resolver, Follow, sitemap, reserved handles · PR 3/4 ([#1134](https://github.com/loveoverflowcom/vink/pull/1134)): Vink Admin (`apps/vink-admin-web`), host kiểm thử Staff 301 và guard hai router (`xtask`) · PR 4/4 ([#1139](https://github.com/loveoverflowcom/vink/pull/1139)): thư viện CMP `:core`/`:shared` (`ReaderLink.kt`, `ReaderLinkHandler.kt`) và Preview specimens | Chưa triển khai trên host native thật: app shell Android ([#1062](https://github.com/loveoverflowcom/vink/issues/1062)), app shell iOS ([#1063](https://github.com/loveoverflowcom/vink/issues/1063)), định danh ký ứng dụng và xuất bản `.well-known` trên `vink.forum` |
| Bằng chứng | Xem phần Kiểm chứng của PR triển khai từng lát và [fixture chuẩn](canonical-urls-fixtures.json) | Đối chiếu trực tiếp trên `worker.test.mjs`, unit `vink-web`, `ssr_boundary`, `verify admin`, `verify unit xtask`, `ui-preview cmp verify` (`:core`, `:shared`, Preview) và các kịch bản `verify web`; chưa có kiểm thiết bị Android/iOS đã ký |

## A · Không gian tên và trang cá nhân / hệ thống

- Đường dẫn hệ thống dùng tiếng Anh kebab-case; mỗi segment tĩnh khớp `[a-z0-9]+(?:-[a-z0-9]+)*`.
- Chỉ root `/` có dấu gạch chéo cuối; mọi đường dẫn chuẩn khác không có `/` cuối.
- Giao diện người dùng giữ nguyên tiếng Việt; không đổi bản sao hiển thị vì đổi URL.
- Trang riêng tư, xác thực, chế độ `following` (`/?mode=following`) và bề mặt Staff bắt buộc mang
  `X-Robots-Tag: noindex, nofollow`, `<meta name="robots" content="noindex, nofollow">`,
  `Cache-Control: no-store`, loại khỏi mọi `sitemap*.xml` và không phát metadata cá nhân.
- Giữ `/` là Khám phá và `/me` cho cả khách đăng nhập lẫn thành viên. Không tự thêm màn riêng
  `/explore`, `/login`, `/me/history` (theo [#1118](https://github.com/loveoverflowcom/vink/pull/1118)
  và [#1119](https://github.com/loveoverflowcom/vink/pull/1119), Đọc gần đây hiển thị ngay trong Tài khoản `/me`).
- Giữ nguyên transport `/api/v1/*`, `/health/*`, asset `/pkg/*`, `/_v/*`, `/_h/*`, `/_z/*`,
  `/robots.txt`, `/sitemap.xml` và các tệp sitemap con (gồm `/sitemap-sketches.xml`), `/vink-service-worker.js`, Preview và fixture.

## B · Tác giả và tên dành riêng (Reserved Handles)

- Hồ sơ tác giả giữ định dạng `/@:handle` (1–40 byte ASCII thường, cùng mẫu segment,
  [handle.rs](../../services/vink-app/src/domain/handle.rs)).
- Route `/:author` chỉ nhận segment bắt đầu bằng `@` hợp lệ; các tên không có `@` trả 404.
- Danh sách reserved handles hiện có: `admin`, `api`, `vink`, `support`, `moderator`, `toi`,
  `ban-viet`, `kiem-duyet`.
- Danh sách reserved handles được duyệt bổ sung cho lần cấp hoặc đổi handle mới (triển khai ở
  [#1124](https://github.com/loveoverflowcom/vink/issues/1124) sau kiểm kê xung đột): `me`,
  `settings`, `login`, `desk`, `notifications`, `w`, `collections`, `tags`, `explore`.
  Hai trang công khai của [#1238](https://github.com/loveoverflowcom/vink/issues/1238) thêm `privacy` và `terms`.
  [`VDR-RESERVED-HANDLE-MODERATION@r1`](../decisions/proposals/platform/VDR-RESERVED-HANDLE-MODERATION.r1.toml)
  thêm `moderation`, chỉ khi trùng cả tên.
- Handle đã cấp trước đó vẫn đọc bình thường; giữ nguyên alias, tombstone và hạn mức đổi. Không
  dùng email, tên đăng nhập cũ hay bút danh thay cho handle.

## C · Nội dung công khai, slug mô tả và SEO

- Định danh luôn là ID bất biến; slug chỉ là phần mô tả giúp URL dễ đọc và ổn định khi đổi tên:
  - Tác phẩm: `/w/:id/:slug` (chọn thay cho `/p` và `/@:handle/:slug-:id`).
  - Tuyển tập công khai: `/collections/:id/:slug` (chọn thay cho `/c` và dạng chỉ có slug).
  - Thẻ công khai: `/tags/:tagId/:slug` (chọn thay cho `/t`; giữ khóa Unicode `TagSlug` của
    `TAG-FR-03`/`TAG-FR-05`, tách riêng lớp URL hiển thị ASCII để phân biệt các thẻ như “ma” và “má”).
- Thuật toán tạo slug ASCII từ metadata đang được phép công khai:
  1. Chuẩn hóa Unicode NFD và loại bỏ mọi dấu kết hợp (combining marks).
  2. Chuyển `đ`/`Đ` → `d`, chuyển chữ ASCII sang thường.
  3. Giữ `a–z` và `0–9`; mọi cụm ký tự còn lại thay bằng một dấu `-`.
  4. Cắt tối đa **80 byte ASCII** và bỏ `-` ở hai đầu.
  5. Nếu rỗng, dùng giá trị mặc định theo loại đối tượng: `work`, `collection` hoặc `tag`.
  - Ví dụ chuẩn: `"Đêm — ở Huế!"` (cả NFC lẫn NFD) → `"dem-o-hue"`.
- Khi trang công khai được phép lập chỉ mục: phát đúng một `<link rel="canonical">` HTTPS tuyệt đối
  trên `https://vink.forum`, khớp `og:url`, JSON-LD (khi có) và `sitemap*.xml`. Không index URL
  riêng, alias, cursor tạm, lỗi hoặc dữ liệu chưa xác minh.
- Khi bài bị ẩn, xóa hoặc thu hồi: phản hồi và redirect (nếu có) không bao giờ tiết lộ tiêu đề hay
  slug nhạy cảm.

## D · Bảng route Product Web và đối chiếu `#1117` / `#1119`

Trên `develop` hiện hành ([#1119](https://github.com/loveoverflowcom/vink/pull/1119) cho
[#1117](https://github.com/loveoverflowcom/vink/issues/1117)), Tài khoản đã tách hai màn con
**Cài đặt** và **Đã lưu** (trước đây qua `/toi?quan-ly=cai-dat` và `/toi?quan-ly=da-luu`). Vì vậy
PR 1/4 ánh xạ thẳng sang các đường dẫn độc lập `/settings` và `/me/saved`.

| Đường dẫn chuẩn | Đường dẫn cũ | Chủ sở hữu & lát | Nhóm điều hướng | Chính sách riêng tư / SEO | Quy tắc chuyển hướng & query |
| --- | --- | --- | --- | --- | --- |
| `/` | `/` | Discovery · giữ nguyên | `explore` | Công khai (`/?mode=following` là riêng: `noindex, nofollow, no-store`) | Giữ `q`, `tag`, `cursor`, `search`, `mode`, `from_tag`; nhận `mode=authors` → `search=authors` |
| `/me` | `/toi` | Account (`pages/me.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi` → 301 `/me`; giữ `next` nội bộ hợp lệ (đã chuẩn hóa), bỏ `next` ngoài/lỗi/trùng |
| `/me/saved` | `/toi?quan-ly=da-luu` | Account / Saved Works · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi?quan-ly=da-luu` → 301 `/me/saved` |
| `/me/edit` | `/toi/chinh-ho-so` | Profile (`pages/profile.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi/chinh-ho-so` → 301 `/me/edit` (trình duyệt giữ fragment `#quyen-rieng-tu`) |
| `/me/edit#dia-chi-tac-gia` | `/toi/dia-chi` | Profile (`pages/profile.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi/dia-chi` → 301 một bước `/me/edit#dia-chi-tac-gia` |
| `/settings` | `/toi?quan-ly=cai-dat` | Account (`pages/me.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi?quan-ly=cai-dat` → 301 `/settings` |
| `/settings/account` | `/toi?quan-ly=tai-khoan` | Account (`pages/me.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi?quan-ly=tai-khoan` → 301 `/settings/account` |
| `/settings/account/delete` | `/toi?quan-ly=xoa` | Account (`pages/me.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi?quan-ly=xoa` → 301 `/settings/account/delete` |
| `/settings/privacy` | `/toi/quyen-rieng-tu` | Profile (`pages/profile.rs`) · PR 1 | `me` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/toi/quyen-rieng-tu` → 301 `/settings/privacy` |
| `/privacy`, `/terms` | — | Trang chính sách và điều khoản ([LayoutSpec](../domains/accounts/legal-pages-design.md)) · #1238 | Không sáng tab | Công khai, không đọc phiên. App trả 404 khi đặt `VINK_LEGAL_DRAFT=disabled`. Mặc định mở bản nháp `noindex`, ngoài sitemap | Bỏ `/` cuối bằng 301 |
| `/desk` | `/ban-viet` | Desk (`pages/desk.rs`) · PR 1 | `desk` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/ban-viet` → 301 `/desk`; giữ cặp `review`, `revision`+`decision` hợp lệ |
| `/desk/collections` | `/ban-viet/bo-suu-tap` | Collections (`pages/collections/owner.rs`) · PR 1 | `desk` (không phải editor) | `noindex, nofollow, no-store`, ngoài sitemap | Ưu tiên khớp trước `:id`; GET/HEAD `/ban-viet/bo-suu-tap` → 301 `/desk/collections` |
| `/desk/new`, `/desk/new?sketch=:uuid` | — | Editor (Viết thử) · #1521 | `desk` | `noindex, nofollow, no-store`, ngoài sitemap | Chỉ nhận ID Nét. Đề bài lấy từ API, không lấy từ URL |
| `/desk/:id` | `/ban-viet/:id` | Editor (`pages/desk.rs`) · PR 1 | `desk` (chế độ editor tập trung) | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/ban-viet/:id` → 301 `/desk/:id` |
| `/desk?review=:id` | `/ban-viet/:id/kiem-duyet` | Desk Review (`pages/desk_review.rs`) · PR 1 | `desk` | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD → 301 một bước `/desk?review=:id` (giữ `revision`+`decision` hợp lệ nếu có) |
| `/desk/:id/read` | — | Xem bản nháp (`pages/draft_read.rs`) · #1153 | `desk` (không phải editor) | `noindex, nofollow, no-store`, không SSR nội dung, ngoài sitemap | Không có dạng cũ; Bàn viết mở trang này trước khi tác giả bấm Sửa |
| `/desk/:id/revisions/:revision` | `/ban-viet/:id/ban/:revision` | Submitted Revision (`pages/submitted_revision.rs`) · PR 1 | `desk` (không phải editor) | `noindex, nofollow, no-store`, không SSR nội dung, ngoài sitemap | GET/HEAD → 301 `/desk/:id/revisions/:revision` |
| `/moderation` | — | Hàng chờ duyệt của Moderator (`pages/moderation/queue.rs`) · #1298 | `moderation` (mobile: `me`) | `noindex, nofollow, no-store`, không SSR nội dung, ngoài sitemap | Bỏ `/` cuối bằng 301. `/kiem-duyet` cũ giữ 404 |
| `/moderation/cases/:id` | — | Màn duyệt một bài (`pages/moderation/case.rs`) · #1298 | `moderation` (mobile: `me`) | `noindex, nofollow, no-store`, không SSR nội dung, ngoài sitemap | Bỏ `/` cuối bằng 301. `/kiem-duyet/ca/:id` cũ giữ 404 |
| `/notifications` | `/thong-bao` | Notifications (`notifications/inbox.rs` & Service Worker) · PR 1 | `notifications` (tải Inbox) | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD `/thong-bao` → 301 `/notifications`; Service Worker `notificationclick` mở `/notifications` |
| `/notifications/comments/:id/:version` | `/thong-bao/nhan-xet/:id/:version` | Notifications (`notifications/destinations.rs`) · PR 1 | `notifications` (không tự tải Inbox) | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD → 301 `/notifications/comments/:id/:version` |
| `/notifications/works/:id/endorsers/:revision` | `/tac-pham/:id/tham/:revision` | Notifications (`notifications/destinations.rs`) · PR 1 | `notifications` (không tự tải Inbox) | `noindex, nofollow, no-store`, ngoài sitemap | GET/HEAD → 301 `/notifications/works/:id/endorsers/:revision` (tách khỏi Reader) |
| `/@:handle/da-luu` *(ngoại lệ cũ → `/me/saved`)* | `/@:handle/da-luu` | Saved Works (`pages/saved_profile.rs`) · PR 1 | Không sáng tab trước xác minh | HTTP 404, `noindex, nofollow, no-store`, ngoài sitemap | **Không 301 HTTP.** Chỉ sau khi trình duyệt xác minh đúng chủ và handle hiện hành mới replace sang `/me/saved`. Khách, khác chủ, đổi phiên và lỗi giữ giao diện 404. |
| `/w/:id/:slug` | `/tac-pham/:id` | Reader (`pages/mod.rs`) · PR 2 | `explore` | Công khai khi `Published`; replacement/lỗi `noindex` | 301 theo tiêu đề của revision đang công khai |
| `/sketches`, `/sketches?tag=…` | Không có | Danh sách Nét | `sketches` | Canonical `/sketches`, không lưu đệm | Có thẻ thì `noindex`. Chỉ đường dẫn không lọc vào sitemap |
| `/sketches/:id/:slug` | Không có | Nét (`pages/sketch.rs`) | Thu gọn rail, ẩn thanh dưới | Công khai khi có bản đang đăng, không lưu đệm | GET/HEAD thiếu hoặc sai slug → 301 sau khi kiểm tra bản công khai. Slug biên tập tối đa 160 byte, độc lập với nhan đề. Bài đã rút → 404 |
| `/collections/:id/:slug` | `/bo-suu-tap/:id` | Collections (`pages/collections.rs`) · PR 2 | `explore` | Công khai khi hiển thị | 301 theo tên hiện tại của bộ công khai |
| `/tags/:tagId/:slug` | `/the/:slug` | Taxonomy (`pages/discovery.rs`) · PR 2 | `explore` | Công khai khi thẻ hợp lệ | Tra slug Unicode cũ trước rồi 301 sang `/tags/:tagId/:slug` |
| `/@:handle` | `/@:handle` | Author (`pages/handle.rs`) · giữ nguyên | `explore` (hoặc `me` khi xác nhận chính chủ) | Công khai theo quyền; alias 301 tới handle hiện hành | Chỉ nhận `@` hợp lệ |
| `/@:handle/followers` | `/@:handle/nguoi-theo-doi` | Social (`pages/follow.rs`) · PR 2 | `explore` | Công khai/riêng tư theo quyền danh sách | Web xác thực và chuẩn hóa href cũ/mới đúng hướng |
| `/@:handle/following` | `/@:handle/dang-theo-doi` | Social (`pages/follow.rs`) · PR 2 | `explore` | Công khai/riêng tư theo quyền danh sách | Web xác thực và chuẩn hóa href cũ/mới đúng hướng |

### Tương thích trang công khai (#1124)

- App HTTP v1 giữ hậu tố cũ trong cả projection công khai, danh sách riêng và alias để Web N−1 tiếp tục đọc được. Web N đọc hai hậu tố theo đúng hướng và tạo đường dẫn mới sau xác thực. API vẫn dùng `followers` và `following`.
- Worker standalone lấy metadata bằng HEAD trên chính tài liệu (phương án A). Xem [ranh giới Edge](../engineering/edge-frontend-implementation.md). Khi mất origin trả 503. Khi rollback, giữ App nhận hai họ đường dẫn cho tới khi mọi bản Web còn lưu đã hết hiệu lực.
- CMP dùng `reader_documents` trong [fixture dùng chung](canonical-urls-fixtures.json). Cả đường cũ, đường chỉ có ID và đường có slug đều trả về cùng WorkId. Đích không chứa query riêng và không phụ thuộc việc trình duyệt có thực hiện 301.

### Quy ước query và fragment

- Tiếp nhận song song cả tên mới và tên cũ trên Web ngay từ PR 1:
  - `comment` và `nhan-xet` (mở đúng nhận xét trên Reader, kèm `#comment-…`).
  - `endorsement-revision` và `ban-tham` (mở vùng Thấm trên Reader, kèm `#work-endorsement`).
  - `collection` và `bo-suu-tap` (ngữ cảnh tuyển tập trên Reader).
  - `collection-cursor` và `trang-bo-suu-tap` (phân trang tuyển tập).
  - `search=authors` và `mode=authors` (tìm tác giả trên Khám phá).
- Giữ `q`, `tag` (lặp đúng giới hạn), `cursor`, `search`, `mode`, `from_tag`, `review`, `revision`,
  `decision` đúng route.
- Tham số `next` chỉ được phép đi qua parser nội bộ có kiểu: chấp nhận đường dẫn nội bộ hợp lệ của
  Product (`/desk`, `/desk/new`, `/desk/new?sketch=:uuid` với đúng một UUID dạng thô,
  `/desk?review=…`, `/desk/:id/revisions/:rev`, `/@:handle`, danh sách theo dõi,
  `/?mode=following`, cùng dạng cũ `/ban-viet…` được chuẩn hóa sang `/desk…`); từ chối mọi URL
  ngoài, `//`, `\`, separator mã hóa (`%2f`, `%5c`), ký tự điều khiển hoặc `next` trùng lặp.
- Giữ nguyên fragment phía trình duyệt `#comment-…`, `#work-endorsement`, `#quyen-rieng-tu`,
  `#dia-chi-tac-gia`, `#desk-review`. Giao thức HTTP không nhận fragment từ request; khi `Location`
  không có fragment, trình duyệt tự bảo toàn fragment gốc (như `/toi/chinh-ho-so#quyen-rieng-tu`
  → `/me/edit#quyen-rieng-tu`).

## E · Bảng route Vink Admin (PR 3 · `#1125`)

Chạy trên host Staff độc lập (`admin.vink.forum`, xem [admin-edge.md](../../infra/production/admin-edge.md));
không nằm trong router Product Web.

| Đường dẫn hiện tại | Đường dẫn chuẩn (PR 3) |
| --- | --- |
| `/` | `/` |
| `/thanh-vien` | `/members` |
| `/thanh-vien/:id` | `/members/:id` |
| `/thanh-vien/:id/ghe-cuoi` | `/members/:id/last-seat` |
| `/kiem-duyet` | `/moderation` |
| `/kiem-duyet/ca/:id` | `/moderation/cases/:id` |
| `/kiem-duyet/tac-pham/:id` | `/moderation/works/:id` |
| `/kiem-duyet/phan-doi/:id` | `/moderation/appeals/:id` |
| `/kiem-duyet/nhan-xet/:id` | `/moderation/comments/:id` |
| `/phan-hoi` | `/feedback` |
| `/phan-hoi/tai-khoan/:id` | `/feedback/accounts/:id` |
| `/phan-hoi/bao-cao/:id` | `/feedback/escalated/:id` |
| `/he-thong` | `/system` |
| `/he-thong/nhat-ky` | `/system/audit-log` |
| `/he-thong/thong-ke` | `/system/analytics` |

Host kiểm thử Staff đối chiếu 15 dòng trong [fixture](canonical-urls-fixtures.json).
GET/HEAD của bookmark cũ trả 301 trực tiếp trước SPA, giữ nguyên UUID và hai lane riêng.
Chỉ giữ `q` và `cursor` đơn trị, không rỗng và không có ký tự điều khiển. Không chuyển tiếp `next`.
Đây là chính sách tương thích của host kiểm thử, không thay bộ lọc hay quyền API.
Đối chiếu [runbook](../../infra/production/admin-edge.md) trước khi chuẩn bị candidate.

Trên SPA Vink Admin, ba trang `/moderation/works/:id`, `/moderation/cases/:id` và `/moderation/comments/:id`
chấp nhận thêm tham số đơn trị tùy chọn `?from=/feedback/escalated/:id` (`#1459`, `CHOICE-01`) để hiển thị
nút “Về báo cáo”. Giá trị được kiểm tra nghiêm ngặt chỉ nhận đường dẫn báo cáo chuyển lên nội bộ
một đoạn (`[A-Za-z0-9_-]+`); mọi giá trị khác hoặc trỏ ra ngoài bị bỏ qua và nút quay lại giữ
“Kiểm duyệt & AI” (`/moderation`).

## F · Liên kết sâu trên Mobile (PR 4 · `#1126`)

- Android App Links và iOS Universal Links chỉ nhận HTTPS trên host chuẩn `vink.forum` cho Reader
  (`/w/` và `/tac-pham/`) trước.
- Các đường dẫn hợp lệ khác của Web (`/`, `/@:handle`, `/@:handle/{followers,following,nguoi-theo-doi,dang-theo-doi}`, `/collections/:id(/:slug)`, `/bo-suu-tap/:id`, `/tags/:id(/:slug)`, `/the/:slug`, `/privacy`, `/terms`) trả `VinkLink.WebFallback(safeWebUrl)` để mở bằng trình duyệt theo host an toàn, không tạo vòng lặp mở lại ứng dụng.
- Hai trang công khai `/privacy` và `/terms` chỉ mở trên Web theo đường dẫn chuẩn, bỏ dấu gạch chéo cuối, query và fragment. `/settings/privacy` và bí danh `/toi/quyen-rieng-tu` vẫn là đường dẫn riêng tư bị từ chối.
- Mở rộng sang `/@`, `/collections/`, `/tags/` khi có đích native và chính sách fallback tương ứng.
- Ứng dụng phân giải trực tiếp `WorkId` từ cả đường dẫn mới (`/w/:id`, `/w/:id/:slug`) và cũ (`/tac-pham/:id`) qua [`VinkLinks.parse`](../../apps/vink-mobile/core/src/commonMain/kotlin/vink/mobile/core/reader/ReaderLink.kt) mà không phụ thuộc redirect HTTP, giữ [`ReaderRemote`](../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/data/remote/ReaderRemote.kt) tắt `followRedirects` với base API tin cậy từ cấu hình.
- **Lựa chọn kỹ thuật CHOICE-01 (chọn phương án A):** tách bộ phân tích URL thuần Kotlin stdlib tại `:core` (`VinkLinks.parse`) và adapter khởi chạy/điều hướng tại `:shared` (`ReaderLinkEntry.open`, `ReaderRuntime.openLink`). Lý do: repo hiện chưa có app shell phát hành cho Android (`#1062`) và iOS (`#1063`), đồng thời guard nguồn `checks::mobile` cấm `java.net`/`android.net`/`platform.*`/`io.ktor` trong `:core` và `:shared.runtime`; phân tích chuỗi URL gốc trực tiếp bảo đảm cùng quy tắc decoding (`%2f`, `%5c`, `%25`, `.`/`..`, cổng `:443`, thông tin đăng nhập, slug NFC/NFD) trên JVM, Android và iOS. Đánh đổi: host shell `#1062`/`#1063` phải truyền chuỗi URL thô (`Intent.dataString` / `NSURL.absoluteString`) thay vì URI đã normalize của OS; được kiểm bằng `canonical-urls-fixtures.json` trên JVM và bộ test chung trên `iosSimulatorArm64Test`.

- Khi nhận kết quả Web, host chỉ mở `safeWebUrl` bằng trình duyệt tách khỏi handler của ứng dụng. Chuyển đúng một lần qua callback `openWeb` hoặc xử lý kết quả trả về. Không gửi lại URL vào intent của ứng dụng. Với `Rejected`, không mở URL thô và không gửi yêu cầu Reader.
- Host truyền chuỗi gốc với scheme và tên miền ASCII, prefix Reader nguyên văn. Trình phân tích giữ ngữ cảnh công khai theo route khi chuyển sang Web, loại `next` và không chuyển query hay fragment vào API Đọc.

### Đặc tả nối host cho `#1062` (Android) và `#1063` (iOS)

Repo hiện chỉ có thư viện sản phẩm `:core`, `:shared` và host chẩn đoán Preview; **chưa có** app shell phát hành, application/bundle ID sản phẩm, chứng thư ký hay tệp `.well-known` trên `vink.forum`.

- **Android App Links (`#1062`):**
  - `AndroidManifest.xml` của app shell đặt `android:launchMode="singleTop"` (hoặc tương đương), nhận cả `onCreate` (cold start) lẫn `onNewIntent` (warm start) và chuyển `intent.dataString` vào `ReaderLinkEntry.open(...)` / `runtime.openLink(...)`.
  - `<intent-filter android:autoVerify="true">` cho `ACTION_VIEW` + `DEFAULT` + `BROWSABLE`:
    - `android:scheme="https"`, `android:host="vink.forum"`
    - `android:pathPrefix="/w/"` và `android:pathPrefix="/tac-pham/"` (lọc loại trừ `/tac-pham/*/tham/*` ngay trong `VinkLinks.parse` → `ForbiddenPath`).
  - Lược đồ `https://vink.forum/.well-known/assetlinks.json`:
    ```json
    [{
      "relation": ["delegate_permission/common.handle_all_urls"],
      "target": {
        "namespace": "android_app",
        "package_name": "CHƯA CẤP — chốt ở #1062",
        "sha256_cert_fingerprints": ["CHƯA KÝ — fingerprint khóa phát hành"]
      }
    }]
    ```
- **iOS Universal Links (`#1063`):**
  - Entitlement `com.apple.developer.associated-domains`: `applinks:vink.forum`.
  - Cold start và warm start nhận URL từ `onOpenURL` / `NSUserActivity` (`webpageURL?.absoluteString`) và chuyển chuỗi thô vào `ReaderLinkEntry.open(...)` / `runtime.openLink(...)`.
  - Lược đồ `https://vink.forum/.well-known/apple-app-site-association` (đặt quy tắc `exclude` cho `/tac-pham/*/tham/*` **trước** mẫu cho phép):
    ```json
    {
      "applinks": {
        "details": [{
          "appIDs": ["CHƯA CẤP — TeamID.BundleID ở #1063"],
          "components": [
            { "/": "/tac-pham/*/tham/*", "exclude": true },
            { "/": "/w/*" },
            { "/": "/tac-pham/*" }
          ]
        }]
      }
    }
    ```
- **Điều kiện còn thiếu để nghiệm thu thiết bị thật:** cần hoàn tất app shell `#1062` và `#1063`, cấp `package_name` / `sha256_cert_fingerprints` / `TeamID.BundleID` thật, xuất bản `.well-known` trên edge `https://vink.forum`, và chạy kiểm tra mở link trên Android + iOS thật (cả đã cài lẫn chưa cài app).

## Quy tắc chuyển hướng, an toàn và lựa chọn kỹ thuật CHOICE-01

- **Chuyển hướng tĩnh một bước:** chỉ áp dụng cho `GET` và `HEAD`. `POST` và phương thức ghi khác
  từ chối bằng `405` (không 301). Chuẩn hóa scheme/host (`http:`/`www.`) cùng đường dẫn cũ tĩnh và
  dấu `/` thừa trong một lần chuyển hướng. Đích luôn tạo từ hằng route đã biết và mã hóa từng segment
  một lần, không phản chiếu `Host` tùy ý, không nhận `next` làm `Location`, chặn encoded separator
  (`%2f`/`%5c`) và dot segment (`.`/`..`).
- **Tách riêng ngữ cảnh điều hướng và tải Inbox:** `Destination::Notifications` đánh dấu mục đang
  chọn cho cả `/notifications`, `/notifications/comments/:id/:version` và
  `/notifications/works/:id/endorsers/:revision`; riêng việc mở/tải danh sách Inbox và hành vi
  `page_only` chỉ bật trên đúng trang `/notifications`.
- **CHOICE-01 (chọn phương án B):** bảng route tĩnh hiện có quy mô nhỏ (~12 mẫu đường dẫn cũ và
  chuẩn hóa dấu `/` cuối), đồng thời Cloudflare Worker (`infra/cloudflare/production/worker.mjs`)
  đóng gói trực tiếp không qua bước sinh mã. Vì vậy chọn matcher có kiểu ở Rust
  ([`apps/vink-web/src/routes.rs`](../../apps/vink-web/src/routes.rs), dùng chung cho Web và legacy
  SSR) cùng matcher tương ứng trong Worker (`worker.mjs` và `dev-server.mjs`), kiểm chống lệch bằng
  cùng một bộ fixture JSON chuẩn ([`canonical-urls-fixtures.json`](canonical-urls-fixtures.json)).
  Đánh đổi: cần cập nhật hai host khi thêm quy tắc tĩnh mới; rủi ro lệch được chặn bởi test đối chiếu
  fixture ở cả Rust và Node, kèm kiểm đột biến (cố ý đổi một alias ở một host để xác nhận test bắt lỗi).
- **Kế hoạch rollback:** giữ khả năng đọc cả hai họ URL ở client/parser; nếu phát sinh sai đích,
  lộ dữ liệu hoặc mất Back, dừng phát liên kết mới và khôi phục đồng bộ router, Worker, metadata và
  guard về bản tương thích trước đó mà không đảo chiều 301 đã phát.
