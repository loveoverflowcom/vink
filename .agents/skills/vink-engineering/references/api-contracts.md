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

Use the following owner for each part of an operation's contract.

- **Business semantics & authority rules:** owning specs in `docs/domains/` and effective records
  in `docs/decisions/`.
- **Wire shapes & fixtures:** for new and migrated business APIs, the providing service owns
  the versioned `.proto` by surface and domain. Each consumer generates only its bindings and
  maps wire types to local types in its adapter. For existing JSON operations, consult the provider
  serializer, contract Markdown and JSON fixtures until that operation's migration is qualified.
- **Static API reference:** generated/indexed views pointing to code owners, never edited into a
  divergent spec.
- **Runtime evidence:** unit/contract parity plus real PostgreSQL or multi-binary HTTP tests; schema
  validation alone never proves commit-time locks, CAS or authorization.

## API-first delivery sequence

1. **Caller & refusals first:** trace the concrete caller journey and write the refusal matrix
   (`Actor × Purpose × Carrier × Origin × Scope × Target × State`) before designing DTOs
   ([caller-first contract](../../vink-architect/references/caller-first-contract.md)).
2. **Schema and fixtures:** design new business operations in Protobuf from the start. For an
   existing operation, use the [migration epic](https://github.com/loveoverflowcom/vink/issues/884)
   to identify its slice, then trace the callers from the checkout. Keep the
   [operation catalog](../../../../services/vink-app/contracts/http/v1/catalog.toml) aligned with
   the mounted route or RPC. Account for compatibility aliases and non-business probes separately.
   Specify success and typed refusals, then test provider output and each caller against binary
   fixtures. Retain JSON fixtures for callers within the rollback window.
3. **Provider implementation:** implement pure domain outcome, application port/use case,
   PostgreSQL transaction/CAS/lock and HTTP/RPC adapter. Keep `no-store` on private/Staff responses
   and verify conditional `ETag` invalidation on public reads.
4. **Consumer parity:** regenerate affected bindings with the pinned toolchain, check for drift
   and exercise failure mappings in the calling Web, Admin or RPC adapter. The caller imports
   its local binding. Keep generators in development tooling and wire types outside domain
   logic and reusable UI. [Physical design](../../vink-architect/references/physical-design.md)
5. **Smallest scoped check:** run static doc/contract checks, unit/fixture parity, targeted
   PostgreSQL (`--filter`) and headless live HTTP before browser E2E
   ([verification guide](verification.md)).

## Change classification & compatibility

Keep published field numbers stable and reserve removed numbers and names. Model absent,
default and explicit clear separately when they have different effects. Define how readers
and commands handle unknown fields and enum values. Check old client/new provider and new
client/old provider over the supported rollout window, including malformed and oversized bodies.

For Product and Staff, negotiate HTTP representations via `Accept` and `Content-Type`, decode
the response by its actual media type and preserve status, cookies, Origin and cache semantics.
Check representation-specific validators and `Vary: Accept` when a cacheable route negotiates.
After an uncertain write, reconcile by command ID, receipt or a fresh read before any retry.
Never switch codec and resend the command on a timeout. Keep JSON only for documented compatibility
and rollback callers. Follow the epic for tool selection and RPC transport qualification.

| Change kind | Required check & rollout rule |
| --- | --- |
| **Additive compatible** | Use dual-side fixtures to verify how existing consumers handle new optional fields and unknown enum values. |
| **Behavioral correction** | Document the fixed bug, update affected fixtures/tests and confirm no caller relies on old behavior. |
| **Breaking wire / semantics** | List all callers (`vink-web`, `vink-admin-web`, services), define rollout order (provider vs consumer), old/new compatibility, migration/down and rollback before editing. |
| **Retire duplicate / unused** | Verify zero callers across `apps/`, `services/*/tests/`, `xtask/` and contracts; test `404` or `410` per policy. |
| **Security fix** | Fail closed immediately; never preserve compatibility aliases that permit purpose, origin or authority bypass. |

## Physical restraint

Keep OpenAPI generators, static renderers and CLI helpers in `xtask/` or build/dev tooling—never add
proc-macro schema crates to runtime services or WASM apps, and keep Staff HTTP on the dedicated Vink Admin origin and private RPC on service sockets.
