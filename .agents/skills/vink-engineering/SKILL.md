---
name: vink-engineering
description: Implementation guide for Vink backend code, covering domain rules, use cases, Axum APIs, PostgreSQL, workers and discussion. Open when a change edits these. A located defect uses vink-logic-fix; publication meaning uses vink-publication.
---

# Vink engineering

Find the owner, change it there, run the check that would catch the failure. A rule, query or route
with one owner needs only this page.

## Find the owner

Follow the route, command or test to its caller in the code. When names do not lead there, the
[domain index](../../../docs/domains/README.md) finds the rule and the
[feature map](../../../docs/engineering/feature-map.md) finds the journey. The
[crate layout](../../../docs/engineering/README.md#cấu-trúc-và-chiều-phụ-thuộc) lists every package.

| Code in `services/vink-app/src/` unless noted | Boundary to keep |
| --- | --- |
| `domain/` pure rules | No Axum, SQLx, Leptos or tokio import |
| `application/` use cases and ports | Checks the actor and orchestrates; handlers call use cases, never stores |
| `persistence/`, `../migrations/`, [`vink-store-postgres`](../../../packages/store-postgres/README.md) | Returns typed outcomes, not wire errors or DTOs; `store-postgres` holds no business SQL |
| `http/`, `identity/` | Resolver keeps `principal`, `anonymous` and `unavailable` apart; [Staff routes](../../../docs/domains/moderation/staff-router.md) stay isolated from Product |
| `domain/discussion/`, `persistence/discussion.rs` | Persistence loads facts under locks and calls the pure decision; PostgreSQL enforces the two tiers again through composite keys and immutable placement. No Discourse adapter or second comment store. Authorship of a work lets someone toggle its comments, never edit, remove or moderate other people's ([authority](../../../docs/domains/discussion/ownership.md#4-quyền-của-tác-giả-tác-phẩm)) |
| `services/{vink-worker,vink-identity,vink-notifications}` | Identity and Notifications own their database and role; Worker shares the App schema through `vink-app-core`. Services never import each other or query another owner's tables |
| `packages/`, `apps/` | Web and Admin never import a service or SQLx |

Dependencies point down: `http`, `persistence` → `application` → `domain`; `verify quick` checks these
imports. A rule from an unsigned proposal stays proposed unless the user selects it. Eligibility,
retry and retention durations stay in their feature; pass explicit values to pure formatters.

## Write the change

- **Values in, closed outcome out.** Model facts, snapshots and decisions as immutable values. Use
  owned `&mut` where one owner accumulates. Do not add persistent collections, forced reducers or a
  domain layer over a thin adapter.
- **Parse at every entrance.** Separate IDs, validated snapshots and outcomes where mixing them could
  corrupt data or permissions. JSON, SQL rows and AI output go through the same fallible constructor;
  a private constructor protects nothing when `serde` or row mapping bypasses it.
- **History is append-only.** Drafts use versioned saves. A correction creates a new snapshot or
  decision and never rewrites the settled one.
- **Keep refusals distinct.** `Conflict`, `Unavailable`, `Rejected` and `Unknown` survive through HTTP
  and UI. No panic on a request path.
- **Authority comes from the server session.** Never trust a user ID, role or display name from the
  browser. Public reads, search and caches check current access; private and account data never enter
  a shared cache. Keep keys, cookies, manuscripts and staff payloads out of logs and errors.
- **Smallest surface.** Items without an external consumer stay `pub(crate)`. A crate, trait or
  dependency needs a real consumer.

## Open only when the change does this

| The change | Open for |
| --- | --- |
| Adds SQL, a migration, a lock, a retry, a job or an outbox event | [Durable writes](references/durable-writes.md): CAS, fences and recovery |
| Adds, changes or retires a route, RPC or wire shape | [API contracts](references/api-contracts.md): fixtures, catalog and consumers |
| Touches revisions, moderation, publish intent, pointers or deletion | [vink-publication](../vink-publication/SKILL.md): which facts must stay separate |
| Has interleavings that two transactions in one test cannot cover | [vink-behavior](../vink-behavior/SKILL.md): whether a model earns its cost |
| Splits a module or crate, or moves a dependency | [Physical design](../vink-architect/references/physical-design.md): what the split removes |

## Verify

| Claim | Check |
| --- | --- |
| Pure rule or use case | `cargo xtask verify unit <owner> --filter <name>` with fixed clock and IDs, including a refusal |
| SQL, lock, role or migration | `cargo xtask verify postgres <owner> --filter <name>` on real PostgreSQL with a stale version and another owner; a fake store proves none of these |
| Route or wire shape | `cargo xtask verify api contract --domain <d>` plus each consumer's fixtures |

For another boundary, or evidence for a PR, use
[select evidence by the claim](references/verification.md#select-evidence-by-the-claim). Report the
owner changed, command, boundary, result and what did not run.
