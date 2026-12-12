## Entry points

Sản phẩm mobile gồm hai module thư viện, chưa có app shell Android/iOS. [`:core`](core/src/commonMain/kotlin/vink/mobile/core)
giữ định danh, model và state thuần Kotlin; model Đọc công khai ở [Reader.kt](core/src/commonMain/kotlin/vink/mobile/core/reader/Reader.kt),
ticket và vòng đời đọc ở [ReadOwner.kt](core/src/commonMain/kotlin/vink/mobile/core/lifecycle/ReadOwner.kt). [`:shared`](shared/build.gradle.kts)
giữ adapter (`vink.mobile.shared.data`), runtime (`.runtime`) và UI Compose (`.ui`), mỗi lớp một package. Chỉ có một build Gradle ở [packages/ui-system/cmp](../../packages/ui-system/cmp/settings.gradle.kts),
nơi `projectDir` trỏ về đây.

## Authoritative contracts

Chiều phụ thuộc: app → `:shared` → `:core`; UI của `:shared` → `:patterns`/`:ui` và chỉ đọc data qua runtime.
Model Reader theo [ReaderResponse](../../services/vink-app/contracts/http/v1/proto/vink/product/publication/v1/publication.proto)
và [VDR-DOCUMENT-SOURCE-FORMAT@r2](../../docs/decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r2.toml).
Backend sở hữu quyền công khai; trang thay thế chỉ mang dữ kiện hợp đồng cho phép ([Xuất bản](../../docs/domains/publication/README.md)).
Vòng đời đọc theo [vector Quint của Web](../vink-web/behavior/README.md) và `ReadOwner` Rust; không thêm paging vào Reader một bài.

## Do not hand-edit & boundaries

`:core` không dùng Compose, HTTP, Protobuf, `:ui`/`:shared`, và ngoài test không gọi API nền tảng.
UI không đi tắt tới data, message sinh ra hay HTTP, kể cả bằng tên fully qualified. Package phải khớp thư mục.
[checks::mobile](../../xtask/src/checks/mobile.rs) kiểm mã nguồn. `verifyDependencyGraph` của từng module kiểm đồ thị đã resolve:
`:core` chỉ có thư viện chuẩn Kotlin; `:shared` tới `:core` và `:ui`, không kéo Preview hay diagnostics.
Thêm field cho trang thay thế cần quyết định về dữ liệu công khai.

## Fastest local verify

Từ gốc repo: test JVM và guard đồ thị chỉ cần JDK 17+; guard mã nguồn chạy cùng `verify static repo`.

```sh
packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :core:check :shared:check
./tools/local-budget run -- cargo xtask verify static repo
```

Trên macOS thêm `-Pvink.ui.nativeTargets=true` và các task `:core:iosSimulatorArm64Test`, `:core:compileKotlinIosArm64`,
`:shared:compileTestKotlinIosSimulatorArm64`; Android cần SDK cho `:shared:compileDebugKotlinAndroid`.
