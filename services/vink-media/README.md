# `vink-media` — Kho đối tượng media bất biến nội bộ

Thư viện Rust nội bộ trong workspace phục vụ [WR-08](../../docs/domains/writing/editor-images.md)
và [VDR-MEDIA-STORAGE@r1](../../docs/decisions/proposals/content/VDR-MEDIA-STORAGE.r1.toml)
(`PENDING`, hướng kiến trúc đã xác nhận ngày 21/12/2026).

## Ranh giới và cấu trúc

- `src/domain/`: kiểu miền thuần (`ObjectKey`, `ContentDigest`, `ObjectReceipt`, `DeleteOutcome`,
  `StoreError`) và cổng `MediaStore` (`put_new`, `read`, `delete`). Không phụ thuộc `std::fs`,
  `std::path`, `vink-app`, `sqlx`, `axum`, `tokio` hay `leptos`.
- `src/local_fs.rs`: `LocalFsStore` lưu tệp bất biến trong một thư mục riêng trên VPS, không để
  mã gọi biết đường dẫn vật lý.
- `src/memory.rs`: `MemoryMediaStore` dùng cho kiểm thử và đối chiếu hợp đồng.
- `src/migration.rs`: `copy_and_verify_object` (kiểm từng đối tượng bằng kích thước và SHA-256)
  và `FallbackMediaStore` cho cắt chuyển / quay lui không cần sửa nguồn Markdown.
- `src/conformance.rs`: bộ kiểm hợp đồng dùng chung cho mọi adapter `MediaStore`.

## Khóa bất biến và lựa chọn kỹ thuật `CHOICE-01`

- **`ObjectKey`** do máy chủ sinh bằng UUIDv7 chuẩn chữ thường có dấu gạch ngang (36 byte ASCII),
  tách hoàn toàn khỏi tên file, URL và đuôi mở rộng của người gửi. `LocalFsStore` phân tầng theo
  2 byte ngẫu nhiên cuối của UUID (`objects/<s1>/<s2>/<key>`), không gắn đuôi tệp và từ chối
  đường dẫn tương đối, `..`, chồng lấn webroot đã khai báo và symlink. Khi khôi phục khóa,
  `parse` kiểm cú pháp UUID chuẩn. App chỉ lấy khóa từ dữ liệu do máy chủ quản lý.
- **Nền tảng**. Adapter tệp dùng Unix. `rustix` cho phép mở từng cấp với `openat` và
  `O_NOFOLLOW`, rồi thao tác trên thư mục đã mở. Khi gốc biến mất hoặc đổi định danh,
  ngừng dùng kho và kiểm tra mount trước khi mở lại. Cổng đồng bộ `MediaStore: Send + Sync`
  dùng I/O chặn. Caller bất đồng bộ phải giới hạn số tác vụ và tách khỏi luồng xử lý request.
- **Lựa chọn `CHOICE-01` — Tệp tạm cùng volume + `hard_link`:**
  1. Tạo tệp tạm riêng trong `<root>/.staging/<uuid>.part` (`create_new`, `0600`, `O_NOFOLLOW`).
  2. Ghi đủ byte, gọi `flush()` và `sync_all()`.
  3. Công bố nguyên tử sang `<root>/objects/<s1>/<s2>/<key>` bằng hard link (`linkat`). Nếu khóa
     đã tồn tại, nhân hệ điều hành trả `AlreadyExists` — không bao giờ ghi đè bản đã lưu; khi hai
     writer đua cùng khóa chỉ một writer thắng.
  4. Gọi `sync_all()` trên thư mục cha rồi gỡ liên kết trong `.staging/`. Nếu lỗi giữa chừng,
     hết chỗ hoặc thua cuộc đua, `StagingGuard` tự xóa tệp `.part` nên lượt `read` không thấy
     tệp nửa chừng.
  - **Lý do chọn**. Hard link trên cùng volume giữ nguyên inode, công bố một lần và từ chối
    ghi đè ngay cả khi hai tiến trình cùng ghi. `rustix` đã có trong lockfile và cung cấp
    thao tác tương đối với thư mục mà không cần viết mã `unsafe`. Nếu dọn tệp tạm thất bại
    hoặc tiến trình chết, dùng `LocalFsStore::prune_staging_older_than` để dọn sau.
  - **Nếu đồng bộ thư mục lỗi sau khi công bố hoặc xóa**, thao tác trả lỗi dù tên tệp có thể
    đã xuất hiện hoặc biến mất. Chưa xác nhận thành công trong DB. Kiểm tra lại kho, đối chiếu
    khóa, độ dài và digest trước khi phục hồi. Thử lại thao tác xóa kể cả khi tệp đã biến mất.

## Hướng dẫn vận hành trên VPS (`VINK_MEDIA_ROOT`)

### 1. Thư mục và mount

