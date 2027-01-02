---
name: vink-leptos-web
description: Build or change Vink Web code in Leptos, for Product, Admin or Preview, covering routes, components, browser state, CSR/SSR/hydration, Tailwind and the CodeMirror editor. Use when the design or behavior is already decided; an open layout starts at vink-ui-design.
---

# Vink Leptos web

Match crate APIs to [Cargo.toml](../../../apps/vink-web/Cargo.toml) and `Cargo.lock`. Trace the caller, change
its owner, then prove the claim (section 5). Open a reference only when its row in section 4 applies.

A chosen design or LayoutSpec is the input: implement it, and publish a changed region of the spec before
changing structure, CTA or reading order. For a UI edit with no spec, state the region in a
[short spec](../vink-layout-spec/SKILL.md) first; pure transport or state work needs none.

## 1. Owners and rendering path

Trace the route in [lib.rs](../../../apps/vink-web/src/lib.rs) and pick the host: Web owns real flows, sample
fixtures live in `apps/vink-preview/leptos`
([Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md)).

| Concern | Owner |
| --- | --- |
| Routes, shell, pages | `apps/vink-web/src/{lib,shell}.rs`, `src/pages/` |
| Reads, fetch, DTOs | `src/{api,server,contract}.rs` (reuse the fetch wrapper in `Resource`) |
| Pure state lifecycles | `src/desk_state.rs` (`EditorSession`/`DraftSession`), `src/tag_state.rs`, `src/read_lifecycle.rs` (`PageChain`; `ReadOwner` from [`vink-read-lifecycle`](../../../packages/read-lifecycle/src/lib.rs)), `src/navigation.rs` |
| Editor owners | `src/pages/desk/`: `saving.rs` sends and settles the draft, `panel.rs` lays out, `leaving.rs` words the leave choice; `src/pages/levels.rs` checks who may name whom |
| Admin shared parts | `apps/vink-admin-web/src/`: `queue.rs` reads paged lists, `subject.rs` fences detail pages, `report_return.rs` carries the way back to a report; `levels.rs` checks who may name whom |
| Auth mechanics vs Web projection | [`vink-web-auth`](../../../packages/web-auth/README.md) (no Leptos) → `src/{session,account}.rs` |
| Document & CodeMirror 6 | `src/{document,editor}.rs` (`BodySource::snapshot`), `apps/vink-web/editor/` |
| Primitives, patterns, tokens, time | `packages/ui-system/shared/tokens.json`, `vink-ui`, `vink-patterns`, `vink-intl` ([UI ownership](../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ)); viewer zone and reactive clock come from the renderer |

- **CSR (`csr`, `mount()`):** static HTML boots the router and calls same-origin `/api/v1`. Build with
  `cargo xtask build spa`; verify with `--scenario standalone`
  ([edge rollout](../../../docs/engineering/edge-frontend-implementation.md)).
- **SSR + hydration (`ssr` → `hydrate`):** Axum provides `PublicReads`/`SiteOrigin`; `SsrMode::Async` sets
  initial status, content and metadata before hydration and later HTTP reads.
- **Feature gates:** shared DOM/fetch under `browser`, server code under `ssr`, mode boot under
  `csr`/`hydrate`. Build `ssr` and `hydrate` separately, never `--all-features`. Featureless builds stay
  green; browser code never imports server persistence or secrets.

## 2. State and UI invariants

Pick the smallest state shape that fits ownership and tests; never mandate MVI/Redux, global stores or
reducers for a simple control.

- **Local signals (`RwSignal`/`Memo`)** hold transient single-owner state. Derive with `Memo` or pure
  functions, not a syncing `Effect`. URL state stays in the router, server facts in
  `Resource`/`LocalResource`.
- **Reusable components** take immutable inputs on independent axes (`Content` × `Phase` × `ActionState`,
  [states.md](../../../packages/ui-system/shared/states.md)) and emit typed intents to their owner.
- **Async races and versioned saves** live behind typed tickets and read-only projections (`EditorSession`,
  `ReadOwner`/`PageChain`, `SessionOwner`), testable without DOM or HTTP and without cloning manuscripts.
- **Product, Preview and tests call the same public API** with fixed `Clock`/`LoadingGate`, IDs, data and
  event order. Never clone UI or add mock product routes; a fixture grants no backend authority.
