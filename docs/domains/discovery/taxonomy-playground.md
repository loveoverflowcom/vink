# Playground phân loại nội bộ · #739

## LayoutSpec

Leptos Preview mở `/taxonomy-playground/` trên cùng origin với API App. Người vận hành đăng nhập bằng phiên Identity có principal được cấp fixture. Trang chọn revision trong danh sách được phép và đọc trạng thái từ PostgreSQL khi mở lại.

| Vùng | Nội dung và thao tác |
| --- | --- |
| Revision | Chọn bản đã công khai, xem epoch, phiên bản danh mục và gốc tác giả. |
| Mô phỏng | Chọn kịch bản, chọn con theo tên và cha. Nút chạy trả mã job, vùng trạng thái đọc lại kết quả đã commit. |
| Đối chiếu | Tập đề xuất và tập hiệu lực sau ghi đè. Lịch sử có generation, provenance, attempt, trạng thái và lý do. |
| Ghi đè | Chọn một con, add/exclude/clear và ghi lý do. Gửi version đã đọc. Khi xung đột, đọc lại trước khi quyết định. |

Các vùng xếp dọc theo thứ tự đọc và Tab. Checkbox có nhãn, select dùng bàn phím hệ thống, phản hồi thao tác qua vùng live. Dùng màu và nút của Preview, cho phép dòng dài tự xuống hàng ở màn hẹp.

## Quyết định và quyền

| Quyết định ở #739 | Hành vi có thể quan sát |
| --- | --- |
| T01, T07 | `REAL_AI=NOT_RUN`, `LUNA_GATE=PENDING`. Provider `loopback-v1` chỉ có mã Rust cục bộ, không có transport, URL hoặc credential. |
| T02 | Căn cứ `synthetic-taxonomy-local-v1` áp cho đúng revision và môi trường scratch. Quyền đọc provenance và thao tác mô phỏng gắn với principal đăng nhập. |
| T03, T04 | Prompt và schema v1 yêu cầu 0–5 con có ý nghĩa trong toàn danh mục active. Gốc tác giả chỉ là gợi ý. Lỗi vượt ngân sách giữ tập thành công cũ. |
| T05 | Publication ghi định danh event trong transaction của pointer. Sau commit worker tiêu thụ event, hoặc Dev/Admin yêu cầu rerun tường minh. Đổi cấu hình hay khởi động không quét lịch sử. |
| T06, T08 | `PUBLIC_AI_PROJECTION=OFF`. Preview đọc riêng tập shadow và áp luật ghi đè của core. Reader và Search giữ đường đọc tác giả/Admin. |

