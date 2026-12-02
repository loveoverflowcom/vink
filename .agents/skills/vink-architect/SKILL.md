---
name: vink-architect
description: Design a substantial Vink change by comparing viable alternatives against current owners, product constraints and evidence, then define verifiable implementation slices. Use for architecture decisions or changes spanning boundaries; small fixes belong directly to vink-work-item.
---

# Vink architect

Produce a design that answers a concrete product or engineering question. Begin with
[AGENTS.md](../../../AGENTS.md), relevant [requirements](../../../docs/product/requirements.md),
[decisions](../../../docs/architecture/decision-log.md), and actual code located through the
[development guide](../../../docs/engineering/README.md). Read
[vink-how](../vink-how/SKILL.md) or [vink-why](../vink-why/SKILL.md) only when the mechanism or
past rationale is unclear. Resolve affected migrated decisions from the
[TOML registry](../../../docs/decisions/README.md) before treating a choice as settled. Do not make
every task run a fixed discovery ceremony.

## Frame the choice through usage

Choose the execution host and trace product authority, normal dependencies and shipped assets.
See the [Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md).

Describe the intended experience, caller or API usage first, including an important failure
case. Turn vague feedback into an observable problem before accepting its suggested fix.
For an API or library seam, a short proposed usage example or contract sketch can reveal the
design more clearly than a long component list; label it proposed and use the existing owner.
Do not publish invented endpoints as an implemented contract. For a new credential, surface or
privileged caller, follow the worked sequence in [caller-first contract](references/caller-first-contract.md):
caller and refused case → contract → owner and check → smallest implementation.

Identify the few decisions this task actually needs: content ownership, commit boundary,
browser/server separation, identity source, recovery, or operational cost. Record assumptions
that remain provisional. Routine reversible implementation choices do not need a new approval;
an unresolved product choice such as auth authority, account recovery (`O-11`) or tombstone
purge policy (`O-08`) cannot be silently settled by a prototype. When an architectural tradeoff hinges on an
undecided product rule, use [vink-shape](../vink-shape/SKILL.md) to separate owner product
decisions from engineering choices; when recording a confirmed decision or updating specs/registries,
use [vink-specify](../vink-specify/SKILL.md). Continue independent work while a necessary choice is clarified.

Before moving a package, trace its public callers, reverse build edges and platform dependencies. A small wrapper can preserve a semantic composition. Compare compilation units separately from ownership using the [UI ownership contract](../../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ).

## Compare viable alternatives

Use the current implementation or smallest extension as the baseline. Compare alternatives
only where they differ materially; do not force multiple designs for an obvious local fix.
For each viable option, name:

- The user-visible result and which existing module owns each new responsibility.
- Data and authority crossing each boundary; atomic writes, version checks and recovery.
- Compatibility or migration work, operational burden, and how to back out safely.
- Evidence already available, the largest uncertainty and the smallest discriminating check.

Preserve Vink's boundaries: independent PostgreSQL data, pure domain rules, server-owned
identity, separate draft/revision/publication/curation, and no browser secrets. Discussion is
Vink-owned ([ADR](../../../docs/domains/discussion/ownership.md)); Discourse is a design
reference, never a runtime integration or second comment store. Read
[vink-publication](../vink-publication/SKILL.md) for lifecycle design and
[vink-behavior](../vink-behavior/SKILL.md) only when state/race analysis adds value.

When evidence can settle the choice and implementation experiments are authorized, use
[vink-prototype](../vink-prototype/SKILL.md). For design-only work, specify the experiment and
its deciding observation without implying it ran. Delegation is optional only when authorized
and available; this skill does not require subagents, multiple models, cloud machines or
worktrees. Keep proposed collaborators' ownership separate if parallel work is requested.

Repeated workarounds, duplicate business rules or casts that bypass domain types are reasons
to revisit the owner or representation. Treat them as evidence to investigate, not automatic
proof that the whole architecture must be replaced.

When the choice is about module, crate or package boundaries, exports or dependency direction,
judge it by the real dependency graph with [physical design](references/physical-design.md):
levelization, escalation/demotion, insulation, minimal public API, hierarchical tests and
measured physical cost. Prefer the smallest change that removes a named dependency over new
layers, crates or traits.

## Make the recommendation executable

Explain the preferred option through a concrete before/after flow, its principal tradeoff,
and what evidence would change the recommendation. Distinguish a provisional recommendation
from an explicit user decision. Update the owning decision record when recording a decision
is in scope; passing a check or merging a prototype alone does not make a D item Accepted.

Split larger work into independently reviewable slices with an owner, observable acceptance,
dependency order and the verification boundary from
[verification.md](../vink-engineering/references/verification.md). Name shared contract/file
ownership when slices overlap. For a multi-PR journey, name the parent if it exists, the person
or team responsible for integration, dependency order and final closure scenario. If exposing a
slice early is unsafe, use an existing rollout control that covers the affected endpoints, jobs
and data, or reorder the slices so the safe boundary lands first. Hiding a UI entry leaves direct
callers able to reach the backend. Include migration and recovery where the change needs them.

For a design request, return the recommendation, key evidence, open choices and slices. For a
request that includes implementation, continue via [vink-work-item](../vink-work-item/SKILL.md).
For a requested handoff, use [vink-prompt](../vink-prompt/SKILL.md). Planning alone does not
create PRs, launch agents or authorize external mutations.