- **DOM stability:** key by domain ID, not index. Inputs and editor nodes stay mounted across reactive
  updates so Vietnamese IME (Telex/VNI), selection and scroll survive. Honor `prefers-reduced-motion` through
  `tokens.css`, keep focus rings and dialog focus return, and **never steal focus** on hydration, resource
  load or action finish.

## 3. Public, private and async correctness

- **Public vs private:** render Reader from its authorized projection, replacement notices included, across
  SSR, CSR, reads and caches. Account-scoped data loads only through browser-only reads (`LocalResource` or a
  `browser`-gated task). Private drafts, staff fields and credentials never enter public HTML, hydration
  payloads, error pages, shared caches or browser config. Public caches, `public_persistence` included, key on
  revision identity and follow current access and invalidation policy. Clear account state on logout or
  switch; sanitize rendered Markdown and imported rich text.
- **Authority:** the server resolves the acting principal, never a browser user ID, role or display name, and
  enforces session/CSRF/Origin. Take one `Session` owner/lane per surface from `vink-web-auth` and report
  refusals through its hook. An enabled button is a projection, not permission.
- **Races:** bind requests to account, subject, version and request ID (`ReadTicket`/`SaveTicket`). Reject
  stale, ABA and post-disposal completions; dispose listeners and timers. Keep loading, empty, unavailable,
  validation, pending moderation, conflict and uncertain distinct. Each mutation defines duplicate-submit and
  retry; reconcile an unkeyed uncertain write instead of replaying it.

## 4. Open by trigger

| Change touches | Open |
| --- | --- |
| Utility classes, tokens, `@layer`, `source(none)` | [Tailwind in Leptos](references/tailwind.md) |
| Desk or Discussion editor, autosave, conflict, leave guard, `ReadOwner` replay | [Editor and runtime](references/editor-and-runtime.md) |
| Focus, IME, overlay, gesture, motion | The matching section of [interaction UX](../vink-ui-design/references/interaction-ux.md) |
| Accessible names, roles, AX locators | [Web semantics](../../../docs/engineering/web-semantics.md#đề-xuất-cho-một-thay-đổi-ui) |
| A new or migrated HTTP operation | [API contract](../vink-engineering/references/api-contracts.md): generate the binding from the provider's Protobuf schema, map it in the fetch adapter, verify errors and uncertain writes before wiring a screen |
| What a publication state means | [vink-publication](../vink-publication/SKILL.md) |
| Admin, or a package shared with it | [Vink Admin](../../../docs/engineering/web-preview-boundary.md#vink-admin-và-cách-ly-build) |
| A new script or inline JS | [Script inventory](../../../docs/engineering/web-preview-boundary.md#script-trong-product-web) |
| Handing off a visual change | [Five result dimensions](../vink-ui-design/references/ux-quality.md#4-bảng-kết-quả-theo-chiều) |

Admin keeps its own DTOs, authority projection, session scope, CSS root and WASM; move mechanics into
`packages/` only when both apps consume them and their stale-response tests agree. Test a Product member
refused at the Staff entrance, and session reads across logout on two real origins. In the author's list a
work can lack a draft: use `author_works` for the list and `draft` for draft operations.

## 5. Verify by claim

Go from claim → failure → independent oracle → smallest real lane, with a fail-before-fix or negative control
(stale ticket, unlawful state, refusal) where a false green is risky. If it is unclear what proves a claim, use
the [evidence table](../vink-engineering/references/verification.md#select-evidence-by-the-claim).

- **Pure state, formatting:** `cargo xtask verify unit web|ui|patterns --filter <name>`; add
  `verify discussion` for `ReadOwner`/`PageChain` replay. Proves no DOM or HTTP.
- **Tokens:** `cargo xtask verify static tokens`.
- **Reusable component:** `cargo xtask verify preview` through the public API; assert role/name, focus,
  keyboard and intent, and open the captures. Proves no product SSR, auth or data.
- **Product route, hydration, auth, editor, races:** `cargo xtask verify web --scenario <name>`
  ([scenarios](../../../docs/engineering/scoped-workflows.md#scenario-web-và-setup)); add
  `--scenario standalone` when shared code affects CSR. **Admin:** `cargo xtask build admin` plus the
  publication scenario.

Screenshots are not interaction, CDP is not OS IME, 200% font size is not browser zoom. Report boolean or enum
outcomes rather than raw DOM/AX/input, with mode, commands, covered races and gaps.
