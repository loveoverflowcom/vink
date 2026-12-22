---
name: vink-prototype
description: Build a bounded Vink experiment that answers one concrete uncertainty, such as trying a library, comparing two implementations or running an S-01 to S-05 spike. Prototype evidence stays separate from feature acceptance.
---

# Vink prototype

Build the smallest experiment that can change a decision, then stop.

## 1. State what it decides

Before coding, write the uncertainty, the baseline, the variant, what success and failure look like, and when
to stop. One variant is enough when it answers the question. Use one representative Vietnamese text or
caller journey and one failure case that could sink the approach. List assumptions and substitutions.
Numeric thresholds come from the user or an owning requirement; otherwise label them provisional.

For a named spike, open its row in [spikes S-01 to S-05](references/spikes.md).

## 2. Build it at the existing seam

- Put it in Preview or an owner-local test fixture, never a product route. Read the
  [Web/Preview boundary](../../../docs/engineering/web-preview-boundary.md) before adding a route or asset.
- **Library or API:** start from a small usage example and the provider's own contract. Keep the dependency
  out of production manifests until a real caller needs it.
- **UI:** show a [LayoutSpec](../vink-layout-spec/SKILL.md) before UI code. A new screen without a chosen
  direction compares 2–3 structures; a chosen variant or small repair uses its short spec.
- **Backend:** open [vink-engineering](../vink-engineering/SKILL.md) only for the layer you touch.
- Extend the current app instead of scaffolding a second Vink. Add a local switch only when the comparison
  needs one, not a permanent flag platform.
- Use synthetic text and fixture identities. Private drafts are not provider test data. Do not weaken
  identity, privacy, validation or version guards to make a demo pass. New migrations follow the normal
  rules.

## 3. Observe

Exercise the boundary that decides the question: PostgreSQL for durability, a browser for hydration, a
pinned service for integration. A textarea, fake adapter or static UI validates only its own seam. Keep
variants on the same fixture, viewport and workload, and note what prevents a fair comparison. Open the
images behind a visual claim. When a run fails, test one concrete hypothesis before retrying.

Record command, input revision or diff, environment and observation together. A planned measurement is not a
result, and a missing boundary is `NOT_RUN` or `UNSUPPORTED`, never a fake success
([statuses](../vink-engineering/references/verification.md#results)).

## 4. Hand off the evidence

Stop when the question is answered or the next step needs new scope or access. Report the finding, how to
reproduce it, its limits, whether to keep, revise or drop the variant, and the smallest next step to
production with the guard or device coverage still missing. Finishing an experiment does not finish its
spike, accept an open decision, deploy or publish. Put requested durable notes in the owning document.

Remove only temporary files and processes the experiment created. Never reset or delete user changes to
restore a baseline. If implementation is already requested, continue within that scope.