- Đặt `VINK_MEDIA_ROOT` tới một volume bền vững riêng ngoài webroot (ví dụ `/var/lib/vink-app/media`),
  tách khỏi `VINK_SITE_ROOT`, mã nguồn, tài sản Web và thư mục tạm ephemeral của container.
- Kiểm tra mount trước khi khởi động. Thư mục cha phải có sẵn, ổn định và thuộc quyền kiểm soát
  của quản trị viên hoặc tài khoản dịch vụ. Tránh bind mount trùng webroot. Truyền từng webroot
  bằng `LocalFsConfig::with_forbidden_prefix(site_root)`, kể cả thư mục chưa tạo. Mọi đường dẫn
  cấu hình phải tuyệt đối và không đi qua symlink. Adapter không tự dò cấu hình máy chủ Web.
- **Không** xuất thư mục media qua Nginx/Caddy/Cloudflare static server; mọi lượt đọc phải đi qua
  tầng kiểm quyền của `vink-app`.
- Mount volume dữ liệu trên hệ thống tệp hỗ trợ hard link POSIX (ext4/XFS/btrfs) với cờ
  `noexec,nosuid,nodev`. Giữ `.staging/` và `objects/` trên **cùng một mount** để `hard_link`
  không gặp lỗi liên thiết bị (`EXDEV`).

### 2. Quyền sở hữu

- Chỉ tài khoản tiến trình chạy `vink-app` / `vink-worker` có quyền đọc/ghi (`chown -R vink:vink /var/lib/vink-app/media`).
- Thư mục gốc, `.staging/` và các nhánh `objects/<s1>/<s2>` dùng quyền `0700`; tệp đối tượng dùng `0600`.
- Kho từ chối thư mục sai chủ hoặc cấp quyền cho nhóm hay người khác. Khi cấp volume mới,
  tạo thư mục bằng `install -d -m 0700 -o vink -g vink /var/lib/vink-app/media`.
  Không cấp quyền đọc cho user web server tĩnh hay tài khoản không liên quan.

### 3. Dung lượng và inode

- Theo dõi cả dung lượng trống lẫn số lượng inode trên volume chứa `VINK_MEDIA_ROOT` và cảnh báo
  sớm (ví dụ 75% / 85%).
- Khi hết chỗ (`ENOSPC` / `EDQUOT`), `put_new` trả `StoreError::QuotaOrNoSpace`, tự dọn tệp tạm
  trong `.staging/` và không tạo tệp hỏng trong `objects/`.

### 4. Sao lưu, khôi phục và chuyển kho

- **Sao lưu:** chụp snapshot volume `objects/` đồng bộ với mốc sao lưu PostgreSQL; bỏ qua `.staging/`.
  Không bao giờ ghi đè một khóa đã tồn tại bằng nội dung khác khi phục hồi.
- **Khôi phục sau dừng đột ngột:** gọi `LocalFsStore::prune_staging_older_than` với ngưỡng an toàn
  (lớn hơn thời gian tải tối đa) để dọn `.part` mồ côi trong `.staging/`; hàm này không chạm vào `objects/`.
- **Chuyển kho / quay lui:** dùng `copy_and_verify_object` để chép từng `ObjectKey` sang kho đích và
  đọc lại đối chiếu kích thước + SHA-256. Trong giai đoạn cắt chuyển hoặc quay lui, dùng
  `FallbackMediaStore` để đọc được ảnh ở cả hai kho và áp dụng `delete` cho cả hai kho mà không
  cần sửa bất kỳ liên kết Markdown `vink-media:<id>` nào.
  Chỉ chuyển sau khi kiểm bản sao. Bộ định tuyến chỉ đọc dự phòng khi thiếu khóa, kiểm kho còn
  lại trước khi ghi mới và trả lỗi nếu không thể xác minh. Việc đổi đích chờ các lượt ghi trên
  cùng bộ định tuyến. App phải điều phối một đích ghi giữa các tiến trình, ngăn sao chép đồng
  thời với thu hồi và chặn quyền đọc ngay cả khi xóa vật lý lỗi. Nếu một kho lỗi, vẫn thử xóa
  ở kho kia rồi báo lỗi để thử lại cả hai.

## Giới hạn kiểm chứng mất điện

Kiểm thử trong `cargo test --locked -p vink-media` gọi thật `sync_all()` trên tệp tạm và thư mục
cha, mô phỏng ngắt ghi giữa chừng, hết chỗ (`StorageFull`) và đua nhiều luồng ghi cùng khóa trên
hệ thống tệp Linux. Tuy nhiên, kiểm thử mức tiến trình user-space **không chứng minh** khả năng
bền vững khi mất điện vật lý thật (phụ thuộc hàng đợi ghi ổ đĩa, cờ mount barrier/flush và cấu
hình lưu trữ VPS).
