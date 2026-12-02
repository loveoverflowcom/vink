# Verification scope and evidence

[Scoped workflows](../../../../docs/engineering/scoped-workflows.md) owns commands,
[local resource budget](../../../../docs/engineering/local-resource-budget.md) owns host limits/cleanup,
[development guide](../../../../docs/engineering/README.md) owns setup and [lane limits](../../../../docs/engineering/README.md#lane-chứng-minh-gì), and
[feature map](../../../../docs/engineering/feature-map.md) maps journeys to tests (coverage intent, never a live PASS table). On a shared Mac, wrap supported heavy commands in the launcher before Cargo bootstrap (browser, Gradle/CMP and native diagnostics report `UNSUPPORTED` there).

Model/proof lanes stay bounded: `discussion` runs Quint models and production Rust replays (D2T, LVE,
[publication](../../../../services/vink-app/behavior/publication/README.md),
[Web ReadOwner/PageChain](../../../../apps/vink-web/behavior/README.md)) plus unimplemented
`services/vink-app/behavior/target` specs (model-only, never implemented behavior); `expressions`
checks EMO lifecycle/replay; `kani` (opt-in, pinned verifier) checks owner-local pure domain
manifests. No model/proof lane proves locking, transactions or I/O (`postgres` owns DB, `web` owns
browser). For stale maps or repeated workflow maintenance, use
[vink-maintain-verification](../../vink-maintain-verification/SKILL.md).

## Start from the diff

Plan an in-scope worktree with `cargo xtask verify changed --plan` (fingerprints staged, unstaged
and non-ignored untracked files), or a PR/committed range or checkout with unrelated local files with
`cargo xtask verify changed --base BASE_SHA --head HEAD_SHA --plan` (account separately for post-head
edits). Run the cheapest selected check while editing; at handoff account for every selected check
and consumer. Execute a reviewed plan by repeating its scope flags with `--expect PLAN_ID` in place
of `--plan` (stops on drift). If prior evidence
covers part of the plan, run the remainder and cite the original SHA/inputs; only an executed plan
yields an overall planner result ([diff planner contract](../../../../docs/engineering/scoped-workflows.md#lập-kế-hoạch-theo-diff)).

When a committed plan cannot inspect a clean checkout of its head, it emits a conservative fallback:
record the reason, trace committed paths to owners, run applicable selectors separately and state
unchecked obligations. An unknown or shared input can require broader regression. Preserve actual
integration and release gates.

## Scoped completion claims

Keep reporting claims distinct alongside the [four status dimensions](../../../../docs/README.md#bốn-chiều-trạng-thái):

- `IMPLEMENTED(scope)`: relevant code and required entrypoint/caller/consumer wiring exist.
- `VERIFIED(scope, inputs, target)`: applicable checks support the claim on those inputs and target.
- `OUTCOME_COMPLETE(journey, target)`: declared journey works across required boundaries on the integrated version.

A child PR may meet its ACs without claiming `OUTCOME_COMPLETE` for a parent journey. Completion
does not imply deployment or automatic GitHub label/issue mutations.

## Select scope during edit, review and integration

Draft PRs may carry focused evidence plus explicit gaps; review traces callers and original inputs;
integration/release closes cross-owner and target gates (check the feature map for opt-in perf,
native, formal, IME, security and visual obligations). Reuse build artifacts and skip routine
`cargo clean` (under disk pressure/corruption, save evidence outside `target` and clean only
authorized reproducible artifacts).

| Change | First edit check | Boundary evidence |
| --- | --- | --- |
| Docs or skills | `verify static docs`, inspect links/CLI | Run changed examples against their owner or plan |
| CSS or shared component | Inspect route/Preview caller; `verify static tokens` | Check rendered themes/sizes and open captures (`--capture checks` = visual `NOT_RUN`); trace Web, Preview, CMP |
| Rust module | `verify check OWNER`, then `verify unit OWNER --filter NAME` | Record matched runnable tests (Cargo still builds/links target) |
| SQL, roles, migration | `verify postgres OWNER` on disposable cluster | Add lifecycle, rollback, races or full `postgres` for shared schema/provisioning |
| Auth or HTTP contract | Owning service tests + scoped PG fixture | Verify real Web/service consumers, disabled auth and negative access |
| Editor, SSR, hydration | Affected `verify web --scenario <name>` | Real hydrated route, save/reload, focus, IME (`standalone` for shared CSR/SSR) |
| Arithmetic/discussion/EMO model | Focused owner regression | Owning Quint/Kani lanes for sequence/domain claims; retain bounds |

## Select evidence by the claim

Choose from **claim → failure mode → independent oracle → real boundary**:

| Change or claim | Suitable check | Limit |
| --- | --- | --- |
| Docs, skills, metadata, path moves | Diff/whitespace, local links/anchors, YAML, `verify static docs` | Exercises no runtime app |
| Pure validation, guard, state transition | Deterministic example/table tests (fixed clock/IDs/order); PBT/bounded enum only when adding real coverage | Proves no DB, transport or DOM |
| Type boundary (no raw ctor, serde or field write) | `compile_fail` doctest + compiling lawful twin with same setup | Stable rustdoc ignores `compile_fail` codes; twin catches broken imports |
| Reusable UI / Preview seam | Controlled public API + deterministic fixtures (`verify preview`, `ui-preview cmp verify`); semantic assertions (role/name, focus, keyboard, error/state, intent) | Preview proves that host only, not product SSR/auth/DB; Desktop JVM ≠ Android/iOS runtime |
| Snapshot binding & publication races | Pure tests + real PostgreSQL concurrency/rollback tests | Mock/fake store cannot prove CAS, locks or transactions |
| Job lease, outbox/inbox, crash/replay | Named failure points, restart/reclaim, uncertain-result reconciliation | Local lock cannot fence an in-flight remote call |
| Discussion write/moderation/visibility | Pure decision tests + real PostgreSQL constraints, locks, direct-SQL negatives | Fake store cannot prove two-tier integrity or create-vs-close races |
| SSR & hydration | Public HTML/metadata + private-data checks, then real browser hydration/navigation | Native string render proves no browser interaction |
| Editor | Vietnamese IME, paste, undo, save/reload, conflicts, poetry round-trip on target browsers | Programmatic/CDP input alone proves no real OS IME |
| UI appearance | Open same-scenario captures (viewport, theme, text scale) | Pixels alone prove no keyboard, screen reader, interaction or loop-stop |
| Behavior model | Tool/version, properties, inputs, seed/bounds, counterexamples | Model PASS and implementation conformance stay separate |

- **Independent oracle & fixtures:** assert observable contract outcomes, exact refusals or durable
  state—never repeat implementation math as the oracle. Fix clocks/IDs/data/event order where
  relevant; test reusable UI through its real public API (no clones or mock product routes); never
  treat fixtures as real backend/auth authority.
- **Failure-sensitive checks (risk-based):** prefer fail-before-fix and targeted negative controls
  (stale ticket, wrong owner, unlawful state, zero-match filter rejection) where false green is
  risky. Never impose blanket mutation testing, coverage thresholds, mandatory formal/PBT tooling or
  tests mirroring doc wording.
- **Dimensions, flakes & pilot:** keep **functional, visual, interaction and accessibility**
  distinct without making any optional. Prefer semantic/stable locators while allowing CSS/geometry
  assertions for real contracts (hit targets, clipping, focus rings). On flakes, diagnose readiness,
  fixtures, input delivery, host limits and oracle—never drop coverage, weaken ACs, suppress
  errors or move a required test to an unexecuted lane to obtain `PASS`. Never turn the advisory UX
  pilot (#174, [UX quality §5](../../vink-ui-design/references/ux-quality.md#5-mức-bắt-buộc-hiện-tại))
  into a universal merge gate or use it to excuse an unmet mandatory AC; propose any materially new
  gate with its scope and cost.

## Evidence handoff and provenance

Writer and reviewer share one chain (one sentence for small fixes; one row per AC when comparing):

`AC/claim → connected source/caller → evidence → result → gap`

Record for each material run: source SHA and dirty inputs, target/feature/profile, toolchain/flags,
dependency locks, generator/validator inputs, fixture/corpus, exact command/scenario, target host,
original log/capture reference and claim. Real DB/browser runs may use isolated synthetic data;
component preview proves preview rendering, while product-route ACs need product-route evidence.

For cold/warm comparisons, name empty vs warm caches and measurement boundary (process RSS vs cgroup
peak) on like workloads/toolchains/fixtures (two-worktree low-disk benchmark stays `NOT_RUN`).
Separate cache HITs from executed assertions; keep raw logs/captures in CI artifacts or local
`target/` and record summaries/inputs in registries. When copying sources into a reused build dir,
preserved mtimes can predate old binaries—verify the changed producer with a regression the old
binary fails.

Keep each runner result on the inputs it executed; record a missing run on new inputs as `NOT_RUN`
and name the prerequisite of any `UNSUPPORTED` boundary. Compare tested inputs to the final delta:
rerun whenever code, build, fixture or target changed in a relevant way; if unrelated (e.g. doc typo
after a browser run on `A`), cite `A` and why it still applies; if applicability is unknown, preserve
the original result and mark the current claim unverified. For UI edits, inspect runtime/hydration
errors and separate regressions from intentional failure fixtures or pre-existing host issues.

## Timing and unavailable dependencies

Run the cheapest focused check during edits and cover the final delta at handoff, reusing valid
results. No fixed formal or full-stack campaign applies to every task. If PostgreSQL, Chrome,
Android/iOS devices or model tools are unavailable, complete independent work, preserve real runtime
semantics and report missing layers (`NOT_RUN`/`UNSUPPORTED`)—never fake auth, publication or
persistence success. On failure, preserve command/output, separate pre-existing/host failures from
regressions and test one supported hypothesis before rerunning.

## Results

Preserve exact `xtask` statuses: `PASS`, `FAIL` (including missing prerequisites), `NOT_RUN`
(including steps skipped after failure), `UNSUPPORTED`, plus `verify changed`'s `PARTIAL` (exit 3)
and `NO_WORK` (exit 3)—never report `PARTIAL`/`NO_WORK` as `PASS`. A workflow file is not proof CI
ran; cite the actual run. Name commands, source inputs, boundary (`pure core`, `fake adapter`,
`real PostgreSQL`, `browser`, `CMP Desktop`, `Android/iOS host`, `deployed`) and seeds/bounds/devices.

Only an opened screenshot is inspected. A model PASS never accepts a requirement, tests production
code or proves DB locking. When a missing layer affects acceptance, state unverified claim, reason,
prerequisite and next check concisely.

## Human smoke handoff

For main UI journey changes or device-only checks, add a ~2-minute review card separating setup from
actions: accessible URL/deep link + build identity (SHA/branch/mode); prepared fixture or honest
setup prerequisite; 3–4 concrete actions with expected results; specific remaining risk to observe.
Human runs stay `NOT_RUN` until observed and add no new approval gate unless policy requires one.
