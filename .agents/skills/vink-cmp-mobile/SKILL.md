---
name: vink-cmp-mobile
description: Build or change Vink Kotlin code, covering product mobile in apps/vink-mobile, the shared Compose Multiplatform UI libraries, CMP Preview and the Android/iOS diagnostic hosts. Use when the design or behavior is already decided; an open layout starts at vink-ui-design.
---

# Vink CMP mobile

Pick the owner, change it, then prove the claim on the right target (section 5). Open a reference only when its
row in section 4 applies.

A chosen design or LayoutSpec is the input: implement it, and publish a changed region of the spec before
changing structure, CTA or reading order. For a UI edit with no spec, state the region in a
[short spec](../vink-layout-spec/SKILL.md) first.

## 1. Pick the owner

| Work | Owner and boundary |
| --- | --- |
| **Product mobile** (#1052) | [apps/vink-mobile/AGENTS.md](../../../apps/vink-mobile/AGENTS.md) and [Reader on mobile](references/product-mobile.md). `:core` holds pure models, Reader state and `ReadOwner`, tickets in memory per mount. `:shared` UI calls runtime, runtime calls data; only data uses Wire, generated messages and HTTP. No app shell yet |
| Primitives, tokens, theme, pure state/navigation/toggle rules | `:ui` (`packages/ui-system/cmp/ui`) |
| DTO-free compositions | `:patterns` (`packages/ui-system/cmp/patterns`), `:patterns → :ui`, never `:preview` |
| Deterministic specimens, replay, inspector, `[Mẫu]` recipes | `:diagnostics`; Desktop `:preview` in `apps/vink-preview/cmp`. Never product code |
| OS lifecycle, insets, keyboard, launch adapters | Native hosts `androidDiagnostic`, `iosDiagnostic` |

Browser routes, CodeMirror, DOM and CSS belong to `vink-leptos-web`. Before adding UI, check existing `Vink*`
composables, [api-coverage.json](../../../packages/ui-system/shared/api-coverage.json) and
[preview-catalog.json](../../../packages/ui-system/shared/preview-catalog.json). A public API edit follows
[EXTENDING.md](../../../packages/ui-system/EXTENDING.md); a shared API is neither identical pixels nor native
acceptance.

## 2. State, lifecycle and previewability

Pick the smallest state shape that fits; never mandate MVI, ViewModel, StateFlow, Decompose/Circuit or another
library.

- **Immutable snapshots:** `data class`, `sealed interface` and `enum class` on independent axes (`Content` ×
  `Phase` × `ActionState` in `VinkState.kt`,
  [states.md](../../../packages/ui-system/shared/states.md)). `val` and read-only `List`/`Map` are not deeply
  immutable: never pass mutable collections across composable APIs; copy or encapsulate them in one owner
  rather than forcing `kotlinx.collections.immutable` or blanket `@Stable`/`@Immutable`.
- **Hoisting:** transient visual state stays local (`remember`, or `rememberSaveable(TextFieldValue.Saver)` in
  samples). Reusable state goes snapshots down, typed intents up. Pure rules stay in
  `VinkState.kt`/`VinkNavigation.kt`/`VinkToggle.kt`. The consumer owns fetch, retry, permission and
  uncertain-write reconciliation; a sample reducer never confirms a server save.
- **Controlled input:** fields take and return `TextFieldValue`, no `String` round-trips, preserving selection,
  IME composition, undo, NFC/NFD, paragraphs and stanzas. Never send partial IME, overwrite typing with a late
  ACK or remount an input for a visual transition.
- **Composition lifecycle:** no side effects in composition. Scope work with keyed
  `LaunchedEffect`/`DisposableEffect`/`rememberCoroutineScope`, preserve cancellation, dispose observers,
  ignore stale completions. Keep call sites and keys stable across theme, size and navigation changes. Manage
  `FocusRequester` explicitly and restore dialog focus without stealing it.
- **Fixtures:** `:diagnostics` and tests call the same public `:ui`/`:patterns` APIs with
  `VinkFixture.CLOCK`/`SEED` (or a manual clock), `[Mẫu]` data and `LocalPreviewLog`. Never clone UI or add
  mock product routes.

## 3. Platform, token and visual invariants

- **`commonMain` portability:** no `java.*`, `javax.*`, `android.*` or `platform.*`. HTTP, SQL, auth and
  transport DTOs stay out of core and UI. Inject platform facts from `androidMain`/`iosMain`/host; use
  `expect`/`actual` only for real ports. AndroidX documentation does not prove CMP `commonMain` or iOS.
- **Tokens and theme:** use generated `VinkTokens.kt`, `VinkTheme`/`VinkScope` and `LocalVink` from
  [tokens.json](../../../packages/ui-system/shared/tokens.json); never hand-edit generated Kotlin or add a
  palette. Stay on pinned stable Material3 and its stable Expressive APIs (`ButtonShapes`), no experimental
  opt-ins.
- **Reflow, insets, motion, fonts:** reflow for dp/sp and 200% scale so Vietnamese marks never clip. The host
  owns window and IME insets, with no double padding. Pass
  `systemDark`/`systemReducedMotion`/`hostActive` down so inactive and reduced-motion scopes stop loops
  (`loopsRun == false`) and keep labels. `VinkFonts` are host-supplied: report the real decode or fallback,
  never Web parity.

## 4. Open by trigger

| Change touches | Open |
| --- | --- |
| Source sets, Gradle pins, replay variables, sidecars, native commands | [Owners & evidence](references/owners-and-evidence.md) |
| A Reader test that fails, or property tests in `:core` | [Reader test diagnostics](references/reader-test-diagnostics.md) |
| Adding or evaluating a third-party library | [Dependency evaluation](references/dependency-evaluation.md) |
| Gestures, focus, IME, overlays, scroll, motion | The matching section of [interaction UX](../vink-ui-design/references/interaction-ux.md) |
| The wire contract | [API contracts](../vink-engineering/references/api-contracts.md) |
| Handing off a visual change | [Five result dimensions](../vink-ui-design/references/ux-quality.md#4-bảng-kết-quả-theo-chiều) |

## 5. Verify the claimed boundary

Go from claim → failure → independent oracle → target, with a negative control (unlawful
`RegionState`/`Problem`/`NoticeSpec`, disabled suppression, `loopsRun == false`) where a false green is risky. If
it is unclear what proves a claim, use the [evidence table](../vink-engineering/references/verification.md#select-evidence-by-the-claim).

- **Product `:core`/`:shared`:** the commands in [Reader checks](references/product-mobile.md#kiểm-chứng).
- **Pure UI rules, Compose semantics, focus and layout:** `cargo xtask ui-preview cmp verify` runs `commonTest`
  vectors and `desktopTest`. Assert roles, labels, headings, `error()`, `stateDescription`, disabled or pending
  reasons, focus return and intents; touch targets, insets and Back order need the owning host. Open cited PNGs
  with their sidecar (light/dark, narrow, 100%/200%); unexposed bounds are `unavailable` ([#24](https://github.com/loveoverflowcom/vink/issues/24)).
- **Native runtime, insets, Back, recreation:** compile with
  `VINK_UI_NATIVE_TARGETS=1 cargo xtask ui-preview cmp verify`, then `cargo xtask ui-preview android|ios verify`
  on a named emulator, simulator or device.

**Never infer Android or iOS PASS from Desktop JVM tests or screenshots.** Compile is not runtime; a static tree
is not TalkBack, VoiceOver or OS IME. Report `PASS`/`FAIL`/`NOT_RUN`/`UNSUPPORTED` per command and target with
the missing prerequisite; an absent device never blocks independent common or Desktop work.
