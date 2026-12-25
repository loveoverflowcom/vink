# UI system — Compose Multiplatform renderer

Gradle project riêng (single root `packages/ui-system/cmp`), không phụ thuộc backend hay app. Ma trận pin đối chiếu tại [gradle/libs.versions.toml](gradle/libs.versions.toml) (kiểm tương thích lại ngày 16/12/2026 theo `#1053`):

| Thành phần | Pin | Nguồn & ghi chú |
| --- | --- | --- |
| Gradle | 8.14.3 (wrapper + `distributionSha256Sum`) | `org.gradle.java.installations.auto-download=false` |
| JDK | 17+ của máy | Không tự tải toolchain |
| Kotlin | 2.4.21 | `kotlin("multiplatform")`, compose compiler plugin cùng phiên bản |
| Compose Multiplatform | 1.13.0 | [Plugin](https://repo.maven.apache.org/maven2/org/jetbrains/compose/compose-gradle-plugin/maven-metadata.xml) giữ 1.13.0, cùng `runtime`, `foundation`, `ui` qua `libs.plugins.compose.multiplatform` |
| Material 3 Multiplatform | 1.13.0 | [Giữ 1.13.0](https://repo.maven.apache.org/maven2/org/jetbrains/compose/material3/material3/maven-metadata.xml) (đồng bộ Jetpack M3 1.5.0); dùng qua `libs.compose.material3` |
| AndroidX Activity Compose | 1.13.0 | [Nâng từ 1.10.1](https://dl.google.com/dl/android/maven2/androidx/activity/activity-compose/maven-metadata.xml), một pin `libs.androidx.activity.compose` dùng chung cho `:ui` (`androidMain`) và `:androidDiagnostic` (`minCompileSdk=36`, `minAndroidGradlePluginVersion=8.9.1`, `minSdk=23`) |
| AndroidX Compose UI Test JUnit4 | 1.13.1 | [Nâng từ 1.9.0](https://dl.google.com/dl/android/maven2/androidx/compose/ui/ui-test-junit4/maven-metadata.xml) trong `:androidDiagnostic` qua `libs.androidx.compose.ui.test.junit4` |
| AndroidX Core SplashScreen | 1.2.0 | [Google Maven](https://dl.google.com/dl/android/maven2/androidx/core/core-splashscreen/maven-metadata.xml), chỉ app host Android dùng qua `libs.androidx.core.splashscreen` (`minCompileSdk=35`, `minAndroidGradlePluginVersion=8.6.0`) |
| [JetBrains Markdown](https://repo.maven.apache.org/maven2/org/jetbrains/markdown/maven-metadata.xml) | 0.7.18 | Mới, chỉ `:shared` dùng AST CommonMark cho Reader qua `libs.jetbrains.markdown` |
| AGP | 8.11.1 | Chỉ áp dụng khi `-Pvink.ui.nativeTargets=true`; `compileSdk` 36, `minSdk` 24 |

**Ghi nhận tương thích Android AAR metadata (`AC-02` #1053, kiểm 16/12/2026):**
- `androidx.activity:activity-compose:1.13.0` tương thích trực tiếp với AGP 8.11.1 + `compileSdk = 36`.
- Tuy nhiên, toàn bộ nhóm Jetpack Compose Android mà CMP `1.13.0` kéo vào (`androidx.compose.ui:ui-android:1.13.0`, `foundation-layout-android:1.13.0`, `animation-android:1.13.0`, `material3-android:1.5.0`, `components-resources-android:1.13.0`), `androidx.core:core:1.19.0` và `androidx.compose.ui:ui-test-junit4-android:1.13.1` đều khai báo `minCompileSdk=37`, `minCompileMinorSdk=1` (`android-37.1`) và `minAndroidGradlePluginVersion=9.1.0`.
- Vì vậy trên toolchain hiện hành (AGP 8.11.1 + Gradle 8.14.3 + `compileSdk = 36`), compile Kotlin Android cho các thư viện KMP (`:ui:compileDebugKotlinAndroid`, `:patterns:compileDebugKotlinAndroid`, `:diagnostics:compileDebugKotlinAndroid`, `:shared:compileDebugKotlinAndroid`, `:shared:compileDebugUnitTestKotlinAndroid`) chạy qua, còn build/test ứng dụng `:androidDiagnostic` (`assembleDebug`, `compileDebugKotlin`, `connectedDebugAndroidTest`) bị chặn ở `checkDebugAarMetadata` / `checkDebugAndroidTestAarMetadata` cho tới khi nâng AGP 9.1+ + Gradle 9.x + `com.android.kotlin.multiplatform.library` + `platforms;android-37.1` (theo dõi ở `#518`).

### Cấu trúc một root, owner và lệnh từ checkout sạch

- **Một Gradle root:** `packages/ui-system/cmp` (wrapper duy nhất tại `packages/ui-system/cmp/gradlew`).
- **Owner và chiều phụ thuộc:**
  - Thư viện giao diện & chẩn đoán (`packages/ui-system/cmp`): `:ui` (primitives, tokens, theme), `:patterns` (`:patterns → :ui`), `:diagnostics` (`:diagnostics → :patterns, :ui`), `:preview` (`apps/vink-preview/cmp` qua `projectDir`), `:androidDiagnostic` (`-Pvink.ui.nativeTargets=true`), `iosDiagnostic/` (XcodeGen).
  - Sản phẩm mobile (`apps/vink-mobile` qua `projectDir` trong `settings.gradle.kts`, [hướng dẫn mobile](../../../apps/vink-mobile/AGENTS.md)): `:core` (pure Kotlin stdlib) và `:shared` (`app → :shared → :core`; `:shared` UI → `:patterns`/`:ui`). `:ui`, `:patterns` và `:diagnostics` không phụ thuộc ngược vào `:core`/`:shared`, và `:shared` không bao giờ kéo `:preview`/`:diagnostics`. Từ `#1183` (PR #1187), chỉ host Desktop `:preview` phụ thuộc một chiều vào `:shared` và variant kiểm chứng `desktopPreviewBridgeElements` để mở `ReaderRoute` sản phẩm bằng fixture Protobuf gốc; `:shared:verifyProductArtifacts` xác nhận `desktopJar` không chứa bridge, Preview, diagnostics hay file `.pb`.
- **Lệnh từ checkout sạch:**
  - Máy JVM-only (không cần Android SDK/Xcode): `packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :ui:desktopTest :patterns:desktopTest :diagnostics:desktopTest :preview:desktopTest :core:check :shared:check` hoặc `cargo xtask ui-preview cmp build` / `cargo xtask ui-preview cmp verify`.
  - Máy Android (cần `ANDROID_HOME` + `-Pvink.ui.nativeTargets=true`): `packages/ui-system/cmp/gradlew -p packages/ui-system/cmp -Pvink.ui.nativeTargets=true :ui:compileDebugKotlinAndroid :patterns:compileDebugKotlinAndroid :diagnostics:compileDebugKotlinAndroid :shared:compileDebugKotlinAndroid :shared:testDebugUnitTest`; host APK/instrumentation (`cargo xtask ui-preview android verify`) phụ thuộc nâng AGP 9.1+ / `android-37.1` nêu trên.
  - Máy macOS (cần Xcode + simulator UDID): `packages/ui-system/cmp/gradlew -p packages/ui-system/cmp -Pvink.ui.nativeTargets=true :core:iosSimulatorArm64Test :core:compileKotlinIosArm64 :shared:iosSimulatorArm64Test :shared:compileKotlinIosArm64` và `VINK_UI_IOS_DEVICE=<UDID> cargo xtask ui-preview ios build`.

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
