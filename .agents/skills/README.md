# Vink agent skills

Runtimes already load every skill's description. When one clearly matches, open it and skip this
page. Otherwise pick **one** primary skill below. Open another only when its stated condition
occurs in the task: links inside a skill are conditional, never a reading list. Hand-offs go
forward with the facts already found; do not reopen a skill read earlier in the task.

A small, clear change (copy, link, one-owner fix) needs its primary skill and the smallest check,
with no shaping, specification or architecture step.

## Choose by intent

| Asked to | Primary skill |
| --- | --- |
| **Understand, read-only** | |
| Explain what the current code does | [vink-how](vink-how/SKILL.md) |
| Explain why it was designed that way | [vink-why](vink-why/SKILL.md) |
| Recover something said or left unfinished in an earlier chat | [vink-recall](vink-recall/SKILL.md) |
| **Decide and specify** | |
| Settle a product rule that has no decision yet | [vink-shape](vink-shape/SKILL.md) |
| Record a settled decision, write a spec, reconcile document and code | [vink-specify](vink-specify/SKILL.md) |
| Compare architecture options or slice a large change | [vink-architect](vink-architect/SKILL.md) |
| Run an experiment that resolves an uncertainty | [vink-prototype](vink-prototype/SKILL.md) |
| **Change the repository** | |
| Build a feature, refactor, docs or tooling change; do an issue; continue a PR; execute a received prompt | [vink-work-item](vink-work-item/SKILL.md) |
| Find the cause of an unexplained, recurring or intermittent defect | [vink-debug](vink-debug/SKILL.md) |
| Fix a located defect in a rule, API, persistence or worker | [vink-logic-fix](vink-logic-fix/SKILL.md) |
| Fix a located defect in layout, copy, focus, input or displayed state | [vink-ui-fix](vink-ui-fix/SKILL.md) |
| **Review and hand off** | |
| Review a diff, PR, commit range or working tree | [vink-code-review](vink-code-review/SKILL.md) |
| Draft, log or amend a GitHub issue, check acceptance or update progress | [vink-github-issue](vink-github-issue/SKILL.md) |
| Only name a branch, commit, push or open/update a PR | [vink-git-workflow](vink-git-workflow/SKILL.md) |
| Write a prompt for another agent or chat | [vink-prompt](vink-prompt/SKILL.md) |
| Refresh the feature map or verification workflow | [vink-maintain-verification](vink-maintain-verification/SKILL.md) |
| **Design and inspect UI** | |
| Design a screen or flow | [vink-ui-design](vink-ui-design/SKILL.md) |
| Describe or compare layouts before UI code | [vink-layout-spec](vink-layout-spec/SKILL.md) |
| Audit a screenshot, component or live page | [vink-ui-inspector](vink-ui-inspector/SKILL.md) |
| Capture the running UI as a reproducible bundle | [vink-ui-capture](vink-ui-capture/SKILL.md) |
| Upload that bundle to Google Drive | [vink-ui-evidence-drive](vink-ui-evidence-drive/SKILL.md) |
| **Area guides, opened when the change touches the area** | |
| Domain rules, Axum API, PostgreSQL, discussion, workers | [vink-engineering](vink-engineering/SKILL.md) |
| Revisions, moderation, publish intent, pointers, deletion | [vink-publication](vink-publication/SKILL.md) |
| State transitions, permission races, Quint models | [vink-behavior](vink-behavior/SKILL.md) |
| Leptos routes, components, browser state, editor | [vink-leptos-web](vink-leptos-web/SKILL.md) |
| Kotlin and Compose Multiplatform mobile | [vink-cmp-mobile](vink-cmp-mobile/SKILL.md) |

## When two seem to fit

- **how / why / recall:** the answer is in current code / in a decision, commit or PR / in an
  earlier conversation.
- **shape / specify:** has the product owner answered? No, shape. Yes, specify.
- **prompt / github-issue / work-item:** the deliverable is a standalone prompt / an issue or its
  progress report / a change in this checkout.
- **code-review / debug / fix:** judge a diff / explain a symptom / repair a known owner with a
  failing case. Authorized fixes to review findings stay in the review.
- **git-workflow / work-item:** work-item owns the change and opens git-workflow when a branch,
  commit or PR is due.

## Add or change a skill

`.agents/skills/<name>/` is the source for every runtime. Each skill needs a single-line,
YAML-safe `description` (quote it when it contains `: `), `agents/openai.yaml`, the symlink
`.claude/skills/<name>` → `../../.agents/skills/<name>` and a row above. Label links with the
portable name. Run `cargo xtask verify static docs`.

| Runtime | Project rules | Discovers skills from | Invoke |
| --- | --- | --- | --- |
| Codex | `AGENTS.md` | `.agents/skills/` and `agents/openai.yaml` | `$vink-<name>` |
| Claude Code | `CLAUDE.md` → `AGENTS.md` | `.claude/skills/` symlinks | `/vink-<name>` |
| [Gemini CLI](https://geminicli.com/docs/cli/skills/) | `GEMINI.md` → `AGENTS.md` | `.agents/skills/` in a trusted workspace; check with `gemini skills list` | By name |
| [Antigravity](https://antigravity.google/docs/skills/) | `AGENTS.md`, under 24,000 bytes | `.agents/skills/` | By name or `/vink-<name>` |
