---
name: vink-leptos-web
description: Build or change Vink Leptos routes, reusable UI components, browser state and the writing editor in standalone CSR or SSR/hydration. Use for public/private rendering, immutable/owned state design, previewability, Tailwind styling, Vietnamese IME, autosave and browser verification.
---

# Vink Leptos web

Keep this skill primary; open references and sibling skills only by trigger. Match crate APIs to
[Cargo.toml](../../../apps/vink-web/Cargo.toml) and `Cargo.lock`.

## 1. Owners and rendering path

Trace the route in [lib.rs](../../../apps/vink-web/src/lib.rs) and pick the host first: Web owns
real reader/writer flows; example fixtures live in `apps/vink-preview/leptos`
([Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md)).

| Concern | Owner |
| --- | --- |
| Routes, shell, pages | `apps/vink-web/src/{lib,shell}.rs`, `src/pages/` |
| Reads, fetch, DTOs | `src/{api,server,contract}.rs` (reuse the fetch wrapper in `Resource`) |
| Pure state lifecycles | `src/desk_state.rs` (`EditorSession`/`DraftSession`), `src/tag_state.rs`, `src/read_lifecycle.rs` (`PageChain`; `ReadOwner` from [`vink-read-lifecycle`](../../../packages/read-lifecycle/src/lib.rs)), `src/navigation.rs` |
| Auth mechanics vs Web projection | [`vink-web-auth`](../../../packages/web-auth/README.md) (no Leptos) → `src/{session,account}.rs` |
| Document & CodeMirror 6 | `src/{document,editor}.rs` (`BodySource::snapshot`), `apps/vink-web/editor/` |
| Primitives, patterns, tokens, time | `packages/ui-system/shared/tokens.json`, `vink-ui`, `vink-patterns`, `vink-intl` (RFC 3339; viewer zone and reactive clock come from the renderer) ([UI ownership](../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ)) |

- For new or migrated HTTP operations, generate the Web or Admin binding from the provider's
  Protobuf schema and map it in the fetch adapter. Verify errors and uncertain writes against
  the [API contract](../vink-engineering/references/api-contracts.md) before wiring a screen.
- **CSR (`csr`, `mount()`):** static HTML boots the router and calls same-origin `/api/v1`. Build
  with `cargo xtask build spa`; verify with `--scenario standalone` (omitted from default `verify web`).
  [Edge rollout](../../../docs/engineering/edge-frontend-implementation.md)
- **SSR + hydration (`ssr` → `hydrate`):** Axum provides `PublicReads`/`SiteOrigin`; `SsrMode::Async`
  sets initial status, content and metadata before hydration and later HTTP reads.
- **Feature gates:** put shared DOM/fetch under `feature = "browser"`, server code under `ssr`,
  mode boot under `csr`/`hydrate`. Keep featureless builds green; browser code never imports server
  persistence or secrets.

## 2. State, previewability and UI design

Pick the smallest state shape fitting ownership and testability—never mandate MVI/Redux, global
stores or reducers on simple controls:

- **Local native signals (`RwSignal`/`Memo`):** for transient single-owner UI state. Audit writers
  and disposal; derive values via `Memo`/pure functions instead of syncing with `Effect`. Keep URL
  state in the router and server facts in `Resource`/`LocalResource`.
- **Immutable snapshots & unidirectional flow:** reusable `vink-ui`/`vink-patterns` components take
  immutable inputs on independent axes (`Content` × `Phase` × `ActionState` per
  [states.md](../../../packages/ui-system/shared/states.md), not one flat enum) and emit typed
  intents up to their owner.
- **Functional core with owned mutation:** isolate async races or versioned saves behind typed
  tickets and read-only projections (`EditorSession`, `ReadOwner`/`PageChain`, `SessionOwner`).
  Owned mutation avoids cloning large manuscripts/lists while staying testable without DOM or HTTP.
- **Previewability & deterministic fixtures:** separate presentation from transport/authority so
  Product, Preview (`apps/vink-preview/leptos`) and tests call the **same public API** with fixed
  `Clock`/`LoadingGate`, IDs, data and event order. Never clone UI or add mock product routes;
  fixtures never grant backend authority.
- **UI, focus & IME invariants:** consume or show a scope-appropriate [LayoutSpec](../vink-layout-spec/SKILL.md)
  before UI edits (skip pure transport/state). Use stable domain keys (not array indices), keep
  input/editor DOM nodes mounted across reactive updates so Vietnamese IME (Telex/VNI) and selection
  survive, keep scroll stable, honor `prefers-reduced-motion` via `tokens.css`, keep keyboard/focus
  rings/dialog focus restore, and **never steal focus** on hydration, resource load or action finish.

## 3. Public, private and async correctness

