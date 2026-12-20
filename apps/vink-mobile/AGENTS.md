## Entry points

[Gradle chung](../../packages/ui-system/cmp/settings.gradle.kts) trỏ tới hai thư viện sản phẩm, chưa có app shell.
- `:core` giữ [model và state Đọc](core/src/commonMain/kotlin/vink/mobile/core/reader) cùng [ReadOwner](core/src/commonMain/kotlin/vink/mobile/core/lifecycle/ReadOwner.kt).
- App → [`:shared`](shared/build.gradle.kts) → `:core`. Trong `vink.mobile.shared`, UI gọi runtime, runtime gọi data.
  Chỉ `.data` dùng Wire, message sinh và HTTP. `.ui` dùng `:ui` và khi cần `:patterns`. Xem [hướng dẫn từng PR](../../.agents/skills/vink-cmp-mobile/references/product-mobile.md).

## Authoritative contracts

Dùng [ReaderResponse](../../services/vink-app/contracts/http/v1/proto/vink/product/publication/v1/publication.proto)
và [fixture nhị phân](../../services/vink-app/contracts/http/v1/fixtures) tại nguồn. Giữ nguyên [source](../../docs/decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r2.toml).
[Backend](../../docs/domains/publication/README.md) quyết định quyền công khai và dữ liệu trang thay thế.

Mỗi mount tạo owner riêng. Chỉ `Started` phát request, lưu owner mới trước khi gửi. `Joined` giữ intent gốc.
Gọi `finish(ticket)` trên owner hiện hành, bỏ qua nếu trả `null`. Trong cùng lần cập nhật, giữ owner
trả về và kiểm [isAnsweredBy](core/src/commonMain/kotlin/vink/mobile/core/reader/ReaderTicket.kt) trước khi áp dụng outcome.
Sai bài là lỗi hợp đồng. Chỉ giữ owner, ticket và nội dung trong RAM, không dùng `rememberSaveable`
hay lưu ra đĩa. Sau process death, mount mới và đọc lại.

## Do not hand-edit & boundaries

Package khớp đường dẫn. Mã sản phẩm `:core` chỉ dùng Kotlin stdlib, không gọi API nền tảng.
[Guard nguồn](../../xtask/src/checks/mobile.rs) kiểm cả tên đầy đủ. `verifyDependencyGraph` kiểm classpath
đã resolve, chặn thư viện ngoài ở `:core` và Preview/diagnostics ở `:shared`.

## Fastest local verify

```sh
packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :core:check :shared:check
./tools/local-budget run -- cargo xtask verify static repo
```

Chạy từ gốc repo với JDK 17+ và Python 3.13+ cho launcher trên macOS. [Kiểm iOS/Android](../../.agents/skills/vink-cmp-mobile/references/product-mobile.md#kiểm-chứng)
dùng `-Pvink.ui.nativeTargets=true`; [chẩn đoán lỗi & property test `:core`](../../.agents/skills/vink-cmp-mobile/references/product-mobile.md#chẩn-đoán-test-reader-và-kết-luận-power-assert-1196).
Ghi SHA, lệnh, target, kết quả; thiếu SDK/Xcode ghi `NOT_RUN` và điều kiện chạy lại.
