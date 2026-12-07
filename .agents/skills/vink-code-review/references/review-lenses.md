# Code review lenses by risk trigger

Non-duplicated domain and boundary probes for [vink-code-review](../SKILL.md); read only the
triggered section. `AGENTS.md` already covers baseline boundaries.

## Intent and SSOT

- Query `cargo xtask decision query <ID>` ([registry](../../../../docs/decisions/README.md)).
  Compare the effective revision with the latest (`head`), which may be the same. Check
  `record.status` for authority. An `OPEN` question or `DESIGN_PROPOSED` design can be current.
  A `PENDING` proposal supplies no signoff. Flag `UNREQUESTED SCOPE` when
  routes, credentials, permissions, schema or UX flows lack request/AC or effective authority (e.g.,
  reviving Password Enrollment retired in `#703`), not for reversible internal refactors. Route open
  product rules to [vink-shape](../../vink-shape/SKILL.md) and confirmed updates to
  [vink-specify](../../vink-specify/SKILL.md).
- Keep the [four status dimensions](../../../../docs/README.md#bốn-chiều-trạng-thái) separate.
  Check spec/code semantic parity (e.g. Unicode character vs byte limits). For generated views,
  run `cargo xtask specification validate` on the reviewed tree. Record any stale projection
  before an authorized repair with `cargo xtask specification render --write`, then validate again.
  Check changed decision pins with `cargo xtask decision refs`. [Ownership guide](../../../../docs/references/specification-ownership.md)

## Boundaries and contracts

- Separate Cargo/module compile graphs from runtime calls
  ([physical design](../../vink-architect/references/physical-design.md)): flag domain rules in
  handlers/components, leaked storage/wire types, consumerless `pub` items/traits and upward/unused
  edges.
- Cargo SemVer covers Rust `pub` items/traits/enums only. For HTTP v1, Identity RPC v1 and outbox
  events, update provider docs, golden fixtures and every decoder together, keep error `code` and
  HTTP status distinct, and bind events to subject IDs/generations. Never edit applied SQL
  migrations; check rolling upgrades, migrator/runtime role fences and fresh/upgrade/restore paths.
- For new or migrated business APIs, trace the mounted operation to the provider's Protobuf
  schema, generated consumer binding and success/refusal fixtures. Check drift and supported
  old/new pairs using the [API contract guide](../../vink-engineering/references/api-contracts.md).
- Check route promotion, assets and deletions against the
  [Web/Preview boundary](../../../../docs/engineering/web-preview-boundary.md). For
  UI/formatting/policy moves, trace non-UI callers, Cargo/Gradle selectors, fingerprints, negative
  guards, aliases and skill links against the
  [UI ownership contract](../../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ).

## Domain and runtime hazards

- **Publication, SQL and workers**: Enforce `WR`/`PUB`/`MOD` and `INV-01..08`—recheck authority,
  version and generation at commit; ensure failed/late evaluator callbacks never approve or beat
  newer revisions/admin decisions (`MOD-01..15`); commit pointer, audit and outbox atomically.
  Require SQL conditional `WHERE` owner/version predicates or locks (never unguarded
  read-then-write), short job-claim transactions with network I/O outside locks, and crash/lease or
  uncertain-remote-write recovery.
- **Discussion, auth, privacy and UI**: Keep secrets out of bundles, HTML, logs and client errors;
  trace each write to the App's [discussion owner](../../../../docs/domains/discussion/ownership.md).
  Check two-tier DB constraints and the versioned decision before a comment becomes public.
  Work authors may toggle comments. Reject edits or removals of others' comments based on work
  authorship alone. Check public DTOs, SSR, search, curation and caches for
  private/withdrawn leaks (`INV-01`, `INV-04`, `INV-08`). Trace CSR/SSR/hydration, Vietnamese IME,
  poetry/unsaved text, stale responses, focus/ARIA, and winning computed token styles/captures
  ([Tailwind cascade](../../vink-leptos-web/references/tailwind.md)).

## Test sensitivity

- Require the real production seam and an independent oracle asserting observable outcomes or
  durable state—not `is_ok()` alone or a copy of the implementation formula. Use a mental or
  disposable negative check (never editing tracked product files or demanding suite-wide mutation)
  when sensitivity is doubtful.
- Match boundaries ([verification.md](../../vink-engineering/references/verification.md#select-evidence-by-the-claim)):
  fakes ≠ PG locks/constraints, string render ≠ hydration/IME, model `PASS` ≠ I/O, `compile_fail`
  doctests need a compiling twin. Investigate flaky checks and preserve coverage in an executed
  lane. Surface UI/hydration errors. Check SHA delta freshness, and apply
  [UX pilot §5](../../vink-ui-design/references/ux-quality.md#5-mức-bắt-buộc-hiện-tại) only at its
  declared scope.
