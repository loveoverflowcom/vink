# Chọn thư viện Compose Multiplatform

Mở khi định thêm hoặc đánh giá một thư viện CMP. Các tên dưới đây là **ứng viên nghiên cứu có điều kiện**, không phải danh mục
phải cài. Không thêm dependency khi chưa có bài toán cụ thể và consumer thật trong mã nguồn.

## 1. Xét ba tầng theo thứ tự

1. **Vink đang có:** [API coverage](../../../../packages/ui-system/shared/api-coverage.json),
   [Preview catalog](../../../../packages/ui-system/shared/preview-catalog.json), primitive trong `packages/ui-system/cmp/ui`,
   composition trong `packages/ui-system/cmp/patterns` và token. Đủ dùng hoặc chỉ cần mở rộng nhỏ thì **dừng ở đây**.
2. **API chuẩn của CMP đang ghim:** `androidx.compose.foundation`, `animation`, `material3`, `material3.adaptive`. Đáp ứng được
   thì dùng, không thêm thư viện.
3. **Thư viện ngoài:** chỉ khi hai tầng trên có khoảng trống cụ thể VÀ một consumer trong sản phẩm đang chờ.

## 2. Tám tiêu chí bắt buộc

1. **Vấn đề và consumer:** module mobile sản phẩm, `:ui`, `:patterns` hay host nào dùng trực tiếp. Từ chối thêm “để sẵn đó”
   hoặc chỉ để làm mẫu.
2. **Artifact và phiên bản:** `group:artifact:version`, đối chiếu Kotlin, Compose, AGP ở
   [build gốc](../../../../packages/ui-system/cmp/build.gradle.kts),
   [Material3](../../../../packages/ui-system/cmp/ui/build.gradle.kts) và
   [Gradle wrapper](../../../../packages/ui-system/cmp/gradle/wrapper/gradle-wrapper.properties) với dependency thực tế của từng
   target.
3. **API theo target:** phần nào gọi được trong `commonMain`, phần nào cần `androidMain`, `iosMain`, `desktopMain`.
4. **Độ ổn định:** Stable, Beta, Alpha hay Experimental; có cần OptIn không.
5. **So với tự viết:** vì sao Foundation/Animation không đủ; vài chục dòng mã đổi lấy một dependency có đáng không.
6. **Chi phí:** giấy phép (ưu tiên Apache 2.0, MIT; từ chối GPL nếu vi phạm ranh giới sở hữu), kích thước nhị phân, thời gian
   build, mức duy trì.
7. **Dự phòng, kiểm thử, gỡ bỏ:** fallback khi một nền tảng lỗi, cách kiểm trên Desktop JVM và thiết bị thật, điều kiện để bỏ.
8. **Nguồn chính thức đã kiểm cùng ngày/phiên bản:** tài liệu JetBrains, Android Developers hoặc repo của tác giả. Không dẫn
   câu trả lời từ chat cũ hay trí nhớ.

## 3. Ứng viên có điều kiện

| Ứng viên | Điều kiện và ranh giới |
| --- | --- |
| **MotionScheme / M3 Expressive** | [VinkTheme](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkTheme.kt) đã dùng `VinkMotion.material`, `VinkButton` dùng `ButtonShapes`. Chỉ mở rộng bằng API stable, giữ reduced motion |
| **Navigation Compose / Navigation 3** | Thuộc app hoặc host, **không** vào `packages/ui-system/cmp/ui`. Thư viện UI dùng policy thuần `VinkNavigation.kt` |
| **Coil 3** | Thuộc data adapter hoặc app, **không** là dependency của `:ui`; `:ui` nhận `Painter`/`ImageBitmap` để consumer không phải mang network client |
| **Compose Unstyled** | Khi Material3 có giới hạn cấu trúc không tùy biến được cho anatomy, token hay trợ năng của Vink |
| **Telephoto** | Khi có màn xem ảnh chi tiết cần zoom/pan |
| **Compottie** | Khi NotoExpressions hoặc minh họa cần Lottie native; Web đang dùng SVG và dotLottie player |
| **Reorderable** | Chỉ khi một tính năng `PRODUCT_CONFIRMED` cần sắp thứ tự bằng kéo. Không lấy tính năng đã hoãn (`WR-04`) làm use case |

## 4. Nguyên tắc cứng

- **Phiên bản AndroidX không chứng minh tương thích CMP.** Kiểm artifact đa nền tảng, thường mang group
  `org.jetbrains.androidx.*`.
- **“Chưa hỗ trợ” có thời hạn.** Tra lại bản phát hành mới nhất của thư viện trước khi dựa vào nhận định cũ.
- **Không nâng cả stack vì một hiệu ứng:** không đổi Kotlin, Gradle hay sang Compose EAP/Dev cho một chuyển cảnh.
- **Điểm tra chính thức:** [Material 3 trong Compose](https://developer.android.com/develop/ui/compose/designsystems/material3),
  [Compose Multiplatform](https://www.jetbrains.com/lp/compose-multiplatform/),
  [repo JetBrains](https://github.com/JetBrains/compose-multiplatform).
