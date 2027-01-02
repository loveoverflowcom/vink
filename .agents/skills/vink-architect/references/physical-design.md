# Physical design for Vink Rust code

Open when a change splits Rust code into modules or crates, or changes what they export or depend on. It
adapts John Lakos, *Large-Scale C++ Software Design* (1996, chapters 2–7) to this workspace. It helps you
decide and show evidence; it is not a target layout. Do not force every service into the same folders, add a
trait per struct or split a crate to make a diagram look cleaner.

## Name what you are judging

**Logical design** is what an abstraction means, promises and protects. **Physical design** is where the code
lives, what it must know, and what is rebuilt and re-tested when it changes. A tidy module tree is evidence of
neither. Say which graph a claim is about: modules inside a crate, Cargo dependencies for a fixed target and
feature set, compiled units, or runtime calls and transactions.

## Principles, with when they apply

Each entry gives the signal, the options and the limit. Pick the smallest change that removes the
named knowledge or dependency, and keep transaction semantics and invariants intact. To support a claim
about closure or rebuild cost with numbers, use [dependency metrics](dependency-metrics.md).

| Principle | Signal | Options | Limit |
| --- | --- | --- | --- |
| **Levelization** | A low module names a higher one (persistence returns transport errors, a policy crate formats UI copy) or two modules need each other | Move the misplaced decision; cut the edge; merge the pair when neither means anything alone | No cycles is necessary, not sufficient: a long chain still drags its closure along |
| **Escalation** | Coordination is spread across peers, or a transport handler makes application decisions (timing equalization, hashing order, capability checks) | Lift the coordination into one use-case owner above the peers | A use case that needs one atomic commit keeps that commit in one transaction owner; never split it into several commits for neat layers |
| **Demotion** | Several consumers need the *same semantics* (a policy value, an ID type, a retry decision) and each re-derives it | Move the shared part into a lower module or a dependency-free crate | Same names or two call sites are not enough; the demoted part must not pull its consumers' context down with it |
| **Insulation** | A caller receives an implementation (a store, a pool, a row type) when it only needs a capability | Return outcomes instead of the implementation; facade methods; `pub(crate)`; convert representations at the boundary | Encapsulation (what callers may touch) and rebuild impact (what recompiles) are different claims; inside one crate a visibility change rarely changes build time |
| **Minimality** | `pub` items with no external consumer; wrappers and re-exports that only rename | Narrow to `pub(crate)` or private; delete unused API; keep ergonomic batch/transaction operations that save callers round trips | Do not starve a widely used abstraction of the operations its users would otherwise rebuild badly |
| **Hierarchical testing** | A risky decision can only be reached through the whole system | Give pure decisions explicit inputs and unit tests at their owner; test transactions against real PostgreSQL; test wire mapping at the transport | Mocks cannot prove PostgreSQL locking or atomicity; do not export internals only for tests |
| **Reuse discipline** | A shared package grows to remove a few repeated lines | Accept small syntactic duplication; share only rules that must never diverge (security, time windows, counting, idempotency) | A small crate is fine when it is a stable, dependency-light rule; size alone never decides keep or delete |
| **Physical cost** | Rebuild fan-out, link time, verification lanes or binary size grow with a change | Remove unused dependency edges; keep heavy dependencies out of widely depended-on crates | Claim a build or performance improvement only with a measurement taken the same way before and after |

Further judgment calls:

- Two runtime objects that know each other do not force two modules to depend on each other.
  Pass an ID, a handle or let a higher owner hold the relationship.
- A value that differs between configurations is data (a policy struct, a constant), not a
  reason for a trait. A trait earns its place when behavior varies or when it insulates a real
  dependency, even with one implementation.
- Public API is a maintenance commitment. For each `pub` item ask which consumer needs it, which
  external types appear in its signature and whether it leaks a representation. Check consumers
  and compatibility before narrowing an existing API.
- Before moving a package, trace its public callers, reverse build edges and platform
  dependencies. Judge compilation units separately from ownership: a small wrapper can keep a
  semantic composition with its owner while the shared part moves.
