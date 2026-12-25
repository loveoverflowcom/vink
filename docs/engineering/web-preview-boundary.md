# Ranh giới Web production, Preview và Test

[#479](https://github.com/loveoverflowcom/vink/issues/479) ghi quyết định ngày 24/11/2026:
màn thử nghiệm biểu cảm thuộc Preview. Nguồn trước thay đổi `develop@93034f7`.
Ngày 26/11/2026 chủ sản phẩm yêu cầu tách mock/preview thành một app riêng trong `apps/` và bỏ
màn quản trị kiểm duyệt khỏi Web (yêu cầu trực tiếp, chưa phải signoff, Epic
[#554](https://github.com/loveoverflowcom/vink/issues/554)). PR 1/4
([#552](https://github.com/loveoverflowcom/vink/issues/552)) chuyển host thực thi sang
[app Preview](../../apps/vink-preview/README.md); [#555](https://github.com/loveoverflowcom/vink/issues/555)
gỡ route staff. [Proposal kiến trúc](../decisions/proposals/ui-system/VDR-WEB-PREVIEW-BOUNDARY.r1.toml)
còn `PENDING`; việc di chuyển không đổi trạng thái đó.

| Phân loại | Surface và caller | Owner, quyết định |
| --- | --- | --- |
| PRODUCT | `/`, `/tags/:tagId/:slug`, `/w/:id/:slug`, `/w/:id`, `/the/:slug`, `/tac-pham/:id` | Khám phá/Reader gọi public reads có phân trang, SSR và cache. URL cũ phân giải qua metadata công khai ([#1124](https://github.com/loveoverflowcom/vink/issues/1124)). |
| PRODUCT | `/desk/collections`, `/collections/:id/:slug`, `/collections/:id`, `/bo-suu-tap/:id` | Quản lý bộ của phiên đã xác nhận (`/ban-viet/bo-suu-tap` → 301) và trang đọc tuyển tập công khai (phân giải theo ID ở #1124). |
| PRODUCT | `/desk`, `/desk/:id` | Desk tác giả, DraftSession/CodeMirror, trạng thái kiểm duyệt (`/desk?review=:id`; `/ban-viet*` và `/ban-viet/:id/kiem-duyet` → 301 một bước theo [đặc tả URL](../architecture/canonical-urls.md)). |
| PRODUCT | `/desk/:id/read` | Xem bản nháp chỉ đọc của tác giả (#1153). Đọc nháp trong trình duyệt, không SSR nội dung, `noindex, nofollow`, không lưu storage. Nằm trong nhóm tách `desk` của bản CSR. |
| PRODUCT | `/desk/:id/revisions/:revision` | Bản đã gửi chỉ đọc của tác giả ([PUB-SUBMITTED-READ-01](../domains/publication/submitted-revision.md), #1002; `/ban-viet/:id/ban/:revision` → 301). Đọc trong trình duyệt, không SSR nội dung, `noindex, nofollow`, không lưu storage. Nằm trong nhóm tách `desk` của bản CSR. |
| PRODUCT | `/notifications`, `/notifications/comments/:id/:version`, `/notifications/works/:id/endorsers/:revision` | Hộp thư thông báo, quyết định nhận xét riêng và danh sách người đã Thấm (`/thong-bao*`, `/tac-pham/:id/tham/:revision` → 301). |
| PRODUCT | `/moderation`, `/moderation/cases/:id` | Hàng chờ và màn duyệt tác phẩm cho Moderator còn bổ nhiệm ([LayoutSpec](../domains/moderation/product-moderation-layout.md), #1298). Trang vỏ riêng tư, đọc trong trình duyệt, không SSR nội dung, `noindex, nofollow`, không lưu storage. Người không có quyền thấy trang không tìm thấy và không gửi yêu cầu kiểm duyệt. Nằm trong nhóm tách `moderator_review` của bản CSR. |
| RETIRED | `/kiem-duyet`, `/kiem-duyet/ca/:id`, `/kiem-duyet/phan-doi/:id` | [#555](https://github.com/loveoverflowcom/vink/issues/555) gỡ các màn, link, probe quyền trên trang Tài khoản và CSS chỉ dùng cho staff. URL cũ về 404. Nhân sự dùng [API được phân quyền](../domains/moderation/implementation.md#7-web-kiểm-duyệt). Vink Admin đích dùng bề mặt Staff riêng. |
| PRODUCT | `/me`, `/me/saved`, `/me/edit`, `/settings`, `/settings/account`, `/settings/account/delete`, `/settings/privacy` | Account/Profile sở hữu Tài khoản, Đã lưu, hồ sơ, Cài đặt, Quản lý/Xóa tài khoản và Quyền riêng tư (`/toi*` → 301 một bước, gồm `/toi/dia-chi` → `/me/edit#dia-chi-tac-gia`). |
| PRODUCT | `/privacy`, `/terms` | [Chính sách và điều khoản](../domains/accounts/legal-pages-design.md), dẫn từ Khám phá, Cài đặt và `/me`. SSR, không đọc phiên. Bản nháp nằm sau `VINK_LEGAL_DRAFT`, mặc định tắt. |
| PRODUCT | `/:author` và hai danh sách `followers`, `following` (đọc cả `nguoi-theo-doi`, `dang-theo-doi`) | Public author/follow resolver kiểm tên, quyền danh sách, alias và tombstone. |
| PRODUCT | `/:author/da-luu` | [Đã lưu](../domains/saved-works/implementation.md#hồ-sơ-web-389) giữ ngoại lệ xác minh chủ và handle hiện hành trước khi replace sang `/me/saved` (không 301 HTTP theo phiên). SSR trả 404 chung kèm `noindex, nofollow, no-store`. |
| PRODUCT | `vink-app → vink-web/ssr`, `vink-web/hydrate`, shared UI/patterns/Markdown, npm editor, điều hướng Rust, cache và `vink.css` | App và UX thật. Giữ edge và font, empty/brand, snippet có caller trong Web build, OCI và Pages. |
| PREVIEW_ONLY | EMO-01A, CSS pilot, npm dotLottie, JS/WASM, poster và NOTICE | `vink-ui-preview` trong `apps/vink-preview/leptos`. `/expressions.html` có HTML tĩnh và hydrate, link từ gallery. URL Web cũ qua NotFound. |
| PREVIEW_ONLY | `state.playground`, catalog/hash, inspector và mẫu màn hình | App Preview (Leptos, CMP Desktop) và specimen `:diagnostics`. Giữ CSS/Tailwind source riêng. |
| TEST_ONLY | Media/Notice hydration, sample WebP, captures | Fixture owner Preview (`apps/vink-preview/leptos/examples`), output `target/ui-preview/leptos`. Giữ. |
| TEST_ONLY | `perf-probe`, CDP fault fixtures và `LocalFixture` | Probe opt-in của browser lane. LocalFixture ràng `VINK_PROFILE=local`, loopback và fixture principal ở App server. Giữ gate hiện có. |
| TEST_ONLY | EMO manifest/Quint/Kani, Rust replay và generated Unicode CMP | `packages/expressions` vẫn phục vụ Preview và lanes kiểm. Web/App không có normal edge. |
| UNKNOWN | Các candidate tương lai chưa xác nhận authority | Ghi caller, nguồn và quyết định còn thiếu trước khi dọn. |

[#747](https://github.com/loveoverflowcom/vink/issues/747) bổ sung giao diện Moderator cộng đồng
có grant trong Product, giữ màn hình quản trị ở Vink Admin riêng. [Đặc tả V1](../domains/moderation/community-moderation-v1.md#phép-đo-của-lát-triển-khai)
sở hữu phép đo AC-09 và CHOICE-PERF-01. [#746 / PR #782](https://github.com/loveoverflowcom/vink/pull/782)
đã kiểm chứng cách ly entry, dependency và artifact bằng một consumer Staff kiểm thử; Vink Admin
thay consumer đó bằng ứng dụng thật bên dưới. Gate vận hành Q14 vẫn đóng.

Nguồn: [router](../../apps/vink-web/src/lib.rs), [App Cargo](../../services/vink-app/Cargo.toml),
[Web build](../../xtask/src/build.rs), [Preview build](../../xtask/src/ui_preview.rs),
[app Preview](../../apps/vink-preview/README.md),
[Web CSS](../../packages/ui-system/leptos/tailwind/web.css), [Preview CSS](../../packages/ui-system/leptos/tailwind/preview.css)
và [server identity](../../services/vink-app/src/identity/mod.rs).

## Kiểm đường dẫn Product và Admin

Guard [web_boundary](../../xtask/src/web_boundary.rs) so từng khai báo Leptos với danh mục
riêng của host và kiểm literal trong helper Rust bằng cây token. Chạy qua
`verify static repo`. Khi thêm route, đối chiếu [bảng chuẩn](../architecture/canonical-urls.md),
kiểm thứ tự tĩnh trước động và thêm ca âm cho alias cũ. Giữ ngoại lệ hữu hạn theo đúng
parser hoặc transport. Guard không suy được kết quả của mọi phép ghép chuỗi khi chạy,
nên phải kiểm cả liên kết, Back và focus qua trình duyệt.

## Vink Admin và cách ly build

| Bề mặt | Entry, projection và client | CSS, artifact và phép kiểm |
| --- | --- | --- |
| Product | `apps/vink-web` sở hữu router, editor, CurrentAccount và client nghiệp vụ. Owner phiên dùng kênh `vink-session`. App có thể render SSR qua feature `legacy-ssr`. | `web.css`, `target/site/pkg` cho hydrate và `target/spa/_v/<revision>/pkg` cho CSR. Pages nhận inventory Product qua packager hiện hành. |
| Preview | `apps/vink-preview/leptos` sở hữu catalog và specimen bằng dữ liệu mẫu. | `preview.css`, `target/ui-preview/leptos`. Chạy `cargo xtask verify preview`. |
| PRODUCT (Staff) | [Vink Admin](../../apps/vink-admin-web/README.md) (`apps/vink-admin-web`, crate `vink-admin-web`, CSR) sở hữu route của bốn nhóm (#747 Q13), shell rail/thanh dưới, projection Staff, scope `vink-admin`, kênh `vink-admin-session`, client `/api/v1/staff/*`, đăng nhập hai yếu tố và hộp xác thực lại. App và Identity quyết định phiên, ghế và quyền đối với từng request. Dùng `vink-ui`, `vink-patterns`, `vink-intl` (số và giờ Việt Nam của Thống kê, #1030), `vink-web-auth`, `vink-read-lifecycle` (#933, không dependency); không phụ thuộc Product, Preview, editor hay crate dịch vụ. | `admin.css` (quét `apps/vink-admin-web/src` và thư viện), `cargo xtask build admin [--release]` dựng `target/admin/site` (HTML, bootstrap ngoài, WASM, CSS, snippet, font) và `vink-admin-web-manifest.json` ghi profile, target, bindgen, digest từng file. `verify web --scenario publication --capture checks` (và `--scenario admin-analytics` cho Thống kê) phục vụ gói qua [host loopback](../../xtask/fixtures/admin-host/serve.mjs) với CSP, OTP thật và DB scratch. Edge production: [runbook](../../infra/production/admin-edge.md), chưa kích hoạt. |

Mỗi bề mặt có entry cụ thể. Từ #931, tên build của Vink Admin (thư mục, Cargo package và file gói `vink-admin-web*`) theo package `vink-admin-web`; tên sản phẩm, host `admin.vink.forum`, `/api/v1/staff/*`, scope `vink-admin`, kênh `vink-admin-session` và lệnh `cargo xtask build|verify admin` là định danh runtime có vòng đời riêng. Vink Admin dùng compiler Tailwind và cache biên dịch Cargo chung, dựng lại thư mục đóng gói riêng từ đầu và chép font của UI System mà `tokens.css` tham chiếu. Product giữ quy trình phát hành editor, receipt theo output, prefix revision và namespace nội dung. Guard `verify static repo` đọc normal graph đã resolve của từng root và target: Product (SSR, hydrate, CSR) không được chứa `vink-admin-web`, Admin không được chứa app khác, crate dịch vụ, Axum hay SQLx; artifact Product và gói Pages từ chối mọi file `vink-admin*`. Script của Vink Admin chỉ gồm glue wasm-bindgen, bootstrap `vink-admin-web-boot.js` và snippet Intl của `Timestamp`; không có script inline. [#747](https://github.com/loveoverflowcom/vink/issues/747) ghi quyết định sản phẩm, [#781](https://github.com/loveoverflowcom/vink/issues/781) đồng bộ đặc tả. Phát hành Vink Admin có gate vận hành riêng.

## Script trong Product Web

Leptos sở hữu state và lifecycle. [History/focus](../../apps/vink-web/src/profile_return.rs) giữ locator theo entry và scope. NavigationGuard xử lý leave/overlay; read_events báo hint để route đọc lại. [Guard](../../xtask/src/web_boundary/scripts.rs) duyệt normal graph của Web, script trong Rust/HTML và snippet trong package.

| Ngoại lệ | Caller và ranh giới |
| --- | --- |
| CodeMirror/Lezer, editor bridge | Document và Comment dùng buffer, IME, undo và incremental decoration của editor. Riêng Document dùng [search.ts](../../apps/vink-web/editor/src/search.ts) để tìm và thay thế cục bộ trong nguồn bằng CodeMirror. Câu tìm và chữ thay không gửi lên mạng hay ghi vào bộ nhớ trình duyệt. Thao tác thay đổi bài đi qua lịch sử và autosave hiện có. Rust sở hữu Markdown/title. Comment tải runtime khi bấm Aa hoặc chọn chữ; textarea đã chỉnh giữ node và áp dụng lệnh Markdown chung qua `document.execCommand('insertText')` để tham gia lịch sử native. Lệnh bị chặn trong composition và không thực hiện mạng hay submit. Khi toolbar mở, adapter đọc trạng thái Đậm/Nghiêng theo selection từ cùng grammar CommonMark; không thay buffer hay history. |
| Chèn và chuẩn bị ảnh (#1218, #1219) | [images.ts](../../apps/vink-web/editor/src/images.ts) giữ chỗ đứng và khung ảnh trong preset Document, [Worker](../../apps/vink-web/editor/src/images/worker.ts) chuẩn bị tệp, [Rust](../../apps/vink-web/src/pages/desk/images.rs) sở hữu phiên, hàng đợi và API. Worker là file `vink-image-worker.js` cùng origin theo `worker-src 'self'` của Edge, chỉ tải ở ảnh đầu tiên và không gọi mạng. Bàn viết chỉ bật khi App nhận ảnh. Reader và Comment không dùng. [Hợp đồng](../../apps/vink-web/editor/README.md#chèn-ảnh-1219). |
| Appearance, CSR entry và rail parser-time | Đồng bộ manifest theo OS, khởi phát preflight dùng một lần `no-store` cho `GET /api/v1/auth/session` (hủy ngay khi có tín hiệu `BroadcastChannel("vink-session")`, không đụng `localStorage` hay `data-theme`), khởi động standalone, hoặc chiếu ARIA trước WASM. Rust cung cấp breakpoint và expanded từ WindowClass/NavLayout. |
| Splitter release (#903, #490) | `cargo xtask build spa --release` và `cargo xtask build web --release` mặc định sinh `__wasm_split.js` cùng core. Loader tải closure theo cùng revision, kiểm SHA-256 bằng SRI trước instantiate, bỏ credentials, timeout 15 giây và chỉ memoize lần thành công. Rust sở hữu UI retry và lifecycle của route. Xtask kiểm manifest và byte Brotli trước publish, kể cả khi bindgen dùng lại receipt. |
| JSON-LD công khai | [Metadata](../../apps/vink-web/src/pages/metadata.rs) ghi dữ liệu WebSite hoặc CreativeWork vào script kiểu `application/ld+json`. Serializer mã hóa dấu phân cách HTML trong dữ liệu công khai. |
| Timestamp inline | Adapter trong [timestamp.rs](../../packages/ui-system/patterns/leptos/src/timestamp.rs) gọi Intl/Date để lấy timezone và format theo môi trường của người đọc. |
| Service Worker Web Push (#940) | [`/vink-service-worker.js`](../../apps/vink-web/service-worker/vink-service-worker.js), scope `/`, do xtask copy ra gốc site. Chỉ xử lý `push` và `notificationclick`: hiện câu trung tính cố định và mở `/notifications` cùng origin. Không `fetch` listener, cache hay request mạng. Rust đăng ký worker và giữ permission, subscription, session qua `web-sys`. |
| IndexedDB | JS giữ transaction và báo complete/abort. [Rust](../../apps/vink-web/src/public_persistence/state.rs) kiểm dữ liệu, phiên bản ghi và ngân sách ngay trong callback đồng bộ. |

Ngoại lệ FFI do owner cho phép tại #903 chỉ áp dụng cho điểm tách khai báo trong [split_routes.rs](../../apps/vink-web/src/split_routes.rs). Với Leptos 0.8.23, `wasm_split_macros` 0.2.2 sinh import/export C, callback qua function table và khởi tạo `LazySplitLoader` của `wasm_split_helpers` 0.2.3. Core, loader và closure phải cùng build. Mỗi lần đổi pin hoặc ABI phải review expansion và chạy lại kiểm 404, sai digest, retry và tab qua rollback. Các crate tiếp tục kế thừa `unsafe_code = "forbid"`. Ngày 25/12/2026 owner duyệt dùng cùng các điểm tách cho bản SSR + hydrate khi giao việc tách route ở #490. Route của HTML máy chủ tải nhóm của mình trước khi hydrate. `VINK_WASM_SPLIT=0` dựng bản một khối cho cả hai.

## App Preview vật lý (#552)

Trước PR này host Leptos nằm lồng trong thư mục thư viện `packages/ui-system/leptos/preview` và
host CMP Desktop trong `packages/ui-system/cmp/preview`. Guard đã cô lập chúng khỏi normal graph
và package Web; vấn đề là owner và vị trí, chưa có số đo cho thấy rò rỉ. Inventory tại
`develop@261ce09` và sau di chuyển:

| Hạng mục | Vị trí, caller | Phân loại và cô lập |
| --- | --- | --- |
| Host Leptos `vink-ui-preview` | `apps/vink-preview/leptos` (workspace member); `cargo xtask build\|dev\|verify preview`, `ui-preview leptos …` | PREVIEW_ONLY. Guard normal graph từ chối theo tên crate, theo root `apps/vink-preview` và thành phần đường dẫn `preview/examples/fixtures` cho Web SSR, hydrate, CSR, API-only và App default. Manifest thư viện bị `verify quick` cấm phụ thuộc `vink-ui-preview`. |
| Host CMP Desktop `:preview` | `apps/vink-preview/cmp`, Gradle root `packages/ui-system/cmp` map `projectDir` (như `:patterns`) | PREVIEW_ONLY. `:ui`/`:patterns`/`:diagnostics`/`:core`/`:shared` bị cấm `project(":preview")`; `:preview` phụ thuộc một chiều vào `:shared` + `desktopPreviewBridgeElements` và đồng bộ 4 fixture `reader.*.pb` vào `build/generated/reader-fixtures` lúc build (`#1183`, PR #1187), `:shared:verifyProductArtifacts` chặn bridge/Preview/diagnostics/`.pb` khỏi `desktopJar`; output `apps/vink-preview/cmp/build`. |
| Fixture hydrate, sample WebP, dotLottie npm | `apps/vink-preview/leptos/{examples,expressions}`; WebP sinh từ `packages/ui-system/shared` lúc build | TEST_ONLY/PREVIEW_ONLY, chỉ ghi vào `target/ui-preview/leptos`. |
| Ví dụ thông báo (counts/inbox/decisions) | `services/vink-app/contracts/http/v1/fixtures/notifications-examples.json`; test `vink-web` `notifications::state`, `notifications-smoke.mjs`, specimen Preview | TEST_ONLY, đặt cạnh contract Gateway thay vì trong host Preview, để test Product không đọc file của app Preview. Test provider `notifications_examples_match_fixture` so sánh toàn bộ fixture. |
| Probe `Select` | `packages/ui-system/leptos/e2e/select-geometry.mjs`; `preview-smoke.mjs` | TEST_ONLY của thư viện UI; không nằm trong crate hay artifact. |
| Tailwind | `web.css` quét `apps/vink-web/src`, `packages/ui-system/leptos/src`, `packages/ui-system/patterns/leptos/src`; `preview.css` quét thêm `apps/vink-preview/leptos/{src,examples}` và import `style/preview.css` của app | Hai entry ở package compiler pin; `xtask` kiểm allowlist `@source` từng entry. Product không quét source Preview. |
| OCI | `infra/Containerfile` sao cả context (cần đủ workspace member) nhưng chỉ build `web`, `api`, `worker`, `identity`, `vink-notifications`; image runtime chỉ nhận binary và `target/site{,-release}` | Source Preview có trong stage build, không được build hay ship. |
| Pages | `infra/cloudflare/production/artifacts.py` | Chặn `expressions/`, `preview/`, `fixtures/`, `vink-ui-preview-*`, `vink_ui_preview*`, `vink-preview*`, `expression_hydration*` trong package mới. |
| Capture | Product: `apps/vink-web/e2e/visual-evidence.mjs` (identity gồm thư viện, không gồm app Preview), output `target/verify-web`. Preview: `focus-capture.mjs`/`InteractionCaptureTest` (identity thêm `apps/vink-preview/{leptos,cmp}`), output `target/ui-preview/leptos/captures` và `apps/vink-preview/cmp/build/captures` | Host và output tách riêng. Corpus review phân loại Product scratch, specimen Preview và ảnh staff lịch sử. |
| Host chẩn đoán native và `:diagnostics` | `packages/ui-system/cmp/{diagnostics,androidDiagnostic,iosDiagnostic}`; opt-in `ui-preview android\|ios` | Qualification host của UI System, chưa chuyển trong PR 1/4 (cần Android SDK/Xcode để kiểm). `:diagnostics` là thư viện specimen dùng chung cho `:preview` và host native. Chuyển hay giữ là việc còn mở. |

## Đặt source và kiểm

- Chốt nơi chạy trước khi viết. Web và Preview/Test dùng được thư viện chung. Production nhận edge
  có caller nghiệp vụ, contract dữ liệu, lỗi, trợ năng và quyền rõ ràng. Specimen, mock và demo
  thực thi nằm trong `apps/vink-preview`; fixture có consumer Product đặt ở owner contract hoặc
  thư viện.
- Mẫu motion dùng Preview với poster, license và hành động mô phỏng. Markdown Live Preview
  trong editor là hành vi làm việc của tác giả. Chi tiết kiểm duyệt tác giả dùng phiên đã xác nhận.
- Để promote prototype, ghi caller thật, authority, fallback, route, dependencies, assets, kiểm
  tra tại runtime và quyết định sản phẩm còn mở. Giữ fixture để tiếp tục thử độc lập.
- CHOICE-01 B dùng đường dựng fixture tĩnh/hydrate hiện có để giữ no-JS và vòng đời. Gallery
  liên kết tới fixture; catalog chung giữa renderer giữ format hiện tại.
- CHOICE-02 kết hợp [guard](../../xtask/src/web_boundary.rs) của repo/build với
  [manifest Pages](../../infra/cloudflare/production/artifacts.py). Duyệt route literal cùng
  inventory, đọc normal graph cho SSR, hydrate và App, dọn cây snippet/pilot cũ rồi kiểm output.
  Pages chặn asset Preview trong package mới và đối chiếu archive đã lưu khi rollback.

## Bàn giao kiểm chứng

Build Web release, Preview, Chrome SSR/hydrate, Quint/Kani, Docker OCI và byte raw/gzip/brotli
trước–sau `NOT_RUN` trong lượt draft. Cần Rust/Cargo với target wasm và wasm-bindgen đúng bản repo,
Node/npm pin, Chrome, PostgreSQL scratch cho Web và Docker cho OCI.
Dùng `cargo xtask build web --release`, `cargo xtask build preview`, `cargo xtask verify preview`,
`cargo xtask verify quick`, `cargo xtask verify expressions`, `cargo xtask verify web --scenario main`.
Ảnh và số đo #57 giữ ở mốc lịch sử.
