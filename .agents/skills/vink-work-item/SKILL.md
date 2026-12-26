---
name: vink-work-item
description: Implement a bounded Vink feature, refactor, issue, docs or tooling change, continue unfinished work, or execute a received VINK_PROMPT_INPUT_V1. A lone defect starts at vink-debug (unknown cause), vink-ui-fix or vink-logic-fix (located).
---

# Vink work item

## Define the result

State who takes the action, what they should observe and which failure the change must prevent, from
the user's request and any linked issue. Check status, branch and starting SHA in the assigned
worktree.

**Small, clear change.** For copy, a link, configuration or a one-owner edit with a known check, edit
the owner, read the diff, run the smallest check and report. A visible UI edit first states region,
before/after and check in one line. Skip the next section unless the change reaches another owner, a
contract or an undecided rule.

**Received prompt or continuation.** The fields are a handoff format, not an additional permission
source; the user's current grant and constraints govern. Re-read the actual branch, status and cited
sources. SNAPSHOT records the author's evidence, not a command to reset the checkout. Recheck decision
pins, keep the acceptance IDs, integration owner and dependencies, and continue independent work before
asking about a stale fact or decision that materially changes correctness. The target environment is
unknown until you inspect it.

When the user also requests issue tracking, follow [vink-github-issue](../vink-github-issue/SKILL.md)
at each verified milestone, on a blocker and before handoff.

## Change the owning module

Follow the entrypoint through its caller, module and existing assertions and confirm the behavior in
source; the [feature map](../../../docs/engineering/feature-map.md) finds an entrypoint that names do
not. Query the decisions the task depends on with `cargo xtask decision query <ID>` and record
[current and head](../../../docs/decisions/README.md#tra-cứu-theo-phạm-vi-công-việc) separately. Make
reversible implementation choices within scope.

Open a guide only when its row applies:

| The change | Open |
| --- | --- |
| Domain, API, PostgreSQL or worker code | [vink-engineering](../vink-engineering/SKILL.md) |
| Revisions, moderation, publishing or deletion | [vink-publication](../vink-publication/SKILL.md) |
| Leptos Web, or Compose Multiplatform mobile | [vink-leptos-web](../vink-leptos-web/SKILL.md) or [vink-cmp-mobile](../vink-cmp-mobile/SKILL.md) |
| HTTP or private RPC contract | [API contracts](../vink-engineering/references/api-contracts.md): keep surface isolation, provider/consumer fixtures and refusal cases synchronized before UI work |
| New credential, surface or privileged caller | [Caller-first contract](../vink-architect/references/caller-first-contract.md): start from the refused case |
| Includes a defect | [vink-debug](../vink-debug/SKILL.md) when the cause is unclear or a previous fix failed; otherwise [vink-ui-fix](../vink-ui-fix/SKILL.md) or [vink-logic-fix](../vink-logic-fix/SKILL.md). Keep the failing input and observed outcome as the reproducer |
| Needs a missing rule on authority, visibility or data meaning | [vink-shape](../vink-shape/SKILL.md) for that question; continue independent work |
| Alters documented behavior or reveals drift | [vink-specify](../vink-specify/SKILL.md) to update the owning record |

## Verify the result

Choose the smallest check that exercises the user's entrypoint and would catch the failure: real
PostgreSQL for transaction guarantees, a browser for editor or hydration behavior, static checks for
skill metadata and documentation links. Fix in-scope failures and check the final diff. When a
prerequisite is missing, run the independent checks and name the acceptance criterion still awaiting
evidence; a missing tool never becomes a PASS, and model, pure-code and integration results stay
separate. Selecting a boundary: [verification guide](../vink-engineering/references/verification.md).

Report the observable result, command, source SHA, boundary and material gaps once. For a requested
commit, push or PR, follow [vink-git-workflow](../vink-git-workflow/SKILL.md) within the authorization
already given.
