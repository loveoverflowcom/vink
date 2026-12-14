---
name: vink-cmp-mobile
description: Build, fix or review Vink product mobile in apps/vink-mobile (Kotlin :core Reader state and tickets, :shared Wire, HTTP, runtime and UI), Compose Multiplatform libraries, Preview and Android/iOS diagnostics. Use for state hoisting, TextFieldValue, IME, tokens, dependencies and target-specific verification.
---

# Vink CMP mobile

Keep this skill primary; open references and sibling skills only by trigger.

## 1. Scope and actual owners

For **product mobile** (#1052), read [apps/vink-mobile/AGENTS.md](../../../apps/vink-mobile/AGENTS.md)
and [Reader ownership, ticket protocol, fixtures and checks](references/product-mobile.md).
The CMP build already hosts both libraries. App shells come later.

- `:core` owns pure Kotlin models, Reader state and `ReadOwner`. Keep tickets in memory per mount.
- `:shared` UI calls runtime, which calls data. Only data uses Wire, generated messages and HTTP
  ([API contracts](../vink-engineering/references/api-contracts.md)).

For **reusable UI and diagnostics**, keep Desktop `:preview` and native `[Mẫu]` recipes out of product code.

- `:ui` (`packages/ui-system/cmp/ui`): primitives, tokens, theme, pure state/navigation/toggle rules.
- `:patterns` (`packages/ui-system/cmp/patterns`): DTO-free compositions (`:patterns → :ui`, never `:preview`).
- `:diagnostics` (`packages/ui-system/cmp/diagnostics`): deterministic specimens, replay, inspector, recipes.
- Native hosts (`androidDiagnostic`, `iosDiagnostic`): OS lifecycle, insets, keyboard, launch adapters.
- Browser routes, CodeMirror, DOM, CSS: [vink-leptos-web](../vink-leptos-web/SKILL.md).

Check [api-coverage.json](../../../packages/ui-system/shared/api-coverage.json),
[preview-catalog.json](../../../packages/ui-system/shared/preview-catalog.json) and existing `Vink*`
composables first. Public API edits follow [EXTENDING.md](../../../packages/ui-system/EXTENDING.md)
(semantics, Leptos counterpart or unsupported reason, catalog scenario); shared API ≠ identical
pixels or native acceptance.

## 2. State, lifecycle and previewability

Pick the smallest state shape fitting ownership and testability—never mandate MVI, ViewModel,
StateFlow, Decompose/Circuit or extra libraries:

- **Immutable-first (`val` ≠ deep immutable):** model snapshots/events with `data class`, `sealed
  interface` and `enum class` across independent axes (`Content` × `Phase` × `ActionState` in
  `VinkState.kt`, per [states.md](../../../packages/ui-system/shared/states.md)). Kotlin `val` and
  read-only `List`/`Map` are **not** deeply immutable: never pass mutable collections across
  composable APIs; copy or encapsulate mutable backing inside one owner rather than forcing
  `kotlinx.collections.immutable` or blanket `@Stable`/`@Immutable`.
- **State hoisting & functional core:** keep transient visual state local (`remember`/`MutableState`,
  or `rememberSaveable(TextFieldValue.Saver)` in samples). Hoist reusable state: immutable snapshots
  down, typed intents up (`onValueChange`, `onRecover`, `onNavigate`, `onDismiss`). Keep pure rules
  in `VinkState.kt`/`VinkNavigation.kt`/`VinkToggle.kt` without forcing reducers on simple controls.
  Consumer owns fetch, retry, permission and uncertain-write reconciliation; sample reducers never
  confirm server saves.
- **Controlled input & composition lifecycle:** fields take/return `TextFieldValue` (no `String`
  round-trips), preserving selection, IME composition, undo, NFC/NFD, paragraphs and poem stanzas.
  Never send partial IME, overwrite typing with late ACK or remount inputs for visual transitions.
  Never run side effects in composition (recomposition ≠ fetch); scope coroutines/listeners via
  keyed `LaunchedEffect`/`DisposableEffect`/`rememberCoroutineScope`, preserve cancellation, dispose
  observers and ignore stale completions. Keep stable call sites/keys across theme, size and
  navigation changes; manage `FocusRequester` explicitly and restore dialog focus without stealing it.
- **Previewability & deterministic fixtures:** `:diagnostics` (`StateSpecimens.kt`,
  `NavigationSpecimens.kt`, `DiagnosticHost.kt`) and tests call the **same public `:ui`/`:patterns`
  APIs** with fixed `VinkFixture.CLOCK`/`SEED` (or manual clock), `[Mẫu]` data and `LocalPreviewLog`.
  Never clone UI or add mock product routes.

## 3. Platform, token and visual invariants

- **`commonMain` portability:** no `java.*`, `javax.*`, `android.*` or `platform.*`. Keep HTTP, SQL,
  auth and transport DTOs out of core and UI. Inject platform facts/effects from `androidMain`/`iosMain`/host. Use `expect`/`actual`
  only for real ports. Verify pinned Gradle artifacts/docs—AndroidX ≠ CMP `commonMain` or iOS.
- **Tokens, Material3, insets & fonts:** use generated `VinkTokens.kt`, `VinkTheme`/`VinkScope` and
  `LocalVink` from [tokens.json](../../../packages/ui-system/shared/tokens.json) (never hand-edit
  generated Kotlin or add a palette); keep Vink's Lavender identity, semantic roles, typography and
  Vietnamese copy. Stay on pinned stable Material3: `VinkTheme` installs the token `MotionScheme` and
  every type slot; use stable Expressive APIs (`ButtonShapes`), never experimental opt-ins. Reflow
  for dp/sp and 200% scale so Vietnamese marks never clip. Host layer owns window/IME insets (no
  double-pad). Flow `systemDark`/`systemReducedMotion`/`hostActive` down so inactive/reduced-motion
  scopes stop loops (`loopsRun == false`) while keeping labels. `VinkFonts` are host-supplied
  (Desktop TTF derivatives vs native system fonts)—report real decode/fallback, never Web parity.

## 4. Load deeper guidance by trigger

| Need | Open on demand |
| --- | --- |
| Source sets, Gradle pins, `VINK_UI_*` replay, sidecars/artifacts | [Owners & evidence](references/owners-and-evidence.md) |
| Evaluating or adding any third-party CMP library (3-tier checklist) | [Dependency evaluation](references/dependency-evaluation.md) |
| UI layout edit (show scope-appropriate spec before editing UI) | [vink-layout-spec](../vink-layout-spec/SKILL.md) |
| Gestures, focus, IME, overlays, scroll, reduced motion | [Interaction UX](../vink-ui-design/references/interaction-ux.md) |
| Visual rubric, 100%/200%, capture provenance | [UX quality](../vink-ui-design/references/ux-quality.md) · [vink-ui-capture](../vink-ui-capture/SKILL.md) |
| Native commands, SDK/Xcode prerequisites, evidence policy | [Native hosts](../../../docs/engineering/README.md#host-chẩn-đoán-ui-native) · [Verification guide](../vink-engineering/references/verification.md#select-evidence-by-the-claim) |

## 5. Verify the claimed boundary

Choose from **claim → failure → independent oracle → target**, adding fail-before-fix or negative
controls (unlawful `RegionState`/`Problem`/`NoticeSpec`, disabled suppression, `loopsRun == false`)
proportionate to risk:

- **Pure rules & vectors:** `commonTest` (`Vink{State,Navigation,Toggle,Identity,Theme}Test`) via
  `cargo xtask ui-preview cmp verify` — independent golden-vector oracle, no rendering or OS claim.
- **Compose semantics, focus, callbacks & layout:** `desktopTest` via `cargo xtask ui-preview cmp verify`
  — assert roles, labels, headings, `error()`, `stateDescription`, disabled/pending reasons, focus
  restore and intents (touch targets, insets and Back order need the owning host); open cited PNGs
  with sidecar (`light`/`dark`, narrow, 100%/200%). Screenshots ≠ interaction; unexposed bounds are
  `unavailable` (capture completeness: [#24](https://github.com/loveoverflowcom/vink/issues/24)).
- **Native Android/iOS runtime, insets, Back & recreation:** require
  `VINK_UI_NATIVE_TARGETS=1 cargo xtask ui-preview cmp verify` (compile) and
  `cargo xtask ui-preview android|ios verify` on a named emulator/simulator/device. **Never infer
  Android/iOS runtime PASS from Desktop JVM tests or screenshots.** Compile ≠ runtime; static tree ≠
  TalkBack/VoiceOver or OS IME.

Report `PASS`/`FAIL`/`NOT_RUN`/`UNSUPPORTED` per command/target with missing prerequisites; device
absence never blocks independent `common`/Desktop work.
