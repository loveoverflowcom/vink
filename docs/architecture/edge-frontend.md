# Frontend Web độc lập trên Cloudflare

Ngày 24/11/2026, chủ sản phẩm chọn SPA Leptos CSR cho [#504](https://github.com/loveoverflowcom/vink/issues/504).
Thiết kế phát hành ở trạng thái `DESIGN_PROPOSED`. [VDR-EDGE-FRONTEND@r2](../decisions/proposals/platform/VDR-EDGE-FRONTEND.r2.toml)
đang `PENDING`. [Revision r1](../decisions/proposals/platform/VDR-EDGE-FRONTEND.r1.toml) lưu đề xuất SSR trước khi đổi hướng.

| Yêu cầu | Owner | Hành vi |
| --- | --- | --- |
| Document và deep link | Cloudflare Pages | Trang công khai động: Worker hỏi App bằng HEAD, trả đúng 301/200/403/404/410 (lỗi origin 503) và gắn canonical, `og:url`. Trang tĩnh khác trả shell 200. WASM mount App/router ở URL hiện tại. Trang không tồn tại có thông báo từ router. |
| Home, tìm kiếm, thẻ, tác giả, quan hệ và Reader | Router và resource của `vink-web` | Gọi HTTP API v1. UI cập nhật metadata, pending, trang thay thế, lỗi và điều hướng alias theo câu trả lời. Khi vào lại Reader, chỉ hiển thị thân bài sau khi xác minh lại với API. |
| Tôi, Bàn viết, kiểm duyệt, tương tác theo phiên | API trên VPS và browser | Index chỉ mang cấu hình hiển thị công khai. Cookie host-only, Origin, kiểm tra phiên, quyền và version ở backend. Nội dung riêng chỉ đi vào trang sau khi được API cho phép. |
| JS/WASM/CSS/font/hình/CodeMirror | Pages Static Assets qua inventory hiện hữu | URL tuyệt đối theo revision. Import editor theo URL của module để tab cũ tiếp tục tải đúng code. Đường dẫn asset thiếu trả lỗi. |
| API và health | Worker → ingress VPS → App | Cùng origin, giữ kiểm tra ingress, IP, cookie, ETag, trạng thái và phân loại cache hiện hữu. Identity, worker nghiệp vụ và PostgreSQL ở VPS. |

## Đánh đổi của Reader

Index tĩnh có tiêu đề chung và hướng dẫn bật JavaScript. Người đọc cần tải WASM và nhận câu trả lời của API trước khi thấy văn bản. Trình thu thập chỉ đọc HTML ban đầu sẽ thấy preview chung. API trả trạng thái của tác phẩm, kể cả khi quyền đọc thay đổi hoặc backend ngừng phục vụ. Mốc cần đo là **văn bản đầu tiên thật sự hiển thị** bên cạnh TTFB, FCP, LCP và thời điểm tương tác. [PRD §9](../product/requirements.md)

## Phân phối mã theo hành trình

CSR release giữ router và các đường đọc Khám phá, Reader, Thẻ trong lõi. Route riêng tư và các thao tác nặng tải closure của mình từ cùng revision khi cần. API sở hữu quyền đọc hoặc ghi dù người dùng đã có chunk. Tổng byte của một phiên dùng mọi tính năng có thể tăng do chi phí chia module. Ngân sách áp dụng cho bundle ban đầu và tổng WASM của bản phát hành. [Nguồn đo và ngưỡng](../engineering/web-performance-baseline.md#ngân-sách-wasm-cho-standalone-905)

Giữ `DefaultDocumentHtml` và `content-visibility` cho Reader. Trong legacy SSR, trình duyệt có toàn văn từ HTML và vẫn hydrate giao diện quanh thân bài. Trong CSR, client dựng thân bài từ hình chiếu API đã được cấp phép. Leptos Islands cần một bước sinh HTML theo route để đạt lợi ích no-JS và metadata theo tác phẩm. Hoãn Islands Product để giữ mô hình Pages + API độc lập theo #504. [Đối chứng nhiều đoạn](../engineering/web-performance-baseline.md#reader-nhiều-đoạn-274)

## Phát hành

Giữ Pages hiện hữu và cùng origin để dùng lại hợp đồng private của API. Worker kiểm inventory cả khi phục vụ asset, nên cần đo số invocation, CPU, giới hạn dung lượng và lưu lượng trên account trước cutover. Static hosting khác có thể phục vụ cùng artifact bằng fallback cho document và proxy cùng origin cho API. Gói trả phí và việc đổi production cần quyết định riêng. [Quy trình và trạng thái](../engineering/edge-frontend-implementation.md)

<!-- vdr: active VDR-EARLY-PRODUCTION-RELEASE@r1 -->
Trước cutover SPA, chính sách Early Production cho phép phát hành nhanh với gián đoạn ngắn và yêu cầu bảo vệ dữ liệu. Các chế độ deploy, điều kiện rollback và thiết kế epoch chuyển tiếp thuộc [runbook production](../../infra/production/early-production.md). Tiêu chí cutover SPA của #504 vẫn xét riêng.
