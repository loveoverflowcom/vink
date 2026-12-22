---
name: vink-architect
description: Compare viable designs for a Vink change that moves a boundary, contract, data owner or commit point, or slice a large change into verifiable PRs. Single-owner changes and fixes go straight to their own skill.
---

# Vink architect

Deliver a recommendation someone can act on: the preferred option, what it costs, what would change the
answer and the slices to build it.

## 1. Frame the question

Start from the real caller, its host and the main failure or refusal, before naming types or modules. Turn
vague feedback into an observable problem before accepting its fix. Find owners through the
[domain index](../../../docs/domains/README.md) and the code; check affected
[system invariants](../../../docs/architecture/requirements-and-evidence.md#inv-01) and run
`cargo xtask decision query <ID>` for each decision, keeping effective revisions apart from `OPEN`,
`DESIGN_PROPOSED` and `PENDING` heads.

Isolate only the decisions this task needs. Routine reversible choices need no approval. An open product
rule goes to [vink-shape](../vink-shape/SKILL.md); a prototype or benchmark never settles it. Continue the
independent parts.

If the change turns out to have one owner and moves no boundary, contract or invariant, stop here and make
the change.

## 2. Compare

Use the current code, or its smallest extension, as the baseline. Compare options only where they differ. A
workaround, duplicate rule or domain-bypassing cast is a signal to investigate, not proof of a rewrite. For
each viable option state:

- **Outcome and owner:** what the user sees, and one owner per responsibility.
- **Boundary and blast radius:** authority and data crossings, atomic commits, version or generation checks,
  compatibility, migration and backout, and which callers, contracts, schemas, tests and owners change
  together.
- **Cost:** build, runtime, maintenance and test cost of each new part. Qualitative unless measured.
- **Evidence:** verified facts, gaps, the smallest check that could flip the choice, and the existing guard
  that would keep the invariant.

Never invent numbers, SLOs, effort hours or composite scores.

## 3. Open a reference when the decision depends on it

| The decision depends on | Open |
| --- | --- |
| A new credential, surface or privileged caller | [Caller-first contract](references/caller-first-contract.md) |
| Splitting or moving a module, crate or package | [Physical design](references/physical-design.md) |
| A claim about coupling, closure or rebuild cost | [Dependency metrics](references/dependency-metrics.md) |
| Latency, memory, size or another quality attribute | [Quality scenarios](references/tradeoffs-and-fitness.md#quality-scenarios-and-tradeoffs) and [estimation](references/tradeoffs-and-fitness.md#estimation-and-cost-boundaries) |
| Whether an invariant needs a new guard | [Fitness functions](references/tradeoffs-and-fitness.md#fitness-functions-and-guards) |
| Product routes, Preview isolation or moving UI, formatting or policy code | [Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md) or [UI ownership](../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ) |
| Publication facts, or event order across actors | [vink-publication](../vink-publication/SKILL.md) or [vink-behavior](../vink-behavior/SKILL.md) |
| One assumption nobody has tested | [vink-prototype](../vink-prototype/SKILL.md) when experiments are authorized; otherwise specify the spike and say it did not run |

## 4. Recommend and slice

Show the before/after flow, main tradeoff, assumptions, unmeasured gaps and the evidence that would flip the
recommendation. A proposed contract is labeled proposed. A passing check or merged prototype never makes a
decision `Accepted`; a confirmed choice is recorded with [vink-specify](../vink-specify/SKILL.md).

Each slice is reviewable alone and names its owner, observable acceptance, dependency order, shared contract
owner, migration and recovery, and
[verification boundary](../vink-engineering/references/verification.md#select-evidence-by-the-claim). A
multi-PR journey also names its parent, integration owner and closing scenario. When early exposure is unsafe,
gate endpoints, jobs and data with an existing rollout control or land the safe boundary first; hiding the UI
leaves direct callers open.

A design request ends with recommendation, evidence, open choices and slices. Planning creates no PR, agent or
external change. When implementation is also requested, start the first slice with
[vink-work-item](../vink-work-item/SKILL.md).
