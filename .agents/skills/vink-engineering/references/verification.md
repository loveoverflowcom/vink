# Verification scope and evidence

Evidence for one change. Pick the row that matches the claim, run it, report the result. A small fix
needs only the next section. Open the later ones for a PR, reused evidence or a missing dependency.

[Scoped workflows](../../../../docs/engineering/scoped-workflows.md#chọn-theo-việc-muốn-làm) owns
commands and prerequisites,
[lane limits](../../../../docs/engineering/README.md#lane-chứng-minh-gì) says what each lane cannot
prove, and the [local resource budget](../../../../docs/engineering/local-resource-budget.md) owns the
macOS launcher for heavy commands. Correcting the map, lanes or guidance themselves is a separate
maintenance task.

## Select evidence by the claim

Go from **claim → failure → independent oracle → real boundary**. Run the first check while editing
and the boundary check before handoff.

| Change or claim | First check | Boundary evidence and its limit |
| --- | --- | --- |
| Docs, skills, metadata, moved paths | Diff, links, anchors; `verify static docs` | Run changed examples against their owner. No app, database or browser lane |
| Pure rule, guard, state transition | `verify unit OWNER --filter NAME` with fixed clock, IDs and order; record the matched tests | Property or bounded tests only when they add coverage. Proves no database, transport or DOM |
| Type boundary | `compile_fail` doctest plus a compiling lawful twin with the same setup | The twin catches broken imports; stable rustdoc ignores `compile_fail` codes |
| SQL, lock, CAS, role, migration | `verify postgres OWNER --filter NAME` on a disposable cluster | Two-connection race, rollback, direct-SQL negative; `lifecycle` or full `postgres` for shared schema or provisioning. A fake store proves none of it |
| Snapshot binding, publication race | Pure decision test | Real PostgreSQL concurrency and rollback |
| Job lease, outbox, crash, replay | Named failure point | Restart, reclaim and uncertain-result reconciliation. A local lock cannot fence an in-flight remote call |
| Discussion write, moderation, visibility | Pure decision test | PostgreSQL constraints and locks, including create-versus-close |
| Auth or HTTP contract | `verify api contract --domain D`, owning service tests | Real consumer, disabled auth and denied access |
| CSS, shared component | Caller in route and Preview; `verify static tokens` | Rendered themes and sizes in Web, Preview and CMP. `--capture checks` leaves visual `NOT_RUN` |
| Reusable UI in Preview | `verify preview` or `ui-preview cmp verify` over the public API with fixtures; role, name, focus, keyboard, state | That host only: not product SSR, auth or data. Desktop JVM is not Android or iOS |
| SSR, hydration | Public HTML and private-data checks | Real browser hydration and navigation |
| Editor | `verify web --scenario NAME` | Vietnamese IME, paste, undo, save/reload, conflict, poetry on target browsers. Scripted input proves no OS IME |
| UI appearance | Open captures of the same scenario, viewport, theme and text scale | Pixels prove no keyboard, screen reader or interaction |
| Behavior model, Kani | Owning lane with version, seed and bounds | Separate from code conformance; proves no lock, transaction or I/O |

- **Oracle.** Assert the contract outcome, exact refusal or durable state. Never repeat the
  implementation's formula. A fixture is not backend or auth authority.
- **Sensitivity.** Prefer a test that failed before the fix. Add a negative control (stale ticket, wrong
  owner, unlawful state, zero-match filter) where a false green is risky. Do not impose blanket mutation
  testing, coverage thresholds, mandatory model tooling or tests that mirror wording.
- **Dimensions.** Functional, visual, interaction and accessibility results stay separate, none
  optional. Prefer semantic locators; assert geometry only for a real contract such as a hit target,
  clipping or a focus ring. The [UX pilot](../../vink-ui-design/references/ux-quality.md#5-mức-bắt-buộc-hiện-tại)
  is advisory: it neither becomes a merge gate nor excuses an unmet mandatory AC.
- **Flakes.** Diagnose readiness, fixture, input delivery, host limits and oracle. Never drop coverage,
  weaken an AC, suppress an error or move a required test to a lane nobody runs.
- **Failures.** Keep the command and output, separate pre-existing and host failures from regressions,
  and test one supported hypothesis before rerunning.

## Plan a PR or a shared change from the diff

`cargo xtask verify changed --plan` covers the worktree, including untracked files that are not ignored.
Add `--base BASE_SHA --head HEAD_SHA` for a committed range, or when unrelated local files are present.
Run a reviewed plan with the same flags and `--expect PLAN_ID` instead of `--plan`
([planner contract](../../../../docs/engineering/scoped-workflows.md#lập-kế-hoạch-theo-diff)).

At handoff, account for every selected check and consumer. If earlier evidence covers part of a plan, run
the rest and cite the original SHA and inputs; only an executed plan has an overall result. A
conservative fallback means the plan could not inspect a clean checkout of that head: record why, run
the owners' selectors and state what stays unchecked. A shared or unknown input can need broader
regression, and integration and release gates still apply.

Keep three claims apart, next to the [four status dimensions](../../../../docs/README.md#bốn-chiều-trạng-thái):

- `IMPLEMENTED(scope)`: the code and its real caller or consumer wiring exist.
- `VERIFIED(scope, inputs, target)`: applicable checks support the claim on those inputs.
- `OUTCOME_COMPLETE(journey, target)`: the journey works across its boundaries on the integrated version.

A child PR can meet its ACs without claiming the parent journey. A draft may carry focused evidence with
explicit gaps. Completion implies neither deployment nor issue or label changes.

## Evidence handoff and provenance

`AC or claim → connected source or caller → evidence → result → gap`: one sentence for a small fix, one
row per AC when comparing.

For each material run record what someone needs to repeat it: source SHA and dirty inputs, exact command
or scenario, target, feature and profile, fixture, host, and the log or capture. Add toolchain, dependency
locks and generator inputs when the claim depends on them. Raw logs and captures stay in CI artifacts or
local `target/`; summaries go to the owning registry. A product-route AC needs product-route evidence.

Before reusing a result, compare its inputs with the final delta. Rerun when code, build, fixture or target
changed in a relevant way. When the difference is unrelated, cite the original SHA and why it still
applies. When unsure, keep the original result and mark the current claim unverified. After copying
sources into a reused build directory, old mtimes can keep an old binary: confirm with a regression that
binary fails. Reuse build artifacts and avoid routine `cargo clean`.

For cold/warm or memory comparisons, name the cache state and measurement boundary on like workloads.
Separate a cache hit from an executed assertion.

## Results

Preserve the runner's status: `PASS`, `FAIL` (including a missing prerequisite), `NOT_RUN` (including
steps skipped after a failure) and `UNSUPPORTED`. `verify changed` adds `PARTIAL` and `NO_WORK`, both exit
3 and neither a `PASS`. A plan, a cache hit or a workflow file is not a run; cite the actual CI run.

Name the boundary with the result: `pure core`, `fake adapter`, `real PostgreSQL`, `browser`,
`CMP Desktop`, `Android/iOS host` or `deployed`. Only an opened screenshot is inspected. A model `PASS`
accepts no requirement and tests no production code.

When PostgreSQL, Chrome, a device or a model tool is missing, finish the independent work and name the
unverified claim, the reason, the prerequisite and the next check. Never fake auth, publication or
persistence success.

## Human smoke handoff

For a changed main journey or a device-only check, add a card of about two minutes: accessible URL and
build identity, prepared fixture or its prerequisite, three or four actions with expected results, and the
remaining risk to watch. It stays `NOT_RUN` until someone observes it and adds no approval gate.
