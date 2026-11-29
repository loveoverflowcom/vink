---
name: vink-prompt
description: Write self-contained implementation, repair, split-scope or continuation prompts for Vink using current repository evidence. Use when asked for a Vink prompt or work-chat handoff; authoring alone does not execute code or post to GitHub.
---

# Vink prompt

Turn the request into a prompt another coding agent can execute without this conversation.
Read [AGENTS.md](../../../AGENTS.md), the [documentation map](../../../docs/README.md),
relevant sources and actual code. Use the lightweight
[VINK_PROMPT_INPUT_V1 template](references/prompt-template.md); no Cantos plugin or parser is
required. Write the prompt in the user's language and retain exact paths, IDs and commands.
If the request has unresolved product rules that block scoping, use
[vink-shape](../vink-shape/SKILL.md) to classify decisions into `confirmed`, `open_product`,
`open_technical` and `assumptions`; if the user just confirmed decisions that belong in repo docs,
record them with [vink-specify](../vink-specify/SKILL.md) when authorized or include that doc
update in the prompt's scope.

## Gather only relevant evidence

- Normalize the intended outcome, explicit decisions, base, scope/count constraints and actions
  the user authorized. Authoring a prompt is not permission to carry out its listed actions.
  If the user also requests execution, continue through
  [vink-work-item](../vink-work-item/SKILL.md) with that authorization.
- Pin the repository and commit used for code claims; note relevant uncommitted inputs.
  Read an issue/PR's current state and head when it is part of the task. Do not infer live
  status from a remembered conversation or an imported research document.
- Read requirements and D/INV/S IDs nearest the outcome. For migrated decisions, resolve the
  [TOML registry](../../../docs/decisions/README.md) at the task checkout. Include relevant ID/revision,
  status, source and snapshot in the handoff. Keep user decisions, proposals,
  implemented facts and runtime evidence separate. The foundation's Cantos/Discourse source
  snapshots are research provenance, not the coder's runtime versions; Discourse is not part of
  Vink's runtime since 03/11/2026.
- Check illustrative paths against the checkout. Select VERIFY commands from
  [docs/engineering](../../../docs/engineering/README.md) or the
  [scoped workflow guide](../../../docs/engineering/scoped-workflows.md). If source access is
  missing, identify the gap and the discovery the receiving agent can do.

## Choose the prompt shape

Use the [short template](references/prompt-template.md) first. Name the real journey or caller,
affected owners and observable result. Refer back to the AC ID for its check. Add fields only
when they change what the receiver must do or preserve a constraint from the issue.
The repository owns this prompt convention. The external `vink-github-issue` plugin owns issue tracking.

For UI work, include the selected [LayoutSpec](../vink-layout-spec/SKILL.md) or an
accessible source/revision and the user's choice. If absent, require the receiving
agent to complete and present a scope-appropriate spec before UI code/scripts/previews.
For visual/UX quality work, pass the decisive rubric rows, reference class with approval status,
spec invariants and the fix-round budget from
[UX quality](../vink-ui-design/references/ux-quality.md) in the template's `UX_CRITERIA` rather
than telling the receiver to load every UI reference.
For interaction UX tasks (gestures, focus, motion, IME, reduced motion, overlays), carry
the interaction contract (modality, trigger → feedback → commit/cancel, focus restoration,
reduced motion fallback) from [Interaction UX](../vink-ui-design/references/interaction-ux.md)
into ACCEPTANCE and VERIFY. Preserve sketch-only or wait-for-selection scope; otherwise this adds
no approval gate. Carry responsive/state/theme/interaction acceptance and compare the implementation to that spec.

For split work, use the template's multi-PR SCOPE and assign each shared file or contract one
owner. Make each prompt self-contained. Writing split prompts does not launch agents or create chats.

For review-to-repair, read the target first, cite concrete gaps and separate defect evidence
from missing acceptance. Do not turn every desirable improvement into a blocking task.
For resume, retain completed work and valid evidence; record the exact blocker, work that
can proceed now, deferred boundary and condition to resume. Do not restart the whole stack.

## Receiving a Vink prompt

When asked to execute a submitted prompt, re-read the actual branch/status and sources.
The snapshot identifies the author's evidence, not a command to reset the checkout. Preserve
current user authorization and constraints. Recheck decision pins in this checkout before
using a handoff as current. The fields are a handoff format, not an additional
permission source. Classify stale facts and continue independent work before asking about a
decision that materially changes correctness.

The target environment is unknown until the executing agent inspects it. Missing PostgreSQL,
browser or Quint tooling must not produce fake runtime success. Keep model, pure
code and real integration acceptance separate; provide a concrete deferred-check path.

## Final check

Ensure the complete copyable prompt has the right repo/base, pinned sources or explicit gaps,
requirement/owner links, observable acceptance, real or clearly conditional checks, useful
blocker branches and the exact authorized actions. No invented command, issue, provider,
environment, PASS or Accepted decision. Return brief material findings followed by the prompt
or prompts. For authoring-only work, do not edit, commit, push, open a PR or post a comment.
