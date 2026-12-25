# Icon ứng dụng và màn khởi động

Bộ dùng chung cho app Android và iOS ([#1299](https://github.com/loveoverflowcom/vink/issues/1299)). Chủ sản phẩm
duyệt thiết kế ngày 25/12/2026. Hiện `:androidDiagnostic` và `iosDiagnostic` dùng bộ này. App sản phẩm
([#1062](https://github.com/loveoverflowcom/vink/issues/1062), [#1063](https://github.com/loveoverflowcom/vink/issues/1063))
nối cùng thư mục, không sao chép.

| Phần | Tệp | Nguồn |
| --- | --- | --- |
| Icon Android 8 trở lên | `android/res/mipmap-anydpi-v26/ic_launcher.xml`, `drawable/vink_launcher_*.xml` | `quote-badge.svg`, hình rộng 48 dp trong khung 108 dp. Lớp `monochrome` cho icon theo chủ đề |
| Icon Android 7 | `android/res/mipmap-xxxhdpi/ic_launcher.png` | Bản sao đúng từng byte của `quote-badge-192.png`. Android tự thu nhỏ cho màn hình thưa hơn |
| Khởi động Android | `android/res/values*/vink_launch_*.xml`, `drawable/vink_launch_mark.xml` | `quote-mark-light.svg` hoặc `quote-mark-dark.svg`, rộng 120 dp trong khung 288 dp |
| Icon iOS | `ios/AppIcon.icon` | `quote-badge.svg`, giữ tỷ lệ. Nền là `fill` của Icon Composer, hai nửa dấu ngoặc là hai lớp SVG |
| Khởi động iPhone | `ios/Launch.xcassets` | Chỉ có màu nền, không có logo |

Nền khởi động là token `color.surface`, màu màn Đọc vẽ đầu tiên. Dùng `color.bg-page` sẽ nháy màu ở giao diện sáng.

## Nối vào app

- **Android:** thêm `sourceSets.getByName("main").res.srcDir(…)` trỏ tới `android/res` và thư viện
  `libs.androidx.core.splashscreen`. Manifest dùng `@mipmap/ic_launcher` và `@style/Theme.Vink.Starting`.
  Activity gọi `installSplashScreen()` trước `super.onCreate()`, không đặt điều kiện giữ màn.
- **iOS:** thêm `AppIcon.icon` và `Launch.xcassets` vào `sources` của XcodeGen, đặt
  `ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon` và `UILaunchScreen.UIColorName: LaunchBackground`.
  Cửa sổ dùng cùng màu này làm nền cho tới khung hình đầu của Compose.

## Khi đổi logo hoặc màu

Sửa [logo gốc](../../../../apps/vink-web/assets/brand/README.md) hoặc
[token](../../shared/tokens.json) trước, rồi sửa các tệp ở đây. Ca kiểm
`launch_artwork_and_colours_follow_their_owners` trong `xtask` so đường vẽ, màu, nền và ảnh PNG với nguồn.
Nó không kiểm tỷ lệ và vị trí hình, nên hãy xem lại trên máy ảo.

Trong `AppIcon.icon`, nền kiểu tối được khai báo riêng để giữ màu tím; nếu bỏ, iOS thay bằng nền đen.
Nửa sau có độ đục 0,62 ở kiểu nhuộm màu và trong suốt. Hiệu ứng kính, bóng và ánh sáng trên hình đều tắt.
Xem trước bằng `ictool` trong Icon Composer:

```sh
"$(xcode-select -p)/../Applications/Icon Composer.app/Contents/Executables/ictool" ios/AppIcon.icon \
  --export-image --output-file /tmp/vink-dark.png --platform iOS --rendition Dark --width 512 --height 512 --scale 1
```
