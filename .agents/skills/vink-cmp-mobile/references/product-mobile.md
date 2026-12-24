# Reader trên mobile

Dùng cùng [AGENTS.md](../../../../apps/vink-mobile/AGENTS.md) cho
[EPIC #1052](https://github.com/loveoverflowcom/vink/issues/1052).
[Gradle settings](../../../../packages/ui-system/cmp/settings.gradle.kts) ánh xạ hai module về
`apps/vink-mobile`. Giữ một wrapper. Host chẩn đoán và recipe `[Mẫu]` chỉ phục vụ kiểm chứng.

## Đặt mã đúng nơi

Đường dẫn dưới đây tính từ `apps/vink-mobile/<module>/src/commonMain/kotlin/vink/mobile/`.
Dùng cùng package ở `commonTest`, `jvmTest` của core hoặc `desktopTest` của shared.

| Phần việc | Nơi đặt và giới hạn |
| --- | --- |
| #1058 · PR 05 | `:shared` → `shared/data` đọc bytes và map sang kiểu core. Chỉ tầng này dùng Square Wire và message sinh. Sinh vào build từ schema gốc. |
| #1059 · PR 06 | `:core` → `core/reader` giữ model, trạng thái và intent. `core/lifecycle` chỉ quản lý request hiện hành. Không Compose, I/O, coroutine hay thư viện state. |
| #1060 · PR 07 | `:shared` → `shared/data/remote` giữ Ktor, engine theo target và GET công khai `/api/v1/works/{work_id}/reader` với `Accept: application/protobuf`. `shared/runtime` gọi adapter bằng kiểu core, điều phối effect và hủy job. Không để cache HTTP lưu nội dung qua restart. |
| #1061 · PR 08 | `:shared` → `shared/ui` nhận snapshot và phát intent qua callback. Dùng `VinkTheme`, `VinkContentRegion` và pattern khi có nhu cầu. Không import data, DTO hay HTTP. |
| #1126 · URL 4/4 | `:core` → `core/reader/ReaderLink.kt` phân giải URL Reader chuẩn/cũ/NFC-NFD thuần stdlib (đối chiếu tại chỗ `docs/architecture/canonical-urls-fixtures.json`); `:shared` → `shared/runtime/ReaderLinkHandler.kt` nối cold/warm link vào `ReaderRuntime` và fallback Web an toàn. |
| #1224 · Ảnh trong bài | `:core` → `core/reader/ReaderImages.kt` giữ ID, ticket. `:shared` → `shared/data` kiểm danh sách và tệp, `shared/runtime` tải theo ticket, `shared/ui/reader/ReaderPictures.kt` giữ khung và giải mã. Decoder ở `androidMain` và `skiaMain` (Desktop, iOS), test chung ở `skiaTest`. [Quy tắc](../../../../docs/domains/writing/editor-images.md#đọc-ảnh-trên-android-và-ios-1224). |
| #1164, #1165 · Ngôn ngữ đọc | `:shared` → `androidMain`, `iosMain` của `shared/runtime` giữ kho và danh sách ngôn ngữ máy, nối vào `ReadingLanguageController`. Kịch bản chung ở `commonTest`. [Quy tắc và việc của host](../../../../docs/domains/public-reading/reading-language.md#kho-và-ngôn-ngữ-máy-trên-cmp). |

Luồng kết quả là data → runtime → UI. Chiều gọi ngược lại. Data và runtime không gọi Compose
hay phụ thuộc UI. Khai báo dependency khi có consumer. Thêm thư viện thì mở
[quy trình đánh giá](dependency-evaluation.md).
[Guard nguồn](../../../../xtask/src/checks/mobile.rs) kiểm tên trong `src`, không suy kiểu trả về.
Kiểm cả chữ ký adapter để tránh rò DTO qua kiểu suy luận hay typealias. Nếu đổi package sinh,
cập nhật guard và đối chứng tương ứng. Gradle kiểm đồ thị của cả module.

## Từ hợp đồng đến state

- Dùng [proto HTTP v1](../../../../services/vink-app/contracts/http/v1/proto/vink/product)
  và bốn [fixture](../../../../services/vink-app/contracts/http/v1/fixtures)
  `reader.{published,hidden,author_deleted,review_withdrawn}.pb`, cùng `reader.images.pb` cho bài có ảnh, tại chỗ. Khai báo input Gradle
  để thay đổi fixture chạy lại test. Không sao chép schema hay fixture vào app.
- [ReaderOutcome](../../../../apps/vink-mobile/core/src/commonMain/kotlin/vink/mobile/core/reader/Reader.kt)
  tách khỏi `ReadFailure`. Kiểm WorkId mong đợi, ID trống, oneof status vắng/lạ, document thiếu,
  format lạ và bytes hỏng. Không đoán format hoặc sửa source. Giữ projection vắng khác
  `Unsupported`, test bytes cho `is_moderator` vắng, false và true.
- [ReadOwner](../../../../apps/vink-mobile/core/src/commonMain/kotlin/vink/mobile/core/lifecycle/ReadOwner.kt)
  là giá trị bất biến. Xử lý lần lượt từng sự kiện trên **một** owner hiện hành, tránh
  gọi `begin` hai lần trên cùng snapshot cũ. `Started` lưu owner mới rồi gửi một lần kèm ticket.
  `Joined` dùng lại ticket, kể cả Refresh nhập vào Initial. `Refused` không gửi. PR 06 giữ riêng
  nội dung và trạng thái mở/làm mới, không suy intent mới từ ticket đã nhập.
- Xử lý cả thành công lẫn lỗi trong một lần cập nhật. Gọi `current.finish(ticket)` trước.
  Nếu `null`, bỏ cả kết quả lẫn lỗi, kể cả 404. Nếu có owner mới, giữ nó kể cả khi payload sai.
  Với outcome, kiểm [ticket.isAnsweredBy(outcome)](../../../../apps/vink-mobile/core/src/commonMain/kotlin/vink/mobile/core/reader/ReaderTicket.kt)
  trước khi áp dụng. Hàm chỉ so WorkId. Sai bài đi vào lỗi hợp đồng, không để kẹt request.
- Kiểm riêng quyền hiển thị ngoài [vector lifecycle](../../../../apps/vink-web/behavior/README.md).
  Control hiện hành hoặc 404 gỡ ngay bài cũ và bản chờ. Hidden/AuthorDeleted chỉ có WorkId,
  ReviewWithdrawn thêm authorName. Lỗi mạng/503 có thể giữ bài còn hợp lệ cùng scope trong phiên.
  Không tự thay chữ khi có revision mới.
- Đổi bài dùng `changeScope` kể cả A→B→A, vô hiệu hóa dùng `invalidate`, rời màn dùng `dispose`.
  Lưu owner trả về vào state trước khi hủy job. Không biến cancellation thành lỗi đọc. Mỗi mount có
  danh tính riêng. Chỉ giữ owner, ticket và dữ liệu Reader trong RAM, không dùng
  `rememberSaveable` hay lưu ra đĩa. Sau process death mở lại bằng WorkId và đọc mới.

## Kiểm chứng

Chạy từ gốc repo. Nếu Python mặc định trên Mac quá cũ, gọi launcher bằng
`/opt/homebrew/bin/python3 ./tools/local-budget run -- …`.

```sh
# JDK 17+, gồm hai guard Gradle và replay JVM
packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :core:check :shared:check
./tools/local-budget run -- cargo xtask verify static repo
./tools/local-budget run -- cargo test -p xtask checks::mobile
# macOS arm64, Xcode và simulator iOS
packages/ui-system/cmp/gradlew -p packages/ui-system/cmp -Pvink.ui.nativeTargets=true \
  :core:iosSimulatorArm64Test :core:compileKotlinIosArm64 :shared:iosSimulatorArm64Test
# Android SDK và toolchain tương thích (#1053)
packages/ui-system/cmp/gradlew -p packages/ui-system/cmp -Pvink.ui.nativeTargets=true \
  :shared:compileDebugKotlinAndroid :shared:testDebugUnitTest
```

PR 05 kiểm thêm codegen từ build sạch, decode trên JVM và compile iOS. PR 07 tách server test
khỏi smoke với App thật. Ghi từng AC với SHA, lệnh, target, kết quả. Thiếu điều kiện thì ghi
`NOT_RUN`, điều kiện thiếu và lệnh chạy lại. Lệnh đã chạy thất bại ghi `FAIL` và task đầu tiên lỗi.
Compile, test JVM, simulator và thiết bị thật là các bằng chứng riêng.

## Chẩn đoán test Reader và kết luận Power-assert (#1196)

Giữ `kotlin.test` với thông báo có cấu trúc, không dùng plugin Kotlin Power-assert (`CHOICE-01 = A`). Khi test lỗi
hoặc cần seed cho property test của `:core` (#1197), mở [cách đọc báo lỗi và chạy lại](reader-test-diagnostics.md).