Chỉ đạo sản phẩm ở [#739](https://github.com/loveoverflowcom/vink/issues/739) hướng dẫn implementation. Current/head và chữ ký quyết định vẫn theo [registry](../../decisions/README.md).

## Chạy trên scratch

`cargo xtask verify web --scenario taxonomy-playground --capture checks` dựng App/Identity, Leptos Preview, worker và PG scratch. Cần Chrome, PostgreSQL và `VINK_TEST_DATABASE_URL` của cluster test. Trên macOS, dùng local-budget cho các lệnh Cargo được hỗ trợ. Browser chạy theo [hướng dẫn ngân sách](../../engineering/local-resource-budget.md).

Khi chạy thủ công, build `cargo xtask build preview` vào `target/ui-preview/leptos`. App và worker dùng `VINK_PROFILE=local`, `VINK_TAXONOMY_PLAYGROUND=enabled`, bind và PG loopback, database có tiền tố `vink_taxonomy_scratch`. App cần Identity xác thực session, bỏ `VINK_DEV_PRINCIPAL`. Operator cấp quyền trong bảng `taxonomy_fixture_grants` cho bộ work, revision và principal của fixture synthetic. Mở `/taxonomy-playground/` trên origin của App. Endpoint nội bộ ở `/api/v1/internal/taxonomy`. POST yêu cầu Origin trùng với App.

Đổi `enabled=false` trong grant để dừng cả lượt đang bay. Đổi trở lại sinh control ID mới. Thu hồi bằng DELETE grant xóa các job và kết quả scratch thuộc grant. Sau restore cần cấp lại grant cho recovery binding mới. Xóa tác phẩm dọn grant cùng transaction retirement. PG giữ tối đa hai lease đang chạy, mỗi job có tối đa ba attempt. Trace không cần dùng văn bản hay prompt để đối soát. Audit giữ revision, epoch, generation, catalog, policy/digest, provenance, mã lỗi và kích thước/thời gian xử lý. Dọn database scratch sau qualification.

## Nghiệm thu

[PR #763](https://github.com/loveoverflowcom/vink/pull/763) dùng fixture synthetic trên Mac mini, PostgreSQL 17 và Chrome. Registry dưới đây ghi số test có thực thi. Lệnh Cargo unit/PG/static chạy dưới `./tools/local-budget run --low-memory --low-disk --`.

| Kiểm chứng | Lệnh / oracle | Kết quả |
| --- | --- | --- |
| Contract và core | `cargo xtask verify unit app --filter taxonomy` | 76 pass. CommonMark giữ dòng, khổ, phủ định và lời trích. Catalog 210 con, budget, schema và luật canonical có ca riêng. |
| Persistence, quyền và race | `cargo xtask verify postgres app --filter taxonomy` | 52 pass tại `df9024a`. Một benchmark catalog cũ đánh dấu ignored. Ép thứ tự claim/reclaim, mất ACK, Admin đổi trong lúc chạy, merge/retire, epoch, thu hồi grant, đình chỉ operator, restore và xóa. |
| Độc lập với moderation | `cargo xtask verify postgres app --filter work_moderation` | 29 pass. Từ API tác giả đến worker, taxonomy chỉ tiêu thụ publication đã commit. |
| Browser | `cargo xtask verify web --scenario taxonomy-playground --scenario evaluator-message --capture checks` | Hai scenario dùng Identity, App, worker, PG và Chrome thật. Đọc lại sau reload, Search theo cha/con, Reader DOM, hai trang DTO/cursor, ETag/304, cache và Admin cùng nhãn. |
| Quan sát và chi phí | `cargo test --locked -p vink-app --test postgres taxonomy_scratch_measurement -- --nocapture` | 40 mẫu mỗi nhánh. p95 commit thay đổi pointer là 330 µs khi chưa cấp grant, 201 µs khi có grant. p95 enqueue → worker → commit PG là 4.397 ms. Số đo local, phụ thuộc cache và thứ tự chạy. |
| Production | `production_routes_closed_even_with_environment_opt_in_and_grant` | GET/POST ở năm đường dẫn trả 404 dù operator có grant và cờ bật. Số job vẫn bằng 0. |

Trên macOS, launcher trả `UNSUPPORTED` cho browser. Lượt Chrome chạy CLI nguyên bản dưới cùng một slot, Cargo một job, một test thread, có guard dừng ở 13.000.000 KiB cho toàn bộ cây tiến trình và PG scratch. Tham số WASM `-C opt-level=s -C debuginfo=0` giữ bản build thử trong ngân sách. Chạy lần lượt, không đòi hỏi đồng thời hai worker hệ thống để tái hiện race: ca PG điều phối hai connection độc lập.

Bằng chứng nền của lát nằm ở [issue #739](https://github.com/loveoverflowcom/vink/issues/739) và nghiệm thu tích hợp trên `develop@9fa57041` nằm ở [#740](https://github.com/loveoverflowcom/vink/issues/740) / [PR #790](https://github.com/loveoverflowcom/vink/pull/790) (cùng `taxonomy-playground.mjs` mở Reader ở đường dẫn chuẩn `/w/:id/:slug`). Gate Luna thật cần corpus được cấp quyền, ngưỡng chất lượng/chi phí và một lượt đo riêng.
