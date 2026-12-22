# `vink-media` — Kho đối tượng media bất biến nội bộ

Thư viện Rust nội bộ trong workspace phục vụ [WR-08](../../docs/domains/writing/editor-images.md)
và [VDR-MEDIA-STORAGE@r1](../../docs/decisions/proposals/content/VDR-MEDIA-STORAGE.r1.toml)
(`PENDING`, hướng kiến trúc đã xác nhận ngày 21/12/2026).

## Ranh giới và cấu trúc

- `src/domain/`: kiểu miền thuần (`ObjectKey`, `ContentDigest`, `ObjectReceipt`, `DeleteOutcome`,
  `StoreError`) và cổng `MediaStore` (`put_new`, `read`, `size`, `delete`). Không phụ thuộc `std::fs`,
  `std::path`, `vink-app`, `sqlx`, `axum`, `tokio` hay `leptos`.
- `src/local_fs.rs`: `LocalFsStore` lưu tệp bất biến trong một thư mục riêng trên VPS, không để
  mã gọi biết đường dẫn vật lý. Phần bảo trì (`open_existing`, `inventory`, `capacity`, dọn `.staging/`)
  chỉ có ở kho cục bộ.
- `src/memory.rs`: `MemoryMediaStore` dùng cho kiểm thử và đối chiếu hợp đồng.
- `src/migration.rs`: `copy_and_verify_object` (kiểm từng đối tượng bằng kích thước và SHA-256)
  và `FallbackMediaStore` cho cắt chuyển / quay lui không cần sửa nguồn Markdown.
- `src/conformance.rs`: bộ kiểm hợp đồng dùng chung cho mọi adapter `MediaStore`.
- `src/image/`: kiểm ảnh tĩnh và chuẩn hóa WebP trước khi vào kho, sau feature `image` (bật mặc
  định). Host chỉ đọc hoặc xóa tệp dùng `default-features = false` để không kéo codec.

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
     writer đua cùng khóa chỉ một writer thắng. Thư mục cha được `sync_all()` trước khi trả
     `AlreadyExists`, nên caller đọc lại và đối chiếu digest có thể coi tệp thấy được là bền vững.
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

## Chuẩn hóa ảnh tĩnh