- **Public vs private:** render Reader from its authorized projection (including replacement
  notices) across SSR, CSR, reads and caches. Load account-scoped data only through browser-only
  reads (`LocalResource` or a `browser`-gated task); private drafts, staff fields and credentials
  never enter public HTML, hydration payloads, error pages, shared caches or browser config. Public
  caches (including `public_persistence`) key on revision identity and follow current
  access/invalidation policy. Clear account state on logout/switch; sanitize rendered Markdown and
  imported rich text (editor HTML is untrusted).
- **Authority:** resolve acting principal on the server (never trust browser user ID/role/display
  name) and enforce session/CSRF/Origin policy. Take one `Session` owner/lane per surface from
  `vink-web-auth` and report refusals through its hook. An enabled button is a projection, never
  permission ([vink-publication](../vink-publication/SKILL.md)).
- **Request identity & races:** bind requests to account, subject, version and request ID
  (`ReadTicket`/`SaveTicket`). Reject stale, ABA and post-disposal completions; dispose listeners
  and timers on teardown. Keep loading, empty, unavailable, validation, pending moderation, conflict
  and uncertain states distinct. Each mutation defines duplicate-submit and retry behavior; reconcile
  unkeyed uncertain writes rather than blindly replaying.

## 4. Load deeper guidance by trigger

| Need | Open on demand |
| --- | --- |
| Tailwind v4 (`class:`, tuples), tokens, `@layer`, `source(none)` | [Tailwind SSOT](references/tailwind.md) |
| Desk/Discussion CodeMirror 6, autosave/conflict/leave guard, `ReadOwner` replay, capture/AX nuances | [Editor](references/editor-and-runtime.md#editor-and-discussion) · [Async](references/editor-and-runtime.md#async-and-read-lifecycle) · [Evidence](references/editor-and-runtime.md#verification-and-evidence) |
| Semantic mapping, AX locators, privacy-safe reporting | [Web semantics](../../../docs/engineering/web-semantics.md) |
| Component owners or runtime scripts | [Source map](../vink-ui-design/references/source-map.md#owner-map-cho-bàn-giao-code) · [Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md) |
| Gestures, overlays, focus, IME, reduced motion | [Interaction UX](../vink-ui-design/references/interaction-ux.md) |
| Visual rubric, 100%/200%, capture contract | [UX quality](../vink-ui-design/references/ux-quality.md) · [Evidence contract](../vink-ui-capture/references/evidence-contract.md) |
| Scenarios & evidence policy | [Web scenarios](../../../docs/engineering/scoped-workflows.md#scenario-web-và-setup) · [Verification guide](../vink-engineering/references/verification.md#select-evidence-by-the-claim) |

For a second browser app, follow [Vink Admin](../../../docs/engineering/web-preview-boundary.md#vink-admin-và-cách-ly-build).
For changes overlapping [the two-app refactor](https://github.com/loveoverflowcom/vink/issues/930),
resolve the app path from the current workspace manifest. Since #931 the Admin Web directory, Cargo
package and build artifacts are `vink-admin-web` (`apps/vink-admin-web`, `vink-admin-web*`). The
product name, origin, `/api/v1/staff/*`, Staff session scope `vink-admin`, tab channel
`vink-admin-session` and `cargo xtask build|verify admin` keep independent runtime identities.
Use `author_works` for the author's list (a work can lack a draft) and `draft` for draft operations.
Keep each app's DTOs, authority projection and interaction policy with its caller. Extract matching read mechanics under `packages/` when Product and Staff
both consume them and their stale-response tests agree on the shared behavior: `vink-read-lifecycle`
(`ReadOwner`, #933) is the example; page validation, errors and refusal stay in each app.
Start with a Product member refused at the Staff entrance. Define the app's projection,
scope/channel, client paths, HTML and CSS roots locally. Build its own WASM and inspect its
manifest, then exercise outstanding session reads across logout with two real browser origins.
Run `cargo xtask build admin` for the artifact and the publication scenario for the session.

## 5. Verify by claim

Choose from **claim → failure → independent oracle → smallest real lane**; add fail-before-fix or
targeted negative controls (stale ticket, unlawful state, refusal) by risk (no blanket mutation):

- **Pure state/formatting:** `cargo xtask verify unit web|ui|patterns --filter <name>` (add
  `verify discussion` for `ReadOwner`/`PageChain` replay). Proves no DOM or HTTP.
- **Tokens/docs:** `cargo xtask verify static tokens` or `verify static docs` (skill-only: no app run).
- **Reusable component semantics/visuals:** `cargo xtask verify preview` via public API + fixed
  fixtures; assert role/name, focus, keyboard, intent and open captures. Proves no product SSR/auth/DB.
- **Product route, SSR/hydration, auth, editor, races:** `cargo xtask verify web --scenario <name>`
  (add `--scenario standalone` when shared code affects CSR). Screenshots ≠ interaction; CDP ≠ OS
  IME; 200% font-size ≠ browser zoom. Report boolean/enum outcomes (not raw DOM/AX/input), mode,
  commands, covered races and gaps.
