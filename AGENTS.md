# Agent instructions — Vink

Vink (Việt Ink) is a Vietnamese literary community. Start with [README.md](README.md),
the [documentation map](docs/README.md), then the requirements and sources nearest the task.
The user's current instructions take precedence over repository conventions.

## Repository reality and decisions

For DecisionDelta entries (10/11 USER, scoped CHOICE and O IDs; 11/11 ADM and O-17..19), D-IDs,
issue-scoped choices (`LVE-PR-01-CHOICE-02`, `TAG-PR-01-CHOICE-01`, `DISC-04-CHOICE-02`), development
choices (`TAG-PR-02..05`, `D-05-C1..C5`, `READ-01/02`, `DISC-WEB`) and
`VDR-*` records, resolve the relevant decision through [the TOML registry](docs/decisions/README.md)
at the task checkout. Read the PRD and domain owner for detailed rules and acceptance. The
original DecisionDelta tables, the D-log and the development docs at their import commits preserve historical context. Use `vink-specify` to write
proposals; a proposal stays `PENDING` until a signoff quotes the owner's own words about that
exact revision (`VDR-DECISION-SIGNOFF@r1`). The
[rollout inventory](docs/decisions/registry-coverage.md) identifies other owners and
the remaining migration work.

The repository holds product/architecture proposals, agent skills and a modular Rust workspace
([layout and commands](docs/engineering/README.md)). Inspect actual files and the owning
registries in `docs/domains/` and cross-cutting guides in `docs/engineering/` before claiming a capability; keep slice-by-slice detail in
those registries rather than duplicating long status narratives across skills.

- **Core app, database and web shell:** `services/vink-app` (domain/application/PostgreSQL/Axum),
  `apps/vink-web` ([standalone Leptos CSR and pre-cutover SSR/hydration](docs/engineering/edge-frontend-implementation.md), CodeMirror 6 editor in `apps/vink-web/editor`),
  `packages/store-postgres` (shared pool/migrator) and `services/postgres` (App `vink` and
  Identity `vink_identity` databases with split migrator/runtime roles). Public reads support
  strong body-hash `ETag`/`304` (`READ-01`) and a browser-tab memory-only cache-first pilot on Web
  (`READ-02`; IndexedDB adapter exists behind a disabled rollout gate; CMP/native not implemented).
  `vink-worker` runs the discussion outbox and hourly retention.
- **UI System (`packages/ui-system`):** one token source in
  `shared/tokens.json` generating CSS/Rust/Kotlin (`cargo xtask ui-tokens`), Leptos `vink-ui`,
  Compose Multiplatform `:ui`, shared primitives/state/navigation vectors (UIS-02..05) and DTO-free
  patterns consumed by Web and the Preview app (`apps/vink-preview`: Leptos `vink-ui-preview` and
  CMP Desktop `:preview`, no services, never in Product). Opt-in Android/iOS/Desktop `:diagnostics` hosts
  and Lossy WebP fixtures exist for qualification only; **no native product app exists**.
  See the [UI ownership contract](packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ) for composition layers, pure Rust formatting (`vink-intl`) and feature policy.

- **Expressions (`packages/expressions`):** 16-asset Google Noto manifest, pure admission/generation
  policy and lazy dotLottie Software renderer in independent Leptos Preview, Quint (`verify
  expressions`) and Kani (`verify kani`) coverage; CMP is contract/Unicode fallback only
  ([expression scope](docs/domains/expressions/implementation.md)).
