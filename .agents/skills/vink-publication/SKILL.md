---
name: vink-publication
description: Change or review Vink literary revisions, audience, moderation decisions, publish intent, public pointers, appeals, deletion and the page left at an old URL. Use when a change could publish, hide or withdraw the wrong version.
---

# Vink publication and moderation

The common failure is treating two facts as one: approved as published, latest as submitted, private as
deleted. Name the facts the change reads and writes, then open only the section that owns them.

## Look up the rule

Search the requirement ID on its domain page: `PUB`/`AUD` in
[publication](../../../docs/domains/publication/README.md), `MOD` in
[moderation](../../../docs/domains/moderation/README.md), `COM` in
[discussion](../../../docs/domains/discussion/README.md), `WR` in
[writing](../../../docs/domains/writing/README.md). Run `cargo xtask decision query <ID>` for `USER`, `O`,
`D` and `ADM` IDs and read `current` apart from `head`. Pure-core behavior for an `OPEN` ID, such as
`O-04`, is a baseline, not a product requirement. Magazine curation (`ED-02`) and multi-chapter works
(`WR-04`) are `DEFERRED`.

| The change touches | Read |
| --- | --- |
| Audience, decision, pointer, lifecycle or the publish guard | [Four independent axes](../../../docs/domains/moderation/publication-moderation.md#3-bốn-trục-độc-lập), then `domain/publication.rs` |
| A write transaction or receipt | [Author lock order](../../../docs/domains/publication/implementation.md#lock-ordering--concurrency), [moderation lock order](../../../docs/domains/moderation/implementation.md#2-thứ-tự-khóa) and [durable writes](../vink-engineering/references/durable-writes.md) |
| Evaluator jobs, callbacks or provider output (`MOD-06` gates real AI) | [Evaluation consumer](../../../docs/domains/moderation/implementation.md#3-consumer-đánh-giá-trong-vink-worker) |
| Who may decide, claim a case or read a snapshot | [Permission table](../../../docs/domains/moderation/publication-moderation.md#7-bảng-quyền), [moderation read scope](../../../docs/domains/moderation/publication-moderation.md#57-phạm-vi-đọc-của-kiểm-duyệt-mod-15) and [Staff routes](../../../docs/domains/moderation/staff-router.md) |
| Appeals | [Appeal contract and Web flow](../../../docs/domains/moderation/implementation.md#6-phản-đối-quyết-định-tác-phẩm-mod-10) |
| Hiding, withdrawal, deletion or an old URL | [Four cases](../../../docs/domains/moderation/publication-moderation.md#6-xóa-riêng-tư-gỡ-trang-ẩn-và-tombstone) and the [endpoint responses](../../../docs/domains/moderation/implementation.md#5-trang-ở-url-cũ-o-17r2) |
| A transition the publication model covers | [Model owner and replay](../../../services/vink-app/behavior/publication/README.md) |

A missing rule that changes who can read or decide goes to [vink-shape](../vink-shape/SKILL.md). A settled
change to a contract or registry goes to [vink-specify](../vink-specify/SKILL.md). Continue the
independent work meanwhile.

## Keep these facts apart

Working draft and version, metadata snapshot, immutable revision/hash, moderation decision/version, author
audience and intent (`intent_generation`), public pointer (`pointer_intent_generation`), lifecycle
(`Active`, `AuthorDeleted`, legacy read-only `Removed`). One status field cannot hold them.

- A publish request names an exact snapshot and expected generation. Never write `publish(latest)`.
- `r1` stays public while `r2` is edited, pending or rejected (`PUB-02`, `INV-02`).
- `Approved` on `r2` without active `Public` intent for `r2` promotes nothing (`AUD-02`, `PUB-01`,
  `INV-01`).
- Saving a draft or snapshot creates no evaluation job and sends nothing to a provider (`MOD-05`,
  `INV-08`).
- `Publication::record_review` takes a `ReviewedRevision` already admitted by the moderation owner. It
  carries no authority: check the actor and decision version again in the transaction that writes.

## Commit rules

- Decide eligibility in the pure core over restored facts (`Publication::restore`,
  `WorkModeration::restore`) and return actionable blockers. A UI preview grants nothing.
- Author writes lock `publications` → `work_publications` → `works` → `principals` (standing fence) → command
  receipt. Moderation writes extend the same prefix.
- Reject a stale generation without side effects. Replay an exact retry from its receipt, after the
  standing fence.
- A ticket and its result bind target, revision/hash, policy version, decision version and job
  (`MOD-07`). A duplicate, expired, wrong-hash or late callback never overwrites a newer decision, beats an
  admin override (`MOD-09`, `INV-03`) or revives a deleted or removed work (`PUB-03`, `INV-07`).
- Model output is untrusted and checked against a strict schema. A timeout, provider error or invalid
  output ends as retryable or `NeedsAdmin`, never published (`MOD-08`). Literary quality is not a posting
  permission (`MOD-01`).
- An appeal binds the exact revision and decision version. Reversing it checks current intent before the
  pointer returns. Recording an appeal is not delivering its notification.

## Reads after a change

Trace the pointer, Reader projection, discovery and caches separately; each checks current access. Check
access before the `ETag`: with the pointer withdrawn, an old validator gets `404` (`READ-01`). Discussion
follows the work's `WorkAccessPlan`.

| Event | Old URL |
| --- | --- |
| Author makes a public work private (`PUB-07`) | `hidden`: HTTP 200, `no-store`, `noindex`, notice and eligible comments. No author name, title, body or tags |
| Public revision rejected ([`O-17@r2`](../../../docs/decisions/signoffs/publication/O-17.r2.toml)) | Review-withdrawn notice, author name and eligible comments. No rejected text or metadata |
| Author deletes a public or hidden work (`PUB-04`, `O-03@r2`, `O-05@r2`) | Read-only tombstone with eligible comments |
| Never public, or legacy `removed` (`PUB-05`) | Not found, thread included |

On all replacement pages comment writers may remove their own comments, and new comments and replies are
refused (`COM-11`). Only the author deletes a work (`PUB-08`). Moderation withdraws a public revision; it never removes
the work or reads private content (`MOD-13`, `MOD-15`). Comment records survive every lifecycle change.

## Verify

Cite the requirement ID with each result. Use pure tests for the decision, `cargo xtask verify discussion`
when a modeled transition changes, `cargo xtask verify postgres app` for lock order, stale generation,
receipts and the `404` with an old ETag, and `cargo xtask verify web` when a page changes. Any change to a
publish, withdraw or decision commit needs the PostgreSQL race, however small the diff. Report the guards
changed, failure cases tested and runtime gaps, with product decision, architecture status, implementation
and evidence kept apart.
