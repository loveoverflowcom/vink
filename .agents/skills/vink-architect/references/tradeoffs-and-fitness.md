# Tradeoffs, estimation and fitness functions

Triggered reference for [vink-architect](../SKILL.md); open only the section the decision needs.
Dependency metrics live in [physical design](physical-design.md#measuring); authority sequences
live in [caller-first contract](caller-first-contract.md). Never impose mandatory numeric
forecasts, invented SLOs, full workshops or unapproved CI gates.

## Quality scenarios and tradeoffs

Use a lightweight quality-attribute scenario (SEI ATAM) only when a quality attribute (latency,
memory, bundle size, isolation, recoverability, modifiability) materially separates options:

- **Source & Stimulus:** who/what triggers the event, load, failure or requirement change.
- **Environment & Artifact:** operating state (normal, peak, degraded, cold cache, offline) and
  affected service, route, store, worker or crate boundary.
- **Response & Measure:** observable behavior and checkable measure; **never invent an SLO or
  numeric threshold** without owner authority ("100 rps, p95 200 ms" is illustrative only).

Name two decision points explicitly: **sensitivity points** (a choice that strongly moves one
attribute, e.g., pool limit, cache scope or WASM opt flag) and **tradeoff points** (a choice that
improves one attribute while degrading another—e.g., Binaryen `-O2` cut V8 lazy-compile work while
growing Brotli q11 WASM bytes +9.5% in
[Web perf baseline](../../../../docs/engineering/web-performance-baseline.md)).

**Change amplification / blast radius:** forecast which callers, HTTP/RPC/event
contracts, SQL migrations, fixtures, build/WASM targets, test lanes and owners change together for
a foreseeable delta. Prefer hiding a volatile decision inside one owner (Parnas 1972, information
hiding); compare predicted blast radius against actual touched owners when verified.

## Estimation and cost boundaries

Quantify only when runtime, build, storage or bundle cost materially separates options; otherwise
stay qualitative and label unmeasured dimensions explicitly.

1. **Observed baseline:** pin SHA, target, profile, features, cache state (cold/warm), host and
   workload/corpus. Reuse Vink owners
   ([local resource budget](../../../../docs/engineering/local-resource-budget.md),
   [Web perf baseline](../../../../docs/engineering/web-performance-baseline.md),
   [scoped workflows](../../../../docs/engineering/scoped-workflows.md); `#497` when landed)
   instead of duplicating SRE handbooks.
2. **Assumptions, range & abstraction cost:** state workload assumptions and a range with
   confidence (or `non-numeric / unmeasured`). Avoid false precision, ungrounded percentages and
   effort hours from LOC. Weigh every new crate, service, trait, queue or cache on **build**,
   **runtime**, **maintenance** and **testing** costs.
3. **Smallest discriminating check:** name the cheapest measurement or authorized spike that could
   flip the choice; once run, compare **observed vs forecast** and retain unmeasured gaps.

Analytical limits:

- **Forecast error:** over a sample with a stated denominator, prefer **absolute error / MAE** and
  **interval coverage** (share of actuals inside range); avoid **MAPE** when actuals can be zero.
- **Little's Law (`L = λW`):** holds only for **mean** values in a **steady-state** system with an
  identical entry/exit boundary. Never substitute `p95`/`p99` for mean `W`, and never size DB pools
  or capacity from `L = λW` alone.
- **Epistemic labels:** distinguish observed Vink data, empirical studies, engineering heuristics
  and provisional Vink assumptions/proposals.

## Fitness functions and guards

Adapt Ford/Parsons/Kua (*Building Evolutionary Architectures*, atomic/holistic ×
triggered/continuous) and Lakos ch. 2 to Vink without adding a global runner, registry or
unapproved CI policy:

- **Hard invariant (enforceable):** authority-backed; requires a deterministic **oracle** and a
  **negative control** proving failure on violation.
- **Advisory signal:** structural metrics (`Ca/Ce/I`, `CCD`, closure), `cargo --timings`, WASM
  bytes or sampled RSS to guide investigation—never a composite score or silent merge gate.
- **Context-dependent principle:** information hiding, levelization, insulation, minimality.

Reuse existing Vink fitness owners before proposing a new guard:

| Invariant class | Existing Vink owner & guard | Negative control |
| --- | --- | --- |
| Cross-crate forbidden edges (`ARCH-*-DEPENDENCIES`) | [system-invariants.toml](../../../../docs/architecture/system-invariants.toml) (`verify static docs` / `repo`) | Rejects forbidden crate/alias; ignores longer own names |
| Web/Preview/WASM purity, API-only no-Leptos, `vink-web-auth`/`vink-intl`, routes & scripts | [web-preview-boundary.md](../../../../docs/engineering/web-preview-boundary.md) (`xtask/src/web_boundary.rs`, `verify static repo`) | Resolved `cargo tree` tests with injected crates |
| Intra-crate levels & SQL-free wire/outcome | Owner-local test (`services/vink-identity/src/lib.rs::levels`) | Edge-scanner sanity test (`the_check_sees_real_edges`); the `sqlx` name scan has none |
| Type-level boundaries | `compile_fail` doctest + lawful twin ([verification.md](../../vink-engineering/references/verification.md#select-evidence-by-the-claim)) | Twin prevents false pass from broken imports |
| Specs, decision pins, skills & UI tokens | `verify static docs`, `verify static tokens`, `cargo xtask decision validate` | Drift, broken-link and invalid-pin checks |
| Privacy, role fences, compatibility & concurrency (`INV-01..08`) | Real PostgreSQL tests (static table lints alone are not a DB fence), golden fixtures & Web scenarios ([verification.md](../../vink-engineering/references/verification.md#select-evidence-by-the-claim)) | Direct-SQL negatives, role-fence failures, refusal fixtures, races |

A genuinely new guard proposal must state authority, scope (atomic/holistic), cadence
(triggered/continuous), oracle, negative control, false-positive risk, cost and owner; CI/merge
policy changes require explicit owner approval.

## Background sources

Optional provenance (not preload): SEI ATAM (Kazman, Klein, Clements); John Lakos, *Large-Scale C++
Software Design* (1996, ch. 2–7); David L. Parnas (1972, information hiding); Neal Ford, Rebecca
Parsons & Patrick Kua, *Building Evolutionary Architectures*; Robert C. Martin (`Ca`/`Ce`/`I`);
Cargo Reference (`cargo tree`, `cargo --timings`); Agent Skills Specification (`agentskills.io`).
