# UI system — Compose Multiplatform renderer

Một Gradle root cho CMP và mobile. [Catalog](gradle/libs.versions.toml) quản lý phiên bản thư viện, plugin và Android SDK. [Wrapper](gradle/wrapper/gradle-wrapper.properties) ghim bản phân phối và SHA-256 của Gradle.

| Thành phần | Phiên bản | Nguồn và phạm vi |
| --- | --- | --- |
| Gradle | 9.5.0 | [Tương thích AGP 9.3](https://developer.android.com/build/releases/agp-9-3-0-release-notes) |
| JDK | 17+ của máy | Không tự tải toolchain |
| Kotlin và Compose compiler | 2.4.21 | [Miền hỗ trợ KMP](https://kotlinlang.org/docs/multiplatform/multiplatform-compatibility-guide.html) |
| Compose Multiplatform | 1.13.0 | [Plugin](https://repo.maven.apache.org/maven2/org/jetbrains/compose/compose-gradle-plugin/maven-metadata.xml), [runtime](https://repo.maven.apache.org/maven2/org/jetbrains/compose/runtime/runtime/maven-metadata.xml), [UI](https://repo.maven.apache.org/maven2/org/jetbrains/compose/ui/ui/maven-metadata.xml), [foundation](https://repo.maven.apache.org/maven2/org/jetbrains/compose/foundation/foundation/maven-metadata.xml) |
| Material 3 Multiplatform | 1.13.0 | [Maven Central](https://repo.maven.apache.org/maven2/org/jetbrains/compose/material3/material3/maven-metadata.xml), Jetpack M3 1.5.0 trên Android |
| AndroidX Activity Compose | 1.13.1 | [Google Maven](https://dl.google.com/dl/android/maven2/androidx/activity/activity-compose/maven-metadata.xml), dùng chung cho `:ui` và `:androidDiagnostic` |
| AndroidX Compose UI Test JUnit4 | 1.13.1 | [Google Maven](https://dl.google.com/dl/android/maven2/androidx/compose/ui/ui-test-junit4/maven-metadata.xml), instrumentation |
| AndroidX Core SplashScreen | 1.2.0 | [Google Maven](https://dl.google.com/dl/android/maven2/androidx/core/core-splashscreen/maven-metadata.xml), chỉ host Android |
| AGP | 9.3.1 | [API 37.1](https://developer.android.com/build/releases/about-agp), `minSdk` 24, host giữ `targetSdk` 36 |
| Ktor / Wire / coroutines | 3.6.2 / 7.2.2 / 1.11.0 | OkHttp và Darwin cùng bản với client core, compiler cùng bản với Wire runtime, test cùng bản với coroutines core |
| [JetBrains Markdown](https://repo.maven.apache.org/maven2/org/jetbrains/markdown/maven-metadata.xml) | 0.7.18 | Chỉ `:shared` dùng AST CommonMark cho Reader |

Đối chiếu stable của Compose và hai pin AndroidX Compose ngày 28/12/2026 (#1053).
AAR của UI và UI Test cần compile SDK 37.1 và AGP ≥ 9.1.0. AGP 9.3.1 hỗ trợ API 37.1 và nằm trong miền hỗ trợ của KMP 2.4.21.
Bốn thư viện dùng [plugin Android cho KMP](https://developer.android.com/kotlin/multiplatform/plugin) với một biến thể Android. Host dùng Kotlin tích hợp của AGP và vẫn có biến thể debug cho instrumentation.

### Cấu trúc một root, owner và lệnh từ checkout sạch

- **Một Gradle root:** `packages/ui-system/cmp` (wrapper duy nhất tại `packages/ui-system/cmp/gradlew`).
- **Owner và chiều phụ thuộc:**
  - Thư viện giao diện & chẩn đoán (`packages/ui-system/cmp`): `:ui` (primitives, tokens, theme), `:patterns` (`:patterns → :ui`), `:diagnostics` (`:diagnostics → :patterns, :ui`), `:preview` (`apps/vink-preview/cmp` qua `projectDir`), `:androidDiagnostic` (`-Pvink.ui.nativeTargets=true`), `iosDiagnostic/` (XcodeGen).
  - Sản phẩm mobile (`apps/vink-mobile` qua `projectDir` trong `settings.gradle.kts`, [hướng dẫn mobile](../../../apps/vink-mobile/AGENTS.md)): `:core` (pure Kotlin stdlib) và `:shared` (`app → :shared → :core`; `:shared` UI → `:patterns`/`:ui`). `:ui`, `:patterns` và `:diagnostics` không phụ thuộc ngược vào `:core`/`:shared`, và `:shared` không bao giờ kéo `:preview`/`:diagnostics`. Từ `#1183` (PR #1187), chỉ host Desktop `:preview` phụ thuộc một chiều vào `:shared` và variant kiểm chứng `desktopPreviewBridgeElements` để mở `ReaderRoute` sản phẩm bằng fixture Protobuf gốc; `:shared:verifyProductArtifacts` xác nhận `desktopJar` không chứa bridge, Preview, diagnostics hay file `.pb`.
- **Lệnh từ checkout sạch:**
  - Máy JVM-only (không cần Android SDK/Xcode): `packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :ui:desktopTest :patterns:desktopTest :diagnostics:desktopTest :preview:desktopTest :core:check :shared:check` hoặc `cargo xtask ui-preview cmp build` / `cargo xtask ui-preview cmp verify`.
  - Máy Android (JDK 17, `ANDROID_HOME`, cài `sdkmanager "platforms;android-37.1" "build-tools;36.0.0" "platform-tools"`): từ gốc repo chạy các lệnh dưới đây. Bật emulator và đặt `ANDROID_SERIAL` trước khi chạy instrumentation. `compileAndroidMain` thay `compileDebugKotlinAndroid`, `testAndroidHostTest` thay `testDebugUnitTest` và dùng `src/androidHostTest`.
  - Máy macOS (cần Xcode + simulator UDID): `packages/ui-system/cmp/gradlew -p packages/ui-system/cmp -Pvink.ui.nativeTargets=true :core:iosSimulatorArm64Test :core:compileKotlinIosArm64 :shared:iosSimulatorArm64Test :shared:compileKotlinIosArm64` và `VINK_UI_IOS_DEVICE=<UDID> cargo xtask ui-preview ios build`.

```sh
packages/ui-system/cmp/gradlew -p packages/ui-system/cmp -Pvink.ui.nativeTargets=true \
  :shared:compileAndroidMain :shared:testAndroidHostTest \
  :androidDiagnostic:checkDebugAarMetadata :androidDiagnostic:checkDebugAndroidTestAarMetadata \
  :androidDiagnostic:assembleDebug :androidDiagnostic:assembleDebugAndroidTest
cargo xtask ui-preview android verify
```

Trên Android, `ui-preview android verify` chạy `:diagnostics:connectedAndroidDeviceTest` (gồm các ca `commonTest` cần giải mã WebP bằng API Android) và `:androidDiagnostic:connectedDebugAndroidTest` (tương tác với host). Các thư viện `:ui`, `:patterns` và `:shared` chạy `testAndroidHostTest` trên JVM.

| Module | Target | Nội dung |
| --- | --- | --- |
| `:ui` | `desktop` (JVM) luôn bật; `android`, `iosArm64`, `iosSimulatorArm64` khi bật native | `commonMain`: `VinkTokens.kt`/`VinkCatalog.kt`/`VinkIcons.kt`/`VinkIdentityVectors.kt` (**sinh ra**), `VinkValues.kt`, `VinkTheme.kt` (`VinkTheme`, `VinkScope`, `LocalVink`, `RoleOverride`, `validate`), component theo họ: `VinkLayout.kt` (`VinkText`, `VinkHeading`, `VinkSurface`, `VinkContainer`, `VinkStack`, `VinkGrid`, `VinkDivider`), `VinkActions.kt` (Button pending có MicroArc ở slot status), `VinkFields.kt`, `VinkMedia.kt`, `VinkIdentity.kt` (`initials`, `tone`, `safeHref`, `expect fun nfc`); UIS-03: `VinkState.kt` (contract thuần: trục nội dung/pha, `RegionState.layout`, `Problem`, `placementFor`, `NoticeSpec`, `LoadingGate`…; `VinkStateVectors.kt` **sinh ra**) và `VinkFeedback.kt` (`VinkContentRegion`, `VinkStatePanel`, `VinkInlineNotice`, `VinkBanner`, `VinkSkeleton`, `VinkLoadingIndicator`, `VinkEdgeProgress`, `VinkStatusBadge`, `VinkListEnd`, `VinkSnackbar`, `VinkDialog`, `VinkMotionActivity`, `rememberLoadingGate`, `rememberSnackbarTimeout`); UIS-04: `VinkNavigation.kt` (`WindowClass.fromDp`, `NavLayout.resolve`, `RailPreference`, `OverlayLayer`/`CloseReason`/`FocusReturn` thuần; `VinkNavItem`, `VinkNavUtility`, `VinkNavigationRail`, `VinkBottomNavigation`, `VinkTopBar`, `VinkAdaptiveScaffold` gọi `content` từ một call site cố định nên đổi khung không remount; `VinkNavigationVectors.kt` **sinh ra**); LVE #73: `VinkToggle.kt` (`ToggleValue`, `TogglePhase`, `CountFact`, `ToggleView.resolve`, `ToggleCopy`, `VinkToggleAction`; `VinkToggleVectors.kt` **sinh ra**); `desktopMain`/`androidMain`/`iosMain`: `nfc` theo nền tảng |
| `:preview` | `desktop` | Nguồn ở [`apps/vink-preview/cmp`](../../../apps/vink-preview/README.md) (#552), `settings.gradle.kts` map `projectDir`. Workbench Compose Desktop, `PreviewFonts` (đọc WOFF2 tự host qua Skia), `StateSpecimens.kt` (họ `state.*`, playground có đồng hồ thủ công và reducer `Submission`), `NavigationSpecimens.kt` (họ `navigation.*` và adapter chẩn đoán `DiagnosticNavigator`: đích có kiểu, back stack, deep link nội bộ, chữ chưa lưu do host giữ — không phải app native), test và capture; `Main.kt` map cửa sổ thu nhỏ → `hostActive = false` (không vòng lặp nào chạy) |

Build này còn chứa hai project sản phẩm mobile `:core` và `:shared` (#1054). Nguồn của chúng ở
[`apps/vink-mobile`](../../../apps/vink-mobile/AGENTS.md); `settings.gradle.kts` map `projectDir`.
Chúng không phải thư viện UI: `:shared` dùng `:ui`, còn `:ui`, `:patterns` và `:diagnostics` không phụ thuộc ngược lại.

Từ UIS-06, `Workbench.kt`, `Components.kt`, `StateSpecimens.kt`, `NavigationSpecimens.kt`,
`ScreenRecipes.kt` nằm ở `:diagnostics/commonMain`, không còn bản sao trong `:preview`.
`:preview` chỉ giữ Desktop window/fonts/tests. `:androidDiagnostic` là debug application host;
`iosDiagnostic/project.yml` sinh Xcode simulator host gọi `NativeSession.controller()` từ cùng
module. Settings chỉ include Android host khi native opt-in; Web/JVM không cần SDK/Xcode.
Decoder ảnh nằm trong diagnostic expect/actual, không đưa Skia/BitmapFactory vào UI commonMain.

Icon ứng dụng và màn khởi động của hai host nằm ở [`launch/`](launch/README.md), dùng chung cho app
sản phẩm sau này. Cửa sổ Desktop dùng `quote-badge-512.png` làm biểu tượng.

Android inject lifecycle và theo dõi Animator duration scale; iOS inject app active và Reduce
Motion notification. UI giữ một call site specimen qua theme/utility; trường controlled dùng
`rememberSaveable(TextFieldValue.Saver)` ở sample để giữ chữ qua Android recreation. Đây không là
local draft recovery hay backend. Bộ nhập thực dùng public `VinkTextField`/`VinkTextArea`.

Lệnh native, replay, SDK/simulator prerequisites và output:
[development](../../../docs/engineering/README.md#host-chẩn-đoán-ui-native).

Interaction foundation (motion chip/overlay, field IME/focus, dialog Back/lifetime):
[contract và findings](../../../docs/design-system/interaction-foundation.md),
Recipe `composition.interaction` dùng component xuất ra thật; vẫn chỉ là diagnostic, không phải app native.
Kịch bản `ime` và replay bộ gõ tiếng Việt: [ma trận và kết luận #1056](../../../docs/design-system/vietnamese-ime.md).

`commonMain` không import `java.*`, `javax.*`, `android.*`, `platform.*` (kiểm trong `verify quick`);
API nền tảng (NFC) đi qua `expect`/`actual`. Text field nhận/trả `TextFieldValue`; ảnh là `ImageState`
đã giải mã do host cấp (preview giải mã bằng Skia, lỗi → `Failed`). Contract: [components.md](../shared/components.md).
Không có target Web Compose: Web là Leptos. Không dùng WebView.

```kotlin
VinkTheme(VinkPreferences(theme = ThemePreference.System), systemReducedMotion = hostReducedMotion) {
    VinkScope(theme = ThemePreference.Dark) {
        val vink = LocalVink.current
        Text("Chữ mẫu", style = vink.text(VinkTextRoles.Reading), color = vink.colors[ColorRole.OnSurface])
    }
}
```

Font: thư viện mặc định `FontFamily.SansSerif/Serif/Monospace`; host inject `VinkFonts`. Preview
desktop nạp Be Vietnam Pro 400/600 và Literata (variation `wght`) từ TTF giải nén lossless của
WOFF2 Web (Gradle sao derivative đã pin vào `build/generated/preview-fonts`). Nguồn, OFL, hash
và cách tái tạo có một owner tại [font assets](../../../apps/vink-web/assets/fonts/README.md).
`FontTest` kiểm metadata/glyph và đo font qua Compose; `FontCaptureTest` giữ 24 ảnh đối chiếu
typography/byline/reader ở light/dark, chữ 100/200% và sidecar `font-contexts.json`.
Host chẩn đoán Android và iOS nạp cùng bộ TTF qua Compose Resources.
`prepareDiagnosticFonts` đối chiếu SHA-256 từng tệp với provenance và đóng gói OFL.
XcodeGen đưa thư mục tài nguyên vào app dùng framework tĩnh. Chỉ host chẩn đoán
cấp font cho các mẫu. Xem [đối chiếu Web và CMP](../../../docs/design-system/cmp-parity.md).

Lệnh: `cargo xtask ui-preview cmp build|run|verify` (xem [README UI system](../README.md)).
Ảnh: `apps/vink-preview/cmp/build/captures/*.png` + `contexts.json` (density 1, font scale 1/2, theme hệ thống
cố định sáng): 30 ảnh nền tảng + 132 ảnh component UIS-02/03 (sáng/tối × hẹp/rộng) + 15 trạng thái/chữ
200% UIS-02 + 29 kịch bản state (sáng, hẹp) + 3 state chữ 200% = 209; cộng 7 ảnh playground sau khi
thao tác (`*--driven--*`, ghi trong `driven-contexts.json`, có lớp dialog) = 216.

EMO-01A: `NotoExpressions.kt` và `NotoExpressionTest.kt` được sinh từ
[manifest biểu cảm](../../expressions/README.md), không phải catalog viết tay thứ hai.
Module `:ui` chỉ hỗ trợ contract lookup và Unicode fallback; poster file là reference tương đối
cho host tương lai. Không có dotLottie Web/native renderer, Rust FFI hoặc product app native.

### Empty artwork diagnostic #261

Các scenario catalog `screen.explore/{empty,no-results}` và `screen.desk/{empty,no-results}`
dùng alpha WebP chung với Web. `:diagnostics:generateEmptyArtwork` kiểm size/SHA theo manifest
canonical `apps/vink-web/assets/empty/asset-manifest.json`, rồi sinh dữ liệu build; không cần
Drive/network lúc chạy. Closed enum `EmptyArtwork` đi qua adapter riêng, giữ nguyên opaque
admission của `decodeContentImage` và hai content fixtures Android API24–27.
[Spec/copy](../../../docs/design-system/native-empty-state-artwork.md).