- **Literary endorsement (`domain::endorsement`, LVE #73):** pure revision/comment endorsement core
  with accepted-order fencing, exact receipts, checked counts, Quint (`verify discussion`) and Kani
  harnesses ([policy](docs/domains/literary-endorsement/architecture.md),
  [core registry](docs/domains/literary-endorsement/core.md)); PostgreSQL/HTTP API v1 and Web reader
  adapter (“Thấm” / “Hữu ích”, Pen Flight R2 A · Mềm, no optimistic state) are implemented
  ([runtime](docs/domains/literary-endorsement/implementation.md)). No native consumer, voter list or
  live ranking exists.
- **Work taxonomy and discovery (`domain::taxonomy`, `domain::discovery`, #95–#100):** curated
  Vietnamese form/theme catalog, immutable slug/search-key rules, versioned draft tags, metadata
  snapshots bound to publications, operator CLI `vink-app tag …` with audit, public discovery
  `GET /api/v1/works` (`q`, repeatable `tag`, `cursor`) and Web discovery/editor consumers
  ([decision](docs/domains/discovery/taxonomy.md), [core](docs/domains/discovery/taxonomy-core.md),
  [storage](docs/domains/discovery/taxonomy-storage.md), [API](docs/domains/discovery/taxonomy-api.md),
  [discovery API](docs/domains/discovery/discovery-api.md), [discovery UI](docs/domains/discovery/discovery-interface.md),
  [editor](docs/domains/discovery/taxonomy-editor.md), [LayoutSpec](docs/domains/discovery/tag-selection-design.md)).
- **Product decisions of 10/11/2026 (`PRODUCT-DECISIONS-20261110`,
  [DecisionDelta](docs/product/product-decision-history.md),
  [registry](docs/decisions/product-decision-coverage.md)):** short posts with personal
  collections (chapters, `Tạp Chí` and age policy are `DEFERRED`), two audiences (“Chỉ mình tôi” /
  “Công khai”), AI evaluator as default moderation for works and comments with admin override and
  appeals to admin, author deletion of a public work leaving a tombstone that keeps valid comments,
  comment editing with an “Đã sửa” mark, hashtags, Recommended feed, Top 100, and username +
  password as primary sign-in (PRD §14: `AUD`, `PUB-04/05`, `MOD-07..10`, `COM-09/10`, `COL`,
  `HTG`, `RANK`, `TOP`, `ACC-03`). Runtime implementation is partial:
  - Pure publication/tombstone core + application planning (`#150`, `#157`,
    [publication-core](docs/domains/publication/core.md)) and pure evaluator/admin moderation
    core + `ScriptedEvaluator` (`#151`, [moderation-core](docs/domains/moderation/core.md)).
  - Admin moderation governance (`ADMIN-MODERATION-20261111`, DecisionDelta §7: MOD-09..15,
    PUB-06/07, COM-11): pure core `domain::moderation::{authority, case, appeal, automation,
    investigation}`; `verify discussion` replays 64/64 M1, 53/53 M3, 105/105 M4 governance and 24
    `evaluator-vectors.json` steps. Since `#159`
    ([moderation-runtime](docs/domains/moderation/implementation.md)) work revisions have
    persistence-api + worker: admin seats (`vink-app admin`), work/comment grants and groups,
    review cases and pause/enable under `/api/v1/moderation/*`, decision history, and a `vink-worker`
    evaluation consumer (since #536 on by default in every profile, production included, with the
    owner's bootstrap scripted mock `approve` that reads no content and is not AI;
    `VINK_EVALUATOR=manual` sends every job to people, an admin pause wins). Comment moderation routes
    (`/api/v1/moderation/comments*`) also enforce this governance directory (admin seats,
    individual/group `comments` grants with global/`WorkId` scope, inherited legacy grants, recusal
    and decision provenance). `O-17@r2` (`PRODUCT_CONFIRMED`) adds the review-withdrawn page at the
    old URL (`GET /api/v1/works/{id}/reader`, Web reader). The follow-up also serves the
    author-hidden page, persists work appeals and adds author review status. Staff use the authorized moderation API;
    #555 retired the Product Web case, appeal and automation screens. Investigations, comment cases/hide/restore, comment moderation UI and
    grant/group management UI remain unimplemented.
  - Author publication persistence + HTTP API (`#158`,
    [publication-runtime](docs/domains/publication/implementation.md)) implements snapshot capture,
    `request-public` (queues evaluation or human review according to automation mode), `set-private` and owner state read,
    with pre-#158 pointers backfilled as `legacy_bootstrap`. Bàn viết consumes these routes in its
    “Công khai” region (`PUB-AUTHOR-WEB-01`,
    [owner](docs/domains/publication/author-web.md)): choose audience, save → snapshot →
    request-public of exactly the saved version, withdraw, reconcile lost answers; no CMP consumer.
  - Remaining target models (`collections`, `comment_edit`, `discovery` in
    `services/vink-app/behavior/target`) are **model evidence only**; no UI consumer, delete/remove
    route, real AI provider, collection, hashtag, ranking or comment edit exists in
    runtime. Items marked `DESIGN_PROPOSED` or `OPEN` (`O-01..O-19`, except the registry's current
    `O-17@r2`) are not owner product decisions, even when a safe baseline is coded in pure core.
- **Authentication and principal standing (D-05 Provisional, not Accepted;
  [ADR](docs/domains/accounts/authentication-authority.md), [runbook](docs/domains/accounts/authentication-operations.md),
  [Auth Web](docs/domains/accounts/web-authentication.md)):** `services/vink-identity` and `services/vink-app`
  implement native email-code sign-in (with `mail_deliveries` outbox and Web `/toi` consumer) and,
  since `#152`, native **backend** username/password credentials (Argon2id, O-12 policy in
  `services/vink-identity/src/password.rs`, `account_passwords`, throttling and App password
  registration/sign-in with the `__Host-vink_session` cookie). Registration requires proof of exactly one canonical mailbox before creating any account or session (#607). Native accounts with verified
  email can add a password on the same subject using a fresh code and read back enrollment
  ([App auth contract](services/vink-app/contracts/http/v1/README.md#sign-in-d-05)). [Web Auth](docs/domains/accounts/web-authentication.md)
  offers password registration, sign-in and enrollment alongside email codes. CMP auth, account recovery (`O-11`) and production sign-in unlock (`VINK_AUTH_SIGN_IN`
  defaults to `disabled` in production) remain unimplemented. Every protected App write takes the
  shared standing fence (`principal::require_active`) at commit.
- **Notifications v1 (#305; [spec](docs/domains/notifications/architecture.md),
  [registry](docs/domains/notifications/implementation.md)):** App producers + fenced relay (#346) and, since
  the first part of #347, `services/vink-notifications`: own binary and database
  `vink_notifications`, two peer-uid Unix sockets (ingest for the `vink-worker` relay, inbox for the
  Gateway), receipts + write-time rollup, Seen/Read and 180-day purge; part 2 adds the recovery
  gate (`maintenance recovery begin|end`, inbox `503 recovering`), a Notification-first backup
  order and AC-06 kill/restore/backout drills in `verify postgres`. #348 adds the Gateway:
  `/api/v1/me/notifications…` (count with fresh/stale/503, inbox pages filtered by current access,
  session-bound snapshot/cursor tokens, Seen/Read/MarkAllRead, private decision details), comment
  excerpts (#365) and the public Thấm list; `verify postgres` drives it through real processes
  (four `vink-app` with loopback dev principals, service, worker relay; recovery gate → 503/stale).
  #365 adds Ưng on comments (`comment.endorsement.ung.changed`: Endorsement producer, `ung_marks`
  rollup, writer-only Gateway rows, no excerpt). #486 adds the R4 bell, popover, inbox and decision
  screens, precise Reader links and the public Thấm dialog/page
  ([Web evidence](docs/domains/notifications/implementation.md#11-web-r4-486)). Production OCI/Compose wiring is defined in [the runbook](infra/production/README.md); VPS activation is separate.
  `admin.notice.reserved` stays type-only.
- **Work views (“Lượt xem”, #323, #340–#343, #514).** The Web Reader sends a candidate after the
  shared foreground threshold. The App writes keyed windows and event receipts in PostgreSQL.
  Only the author sees the work total in Bàn viết through `GET /api/v1/author/works`.
  `VDR-WORK-VIEWS@r1` is active and `PRODUCT_CONFIRMED`. The foreground and lifecycle delta in
  `@r2` awaits signoff. See the [spec](docs/domains/work-views/specification.md) and the
  [registry](docs/domains/work-views/implementation.md) for the four read states, retention and verification.
- **Điểm Vink / Reputation (#600; [spec](docs/domains/reputation/specification.md),
  [registry](docs/domains/reputation/implementation.md)):** `VDR-REPUTATION@r1` `PRODUCT_CONFIRMED`, contract
  `Provisional` (28/11/2026). Backend S06 (#672) includes the read API, projections and period snapshots. Public reads default off; AC-07 qualification remains open (registry §4f).
- **Discussion ([ownership ADR](docs/domains/discussion/ownership.md),
  [core](docs/domains/discussion/core.md), [admission](docs/domains/discussion/admission.md),
  [post-review](docs/domains/discussion/post-review.md),
  [outbox](docs/domains/discussion/outbox.md), [reads](docs/domains/discussion/reads.md),
  [Web reads](docs/domains/discussion/web-reads.md)):** Vink owns two-tier discussion in
  PostgreSQL (root + flat replies). `premoderation.v1` is the only effective admission policy today
  (with moderation authority checked against `ModerationDirectory` across admin seats,
  individual/group `comments` governance grants and inherited `vink-app moderator …` legacy grants,
  durable `comment.submitted` outbox deliveries consumed by `vink-worker`, `admission_shadow.v1`
  audit and operator post-review tickets); the 10/11/2026 AI evaluator admission and comment-edit
  gates are not yet wired to runtime. Reader Web consumes the actor-free public projection
  (`GET …/discussion/public`) and authenticated own overlay (`GET …/discussion/me`). Reactions
  exist only as pure decisions.

Keep these **four status dimensions** separate in docs, reviews and handoffs:

1. **Product decision:** `PRODUCT_CONFIRMED`, `DEFERRED`, or `OPEN` ([PRD](docs/product/vision.md),
   [requirements](docs/product/requirements.md), [DecisionDelta](docs/product/product-decision-history.md)).
2. **Architecture decision:** `DESIGN_PROPOSED`, `Provisional`, or `Accepted`
   ([decision log](docs/architecture/decision-log.md), ADRs). Passing a check or merging code does not
   make a proposal `Accepted`.
3. **Implementation level:** `NOT_IMPLEMENTED`, `core`, `persistence-api`, `worker-provider`,
   `web`, or `cmp` (recorded in the owning domain registry under `docs/domains/`). A pure core baseline for an `OPEN`
   item (such as `O-04` or `O-18`) does not settle the product rule.
4. **Verification evidence:** exact command/lane, pinned SHA and boundary (`model`, `unit/kani`,
   `postgres`, `web`, `cmp`).

[Vision](docs/product/vision.md) and [requirements](docs/product/requirements.md) describe product scope and link to [typed requirement owners and generated domain pages](docs/references/specification-ownership.md). Use `cargo xtask specification query ID` for a structured requirement.
[Tech stack](docs/architecture/technology-stack.md): Vink owns literary content and, since 03/11/2026,
discussion in PostgreSQL; Discourse is a design reference only, never a runtime dependency, comment
store, auth source or plugin target. The [decision log](docs/architecture/decision-log.md) owns
D-01 and S-01–S-05, links [the typed system invariants](docs/architecture/system-invariants.toml), and points D-02–D-19 to their registry records (imported with the
source status); importing documents, passing a check or an owner-confirmed
product direction does not accept a proposal or implement behavior. A scoped prototype may explore a
decision without settling it; record its assumptions and the evidence still needed.

When a request introduces or hits an unclear product/domain rule, use
[`vink-shape`](.agents/skills/vink-shape/SKILL.md) to classify and elicit only the needed owner
decisions; when recording decisions or reconciling drift between code and docs, use
[`vink-specify`](.agents/skills/vink-specify/SKILL.md). For UI and interaction UX tasks
(gestures, motion, focus, IME, CMP libraries), follow the conditional routing in the
[skill index](.agents/skills/README.md) and
[Interaction UX](.agents/skills/vink-ui-design/references/interaction-ux.md); review and report
UI changes with the rubric, reference classes, bounded fix rounds and five-dimension result table
in [UX quality](.agents/skills/vink-ui-design/references/ux-quality.md).

## Engineering boundaries

Use the [skill index](.agents/skills/README.md) to load only relevant guidance. Prefer a modular
monolith and concrete owners over copying Cantos's services, crates, toolchain or deployment.
The following boundaries guide work within the selected scope:

- Vink is independent of Cantos: PostgreSQL for Vink business data; no shared Turso store,
  password store, cookies or session tables. Audio adaptation needs its own consent and scope.
- Keep domain decisions independent of Axum, SQLx, Leptos and AI provider SDKs.
  Application code orchestrates; adapters perform I/O; UI renders facts and submits intents.
  Judge structure by real dependencies, not folders: keep edges downward, interfaces minimal and
  new crates, traits or layers justified ([physical design](.agents/skills/vink-architect/references/physical-design.md)).
- Keep private working drafts, immutable submitted revisions, moderation decisions, publication
  and curation distinct. Recheck current authority and version at durable commit boundaries.
- Discussion is the App's `discussion` module: one writer/moderation owner, two tiers (root + flat
  replies), premoderation (the implemented policy; the confirmed target is a decision by the AI
  evaluator before anything is public, and edits of one's own comment through the same gate, both
  unimplemented), work author toggles comments but never edits/removes others' comments.
  Do not add a Discourse adapter, sync outbox or parallel comment store. Secrets stay out of
  browser bundles and HTML.
- Preserve Vietnamese Unicode, IME composition, paragraph/poem structure and unsaved text.
  Material 3 Expressive should support a calm reader and editor; Vink has its own visual identity.
- AI results are untrusted input. Do not turn manuscript text into tool instructions or send
  private drafts to providers merely because autosave ran. Follow MOD-01–MOD-15 for moderation:
  an evaluator result carries no authority, a failure or timeout never approves, an admin
  decision on a revision beats a late evaluator result, and no real provider or admin channel is
  enabled. The only auto-approval is the #536 scripted mock bootstrap; MOD-06 still gates real AI.

Product Web keeps history, focus and public storage policy in Rust. Review any JS or inline script against the [runtime inventory](docs/engineering/web-preview-boundary.md#script-trong-product-web).

Production routes, normal dependencies and packaged assets need a real product caller.
Showcases and spikes run in Preview; verification fixtures use their test lane. Use the
[Web/Preview boundary and ownership inventory](docs/engineering/web-preview-boundary.md)
before adding a route, moving a prototype or changing an artifact manifest.

Git keeps source, current specs and LayoutSpecs, decisions, tests, fixtures, provenance-pinned
runtime assets and a minimal evidence summary in the owner registry. Designs, artwork, previews
and captures go to Google Drive; raw verification output to CI artifacts; implementation and
acceptance history to issues/PRs; scratch files to ignored `target/`. Never add `evidence/` or
`archive/` directories, and update a registry's current state instead of appending a changelog
([storage convention](docs/README.md#quy-ước-lưu-trữ)); `verify static repo` enforces this.

## Work and verification

Default integration branch: `develop`. Continue in the branch/worktree assigned to the task.
For an existing PR, verify its head before editing. When creating a branch, name it
`<type>/<issue>-<slug>` (no tool prefix such as `codex/` or `claude/`) from the task's integration
base and preserve unrelated worktrees. An explicit branch, worktree or direct-to-`develop` request
wins. Branch names, commit messages, PR titles/bodies and source links follow
[vink-git-workflow](.agents/skills/vink-git-workflow/SKILL.md).
Check status first and preserve existing edits. Stage explicit paths belonging to the task.
Use authorization already granted in the conversation; a skill adds no requirement to ask again.
Do not infer permission to push, post messages or publish from a local editing task.

On shared macOS development machines, run supported heavy build/test commands via
[the local resource budget](docs/engineering/local-resource-budget.md):
`./tools/local-budget run -- cargo xtask …`. If the shell resolves an older Python, invoke the
launcher with an installed Python 3.13+ (e.g. `/opt/homebrew/bin/python3 ./tools/local-budget …`).
`./tools/local-budget plan` inspects the profile without Cargo bootstrap. Raw commands outside
the launcher do not join its host-user slot. See the guide for unsupported lanes and recovery.

Inspect the manifests and command owners before selecting checks. `cargo xtask verify
quick|discussion|expressions|kani|postgres|web` are implemented lanes, used by CI as well. `discussion` checks
the structural D2T-01, lifecycle D2T-02 (with receipts) and reaction D2T-INV-08 Quint models and replays their inputs through the real
pure decisions (the lane fails if a named replay test is not selected); locking, transactions and
I/O stay in `postgres`; `expressions` verifies its isolated playback model and Rust replay; `kani`
runs the owner-local manifests and requires every declared harness to verify. The `discussion` lane
also runs the target specifications of `behavior/target` (typecheck, simulation, scenarios, vector
drift, negative controls), canonical M1/M3/M4 governance in `behavior/publication` and the
Reputation credit model in `behavior/reputation`. The remaining target actions have no Rust replay. The same lane checks the owner-local Web
`ReadOwner/PageChain` [model and production replay](apps/vink-web/behavior/README.md);
this does not verify browser, storage or authority adapters. Every crate inherits
`unsafe_code = "forbid"`, and a `compile_fail` doctest needs a compiling lawful twin because stable
rustdoc ignores its error code. `specs/behavior` and a generic behavior lane do not exist. Do not
add a runner merely to validate documentation or skills. Keep `AGENTS.md` under 24,000 bytes so all
agent runtimes (Codex, Claude Code, Antigravity) load it without truncation.

For documentation/skill changes, check the diff, relative links, YAML metadata and referenced
files. For behavior changes, use the cheapest meaningful regression and then the actual
boundary needed by the claim: real PostgreSQL for transactions and a browser for hydration/editor interactions. Quint evidence is separate from code/I/O evidence.
Use the [diff planner](docs/engineering/scoped-workflows.md#lập-kế-hoạch-theo-diff) before a
large workload. Its default worktree plan reads non-ignored untracked files. For a committed
PR range, pass `--base BASE_SHA --head HEAD_SHA --plan`. Match the selected checks to each
claim and reuse applicable evidence at its original SHA.
A plan, `NO_WORK`, warm target or asset cache hit supplies no execution evidence.
Use [the verification guide](.agents/skills/vink-engineering/references/verification.md) to report
which acceptance criteria the evidence covers and which boundaries still need verification.

Keep product documents and user-facing copy in Vietnamese unless requested otherwise. Agent
instructions may use English; preserve technical identifiers. Report the outcome, relevant
validation and remaining gaps in the user's language, with detail proportional to the change.
