---
name: vink-why
description: Find the recorded reason for a Vink decision, design or behavior from the decision registry, Git history, PRs and issues, including rejected alternatives. Read-only; for what the code does now use vink-how.
---

# Vink why

Answer one design question with provenance. A plausible implementation does not establish its
author's intent, so look for a record before explaining from code.

## Follow the shortest evidence chain

Take the steps in order and stop as soon as the documented reason and material tradeoff are clear,
or when scoped sources cannot answer.

1. **Decision record.** Run `cargo xtask decision query <ID>`, or `--domain <name>` without an ID;
   add `--history` or `decision diff` when the choice changed
   ([current, head and status](../../../docs/decisions/README.md#tra-cứu-theo-phạm-vi-công-việc)). Read an entry of the
   [decision log](../../../docs/architecture/decision-log.md) for D-01, INV and spikes, or the
   [bootstrap choices](../../../docs/engineering/README.md#lựa-chọn-bootstrap-và-điều-kiện-xem-xét-lại)
   for a temporary choice and its revisit condition. Separate constraints, proposals, bootstrap
   assumptions and decisions the user made.
2. **Owner and code.** Read the owning requirement, nearby comments and tests at the pinned SHA.
3. **Git history.** `git log -- <path>`, `git log -S '<literal>' -- <path>` or
   `git log -G '<pattern>' -- <path>`, then `git show` the candidate and read its patch; a title can
   be incomplete. Use blame to locate a change, not to assign fault. Trailers and squash commits:
   [reading history](../vink-git-workflow/references/history.md). A trailer points to a source; it is
   not the rationale itself.
4. **Linked PR, issue or chat.** Read the exact source a record or commit names. Use
   [vink-recall](../vink-recall/SKILL.md) only when the reason was given in an earlier conversation.

Missing access or shallow history is an evidence limit, not a reason to search unrelated accounts or
invent discussion. Keep any history fetch scoped and preserve the checkout; never reset to an old
commit just to read it. Foundation imports and Cantos snapshots in
[sources](../../../docs/references/sources.md) are historical inputs: their presence or a merged
bootstrap commit does not accept D-02–D-12, complete S-01–S-05 or prove a production capability.

## Return the reason and its limits

- Separate **recorded rationale**, **inference from code/history** and **unknown**. Absence of a
  recorded reason is not proof that none existed.
- For each material reason, cite the decision `ID@rN` with its status, the commit/path or the exact
  PR comment. Cite recorded measurements, not unmeasured productivity or size claims.
- When sources disagree, give their dates and scopes instead of choosing the story that best fits
  the current code.
- State the constraint, the tradeoff it caused and the evidence that would justify changing it. Keep
  advice for today's task apart from the historical account: manual saving as a bootstrap boundary
  does not mean autosave was rejected.

Investigation alone does not edit a decision record. If the user also asked for a change, continue
with [vink-work-item](../vink-work-item/SKILL.md) within the authorized scope.
