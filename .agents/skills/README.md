# Vink agent skills

Start with [AGENTS.md](../../AGENTS.md) and the [documentation map](../../docs/README.md).
Pick one primary skill for the task; load a second only when the slice crosses its boundary.
Do not run a full discovery ceremony for a small, clear change.

## Runtime discovery

The skill source of truth lives in `.agents/skills/<name>/SKILL.md` (with `agents/openai.yaml`
metadata for Codex and `.claude/skills/<name>` symlinks for Claude Code). The agent runtimes
supported by this repository read the same canonical instructions:

| Runtime | Project rules | Skill discovery | Explicit invocation |
| --- | --- | --- | --- |
| **Codex** | `AGENTS.md` | `.agents/skills/<name>/SKILL.md` + `agents/openai.yaml` | `$vink-<name>` (e.g. `$vink-shape`, `$vink-work-item`) |
| **Claude Code** | `CLAUDE.md` (`@AGENTS.md`) | `.claude/skills/<name>` symlink → `../../.agents/skills/<name>` | `/vink-<name>` (e.g. `/vink-shape`, `/vink-work-item`) |
| **Gemini CLI** | `GEMINI.md` (`@AGENTS.md`) | Workspace alias `.agents/skills/<name>/SKILL.md` in a trusted workspace | Mention the skill by name. Check discovery with `gemini skills list`. [Gemini CLI skills](https://geminicli.com/docs/cli/skills/) |
| **Antigravity** | `AGENTS.md` (must stay `< 24,000` bytes so `<user_rules>` never truncates) | `.agents/skills/<name>/SKILL.md` (single-line YAML-safe `description:`) | Mention the skill name or use `/vink-<name>` in the app or CLI. [Antigravity skills](https://antigravity.google/docs/skills/) |

In `SKILL.md`, link another skill by its portable name and relative path, e.g.
[vink-work-item](vink-work-item/SKILL.md). Quote a single-line YAML description containing
`: `. Use the browser, image viewer and GitHub tools exposed by the current host for authorized
actions. Branch selection and macOS launcher setup are in [AGENTS.md](../../AGENTS.md#work-and-verification);
branch names, commits and PRs follow [vink-git-workflow](vink-git-workflow/SKILL.md).

For work crossing UI, parsing/formatting and feature policy, use the [owner map](../../packages/ui-system/README.md#ranh-giới-ui-định-dạng-và-nghiệp-vụ).

## Choose the right skill

| Task | Skill |
| --- | --- |
| Clarify feature scope, detect open product rules in `O-01..O-19`, classify product vs technical choices and ask the owner | [vink-shape](vink-shape/SKILL.md) |
| Turn confirmed decisions into domain/UX/data specs, update owning docs (`docs/product/`, `docs/domains/`, `docs/architecture/`, `docs/engineering/`) and reconcile doc/code drift | [vink-specify](vink-specify/SKILL.md) |
| Deliver a bounded feature, issue or continuation | [vink-work-item](vink-work-item/SKILL.md) |
| Investigate a recurring, intermittent or unexplained defect across owners | [vink-debug](vink-debug/SKILL.md) |
| Repair a localized rule, API, persistence or worker defect and verify the caller | [vink-logic-fix](vink-logic-fix/SKILL.md) |
| Write or execute a self-contained Vink prompt for another coding chat | [vink-prompt](vink-prompt/SKILL.md) |
| Explain how an existing Vink flow works in code | [vink-how](vink-how/SKILL.md) |
| Investigate why a design or behavior was chosen | [vink-why](vink-why/SKILL.md) |
| Recover context from earlier chats or handoffs | [vink-recall](vink-recall/SKILL.md) |
| Compare architecture options and slice a large change | [vink-architect](vink-architect/SKILL.md) |
| Run a bounded spike or compare competing implementations | [vink-prototype](vink-prototype/SKILL.md) |
| Domain, Axum API, PostgreSQL, discussion module, worker and verification | [vink-engineering](vink-engineering/SKILL.md) |
| Revisions, audiences, moderation, publish intent, pointers and tombstone deletion | [vink-publication](vink-publication/SKILL.md) |
| Leptos standalone CSR or SSR/hydration, routes, browser state and JS editor | [vink-leptos-web](vink-leptos-web/SKILL.md) |
| Product mobile in [apps/vink-mobile](../../apps/vink-mobile/AGENTS.md) (`:core` Reader model, state, tickets, `:shared` Wire, HTTP, runtime and UI), Kotlin Compose Multiplatform `:ui`/`:patterns`, gestures, insets, focus, dependency evaluation, Android/iOS diagnostic hosts and Desktop previews | [vink-cmp-mobile](vink-cmp-mobile/SKILL.md) |
| Expressive M3 UX, interaction design (gesture/motion/focus/IME/reduced-motion), tokens, Vietnamese typography and accessibility | [vink-ui-design](vink-ui-design/SKILL.md) |
| Describe and compare UI layout and interaction structure before generating or editing UI | [vink-layout-spec](vink-layout-spec/SKILL.md) |
| Capture a reproducible UI/UX implementation snapshot and coverage report from a checkout | [vink-ui-capture](vink-ui-capture/SKILL.md) |
| Upload a captured UI evidence bundle to Google Drive and update the review index | [vink-ui-evidence-drive](vink-ui-evidence-drive/SKILL.md) |
| Component-by-component UI/UX and interaction audit from screenshots, source or a permitted live page | [vink-ui-inspector](vink-ui-inspector/SKILL.md) |
| Repair a scoped UI or interaction defect, or prepare an implementation handoff from findings/designs | [vink-ui-fix](vink-ui-fix/SKILL.md) |
| State-transition/race impact and focused Quint models | [vink-behavior](vink-behavior/SKILL.md) |
| Refresh the feature map or verification workflow | [vink-maintain-verification](vink-maintain-verification/SKILL.md) |
| Review a PR, commit range, patch or local diff | [vink-code-review](vink-code-review/SKILL.md) |
| Name a branch, write a commit or PR title/body, link sources, or read history for the issue/decision behind a change | [vink-git-workflow](vink-git-workflow/SKILL.md) |

## Khi công việc đi qua nhiều owner

Với lỗi chưa rõ nguyên nhân, bắt đầu ở `vink-debug`. Khi đã có ca tái hiện và biết nơi sửa, đi thẳng tới `vink-ui-fix` hoặc `vink-logic-fix` và kiểm lại cùng ca đó. Khi thay đổi quyền, trạng thái hay ý nghĩa dữ liệu mà quy tắc còn mở, dùng `vink-shape`. Khi có quyết định của chủ sản phẩm, dùng `vink-specify` để cập nhật [đúng nguồn](../../docs/references/specification-ownership.md). Ghi current, head và bằng chứng theo SHA khi bàn giao.

Với tương tác mới, dùng [hướng dẫn interaction](vink-ui-design/references/interaction-ux.md) và [LayoutSpec](vink-layout-spec/SKILL.md) trước khi sang renderer. [Quy trình chất lượng UX](vink-ui-design/references/ux-quality.md) sở hữu phân vai, mốc tham chiếu, ngân sách vòng sửa và bảng năm chiều. [Quy trình đánh giá thư viện CMP](vink-cmp-mobile/references/dependency-evaluation.md) áp dụng khi đổi dependency.
