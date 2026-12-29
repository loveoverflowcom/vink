# Editor, async runtime and browser evidence

For Desk or Discussion CodeMirror 6, autosave/conflict/leave guard and `ReadOwner` replay.

## Editor and discussion

- **Source and format:** Desk edits Markdown in one CodeMirror 6 `EditorView`. Every save writes Markdown; an
  older `default` draft converts only on a save at the right version, keeping its literal text
  ([WR-01](../../../../docs/domains/writing/README.md#wr-01)). Preserve buffer and selection when extensions
  are reconfigured.
- **Save & leave:** opening a new piece creates only a local writing surface; text autosaves once the title or
  body has characters, and an empty pair is refused. Tags use a separate version and share the 3-second idle timer with text. Route
  exits go through `NavigationGuard` and read text via `BodySource::snapshot`
  ([read-freshness](../../../../docs/domains/public-reading/read-freshness.md#luồng-và-lifetime-hiện-hành)).
- **Surface:** Desk mounts `Document`; Discussion renders an SSR `<textarea>` and lazy-loads `Comment` on
  explicit formatting intent ([editor README](../../../../apps/vink-web/editor/README.md)). Preserve typing
  across delayed imports, keep source/format/key immutable on retry, check public and own Reader projections.
- **Bridge & Vietnamese input:** browser policy and listener lifetime stay in Rust; JS owns mount,
  subscriptions, selection and teardown without recreating `EditorView` on routine updates. Preserve Telex/VNI
  composition, undo/redo, selection, line breaks and stanzas. Never submit a partial composition or overwrite
  typing with a server echo; validate and sanitize on the server too.

## Async and read lifecycle

- **Autosave & conflicts:** distinguish local edits, saving, confirmed saved, failed, conflict and uncertain. A
  late ACK for v7 never marks edit 8 saved. Conflict or timeout keeps typing while reconciling or retrying
  safely; two tabs never silently overwrite each other. A local recovery copy is not server persistence: scope
  it to the account and clean it on shared devices.
- **Read ownership:** `ReadOwner`/`ReadTicket`
  ([`vink-read-lifecycle`](../../../../packages/read-lifecycle/src/lib.rs), shared with Vink Admin) and
  `PageChain` (`src/read_lifecycle.rs`) fence A→B→A switches, invalidation, disposal/remount and
  refresh-superseding-append. `change_scope` updates the owner only: adapters clear private DTOs and chains on
  session or permission change. `cargo xtask verify discussion` replays production code against Quint traces
  and negative controls ([behavior README](../../../../apps/vink-web/behavior/README.md)):
  `PURE_CORE_CONFORMANCE` only.

## Verification and evidence

- **Wiring:** pick the journey in
  [scoped workflows](../../../../docs/engineering/scoped-workflows.md#scenario-web-và-setup), trace
  [browser-smoke.mjs](../../../../apps/vink-web/e2e/browser-smoke.mjs) (`editor` →
  [editor-autosave.mjs](../../../../apps/vink-web/e2e/editor-autosave.mjs), `standalone` →
  [auth-password-smoke.mjs](../../../../apps/vink-web/e2e/auth-password-smoke.mjs)) and extend assertions
  beside it.
- **Editor changes (`WR-01`–`WR-03`, `S-01`):** test Vietnamese prose and verse with composition, paste, undo,
  late ACK and unsaved leave. Report CDP composition separately from a named OS IME. Open captures across
  viewport, theme and locale; check focus and keyboard separately.
- **Capture limits:** Preview 200% multiplies root font size and is not zoom. A full-page capture that resizes
  the viewport proves nothing about viewport-anchored dialogs.
