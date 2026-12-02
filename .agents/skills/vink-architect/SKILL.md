---
name: vink-architect
description: Design a substantial Vink change by comparing viable alternatives against current owners, product constraints, tradeoffs and evidence, then define verifiable implementation slices. Use for architecture decisions or changes spanning boundaries; small fixes belong directly to vink-work-item.
---

# Vink architect

Answer a concrete product or engineering question from [AGENTS.md](../../../AGENTS.md), owning specs
via the [domain index](../../../docs/domains/README.md),
[system invariants](../../../docs/architecture/system-invariants.toml) and actual code. Query
affected decisions with `cargo xtask decision query <ID>` to separate effective revisions from
`OPEN`, `DESIGN_PROPOSED` or `PENDING` heads. Keep this skill primary; open references or sibling
skills only by trigger instead of preloading monolithic docs.

## Scope proportionately

- **Small single-owner fix** (no boundary, contract, invariant or cross-owner blast-radius shift):
  skip scenarios, metrics and multi-option ceremony; go straight to
  [vink-work-item](../vink-work-item/SKILL.md).
- **Material boundary or ownership choice** (default): compare baseline and viable options
  qualitatively against owners, invariants, tradeoffs and blast radius.
- **Cost- or performance-differentiated choice**: add an observed baseline, workload/scope
  assumptions, explicit range or unmeasured gap and the smallest discriminating check—never fake
  numbers, invented SLOs, LOC-to-hours estimates or a full ATAM workshop.
- **Unresolved decisive assumption** (when experiments are authorized): state the deciding
  observation and stop rule, then run a bounded spike via [vink-prototype](../vink-prototype/SKILL.md);
  for design-only work, specify the spike without implying it ran.

## Frame usage and owners

Start from the real caller, execution host and primary failure or denial case before naming types
or modules; turn vague feedback into an observable problem before accepting its fix. Sketch a
labeled proposed contract for API/library seams without publishing invented endpoints as
implemented. Isolate only the decisions this task needs (ownership, commit boundary,
browser/server split, identity, recovery, cost) and record provisional assumptions. Routine
reversible choices need no new approval; unresolved product rules (`O-11`, `O-08`, auth authority)
cannot be settled silently by a prototype or benchmark. Continue independent work while product
rules are clarified.

## Compare viable alternatives

Use current code or its smallest extension as baseline. Compare options only where they differ
materially; treat repeated workarounds, duplicate rules or domain-bypassing casts as signals to
investigate, not automatic proof to rewrite. For each viable option, state:

- **Outcome & ownership:** user-visible result, existing owner per responsibility and quality
  driver (brief scenario only when quality attributes govern the choice).
- **Boundary & blast radius:** authority/data crossings, atomic commits, version/generation checks,
  compatibility, migration/backout and predicted change amplification (callers, contracts, schemas,
  events, builds, tests, owners).
- **Tradeoffs & cost:** sensitivity/tradeoff points, abstraction cost (build, runtime, maintenance,
  tests), assumptions and uncertainty (qualitative when unmeasured).
- **Evidence & guards:** verified facts vs gaps, flipping evidence, smallest discriminating check
  and authority-backed invariants reusing existing guards (never arbitrary targets or composite scores).

## Load deeper references by trigger

| Decision touches or raises uncertainty in | Open on demand |
| --- | --- |
| New credential, surface or privileged caller | [Caller-first contract](references/caller-first-contract.md) |
| Module/crate splits or package moves, exports, dependency/build metrics or rebuilds | [Physical design](references/physical-design.md) · [Measuring](references/physical-design.md#measuring) |
| Product routes, Preview isolation or UI/formatting/policy moves | [Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md) · [UI ownership](../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ) |
| Quality scenarios, sensitivity/tradeoff points or blast radius | [Quality scenarios and tradeoffs](references/tradeoffs-and-fitness.md#quality-scenarios-and-tradeoffs) |
| Cost/perf forecasts, abstraction cost, uncertainty or Little's Law | [Estimation and cost boundaries](references/tradeoffs-and-fitness.md#estimation-and-cost-boundaries) |
| Enforcing invariants vs advisory metrics and Vink guards | [Fitness functions and guards](references/tradeoffs-and-fitness.md#fitness-functions-and-guards) |
| Unclear current flow or historical rationale | [vink-how](../vink-how/SKILL.md) or [vink-why](../vink-why/SKILL.md) |
| Undecided product rule or confirmed spec/decision update | [vink-shape](../vink-shape/SKILL.md) or [vink-specify](../vink-specify/SKILL.md) |
| Publication lifecycle or state/concurrency races | [vink-publication](../vink-publication/SKILL.md) or [vink-behavior](../vink-behavior/SKILL.md) |

## Make the recommendation executable

Present the preferred option via a before/after flow, principal tradeoff, assumptions, unmeasured
gaps and what evidence would flip the recommendation. Keep provisional recommendations separate
from confirmed decisions and update the owning record when in scope; passing a check or merging a
prototype never makes a decision `Accepted`.

Split larger work into independently reviewable slices with owner, observable acceptance,
dependency order, shared contract/file owner, migration/recovery and verification boundary
([verification.md](../vink-engineering/references/verification.md)). For multi-PR journeys, name
parent, integration owner and closure scenario. When early exposure is unsafe, gate endpoints, jobs
and data via an existing rollout control or land the safe boundary first—hiding UI leaves direct
backend callers open. Delegation is optional only when authorized (keep ownership disjoint). Return
recommendation, evidence, open choices and slices for design requests; continue via
[vink-work-item](../vink-work-item/SKILL.md) to implement or [vink-prompt](../vink-prompt/SKILL.md)
for handoff. Planning alone never creates PRs, launches agents or authorizes external mutations.