- Test a boundary by imagining a different representation behind it (a stored value becomes
  computed, a table splits, a provider changes). Following Parnas's information hiding (1972), hide
  the volatile design decision inside one owner so foreseeable changes do not amplify across
  callers; if callers must change, the representation has become the contract.
- A contract states valid inputs, outcomes, errors, side effects and edge cases (expiry at the
  exact instant, retries keeping an event ID, whether a failed proof is spent). A refactor keeps
  the promised behavior; calling a behavior incidental needs evidence.
- Splitting purely to test has diminishing returns. A private helper fully exercised through
  its owner can stay private; test complex internals in the module that owns them.
- `main.rs` assembles: configuration, pools, transports, workers and lifecycle. Decisions belong
  to modules that tests can call.

## Rust and Vink translation

- Inside a crate, enforce levels with module visibility and, when the levels matter, a small
  owner-local test over `crate::` references (see `services/vink-identity/src/lib.rs`, module
  `levels`). Prefer this to new tooling.
- Between crates Cargo already forbids cycles; it does not keep a crate from depending on more
  than it needs. Remove dependency edges that no code uses.
- A binary and integration tests are separate crates, so a service library exposes modules as
  `pub`; narrow the items inside them instead.
- Keep wire contracts (`serde` DTOs, error codes) free of storage derives such as
  `sqlx::FromRow`, and keep storage free of transport error choices. Convert at the boundary
  that owns the mapping.
- A shared policy crate holds values and validation; copy and formatting stay with the UI
  owner, counting and authority with the service owner.

## Recorded decisions

- **Identity (`services/vink-identity`)** stays one crate. Its
  [`levels` test](../../../../services/vink-identity/src/lib.rs) checks explicit `crate::module` paths in the
  listed library files, with `the_check_sees_real_edges` as its control; review new modules and other path forms
  separately. For RPC calls `authority` gates the store by method, and `http` maps `outcome` values to the
  contract without seeing `accounts`. Persistence returns outcomes and `StoreError`, never `ContractError`.
  Rejected: new crates, a ports trait per store, splitting `delivery` (its retry policy is already unit-tested
  beside the outbox) and moving `mail::Purpose` (`accounts` reaches mail through `delivery` anyway).
