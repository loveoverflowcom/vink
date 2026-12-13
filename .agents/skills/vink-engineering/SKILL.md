---
name: vink-engineering
description: Implement or refactor Vink domain logic, Axum APIs, PostgreSQL persistence, Vink-owned two-tier discussion, workers and contracts. Use for backend, pure-core modeling, minimal boundaries, concurrency, privacy and claim-based verification; discover actual code and runners before editing.
---

# Vink engineering

Keep this skill primary; open references and sibling skills only by trigger. Inspect actual code,
callers and runners before editing; never copy Cantos runtime assumptions or invent infrastructure.

## 1. Discover owner and claim

Locate domain specs in [docs/domains/README.md](../../../docs/domains/README.md), journeys/tests in
[feature map](../../../docs/engineering/feature-map.md), and crate/dependency layout in
[docs/engineering/README.md](../../../docs/engineering/README.md#cấu-trúc-và-chiều-phụ-thuộc):

| Layer | Owner | Boundary |
| --- | --- | --- |
| Pure domain | `services/vink-app/src/domain/` | Zero Axum, SQLx, Leptos or tokio imports |
| Use cases & ports | `services/vink-app/src/application/` | Actor checks + orchestration; handlers call use cases, never stores |
| SQLx & migrations | `services/vink-app/src/persistence/`, `migrations/`, [`vink-store-postgres`](../../../packages/store-postgres/README.md) | Returns typed outcomes, not wire errors/DTOs; `store-postgres` has zero business SQL |
| HTTP v1, SSR, auth | `services/vink-app/src/http/` (`auth/staff.rs`: `StaffAdmin`, `SensitiveOperation`), `contracts/http/v1/`, `src/identity/` | Provider owns schema/fixtures; async principal resolver (`principal`/`anonymous`/`unavailable`) and [Staff router isolation](../../../docs/domains/moderation/staff-router.md) |
| Workers & services | `services/vink-worker/src/main.rs`, [`vink-identity`](../../../services/vink-identity/README.md), [`vink-notifications`](../../../services/vink-notifications/README.md), [`postgres`](../../../services/postgres/README.md) | Separate DBs/roles; services never import each other or query another owner's tables |
| Shared crates & Web | `packages/{web-auth,read-lifecycle,vink-intl,markdown-text,work-view-policy,expressions,ui-system}`, `apps/{vink-web,vink-admin-web}/` | Add a crate only for a concrete consumer; Web and Admin never import services or SQLx |

`verify quick` enforces `domain/`/`application/` import rules and Web isolation. State the rule,
owner and prevented failure (one sentence for small fixes; `Claim | Failure | Owner | Check` for
multi-claim work). Proposed rules stay proposed unless an effective decision or the user selects
them. Keep eligibility/retry/retention durations in their feature and pass explicit values to pure
formatters ([UI ownership](../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ)).

## 2. Pure core, types and minimal boundaries

- **Immutable-first + owned mutation:** model facts, validated snapshots, settled decisions and pure
  rules as value types (`&self`/value in → closed outcome out). Use owned `&mut` where single-owner
  accumulation avoids copies; never add persistent collections, forced reducers or an artificial
  domain layer over a thin adapter.
- **Fallible typed construction:** separate IDs, validated snapshots and outcomes where mixing could
  corrupt data or permissions. Enforce fallible parsing at JSON, SQL and AI-output boundaries too—a
  private constructor fails if `serde` or row mapping bypasses it.
- **Immutable history:** working drafts use versioned saves; settled snapshots and decisions keep
  identity/history (corrections create a new snapshot or decision, never rewrite evidence).
- **Closed outcomes & contracts:** preserve `Conflict`, `Unavailable`, `Rejected`, `Unknown` through
  HTTP and UI; no panics on request paths. On API changes, update provider contract + positive/negative
  fixtures first, then every affected consumer (`vink-web`, `vink-admin-web`); both fixture suites must
  pass and contract docs must match mounted routes. No global Vink–Cantos package.
- **Minimal surface:** dependencies point down (`http`, `persistence` → `application` → `domain`),
  non-external items stay `pub(crate)`, and crates/traits/dependencies require a real consumer.

## 3. PostgreSQL, workers, discussion and privacy

- **CAS & transactions:** enforce concurrency in SQL constraints or conditional writes (read-then-write
  outside a tx gives no guarantee): optimistic versions for drafts, locks/CAS for shared transitions.
  Reference pattern: `PgStore::save_draft` (`persistence/postgres.rs`) takes the locked standing fence
  (`require_active`) in the same tx, then puts owner, version and the active-publication guard in one
  conditional `UPDATE`; the follow-up read only classifies an unwritten save for that owner. Commit
  publication, audit and outbox atomically; re-read authority, revision/hash, decision version and
  expected generation at write commit. Never edit applied migrations; add new migrations with
  recovery paths; seed stays in `dev_seed.rs`.
- **Workers, fencing & outbox:** claim jobs in short txs; run network calls outside DB locks.
  Re-check lease/version, automation mode and subject state at apply commit. Define attempts,
  deadlines, retryable errors and crash recovery. AI/provider output is untrusted/bounded—outages
  never authorize publication. Outbox = local durability, **not** remote exactly-once: reconcile
  uncertain creates, bind stable subject IDs/generations and state actual remote fencing.
- **Authority & privacy:** derive acting principal strictly from server session/mapping (never trust
  browser user ID, role or display name). Public reads, search and caches require current access
  checks plus immutable keys; private/account data never enters shared caches. Keep keys, cookies,
  raw manuscripts and staff webhook payloads out of logs/errors. Measure queries before indexing or
  caching; test withdrawn/private content stays hidden.
- **Vink-owned two-tier discussion (03/11/2026):** Discourse is design provenance only—never add a
  Discourse adapter, sync outbox or second comment store. Persistence loads facts under locks and
  calls pure decisions (`domain/discussion/`: `decide_submission`, lifecycle); PostgreSQL
  independently enforces two tiers via composite keys and immutable placement. Work authors toggle
  comments for their work only, never editing, removing or moderating others' comments.

## 4. Load deeper guidance by trigger

| Need | Open on demand |
| --- | --- |
| Defect in a rule, API mapping or durable write | [vink-logic-fix](../vink-logic-fix/SKILL.md) pairs the failing caller with a control at the responsible boundary. For an intermittent or unexplained failure, first isolate it with [vink-debug](../vink-debug/SKILL.md). |
| Diff planner, claim→check matrix, provenance, statuses | [Verification guide](references/verification.md) |
| New Protobuf business APIs, migration of existing HTTP/RPC operations, fixtures and rollback | [API contracts](references/api-contracts.md) |
| State, permission, lifecycle or retry race impact | [vink-behavior](../vink-behavior/SKILL.md) |
| Publication gates, revisions, moderation, tombstones | [vink-publication](../vink-publication/SKILL.md) |
| Module/crate splits, boundary refactors, coupling cost | [Physical design](../vink-architect/references/physical-design.md) |
| Conditional tech-stack ownership/job rules | [Technology stack](../../../docs/architecture/technology-stack.md) |
| Leptos Web or CMP UI consumers | [vink-leptos-web](../vink-leptos-web/SKILL.md) · [vink-cmp-mobile](../vink-cmp-mobile/SKILL.md) |

## 5. Verify and hand off

Pick the smallest real check via [verification.md](references/verification.md#select-evidence-by-the-claim)
from **claim → failure → independent oracle → owner**:

- **Pure rules & type boundaries:** deterministic `cargo xtask verify unit <owner> --filter <name>`
  (injected clock/IDs/inputs, negative/refusal cases, `compile_fail` + compiling lawful twin).
- **CAS, roles, migrations & contracts:** real PostgreSQL (`cargo xtask verify postgres <owner>`)
  with concurrent/stale-version and cross-owner refusals plus provider/consumer fixture tests—a fake
  store never proves SQL locking, constraints or CAS.
- **Docs/skills only:** `cargo xtask verify static docs` + diff/link/anchor review; never demand
  runtime or DB lanes.

For a bug, reproduce it and add a regression asserting the exact outcome through the owning boundary;
scale other negative controls to risk (no blanket mutation or coverage gates), and report owners/requirements, commands, boundary (`pure`, `fake adapter`,
`real PostgreSQL`, `browser`), results and unrun prerequisites.
