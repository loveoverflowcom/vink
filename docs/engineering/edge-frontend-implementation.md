# Frontend standalone cho Vink

[ADR](../architecture/edge-frontend.md) · [Issue #504](https://github.com/loveoverflowcom/vink/issues/504) · [Proposal r2 đang chờ signoff](../decisions/proposals/platform/VDR-EDGE-FRONTEND.r2.toml)

## Build và chạy local

Từ gốc checkout sạch, với toolchain của Web trong [scoped workflows](scoped-workflows.md), chạy:

```sh
VINK_SPA_SIGN_IN=enabled VINK_SPA_FOLLOWING_FEED=enabled ./tools/local-budget run -- cargo xtask build spa --release
node apps/vink-web/dev-server.mjs target/spa 8080 3000
```

Mở `http://127.0.0.1:8080`, kể cả khi backend dừng. Gói frontend phát hành gồm `target/spa/index.html`, `_v/<git-sha>/pkg/` và `vink-service-worker.js`. Build cũng chép các nhóm tĩnh sang `_h/<digest>/` để host loopback phục vụ đúng URL của bản phát hành. Source archive thiếu thư mục Git cần truyền `VINK_SPA_REVISION` đủ 40 chữ số hex thường. Hai cờ `VINK_SPA_*` bật điều khiển tương ứng khi deployment đã bật backend, mặc định tắt. Backend quyết định quyền cho mỗi request.

`build spa --release` mặc định tạo gói WASM theo route và kiểm ngân sách trước khi công bố index. Đặt `VINK_WASM_SPLIT=0` để dựng monolith cho khảo sát hoặc cho một revision phát hành mới. Hai biến thể khác byte nên phải ở hai site kiểm riêng. Khi quay lại revision từng phát hành, giữ gói đã lưu cùng SHA và không dựng lại biến thể khác dưới namespace đó. [Ngân sách và cách đo](web-performance-baseline.md#ngân-sách-wasm-cho-standalone-905)

Trong terminal khác, với App/Identity scratch đã chuẩn bị và credential runtime phù hợp:

```sh
# Toolchain Rust native theo pin của checkout; không cài target WASM cho backend.
export RUSTUP_TOOLCHAIN="$(sed -n 's/^channel = "\([^"]*\)"/\1/p' rust-toolchain.toml)"
./tools/local-budget run -- cargo xtask build api
VINK_BIND=127.0.0.1:3000 VINK_PUBLIC_ORIGIN=http://127.0.0.1:8080 target/debug/vink-app serve-api
```

Node phục vụ asset ở loopback và chuyển API, health, robots và sitemap tới cổng App. Cần đặt public origin của App trùng URL frontend để các thao tác đăng nhập/lưu vượt kiểm tra Origin. Cấu hình socket/UID, mail outbox và DB của Identity theo [runbook auth](../domains/accounts/authentication-operations.md). Lane `cargo xtask verify web --scenario standalone` tự dựng scratch App/Identity và chạy Chrome. [Cấu hình credential test](scoped-workflows.md)

Target `api` của [Containerfile](../../infra/Containerfile) build `vink-app` với `--no-default-features --features api` và chạy `serve-api`. Target `worker` build package `vink-worker`. Cả hai đều bỏ Leptos. Lệnh `cargo xtask infra build-images docker linux/amd64 --api-only` đóng gói bốn image `api/worker/identity/notifications`. Workflow publish-images dùng `api_only=true` để kiểm tra và phát hành bộ này. Giữ `website=false` khi chọn bộ API. Build frontend và API chạy độc lập.

## Metadata của URL công khai

Host App với `legacy-ssr` và Worker dùng cùng quyết định trên metadata công khai của App. Worker standalone hỏi HEAD trên chính đường dẫn tài liệu, với `X-Vink-Document: 1`, không gửi cookie hay quyền người xem. App trả đích 301 hoặc đường dẫn đã xác minh qua `X-Vink-Public-Path`. Đường dẫn chuẩn có canonical và og:url ngay trước JavaScript. Khi mount, Rust gỡ hai thẻ tạm trước khi Leptos quản lý head. Lỗi origin trả 503, mọi phản hồi động dùng no-store. Shell tĩnh của trang riêng không cần lượt hỏi này.

| URL | Canonical và nội dung chia sẻ |
| --- | --- |
| `/` | Trang Khám phá có dữ liệu WebSite. Tìm kiếm giữ phạm vi, từ khóa, bộ lọc và cursor của kết quả. Xếp hạng giữ bảng và kỳ đang chọn. Feed cá nhân dùng noindex. |
| `/tags/:tagId/:slug` | Dùng ID và slug ASCII. Khóa lọc Unicode truyền riêng qua `X-Vink-Tag-Key`. Thẻ đang dùng lấy tên và mô tả công khai. |
| `/w/:id/:slug` | URL tác phẩm độc lập với ngữ cảnh quay lại. Bản Published cung cấp tiêu đề, trích đoạn và CreativeWork. Trang thay thế chỉ hiển thị dữ kiện theo chính sách thu hồi. |
| `/@handle` | Dùng địa chỉ hiện hành, bỏ cursor khỏi canonical. Preview dùng bút danh và bio công khai. |
| `/collections/:id/:slug` | Dùng ID và slug ASCII. Tên và mô tả lấy từ bộ sưu tập công khai đã duyệt. |

Hai host công bố PNG 96 px tại `/pkg/brand/ink-ring-badge-light-96.png`. Pages ánh xạ URL này tới asset của gói đang phục vụ và yêu cầu revalidate. Thẻ SVG thích ứng tiếp tục theo theme trình duyệt. Ảnh chia sẻ vuông dùng biểu tượng Vink có nền sáng 512 px. [Nguồn logo](../../apps/vink-web/assets/brand/README.md)

### Khám phá URL và quyền lập chỉ mục

Trên host công khai, Worker chuyển GET và HEAD của `/robots.txt`, `/sitemap.xml` và bốn tệp sitemap con tới App ở cả hai chế độ. App dựng URL bằng `VINK_PUBLIC_ORIGIN`. Sitemap tác phẩm gồm cả trang chủ. Ba tệp còn lại lấy handle hiện hành, ID và tên của thẻ đang hoạt động và bộ sưu tập từ projection công khai đã duyệt. Các tệp dùng `no-store`, bỏ `lastmod` và chỉ chứa URL gốc của từng thực thể. [Handler](../../services/vink-app/src/http/sitemap.rs) · [Truy vấn](../../services/vink-app/src/persistence/sitemap.rs)

| Document trên host công khai | Sitemap | Kết quả crawler |
| --- | --- | --- |
| Trang chủ, Reader Published, hồ sơ hiện hành, thẻ đang dùng, bộ sưu tập công khai đã duyệt | Có | SSR xuất metadata của projection. Standalone gắn URL đã xác minh cho trang động và lấy projection khi mount. |
| Reader Hidden, ReviewWithdrawn, AuthorDeleted có trang thay thế | Loại | SSR 200, noindex, no-store. Reader giữ thông tin thay thế và nhận xét theo quyền hiện hành. |
| Tác phẩm chưa từng công khai, đã xóa theo diện không còn trang hoặc không tồn tại | Loại | SSR và API Reader trả 404. Hồ sơ Gone có contract 410 riêng. Lỗi đọc tạm thời trả 5xx. Standalone phân giải trạng thái sau khi tải shell. |
| Bàn viết, tài khoản, thông báo, danh sách đã lưu, người Thấm và feed đang theo dõi | Loại | Worker gắn `X-Robots-Tag: noindex` trên document. Đăng nhập Vink Web mở trong giao diện, API kiểm tra phiên tại từng thao tác. |
| API, asset và biến thể query | Loại | API Reader có hợp đồng conditional read riêng. Robots cho phép tải asset để render. |
| Host Admin, preview và test | Loại | Host Admin có meta tĩnh và header riêng. Preview của Worker từ chối document, host test đã ngừng phục vụ. |

Mỗi tệp con có tối đa 50.000 URL, truy vấn chỉ lấy ID và nhãn công khai hoặc handle cùng tối đa một hàng bổ sung để phát hiện tràn. Khi một nhóm vượt giới hạn hoặc câu lệnh PostgreSQL quá ba giây, App trả 503 để crawler thử lại. Khi gần giới hạn, cần chia nhỏ nhóm đó trước khi tăng quy mô. [Quyền Reader](../domains/publication/author-authority.md) · [Host Admin](../../infra/production/admin-edge.md)

## Đóng gói, phát hành và rollback FE

Giữ hai thư mục artifact bất biến từ hai checkout sạch A và B. Tên phiên bản là Git SHA. Giữ index, toàn bộ cây `_v` và Service Worker (với bản có đăng ký Product). Dùng lại đúng artifact đã kiểm khi rollback.

```sh
python3 infra/cloudflare/production/artifacts.py --spa "$BUILD_B" --retain "$BUILD_A" --out "$PAGES_B"
python3 infra/cloudflare/production/artifacts.py --spa "$BUILD_A" --retain "$BUILD_B" --out "$PAGES_ROLLBACK"
```

Mỗi lệnh tạo một thư mục mới, xác thực inventory, giới hạn file và trùng namespace. Packager cũng dựng `/_h/<digest>/` cho font, brand và ảnh empty-state, kiểm mọi tham chiếu `/_h/` trong `index.html` và `vink.css`, rồi tạo bản Brotli q11 ở `/_z/` bằng Node 22+ ([#491](../../infra/production/cloudflare-edge.md#asset-theo-nội-dung-và-tiền-nén-491)). Khi rollback, document chọn A còn tab đã mở B vẫn tải được các import của B. Có thể lặp `--retain` cho các bản trong cửa sổ tương thích. Lần chuyển từ SSR phải giữ các asset versioned của document SSR đang mở trong cửa sổ đó. Truyền `--retain "$ARCHIVES/$OLD_SHA"` cho thư mục cũ chứa `pkg` và `manifest.json` của controller. Packager đối chiếu SHA và inventory cũ trước khi nhận.

`/vink-service-worker.js` lấy đúng bytes của gói active tại canonical Product origin và yêu cầu
revalidation. Bộ giữ artifact không lấy script từ `--retain` để phục vụ URL gốc. Shell phát hành
thiếu script đã khai báo sẽ bị từ chối khi stage. [Runbook Web Push](../../infra/production/web-push.md)

Dùng `npm ci --prefix infra/cloudflare` rồi chạy `node infra/cloudflare/production/local-edge.mjs "$PAGES_B" http://127.0.0.1:3000 8080` để diễn tập local bằng workerd. Kiểm Reader hiện văn bản của `GET /api/v1/works/{id}/reader`, guest không đọc được nháp, cookie/Origin, `/health/ready`, asset A/B và hành vi API down. Xác nhận backend đang phục vụ DTO v1 mà cả hai artifact sử dụng trước mỗi promote/rollback. `serve-api` phục vụ robots và sitemap. HTML và asset của standalone do frontend cung cấp.

Đối chiếu URL đăng nhập của từng bundle, cả ở tab đang mở và khi rollback Web với App giữ nguyên, theo [ma trận tương thích đăng nhập #824](../../infra/production/cloudflare-edge.md#tương-thích-đăng-nhập-khi-phát-hành-và-rollback-824).

Sau signoff r2 và quyền cutover, dùng Wrangler đã pin trong `infra/cloudflare/node_modules/.bin/` để upload thư mục đã stage vào project `vink-production`. Stage alias `r-<26 ký tự đầu của SHA>` để kiểm byte theo revision, đối chiếu predecessor thực tế, sau đó dùng `wrangler pages deploy "$PAGES_B" --project-name vink-production --branch main`. Khi cần quay lại, upload `"$PAGES_ROLLBACK"` qua cùng quy trình. Các lần đổi UI sau cutover không cần restart VPS. [Runbook production hiện tại](../../infra/production/cloudflare-edge.md)

### Kiểm chứng trên trình duyệt

Lane `cargo xtask verify web --scenario standalone --release` dựng hai database dùng một lần, chạy App API-only và Identity thật, rồi mở Chrome trên frontend. Sau `npm ci --prefix infra/cloudflare`, thêm `VINK_STANDALONE_WORKERD=1` vào cùng lệnh để chạy qua Worker và static binding của workerd. Cả hai cách dùng cùng hành trình. Chrome kiểm tra Reader, tìm kiếm/lịch sử, thẻ tiếng Việt, hồ sơ công khai và hồ sơ không tồn tại, đăng ký, lưu/mở nháp, giữ chữ chưa lưu, gửi bản duyệt, riêng tư của nhận xét chờ, quyền kiểm duyệt, đăng xuất và đổi tài khoản.

### Thời điểm đọc được tác phẩm

Ngày 24/11/2026, Chrome trên macOS đọc cùng tác phẩm mẫu qua PostgreSQL scratch. So sánh hai build release từ mã runtime `3b8b07a5`. SSR dùng Axum, CSR dùng static host Node cùng origin với API. Mỗi ô là một lần chạy cục bộ, đơn vị ms. “Văn bản” là callback frame đầu tiên sau khi DOM chứa dòng đầu của tác phẩm. FCP có thể chỉ là shell. LCP là quan sát mới nhất khi lấy mẫu. “Sẵn sàng” là hydration hoàn tất ở SSR và shell đã mount ở CSR; mốc văn bản đo trải nghiệm đọc chung. Thứ tự các cặp số là **SSR / CSR**.

| CPU | Lần mở | TTFB | FCP | LCP | Sẵn sàng | Văn bản | GET Reader của CSR, bắt đầu–kết thúc |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1× | Cache trống | 13 / 4 | 68 / 52 | 68 / 116 | 114 / 85 | 60 / 109 | 86–92 |
| 1× | Reload | 6 / 1 | 48 / 36 | 48 / 52 | 34 / 18 | 28 / 32 | 19–21 |
| 1× | Tab mới, cache ấm | 3 / 1 | 40 / 24 | 40 / 84 | 84 / 55 | 24 / 75 | 56–58 |
| 4× chậm | Cache trống | 4 / 1 | 64 / 32 | 64 / 32 | 143 / 88 | 53 / 114 | 89–91 |
| 4× chậm | Reload | 4 / 1 | 52 / 24 | 52 / 24 | 152 / 91 | 45 / 121 | 92–93 |
| 4× chậm | Tab mới, cache ấm | 8 / 2 | 128 / 68 | 128 / 296 | 403 / 187 | 109 / 279 | 192–194 |

Tổng `transferSize` khi cache trống là 8.934.039 / 6.625.792 byte. Khi reload hoặc mở tab mới là 24.539 / 4.970 byte. SSR trả văn bản trong HTML. CSR bắt đầu GET Reader sau khi WASM mount ở 6/6 mẫu. Khi CPU bị làm chậm, tab mới có khoảng chờ lớn nhất. Trace CSR ghi năm lượt API gồm session, Reader, discussion và hai lượt endorsement; cần đo phân phối nhiều lần cùng chi phí thực tại edge trước cutover. Không dùng số loopback để dự toán quota hay tốc độ production.

Để chạy lại, dùng `browser-smoke.mjs --phase reader-startup` với `--base` trỏ từng host, `--chrome` trỏ Chrome và `--state` trỏ một tệp trong thư mục scratch. Mỗi dòng `READER_STARTUP` trả về timing, byte và thời điểm từng API.

## Ranh giới chuyển đổi

- `build web`, `dev web`, các kịch bản hồi quy SSR cũ và controller `release.py` ghép image với asset vẫn phục vụ hệ thống đã phát hành. Build standalone dùng chung router và components, chỉ khác điểm khởi động. Ngừng đường phát hành ghép ngay khi chuyển production sang artifact độc lập. Gỡ feature `legacy-ssr`, hydration entry và adapter in-process sau khi hoàn tất di trú các kịch bản còn dùng SSR và hết cửa sổ rollback cũ.
- Merge không xác nhận signoff hay cutover. Còn cần đo quota/thời gian thực trên Cloudflare, kiểm cửa sổ tương thích trên release thật và xác minh topology sau khi được phép triển khai.
