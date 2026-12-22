---
name: vink-behavior
description: Analyze Vink state transitions, permission or retry races whose event order matters, and write or review focused Quint models and their Rust replay. A local guard fix or a two-connection race test does not need it.
---

# Vink stateful behavior

Decide first whether a model can tell you something a test cannot. Most changes stop at the next table.

## Classify the change

Find the requirement on its [domain page](../../../docs/domains/README.md) and the real entrypoint in code.
Query decision IDs with `cargo xtask decision query <ID>`. An explicit user decision, a recorded rule, an
unsigned proposal and an implementation fact carry different authority; running a model settles none of
them.

| Situation | Action |
| --- | --- |
| Copy, layout or format; outcomes unchanged | State no semantic impact and stop |
| One guard or one known interleaving | Reproduce it with a unit or two-connection PostgreSQL test. No model |
| Code violates a selected requirement | Fix the code and keep the correct oracle |
| A model contradicts its requirement | Correct the model with cited evidence; do not rewrite the rule to bless the code |
| The user changes a requirement | Update its owner, then the affected model, tests and code in scope |
| Several actors, retries or late events interact and no scenario covers it | Add a focused scenario to the owning model, or a small model |
| The rule is undecided, or PRD and code conflict | Take that question to [vink-shape](../vink-shape/SKILL.md), record the answer with [vink-specify](../vink-specify/SKILL.md) and continue independent work |
| Review or prompt only | Report the classification and proposed delta |

## Find the owning model

Models live beside their owner in `services/vink-app/behavior/*`,
[Web read lifecycle](../../../apps/vink-web/behavior/README.md) and `packages/expressions/behavior`. Read the
owner's README for scope, invariants, vectors and gaps, and reuse its IDs. One policy has one model: do not
add copies for browser, worker and API.

- [Discussion, endorsement, admission, outbox](../../../services/vink-app/behavior/discussion/README.md),
  [publication and governance](../../../services/vink-app/behavior/publication/README.md),
  [collections](../../../services/vink-app/behavior/collections/README.md) and
  [reputation](../../../services/vink-app/behavior/reputation/README.md) replay production Rust.
- [Target models](../../../services/vink-app/behavior/target/README.md) have no replay and describe no
  implemented behavior. When code implements one, move it to its owner with a replay.

`cargo xtask verify discussion` runs all of these except expressions, which has
`cargo xtask verify expressions`. There is no generic behavior lane. `cargo xtask verify kani` checks single
decisions over a whole domain, not sequences or races. Take the Quint version from the owner's lockfile and
record it when unavailable.

## Write or change a model

Keep the state space small and aimed at one risk, such as a late evaluator result against an admin override.

- State finite actors, revisions, versions, failure points and assumptions. Model authorization as an
  explicit guard or assumption, not a trusted actor.
- Name each property and show a reachable state that exercises its antecedent. If publish is unreachable,
  a privacy property is vacuous.
- Prove sensitivity with a type-correct violation of the relevant guard. A syntax error or zero selected
  scenarios is not a negative control.
- Safety is not progress. Liveness needs scheduling, time and fairness assumptions and someone operating
  the queue; a boolean such as `hasHumanQueue` proves no response.
- Keep counterexamples with source, tool version, command, seed and bounds. Read the trace against the
  requirement before changing an expectation or the code.

## Tie it to the implementation

Replay calls the production decision with events and inputs, then compares exact outcomes. Feeding expected
states, or a second handwritten reducer, only compares two models. Label synthetic assumptions.

Locks, transactions and rendering keep their own PostgreSQL and browser tests. Report simulation, bounded
checking and implementation conformance separately with their limits. A `PASS` neither accepts a draft model
nor establishes runtime acceptance.
