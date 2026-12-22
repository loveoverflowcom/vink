---
name: vink-prompt
description: Write a self-contained Vink implementation, repair, split-scope or continuation prompt for another agent or chat. The deliverable is text only; to carry out a received VINK_PROMPT_INPUT_V1 use vink-work-item.
---

# Vink prompt

Turn the request into a prompt another coding agent can execute without this conversation. Write it
in the user's language and keep exact paths, IDs and commands. Authoring a prompt is not permission
to carry out its listed actions: do not edit, commit, push, open a PR or post a comment for
authoring-only work. If the user also asked for execution, continue through
[vink-work-item](../vink-work-item/SKILL.md) with that authorization.

## Gather only what the receiver needs

- Normalize the intended outcome, explicit decisions, base, scope/count constraints and the actions
  the user authorized.
- Pin the repository and commit used for code claims and note relevant uncommitted inputs. Read the
  current state and head of an issue/PR that is part of the task; do not infer live status from a
  remembered conversation or an imported research document.
- Read the requirement and decision nearest the outcome with `cargo xtask decision query <ID>` and
  carry [ID/revision, status, source and snapshot](../../../docs/decisions/README.md#tra-cứu-theo-phạm-vi-công-việc). Keep user decisions, proposals, implemented facts and
  runtime evidence separate. Cantos/Discourse snapshots are research provenance, not the receiver's
  runtime versions.
- Check illustrative paths against the checkout. Select VERIFY commands from the
  [scoped workflow guide](../../../docs/engineering/scoped-workflows.md). If source access is missing,
  name the gap and the discovery the receiver can do.
- List an undecided product rule under `open_product`. Use [vink-shape](../vink-shape/SKILL.md) only
  when it blocks scoping. Put a confirmed decision that still needs recording in the prompt's scope.

## Size the prompt

Use the [VINK_PROMPT_INPUT_V1 template](references/prompt-template.md) and its short form first. Name
the real journey or caller, affected owners and observable result. Add a field only when it changes
what the receiver must do or preserves a constraint from the issue. The template covers these
extensions:

- **Split work:** assign each shared file or contract one owner and make every prompt self-contained.
  Writing split prompts does not launch agents or create chats.
- **UI work:** carry the selected LayoutSpec and the decisive UX criteria instead of telling the
  receiver to load every UI reference.
- **Review to repair:** read the target first, cite concrete gaps and separate defect evidence from
  missing acceptance. Do not turn every desirable improvement into a blocking task.
- **Resume:** keep completed work and valid evidence; record the exact blocker, work that can proceed
  now, the deferred boundary and the condition to resume. Do not restart the whole stack.

## Final check

The copyable prompt has the right repo/base, pinned sources or explicit gaps, owner links, observable
acceptance, real or clearly conditional checks, useful blocker branches and the exact authorized
actions. It contains no invented command, issue, provider, environment, PASS or Accepted decision.
Return brief material findings, then the prompt or prompts.
