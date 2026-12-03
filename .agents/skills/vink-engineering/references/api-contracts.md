# API contracts, surface isolation and compatibility

Use this reference when adding, changing or retiring HTTP v1 routes or private service RPCs.
Keep domain policy independent of Axum, SQLx, Leptos and provider SDKs, and check real callers
before changing wire shapes ([HTTP v1 README](../../../../services/vink-app/contracts/http/v1/README.md)).

## Three isolated surfaces

| Surface | Entrance & transport | Credential & Origin | Authority & cache |
| --- | --- | --- | --- |
| **Product HTTP** | `/api/v1/*` | Guest, Product Session (`__Host-vink_session`), or Product Bearer; unsafe methods require Product `Origin` | Active standing / ownership / Moderator capability (`Reviewer<false>`) resolved at commit; private reads use `no-store` |
| **Staff HTTP** | `/api/v1/staff/*` (mounted only when `VINK_STAFF_ORIGIN` is set) | Staff Session (`__Host-vink_staff_session`, 2FA, 8h TTL); requests with `Origin` or unsafe methods require exact `VINK_STAFF_ORIGIN` | Business routes require `StaffAdmin`; designated sensitive operations also require sign-in within 5 minutes. Staff mutations recheck the seat at commit; all responses `no-store` |
| **Private RPC** | Unix domain socket only (`vink-identity`, `vink-notifications`) | Peer UID (`VINK_IDENTITY_SERVER_UID` / configured caller) + per-call deadline | Never exposed over TCP, browser bundles or interactive Try-it docs |

Do not cross-accept credentials between Product and Staff, fall back between surfaces on refusal,
or rely on UI projections (`CurrentAccount`) as server authorization
([staff router](../../../../docs/domains/moderation/staff-router.md),
[staff session](../../../../docs/domains/accounts/staff-session.md)).

## Canonical owners by data kind

Do not create a competing fourth SSOT (such as hand-authored OpenAPI duplicating Rust DTOs and
fixtures):

- **Business semantics & authority rules:** owning specs in `docs/domains/` and effective records
  in `docs/decisions/`.
- **Wire shapes & dual-side fixtures:** provider `http/contract*.rs` (or service `contract.rs`),
  contract Markdown, and JSON fixtures under `contracts/*/v1/fixtures/`. Compare provider serialization to the fixture and decode that fixture in each affected consumer.
- **Static API reference:** generated/indexed views pointing to code owners, never edited into a
  divergent spec.
- **Runtime evidence:** unit/contract parity plus real PostgreSQL or multi-binary HTTP tests; schema
  validation alone never proves commit-time locks, CAS or authorization.

## API-first delivery sequence

1. **Caller & refusals first:** trace the concrete caller journey and write the refusal matrix
   (`Actor × Purpose × Carrier × Origin × Scope × Target × State`) before designing DTOs
   ([caller-first contract](../../vink-architect/references/caller-first-contract.md)).
2. **Contract & fixtures first:** update the owning contract doc and add positive + negative JSON
   fixtures (including stale version, wrong purpose/origin, recusal and `dependency_unavailable`).
3. **Provider implementation:** implement pure domain outcome, application port/use case,
   PostgreSQL transaction/CAS/lock and HTTP/RPC adapter. Keep `no-store` on private/Staff responses
   and verify conditional `ETag` invalidation on public reads.
4. **Consumer parity:** update decoders and failure mappings in `apps/vink-web` and/or
   `apps/vink-admin` against the shared fixtures without importing service crates or adding a shared
   service-to-frontend DTO crate unless build boundaries prove it necessary
   ([physical design](../../vink-architect/references/physical-design.md)).
5. **Smallest scoped check:** run static doc/contract checks, unit/fixture parity, targeted
   PostgreSQL (`--filter`) and headless live HTTP before browser E2E
   ([verification guide](verification.md)).

## Change classification & compatibility

| Change kind | Required check & rollout rule |
| --- | --- |
| **Additive compatible** | Verify existing consumers ignore new optional fields/enums via dual-side fixture decode tests. |
| **Behavioral correction** | Document the fixed bug, update affected fixtures/tests and confirm no caller relies on old behavior. |
| **Breaking wire / semantics** | List all callers (`vink-web`, `vink-admin`, services), define rollout order (provider vs consumer), old/new compatibility, migration/down and rollback before editing. |
| **Retire duplicate / unused** | Verify zero callers across `apps/`, `services/*/tests/`, `xtask/` and contracts; test `404` or `410` per policy. |
| **Security fix** | Fail closed immediately; never preserve compatibility aliases that permit purpose, origin or authority bypass. |

## Physical restraint

Keep OpenAPI generators, static renderers and CLI helpers in `xtask/` or build/dev tooling—never add
proc-macro schema crates to runtime services or WASM apps, and keep Staff HTTP on the dedicated Vink Admin origin and private RPC on service sockets.