App gửi byte vào `ImageWorkers::submit`, chờ `ImageTask`, rồi ghi `NormalizedImage` bằng `put_image`.
Chỉ module này tạo được `NormalizedImage`, nên tệp bị từ chối không có đường vào kho. Kích thước,
MIME, digest và `has_alpha` đọc lại từ đầu ra, không lấy từ client. App vẫn phải kiểm phiên, chủ
bài và hạn mức trước khi gọi. Nơi duy nhất gọi codec là [host API của App](../vink-app/src/media.rs)
([#1215](https://github.com/loveoverflowcom/vink/issues/1215), mặc định tắt). Worker
([#1217](https://github.com/loveoverflowcom/vink/issues/1217)) dùng kho mà không kéo codec, `vink-app-core`
không dùng cả hai, `verify static repo` kiểm điều này.

### Chính sách

| Dữ kiện | Cách xử lý |
| --- | --- |
| Loại tệp | JPEG, PNG, WebP tĩnh. MIME khai báo phải khớp chữ ký và cấu trúc. SVG, GIF và loại khác nhận `UnsupportedType`, APNG và WebP động nhận `Animated`. Không tự chọn một khung hình. |
| Kích thước | Xét số byte, cạnh, tổng pixel và bộ nhớ ước tính từ header, trước khi cấp phát bộ đệm pixel. |
| Chiều ảnh | Đưa orientation 1–8 của EXIF vào pixel cho cả ba định dạng. Giá trị hỏng coi như ảnh đã đứng. |
| Thu nhỏ | Giữ tỷ lệ, tối đa 1.920 × 1.920 pixel tính theo **diện tích**, không phóng lớn. |
| Độ trong suốt | Giữ nguyên kênh alpha, nén không mất dữ liệu. Thu nhỏ trên màu đã nhân alpha để viền không bị đen. Alpha đặc hoàn toàn thì bỏ kênh. |
| Màu | Đầu ra là sRGB không gắn profile. ICC RGB hoặc xám và `cICP` Display P3 được chuyển màu. CMYK, HDR, ICC không đọc được nhận `UnsupportedColor`. Ảnh không ghi màu coi là sRGB như trình duyệt, kể cả khi PNG chỉ có `gAMA`. |
| Metadata | Đầu ra chỉ có `VP8 `, `VP8L` hoặc `VP8X` + `ALPH` + `VP8 `. EXIF, GPS, XMP, ICC, chú thích và phần nối sau ảnh đều bị bỏ. |

Ảnh bìa opaque theo [quy ước ảnh nội dung](../../packages/ui-system/shared/content-images.md) không đổi.

### Giới hạn mặc định

`ImageLimits` là tham số thử của #1212, không phải cam kết sản phẩm.

| Tham số | Giá trị |
| --- | ---: |
| Tệp gửi lên | 12 MiB |
| Cạnh / tổng pixel nguồn | 8.192 / 25 triệu |
| Bộ nhớ ước tính mỗi ảnh | 224 MiB |
| Thời gian, gồm cả lúc chờ | 10 giây |
| Số ảnh cùng lúc / số ảnh chờ | 1 / 4 |

`ImageWorkers` chạy codec trên luồng hệ điều hành riêng, trả future không gắn runtime. Hết chỗ chờ
thì nhận `Busy`. Bỏ `ImageTask` là hủy việc. JPEG và PNG thường dừng được giữa lúc giải mã. WebP, PNG
đan dòng, bước thu nhỏ và mã hóa chạy hết rồi mới dừng, trong lúc đó luồng vẫn bị giữ nên trần đồng
thời không bị vượt. Bộ nhớ tối đa vào khoảng `số luồng × 224 MiB + (số luồng + số chờ) × 12 MiB`.

### `CHOICE-01` của #1214: giữ bitstream WebP, chỉ mã hóa khi cần

WebP đã nén, đứng đúng chiều, là sRGB và vừa diện tích thì giữ nguyên bitstream, dựng lại container
sạch. Các ảnh khác được giải mã rồi mã hóa đúng một lần (WebP q82, method 4). Chrome luôn gắn ICC vào
WebP xuất từ canvas, nên profile được xét theo tác động lên màu (lệch tối đa 2/255), không theo việc
có hay không có ICC. JPEG buộc phải qua một lượt nén mất dữ liệu nữa vì đầu ra là WebP.

Codec Rust an toàn bộ nhớ đọc byte lạ trước. libwebp (C) mã hóa pixel đã kiểm, và xác nhận lại khung
WebP mà codec Rust đã nhận. Bước này cần thiết vì codec Rust bỏ qua khung đọc lố vài bit ở cuối,
trong khi trình duyệt báo ảnh hỏng. `libwebp-sys` 0.9.6 đã có bản vá CVE-2023-4863.

Đo ngày 22/12/2026 trên Apple M4, macOS 26.5.2, bản release, mỗi ảnh một tiến trình:

| Ảnh mẫu | Byte vào | Byte ra | Cách xử lý | Thời gian | RAM đỉnh |
| --- | ---: | ---: | --- | ---: | ---: |
| JPEG 5.712 × 4.284 | 9.473.299 | 191.012 | mã hóa | 322 ms | 128 MiB |
| JPEG progressive 4.032 × 3.024 | 3.362.888 | 204.444 | mã hóa | 356 ms | 90 MiB |
| Trang chữ PNG 1.240 × 1.754 | 182.703 | 100.452 | mã hóa | 85 ms | 22 MiB |
| Trang chữ dài PNG 1.080 × 6.000 | 638.433 | 254.788 | mã hóa | 183 ms | 56 MiB |
| Tranh PNG có alpha 2.400 × 2.400 | 747.641 | 154.212 | mã hóa | 603 ms | 113 MiB |
| Ảnh 12 MP client đã nén | 96.188 | 95.706 | giữ bitstream | 56 ms | 14 MiB |
| Trang chữ client đã nén | 100.924 | 100.442 | giữ bitstream | 35 ms | 11 MiB |
| Tranh có alpha client đã nén | 149.296 | 148.832 | giữ bitstream | 86 ms | 53 MiB |

- **Độ rõ** (PSNR đo bằng ffmpeg). Trang chữ so với PNG gốc: q75 45,2 dB, q82 46,4 dB, q90 47,5 dB, byte lần lượt 86.650,
  100.452, 123.902. Nén lại trang client đã nén làm giảm từ 46,4 xuống 45,2 dB mà chỉ bớt 2% byte.
  Giữ bitstream cho pixel trùng hoàn toàn. `sharp_yuv` thêm 0,7 dB nhưng gần gấp đôi thời gian, nên
  chưa bật.
- **Trang dài.** Cạnh dài 1.920 px ép trang 1.080 × 6.000 còn rộng 345 px. Trần diện tích giữ 814 px.
  Phần client ở [#1218](https://github.com/loveoverflowcom/vink/issues/1218) nên tính theo diện tích.
- **Đồng thời.** 12 ảnh trộn mất 3,6 / 1,9 / 1,0 giây với 1 / 2 / 4 luồng. RAM đỉnh của tiến trình là
  241 / 486 / 766 MiB, gồm cả vùng đã giải phóng mà allocator macOS còn giữ.
- **Ước tính bộ nhớ.** Byte Rust đang cấp phát ở các ca nặng (PNG alpha 25 MP 146 MiB, progressive
  19 MP 111 MiB, WebP lossless 14 MP 106 MiB) đều dưới mức ước tính từ header.

Chạy lại bằng ảnh của bạn. Truyền một tệp mỗi lần để RAM đỉnh thuộc về đúng ảnh đó:

```sh
VINK_IMAGE_SAMPLES=/duong/dan/anh.jpg VINK_IMAGE_OUT=/tmp \
  /usr/bin/time -l cargo test --release -p vink-media --lib image::measure -- --ignored --nocapture
```

### Bộ ảnh kiểm thử

[`fixtures/image-corpus.txt`](fixtures/image-corpus.txt) giữ ảnh dạng base64, sinh bằng
[`image_corpus.py`](fixtures/image_corpus.py). Các dòng `chrome-*` là đầu ra canvas thật của Chrome 159.
Test giải mã đầu ra bằng libwebp, còn pipeline dùng codec Rust.

### Giới hạn đã biết

- Ảnh chụp trong bảng là ảnh dựng có nhiễu, chưa phải ảnh máy ảnh thật. Chưa đo RAM trên Linux hay VPS.
- JPEG bị cắt giữa lượt quét tinh chỉnh cuối rồi gắn lại dấu kết thúc vẫn được nhận. Ảnh đủ pixel, chỉ
  thiếu vài bit chi tiết.
- Byte thừa nằm bên trong chính chunk `VP8 ` không bị phát hiện khi giữ bitstream. Khi phục vụ cần
  `Content-Type: image/webp` và `X-Content-Type-Options: nosniff`.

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

- `vink-app` và `vink-worker` phải chạy cùng một UID và cùng thấy volume này. Kho kiểm chủ sở hữu là đúng UID
  đang chạy, nên Worker khác UID nhận lỗi mở kho và không đối soát được (`chown -R vink:vink /var/lib/vink-app/media`).
- Thư mục gốc, `.staging/` và các nhánh `objects/<s1>/<s2>` dùng quyền `0700`; tệp đối tượng dùng `0600`.
- Kho từ chối thư mục sai chủ hoặc cấp quyền cho nhóm hay người khác. Khi cấp volume mới,
  tạo thư mục bằng `install -d -m 0700 -o vink -g vink /var/lib/vink-app/media`.
  Không cấp quyền đọc cho user web server tĩnh hay tài khoản không liên quan.

### 3. Dung lượng và inode

- Theo dõi cả dung lượng trống lẫn số lượng inode trên volume chứa `VINK_MEDIA_ROOT` và cảnh báo
  sớm (ví dụ 75% / 85%).
- Khi hết chỗ (`ENOSPC` / `EDQUOT`), `put_new` trả `StoreError::QuotaOrNoSpace`, tự dọn tệp tạm
  trong `.staging/` và không tạo tệp hỏng trong `objects/`. Người dùng nhận `503`, ảnh cũ vẫn đọc được.
- Worker ghi phần trăm dung lượng và inode đã dùng sau mỗi lượt, cảnh báo từ 85%.
- Khi volume đầy:
  1. Bỏ `VINK_MEDIA_UPLOADS` rồi khởi động lại App. Tác giả vẫn đọc được ảnh.
  2. Chạy `vink-worker media-audit`. `unfinished`, `unused`, `erased` cho biết số byte có thể lấy lại.
  3. Mở rộng volume, hoặc dọn theo [mục 5](#5-đối-soát-và-phục-hồi) khi đã có thời gian chờ được duyệt.
  4. Không xóa tệp trong `objects/` bằng tay. DB không biết và ảnh đó sẽ thành thiếu.

### 4. Sao lưu, khôi phục và chuyển kho

- **Sao lưu:** chụp snapshot volume `objects/` đồng bộ với mốc sao lưu PostgreSQL; bỏ qua `.staging/`.
  Không bao giờ ghi đè một khóa đã tồn tại bằng nội dung khác khi phục hồi.
- **Sau dừng đột ngột:** không cần thao tác tay. Worker đếm `.part` mồ côi trong `.staging/` và dọn chúng theo
  [mục 5](#5-đối-soát-và-phục-hồi). Bước này không chạm vào `objects/`.
- **Chuyển kho / quay lui:** dùng `copy_and_verify_object` để chép từng `ObjectKey` sang kho đích và
  đọc lại đối chiếu kích thước + SHA-256. Trong giai đoạn cắt chuyển hoặc quay lui, dùng
  `FallbackMediaStore` để đọc được ảnh ở cả hai kho và áp dụng `delete` cho cả hai kho mà không
  cần sửa bất kỳ liên kết Markdown `vink-media:<id>` nào.
  Chỉ chuyển sau khi kiểm bản sao. Bộ định tuyến chỉ đọc dự phòng khi thiếu khóa, kiểm kho còn
  lại trước khi ghi mới và trả lỗi nếu không thể xác minh. Việc đổi đích chờ các lượt ghi trên
  cùng bộ định tuyến. App phải điều phối một đích ghi giữa các tiến trình, ngăn sao chép đồng
  thời với thu hồi và chặn quyền đọc ngay cả khi xóa vật lý lỗi. Nếu một kho lỗi, vẫn thử xóa
  ở kho kia rồi báo lỗi để thử lại cả hai.

### 5. Đối soát và phục hồi

Luật phân loại và thứ tự xóa nằm ở [đặc tả WR-08](../../docs/domains/writing/editor-images.md#đối-soát-và-dọn-tạm-1217).
Worker đọc `VINK_MEDIA_ROOT` cùng giá trị với App. Nó chỉ mở kho đã có, không tạo thư mục, nên volume chưa mount
là lỗi `media reconciliation failed`, không phải một kho rỗng.

**Bật dọn lần đầu**

1. Để mặc định `VINK_WORKER_MEDIA=report`. Đọc dòng `media reconciliation pass` qua vài lượt. `missing`, `damaged`
   và `unreadable` phải bằng 0.
2. Sau khi thời gian chờ được duyệt, đặt `VINK_WORKER_MEDIA_TEMPORARY_HOURS` mà vẫn giữ `report`. Mục `due` là
   đúng những gì sẽ bị xóa.
3. Đổi sang `VINK_WORKER_MEDIA=reclaim`. Muốn ngừng thì đổi lại `report` và khởi động lại Worker. Ảnh đang dọn dở
   giữ trạng thái `purging` và được làm tiếp khi bật lại.

**Sau restore hoặc nghi mất tệp**

1. Dừng App và Worker, giữ hàng rào khôi phục đóng. Đặt `VINK_WORKER_MEDIA=report` cho lần khởi động sau.
2. Restore PostgreSQL và volume. Chọn snapshot volume **mới hơn hoặc bằng** mốc DB: tệp thừa chỉ tốn chỗ, tệp
   thiếu làm hỏng ảnh.
3. Chạy `vink-worker media-audit` bằng đúng user của service. Lệnh chỉ đọc và chạy được khi hàng rào đóng.

   | Kết quả | Ý nghĩa và cách xử lý |
   | --- | --- |
   | Mã `0` | Mọi ảnh đã ghi nhận đều có đúng tệp. |
   | Mã `1`, có `missing` | DB nhắc tới tệp không có. Chép bù từ snapshot khác bằng `rsync -a --ignore-existing <snapshot>/objects/ <root>/objects/` rồi chạy lại. |
   | Mã `1`, có `damaged` | Tệp có nhưng khác digest. Chuyển tệp hỏng sang nơi khác rồi chép bản đúng từ snapshot. Không ghi đè tại chỗ. |
   | Mã `1`, có `unreadable` | Kho lỗi đọc. Kiểm ổ đĩa và quyền trước, chưa kết luận mất tệp. |
   | Mã `2` | Không mở được kho hoặc DB. Kiểm mount, chủ sở hữu, quyền `0700`, schema. |
   | `unknown_objects` > 0 | Tệp mà DB không nhắc tới, thường do DB cũ hơn volume. Vink không tự xóa. Giữ tới khi chốt không quay về DB mới hơn. |
   | `foreign_entries` > 0 | Tệp lạ trong `objects/`, không do kho tạo. Tìm nguồn gốc. |

4. Mở hàng rào, khởi động App và Worker ở `report`. Chỉ bật lại `reclaim` khi đã chốt bản phục hồi. Dọn sớm hơn có
   thể xóa ảnh mà bản DB mới hơn còn dùng.

Ảnh thiếu tệp không tự biến mất. Tác giả nhận `500` khi mở ảnh đó, chữ vẫn nguyên. Đặt lại đúng tệp là đủ,
không cần sửa DB.

**Quay lui bản App.** Migration `20270108000000` chỉ thêm trạng thái. Trước khi chạy lại App đời trước, đưa Worker về
`report`. App đời trước không gắn, không đọc và không tính các hàng `purging`, `purged`. Nó chỉ trả lỗi nội bộ khi
client gửi lại đúng lệnh cũ của một ảnh đã dọn.

## Giới hạn kiểm chứng mất điện

Kiểm thử trong `cargo test --locked -p vink-media` gọi thật `sync_all()` trên tệp tạm và thư mục
cha, mô phỏng ngắt ghi giữa chừng, hết chỗ (`StorageFull`) và đua nhiều luồng ghi cùng khóa trên
hệ thống tệp Linux. Tuy nhiên, kiểm thử mức tiến trình user-space **không chứng minh** khả năng
bền vững khi mất điện vật lý thật (phụ thuộc hàng đợi ghi ổ đĩa, cờ mount barrier/flush và cấu
hình lưu trữ VPS).
