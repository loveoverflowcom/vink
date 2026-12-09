# Editor, async runtime and browser evidence

On-demand reference for [vink-leptos-web](../SKILL.md). Open only for Desk/Discussion CodeMirror 6,
autosave/conflict/leave-guard, `ReadOwner` replay or capture/AX nuances.

## Editor and discussion

- **Canonical `{format, source}`:** Desk edits `default` or `markdown` in one CodeMirror 6
  `EditorView`. Preserve buffer/selection when reconfiguring Markdown extensions; server-confirmed
  format conversion applies converted source and moves cursor to start.
- **Save & leave:** first save of a new draft is explicit "Gửi"; later text edits may autosave.
  Tags have a separate version and require explicit save. Route exits via `NavigationGuard`, read
  text via `BodySource::snapshot` ([read-freshness](../../../../docs/domains/public-reading/read-freshness.md#luồng-và-lifetime-hiện-hành)).
- **Surface vs format:** Desk mounts `Document`; Discussion renders SSR `<textarea>` and lazy-loads
  `Comment` on explicit formatting intent (CommonMark inline decoration, no title/outline;
  [editor README](../../../../apps/vink-web/editor/README.md)). Preserve typing across delayed
  imports, verify immutable source/format/key on retry, and check public + own Reader projections.
- **Bridge & Vietnamese input:** keep browser policy/listener lifetime in Rust (check
  [script inventory](../../../../docs/engineering/web-preview-boundary.md#script-trong-product-web));
  JS owns mount, subscriptions, selection and teardown without recreating `EditorView` on routine
  updates. Preserve Telex/VNI composition, undo/redo, selection, line breaks and poem stanzas; never
  submit partial composition or overwrite typing with server echo; validate/sanitize on server too.

## Async and read lifecycle

- **Autosave & conflicts:** distinguish local edits, saving, confirmed saved, failed, conflict and
  uncertain outcome. Late ACK for v7 never marks newly typed edit 8 saved. Conflict/timeout keeps
  typing while reconciling or retrying safely; two tabs never silently overwrite each other. A local
  recovery copy is not server persistence (scope to account, handle shared-device cleanup).
- **Read ownership:** `ReadOwner`/`ReadTicket` ([`vink-read-lifecycle`](../../../../packages/read-lifecycle/src/lib.rs), shared with Vink Admin) and `PageChain` (`src/read_lifecycle.rs`) fence A→B→A
  switches, invalidation, disposal/remount and refresh-superseding-append. `change_scope` updates
  the owner only—adapters must clear private DTOs/chains on session/permission change.
  `cargo xtask verify discussion` replays production code against Quint traces/negative controls
  ([behavior README](../../../../apps/vink-web/behavior/README.md)): `PURE_CORE_CONFORMANCE` only.

## Verification and evidence

- **Scenario wiring:** pick the journey in [scoped workflows](../../../../docs/engineering/scoped-workflows.md#scenario-web-và-setup),
  trace [browser-smoke.mjs](../../../../apps/vink-web/e2e/browser-smoke.mjs) (`editor` →
  [editor-autosave.mjs](../../../../apps/vink-web/e2e/editor-autosave.mjs), `standalone` →
  [auth-password-smoke.mjs](../../../../apps/vink-web/e2e/auth-password-smoke.mjs), `auth` for
  Identity, `discussion` for late replies/closed-mode recovery) and extend assertions beside it.
- **Semantic, editor & capture limits:** follow [web-semantics.md](../../../../docs/engineering/web-semantics.md)
  (owner → native control, independent effects, negative oracle, boolean/enum reports). For editor
  changes (`WR-01`–`WR-03`, `S-01`), test Vietnamese prose/verse (composition, paste, undo, late ACK,
  unsaved leave); report CDP separately from named OS IME. Open visual captures across
  viewport/theme/locale, check focus/keyboard separately, and apply
  [UX quality](../../vink-ui-design/references/ux-quality.md) +
  [evidence contract](../../vink-ui-capture/references/evidence-contract.md) (preview 200% = root
  font-size multiplier, not zoom; viewport-resizing full-page captures don't prove viewport-anchored
  dialogs). See [verification.md](../../vink-engineering/references/verification.md#select-evidence-by-the-claim).
