# Đọc báo lỗi test Reader và property test `:core`

Mở khi test `:core`/`:shared` lỗi, khi thêm helper chẩn đoán, hoặc khi cần seed để chạy lại.

## Báo lỗi Reader và lựa chọn Power-assert (#1196)

- **Lựa chọn `CHOICE-01 = A` (không dùng Kotlin Power-assert):** giữ `kotlin.test` kèm thông báo
  có cấu trúc và helper chẩn đoán trong source set test (`commonTest` / `desktopTest`). Bỏ phương án
  `B` (plugin experimental `org.jetbrains.kotlin.plugin.power-assert`) vì Power-assert in tự động
  `toString()` của biểu thức trung gian mà không có hook lọc allowlist (dễ làm lọt `Document.source`,
  thông điệp Wire, cookie, token hoặc URL riêng vào console/XML/HTML), không bổ sung cây semantics
  Compose hay dấu vết vòng đời `ReaderRuntime`, đồng thời tăng phụ thuộc compiler plugin experimental.
  Chỉ cân nhắc lại nếu plugin ổn định có cơ chế lọc/allowlist kiểm soát được và không áp dụng trên
  suite xử lý nội dung bài, Wire, header xác thực hoặc URL riêng.
- **Cách đọc kết quả khi test lỗi:** `:core:jvmTest` và `:shared:desktopTest` bật `testLogging`
  chỉ cho `FAILED` (`TestExceptionFormat.FULL`, `showExceptions`, `showCauses`, `showStackTraces`,
  `showStandardStreams = false`), nên test đạt giữ console gọn và cùng nội dung đã lọc nằm trong
  JUnit XML (`apps/vink-mobile/shared/build/test-results/desktopTest/`) và HTML
  (`apps/vink-mobile/shared/build/reports/tests/desktopTest/`).
  - **Lỗi runtime (`[ReaderRuntime failure]`):** đọc `case`, `check`, `expected`/`actual`, dòng
    `counts:` (`requests`, `applied`, `cancelled`, `lateIgnored` tách riêng `duplicateLoads` và
    `joinedIntents`), `state.before` → `state.after`, `lastEvent` và chuỗi `trace` với bí danh
    `work#*`, `rev#*`, `gen#*`, `ticket#*`.
  - **Lỗi UI (`[ReaderUI failure]`):** đọc `expected`/`actual` node (`tag`, `role`, `heading`,
    `focused`, `enabled`, nhãn chrome allowlist), `focusedNode(merged)`, khối `runtime:` đính kèm
    (nếu có), và cây `semantics (merged)` cùng `semantics (unmerged)` đã thay mọi chữ nội dung bài
    bằng `<redacted-text len=…>`. Lỗi thu thập cây được ghi `<tree-collection-failed: …>` mà không
    che lỗi assertion gốc.
  - **Lọc dữ liệu nhạy cảm:** chỉ xuất trường theo allowlist qua `ReaderDiagnosticSanitizer`,
    `ReaderRuntimeTrace`, `ReaderUiDiagnostics` và `ReaderWireDiagnostics` (trong `vink.mobile.shared.data`);
    `:shared:verifyProductArtifacts` chặn toàn bộ helper chẩn đoán/testing khỏi `desktopJar`.

## Property-based testing cho `:core` và kết luận `kotest-property` (#1197)

- **Lựa chọn `CHOICE-01 = A` (`kotlin.test` + `PropertyRunner` có seed và shrinker theo miền trong `jvmTest`):**
  giữ đồ thị `:core` production chỉ có Kotlin stdlib và `jvmTest` chỉ dùng `kotlin("test")` (0 dependency mới).
  Bỏ phương án `B` (`io.kotest:kotest-property-jvm:6.3.0`, đối chiếu POM Maven Central ngày 20/12/2026) vì
  `kotest-property-jvm` kéo theo `kotest-framework-engine-jvm`, `kotest-assertions-core-jvm`,
  `kotlinx-coroutines-core-jvm:1.10.2` (`checkAll` là `suspend`), `kotlin-reflect:2.2.21` (lệch bản Kotlin `2.4.21`
  đang ghim), `rgxgen`, `java-diff-utils` và `opentest4j`; đồng thời việc thu nhỏ chuỗi sự kiện có tham chiếu
  ticket (`ReadOwner` / `ReaderState`) vẫn cần shrinker hiểu quan hệ phát hành–hoàn tất ticket để giữ chuỗi hợp lệ.
  Chỉ cân nhắc lại `kotest-property` nếu về sau `:core` cần sinh ngữ pháp/AST phức tạp vượt quá chi phí tự duy trì
  generator và shrinker.
- **Cách chạy và truyền seed (`:core:jvmTest`):** bộ mặc định giới hạn số ca và số bước trong `PropertyRunner`
  (`ReadOwnerPropertyTest`, `ReaderStatePropertyTest`, `ReaderLinkPropertyTest`). Truyền seed lặp lại từ gốc repo:
  ```sh
  packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :core:jvmTest \
    -Dvink.pbt.seed=1197 --rerun-tasks
  ```
  Hỗ trợ thêm `-Dvink.pbt.cases=<n>` và `-Dvink.pbt.maxSteps=<n>` (hoặc `-P` tương ứng). Khi thất bại, báo lỗi
  `[CoreProperty failure]` ghi `baseSeed`, `caseSeed`, tiến trình rút gọn, `firstFailingStep`, `expected`, `actual`,
  chuỗi/đầu vào tối giản và hai lệnh chạy lại (`replayCase` với `-Dvink.pbt.cases=1` và `replaySuite`).
- **Phần hoãn cho ngôn ngữ (`#1160` / `#1163`):** tại mốc triển khai `#1197`, cả `#1160` (vector quy tắc chọn ngôn ngữ)
  lẫn `#1163` (hàm Kotlin chọn ngôn ngữ trong `:core`) đều đang mở và chưa có trên `develop`. Khi `#1160` và `#1163`
  cập bến, bổ sung property kiểm Auto vs chọn tay cùng ngôn ngữ, xóa lựa chọn và kết quả cũ đến muộn ngay trên
  `PropertyRunner` mà không cần thêm runner ngoài.
