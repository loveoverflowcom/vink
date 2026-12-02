# CMP owners and evidence

Verified against `develop@52f3e9ac` (02/12/2026); re-read manifests and call sites before editing.

| Concern | Source |
| --- | --- |
| Targets, inclusion, pins | [settings](../../../../packages/ui-system/cmp/settings.gradle.kts), [root build](../../../../packages/ui-system/cmp/build.gradle.kts), [UI build](../../../../packages/ui-system/cmp/ui/build.gradle.kts) |
| Primitives, motion, generated values | [UI commonMain](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui) — `Vink{Theme,Values,Motion,Layout,Actions,Fields,Identity,Media}.kt`, `NotoExpressions.kt` (+ generated `VinkTokens`/`VinkCatalog`/`VinkIcons`/`*_Vectors`) |
| State, toggle, navigation | Same dir: `Vink{State,Feedback,Navigation,Toggle}.kt`; [states](../../../../packages/ui-system/shared/states.md), [navigation](../../../../packages/ui-system/shared/navigation.md) |
| Literary compositions | [patterns CMP](../../../../packages/ui-system/cmp/patterns), [pattern contract](../../../../packages/ui-system/patterns/README.md) |
| Shared deterministic specimens | [diagnostics commonMain](../../../../packages/ui-system/cmp/diagnostics/src/commonMain/kotlin/vink/ui/preview) — `Workbench`, `Components`, `StateSpecimens`, `NavigationSpecimens`, `EndorsementSpecimens`, `TagSpecimens`, `InteractionSpecimen`, `ScreenRecipes`, `DiagnosticHost` |
| Desktop preview & Compose tests | [desktopMain](../../../../apps/vink-preview/cmp/src/desktopMain/kotlin/vink/ui/preview), [desktopTest](../../../../apps/vink-preview/cmp/src/desktopTest/kotlin/vink/ui/preview) |
| Android debug host | [androidDiagnostic](../../../../packages/ui-system/cmp/androidDiagnostic) (`DiagnosticActivity.kt`, `DiagnosticTest.kt`) |
| iOS simulator host | [iosDiagnostic](../../../../packages/ui-system/cmp/iosDiagnostic) (`project.yml`, `Sources/App.swift`, `Tests/DiagnosticTests.swift`, `iosMain` controller) |

Gradle owns `:patterns` (`:patterns → :ui`); `:ui`, `:patterns`, `:diagnostics` never depend on
`:preview` (`apps/vink-preview/cmp`). `verify quick` rejects `java.*`, `javax.*`, `android.*` and
`platform.*` in `commonMain`; NFC and image decoding stay in target adapters.

## Select checks and artifacts

Commands and prerequisites live in [development guide](../../../../docs/engineering/README.md#host-chẩn-đoán-ui-native)
and [CMP README](../../../../packages/ui-system/cmp/README.md). Verified pins: Kotlin `2.2.20`,
CMP `1.9.0`, Material3 `1.8.2`, AGP `8.11.1`, Gradle `8.14.3`/JDK `17+`, Android SDK `36`, Xcode
for iOS (manifests win on drift).

| Claim | Boundary & command | Limits / artifacts |
| --- | --- | --- |
| Pure region/overlay/toggle/identity policy | `commonTest` vectors via `cargo xtask ui-preview cmp verify` | No rendering or OS claim |
| Compose layout, `TextFieldValue`, semantics, callbacks | `desktopTest` via `cargo xtask ui-preview cmp verify`; open `apps/vink-preview/cmp/build/captures` PNGs + sidecar | JVM off-screen only; no Android/iOS runtime, native IME or screen reader |
| Gestures, nested scroll, focus flow | Desktop JVM for logic; `ui-preview android\|ios verify` for native tracking | JVM proves logic, not touch feel/fps; static tree ≠ TalkBack/VoiceOver |
| Reduced motion & loop stop | JVM assertion `loopsRun == false` + visual stop | Static PNG proves one frame, not loop stop |
| Web counterpart or token change | `verify static tokens` / `quick` + `verify preview` (`verify web` if app consumer changes) | Browser pixels ≠ CMP |
| Native target compilation | `VINK_UI_NATIVE_TARGETS=1 cargo xtask ui-preview cmp build\|verify` | Compile proves no runtime interaction |
| Android runtime, insets, Back, recreation | `cargo xtask ui-preview android verify` (`ANDROID_SERIAL`) | `androidDiagnostic/build/outputs/androidTest-results` + serial screenshots |
| iOS simulator runtime | `VINK_UI_IOS_DEVICE=<UDID> cargo xtask ui-preview ios verify` | `.xcresult` under `iosDiagnostic/build/DerivedData/Logs/Test` + UDID screenshots |
| OS IME, TalkBack/VoiceOver, device lifecycle | Real named OS input / screen-reader / device sequence | Programmatic input and semantics dumps do not substitute |

Replay accepts catalog IDs plus `entry`, `scenario`, `theme`, `motion`, `scale` (`VINK_UI_*` env
vars on native; launch args on Desktop)—sample inputs only, not a product router. Preview `scale=200`
multiplies OS font scale; record both separately. Preserve image provenance (catalog/scenario,
SHA/dirty fingerprint, fixture, host, theme, logical dp vs px, density, OS scale vs preview
multiplier, insets, fonts, motion); inspect actual sidecar fields rather than assuming one schema.
Use `capture_mode=offscreen` only for off-screen renders; keep raw artifacts, inspected flags and
Drive uploads distinct.

## Selective Cantos provenance

Studied `cantos-cmp-mobile@ce8ac58be662342e68f3d9e171be307efae44d9c` for owner mapping, controlled
inputs, injected lifecycle and host-specific evidence. Adapted strictly to Vink; no Cantos player,
media, outbox, auth, localization, Preview CLI, module names or commands are inherited.
