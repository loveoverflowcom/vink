# Spikes S-01 to S-05

Open only the row of the named spike. Questions and go/no-go criteria are in the
[spike table](../../../../docs/architecture/decision-log.md#6-năm-thử-nghiệm-cần-làm-trước-khi-chốt-stack).

| Spike | Starting seam | Evidence a small demo does not give |
| --- | --- | --- |
| S-01 editor, SSR | [DocumentView](../../../../apps/vink-web/src/document.rs), [Editor](../../../../apps/vink-web/src/pages/desk.rs), [EditorSession](../../../../apps/vink-web/src/desk_state.rs) | OS IME and device input, paste, undo, unsaved-text recovery, two tabs, schema round-trip |
| S-02 comment premoderation | Vink's own `domain/discussion*` and `application/discussion.rs`; Discourse was replaced on 03/11/2026 | Every enabled write path stays pending until a versioned decision; no list, count, preview or notification leak |
| S-03 identity | [App Identity boundary](../../../../services/vink-app/src/identity/mod.rs) | The selected real authority; linking, logout, ban, forged requests, session and CSRF |
| S-04 durable changes | `application/` and `persistence/` in the App, PostgreSQL tests | Real transaction, crash and replay; local CAS proves no remote fence |
| S-05 AI, operations | [Moderation worker and rollout](../../../../docs/domains/moderation/implementation.md#8-rollout) | Scoped provider and data authorization, untrusted-output handling, evaluation and queue evidence |