- **App persistence (`services/vink-app/src/persistence`)** keeps
  [`error`](../../../../services/vink-app/src/persistence/error.rs) and
  [`snapshot`](../../../../services/vink-app/src/persistence/snapshot.rs) below every domain (#1487). `integrity`
  logs a broken stored value once with the line that found it; callers add `StoreError::for_log`. The
  [`levels` test](../../../../services/vink-app/src/persistence/levels.rs) lists what a module may take from
  Discussion. Rejected: keeping them in `postgres.rs`, which also owns drafts and so needs `principal` and
  `work_images`, and folding in the analytics, rating and recovery transactions, whose bounds or error types differ.
- **Work commands in App persistence** stand on four lower owners and do not name each other for them (#1488):
  [`work_state`](../../../../services/vink-app/src/persistence/work_state.rs) reads a work's paired facts,
  [`moderation_directory`](../../../../services/vink-app/src/persistence/moderation_directory.rs) reads and locks
  review authority, [`principal`](../../../../services/vink-app/src/persistence/principal.rs) fences standing, and
  [`moderation_write`](../../../../services/vink-app/src/persistence/moderation_write.rs) holds the lock order with
  every locked read and write of a decision or case. Each command still opens and commits its own transaction.
  Rejected: one module for publication and moderation, which every caller of a lock would then depend on, and a
  trait between them, since nothing varies. The `levels` test also lists the three groups that still name each other.
- **Work-case conclusion (`Vink::conclude_work_case`)** escalates image verification and conclusion branching out of
  `http/moderation.rs` into [`application/moderation.rs`](../../../../services/vink-app/src/application/moderation.rs)
  over two narrow ports (#1489): `WorkCaseConclusionStore` (implemented by `PgStore` in `persistence/moderation.rs`)
  and `ImageVerifier` (implemented by `ImageFiles` in `media.rs`). `RevisionImages` sits in
  [`application/work_images.rs`](../../../../services/vink-app/src/application/work_images.rs) beside `ReadableImage`,
  and `VerifiedCaseImages` keeps a private constructor in `application/moderation.rs` so no external caller or HTTP
  handler can pass unchecked image metadata into the commit transaction (`approve_checked_case` is removed). Reading
  linked images runs in a read-only snapshot only for eligible claimed approvals and returns `Ok(None)` when the commit
  transaction should produce the authoritative refusal (requeuing expired claims under MOD-12, `principal_suspended`,
  or `case_closed`), while bytes are checked outside any DB lock and links are re-verified under lock at commit.
  Rejected: a concrete orchestrator in `vink-app` bound to `PgPool` and `ImageFiles`, which would split moderation
  orchestration from `Vink::unpublish_work` and `Vink::finish_work_image`, keep `approve_checked_case` public across
  crates, and prevent unit-testing the orchestration without PostgreSQL or `vink-media`.
- **Editor in Product Web (`apps/vink-web/src/pages/desk`)** composes three owners that know neither it nor each
  other (#1491). [`saving`](../../../../apps/vink-web/src/pages/desk/saving.rs) holds every ticket, timer and request
  of the draft together with the leave guard: a held navigation waits for the same answers, so splitting them would
  need two owners of one lifetime. It names no `vink_ui` and no page; focus and scroll come back through callbacks.
  [`panel`](../../../../apps/vink-web/src/pages/desk/panel.rs) owns layout and the resize listeners and takes its
  content as views. [`leaving`](../../../../apps/vink-web/src/pages/desk/leaving.rs) turns state into words and
  choices. Words about a save ([`save_status`](../../../../apps/vink-web/src/pages/save_status.rs)) and the way back
  ([`desk_return`](../../../../apps/vink-web/src/pages/desk_return.rs)) were demoted below the pages that share them.
  The [`levels` test](../../../../apps/vink-web/src/pages/levels.rs) pins the edges and the one sender. Rejected: a
  context with the whole editor state, which every control would then depend on, and a file per function.
- **Vink Admin (`apps/vink-admin-web/src`)** has five features that do not name each other (#1492). What two of them
  borrowed from a third was demoted below all: the paged list with its session check
  ([`queue`](../../../../apps/vink-admin-web/src/queue.rs)), scroll, focus and history (`page_nav`), notices, and the
  way back to a report ([`report_return`](../../../../apps/vink-admin-web/src/report_return.rs)), which carries one
  report ID instead of the feedback store. The automation panel has no single page, so it is a module that three pages
  compose. Each feature keeps its endpoints, filters and refusal rules; the member list keeps its own state because a
  refusal empties it. The [`levels` test](../../../../apps/vink-admin-web/src/levels.rs) pins every edge. Rejected:
  routing the return through callbacks in the shell, which adds wiring for one ID, and a shared crate with Product.
- **Product Web contract and editor state (`apps/vink-web/src`)** cut two upward cycles without adding a crate or
  touching `vink-web-auth` (#1493). [`DeletionStage`](../../../../apps/vink-web/src/contract.rs) was demoted from
  `account/forms/deletion.rs` into `contract` beside `DeletionReceipt` because both wire codecs and the form share the
  same two confirmed states (`Accepted`, `Deleted`), with `DeletionReceipt` and its Protobuf decoder gated by
  `any(test, feature = "browser")` so host unit tests exercise both codecs and provider fixtures. Draft-tag reads and
  writes own [`TagFailure`](../../../../apps/vink-web/src/tag_state.rs) (8 transport/resource outcomes with `retryable`
  and `uncertain`) instead of borrowing `desk_state::Failure`, which carries text-only `InvalidTitle` and
  `ImageUnusable`; [`desk_state`](../../../../apps/vink-web/src/desk_state.rs) widens `TagFailure` into `Failure` and
  delegates shared `retryable`/`uncertain` rules to it, while [`save_status`](../../../../apps/vink-web/src/pages/save_status.rs)
  maps `ApiError` to `TagFailure` and extends it with `ImageUnusable` for text. The
  [`levels` test](../../../../apps/vink-web/src/levels.rs) pins `contract`, `tag_state` and `desk_state` with negative
  controls over Rust tokens, including `browser`-gated modules and paths in macro input. The dev-only tokenizer
  does not expand macros. Rejected: a duplicate form-side deletion stage enum,
  demoting `desk_state::Failure` with text-only variants below `tag_state`, and nesting `Failure::Transport(...)` in a
  new top-level module.
- **Public reads in Product Web (`apps/vink-web/src`)** cut four upward cycles (`api ↔ public_reads`,
  `public_reads ↔ public_persistence`, `server ↔ api` and `contract ↔ api`) without adding a crate or changing
  `public_persistence::ENABLED = false` (#1494). `contract` now owns [`wire`](../../../../apps/vink-web/src/contract/wire.rs)
  and stands at Level 0 (`[]`); `LoadError` moved beside `Rejection` in [`freshness`](../../../../apps/vink-web/src/freshness.rs)
  so [`server`](../../../../apps/vink-web/src/server.rs) never names `api`. The pure public key/snapshot value model and
  RAM weight accounting moved to [`public_snapshot`](../../../../apps/vink-web/src/public_snapshot.rs) below
  [`public_persistence`](../../../../apps/vink-web/src/public_persistence.rs); conditional HTTP fetching, raw-304 single
  reload fallback and wire refusal classification moved to [`public_transport`](../../../../apps/vink-web/src/public_transport.rs)
  below `api` and `public_reads`. [`public_reads`](../../../../apps/vink-web/src/public_reads.rs) now owns
  `works_resource` and `reader_resource` (calling `server::SharedPublicReads` per SSR request and `browser::load` in the
  browser; unused `api::publication_resource` was removed) over three layered submodules: pure
  [`coordinator`](../../../../apps/vink-web/src/public_reads/coordinator.rs), monomorphized async
  [`driver`](../../../../apps/vink-web/src/public_reads/driver.rs) (letting host unit tests exercise the disabled
  storage/lease/barrier/restore workflows through a `public_persistence::state`-backed test adapter without flipping
  `ENABLED`), and browser-only [`browser`](../../../../apps/vink-web/src/public_reads/browser.rs). The
  [`levels` test](../../../../apps/vink-web/src/levels.rs) pins every top-level and `public_reads` submodule edge with
  negative controls. Rejected: a runtime DI container or dynamic `Box<dyn ...>` host registry in production browser
  WASM (only one browser host exists; SSR never touches `Coordinator`), and keeping `works_resource`/`reader_resource`
  in `api` while routing `fetch_public_typed` through callbacks.
- **Discovery in Product Web (`apps/vink-web/src/pages/discovery`)** separates filter state, URL/mode navigation,
  pure pagination/rebuild transitions, return-position tracking, shared work rows, public results, following feed and
  same-scope search into an acyclic graph below [`discovery.rs`](../../../../apps/vink-web/src/pages/discovery.rs)
  without adding a crate or a second query/cache store (#1495). Two shared leaves were demoted out of `pages/discovery.rs`
  so peer pages no longer reach back into Discovery: [`highlighted_text`](../../../../apps/vink-web/src/ui/mod.rs) moved
  to `ui` (breaking `author_discovery ↔ discovery`) and [`PublicTags`](../../../../apps/vink-web/src/pages/public_tags.rs)
  moved to its own page leaf (breaking `submitted_revision → discovery` and shattering the 9-node page cycle in
  [`pages/levels.rs`](../../../../apps/vink-web/src/pages/levels.rs)). Inside `pages/discovery/`,
  [`navigation`](../../../../apps/vink-web/src/pages/discovery/navigation.rs),
  [`paging`](../../../../apps/vink-web/src/pages/discovery/paging.rs) (zero Leptos/DOM/transport),
  [`return_position`](../../../../apps/vink-web/src/pages/discovery/return_position.rs) and
  [`filters`](../../../../apps/vink-web/src/pages/discovery/filters.rs) (single page caller of `api::tag_sheet_resource`)
  stand at Level 0; [`work_row`](../../../../apps/vink-web/src/pages/discovery/work_row.rs) stands
  at Level 1 below both [`results`](../../../../apps/vink-web/src/pages/discovery/results.rs) (single page caller of
  `public_reads::{works_resource, follow_works, continuation}`, preserving the 2-observer READ-02 budget and zero `api`
  imports) and [`feed`](../../../../apps/vink-web/src/pages/discovery/feed.rs); [`search`](../../../../apps/vink-web/src/pages/discovery/search.rs)
  stands at Level 3 above `results` and `author_discovery` without `use super::*`; and `discovery.rs` stays a route/shell
  composer at Level 4. Both [`levels.rs`](../../../../apps/vink-web/src/levels.rs) (pinning `discovery`, `public_list`,
  `search`, `routes`, `session` strictly below UI/pages/transport) and `pages/levels.rs` enforce every edge and single
  read owner with negative controls. Rejected: a global second query/results store beside `src/discovery.rs` and
  `src/public_reads.rs` (would duplicate READ-02 freshness/fencing), and a component-only split that left append,
  rebuild, filter-choice and search-retention transitions coupled to browser-only reactive closures.
- **[Work views](../../../../packages/work-view-policy/src/lib.rs)** and
  **[read lifecycle](../../../../packages/read-lifecycle/src/lib.rs)** stay dependency-free crates because
  consumers that may not depend on each other share one rule. Their crate docs own the split of
  responsibilities, and `verify static repo` rejects any dependency of the read-lifecycle crate.
- **Service HTTP negotiation and Unix sockets (`vink-app`, `vink-identity`, `vink-notifications`)** split
  along two separate boundaries (#1496) without cross-service imports or HTTP frameworks in `packages/`:
  1. Pure RFC 9110 §12.5.1 `Accept` (`qvalue`, specificity, wildcard exclusion) and strict `Content-Type`
     parsing were demoted into dependency-free [`vink-http-negotiation`](../../../../packages/http-negotiation/src/lib.rs)
     (`vink-app` behind feature `api`, `vink-identity`, `vink-notifications`), parameterized by each service's
     default `WireFormat` and `MissingContentType` policy (`Reject` on App, `DefaultJson` on the two private
     sockets). Codecs, body limits, `ErrorEnvelope` schemas, secret-redaction rules, `Vary: Accept` vs
     `Cache-Control: no-store`, `Wired`/`WireBody` and Web Push Protobuf-only guards stay in each service's
     `http/wire.rs`.
  2. Pure-`std` Unix socket directory validation (`0o027`), live-vs-stale socket detection, `0o660` binding
     and `(dev, ino)`-pinned removal were demoted into dependency-free
     [`vink-unix-socket`](../../../../packages/unix-socket/src/lib.rs) for `vink-identity` and
     `vink-notifications`. The HTTP/1.1 `serve` loop (`hyper`/`axum::Router`), `Peer` credential extraction,
     `HEADER_TIMEOUT`, `SHUTDOWN_GRACE` and tracing stay in each service's `server.rs` so `packages/*`
     remains free of HTTP frameworks (`checks.rs`); `vink-app`'s `push_authority` (binary framing, `0o700`/`0o600`)
     and the three Unix-socket RPC clients stay with their owners. `verify static repo` enforces zero normal
     dependencies on both new crates and blocks them from `vink-app-core`, `vink-worker` and browser WASM;
     [`vink-notifications/src/lib.rs`](../../../../services/vink-notifications/src/lib.rs) adds an owner-local
     `levels` test. Rejected: sharing `serve(axum::Router)` in `packages/` (violates the HTTP-framework ban on
     shared packages), merging `push_authority` (different protocol and trust boundary), and coupling `vink-web`
     or `vink-worker` to `vink-http-negotiation`.

## Report

For each physical change, answer:

1. Which part had to know too much about which other part before?
2. Which knowledge or dependency is gone now?
3. Which behavior became easier to verify, and at which level?
4. What new cost appeared (a module, an indirection, a larger closure), and why is it worth it?
