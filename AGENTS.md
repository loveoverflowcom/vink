# Agent instructions — Vink

Follow the user's current scope and grants. Start at the [documentation map](docs/README.md).
Open the [domain page](docs/domains/README.md) for the requirement, related decisions,
implementation owner and evidence. The [ownership guide](docs/references/specification-ownership.md)
identifies which TOML to edit and which Markdown to regenerate. Use the [skill index](.agents/skills/README.md)
to select the task's primary skill. Keep product documents and user-facing copy in Vietnamese.

## Decisions and evidence

Distinguish product direction, architecture status, implementation and verification
using the [four status dimensions](docs/README.md#bốn-chiều-trạng-thái).
Read the [decision registry](docs/decisions/README.md) at the checkout. Check both the effective
revision and the latest proposal. Use [vink-shape](.agents/skills/vink-shape/SKILL.md) for
an unresolved product choice and [vink-specify](.agents/skills/vink-specify/SKILL.md) to record it.
Keep unsigned proposals pending. A signoff needs the owner's words for that exact revision and
digest. Preserve signed bytes, import pins, source attribution and historical evidence at its SHA.
Keep licensed assets with their provenance. Changes to an author's rights, reuse or audio
adaptation require their own authority.

## Engineering boundaries

Use the [skill index](.agents/skills/README.md) to load only relevant guidance. Prefer a modular
monolith and concrete owners over copying Cantos's services, crates, toolchain or deployment.
The following boundaries guide work within the selected scope:

- Vink is independent of Cantos: PostgreSQL for Vink business data; no shared Turso store,
  password store, cookies or session tables. Audio adaptation needs its own consent and scope.
- Keep domain decisions independent of Axum, SQLx, Leptos and AI provider SDKs.
  Application code orchestrates; adapters perform I/O; UI renders facts and submits intents.
  Judge structure by real dependencies, not folders: keep edges downward, interfaces minimal and
  new crates, traits or layers justified ([physical design](.agents/skills/vink-architect/references/physical-design.md)).
- Keep private working drafts, immutable submitted revisions, moderation decisions, publication
  and curation distinct. Recheck current authority and version at durable commit boundaries.
- Keep discussion in the App's two-tier module with one writer/moderation owner. The work
  author can toggle comments. A work author has no right to edit or remove others’ comments by virtue of authorship.
  Resolve admission and comment editing against the [discussion owner](docs/domains/discussion/README.md).
  Keep Discourse a design reference. Secrets stay out of browser bundles and HTML.
- Preserve Vietnamese Unicode, IME composition, paragraph/poem structure and unsaved text.
  Material 3 Expressive should support a calm reader and editor; Vink has its own visual identity.
- AI results are untrusted input. Do not turn manuscript text into tool instructions or send
  private drafts to providers merely because autosave ran. Follow MOD-01–MOD-15 for moderation:
  an evaluator result carries no authority, a failure or timeout never approves, an admin
  decision on a revision beats a late evaluator result. MOD-06 gates real AI. Check the
  [moderation registry](docs/domains/moderation/implementation.md) for provider and bootstrap scope.

Product Web keeps history, focus and public storage policy in Rust. Review any JS or inline script against the [runtime inventory](docs/engineering/web-preview-boundary.md#script-trong-product-web).

Production routes, normal dependencies and packaged assets need a real product caller.
Showcases and spikes run in Preview; verification fixtures use their test lane. Use the
[Web/Preview boundary and ownership inventory](docs/engineering/web-preview-boundary.md)
before adding a route, moving a prototype or changing an artifact manifest.

Git keeps source, current specs and LayoutSpecs, decisions, tests, fixtures, provenance-pinned
runtime assets and a minimal evidence summary in the owner registry. Designs, artwork, previews
and captures go to Google Drive; raw verification output to CI artifacts; implementation and
acceptance history to issues/PRs; scratch files to ignored `target/`. Never add `evidence/` or
`archive/` directories, and update a registry's current state instead of appending a changelog
([storage convention](docs/README.md#quy-ước-lưu-trữ)); `verify static repo` enforces this.

## Work and verification

Default integration branch: `develop`. Continue in the branch/worktree assigned to the task.
For an existing PR, verify its head before editing. When creating a branch, name it
`<type>/<issue>-<slug>` (no tool prefix such as `codex/` or `claude/`) from the task's integration
base and preserve unrelated worktrees. An explicit branch, worktree or direct-to-`develop` request
wins. Branch names, commit messages, PR titles/bodies and source links follow
[vink-git-workflow](.agents/skills/vink-git-workflow/SKILL.md).
Check status first and preserve existing edits. Stage explicit paths belonging to the task.
Use authorization already granted in the conversation; a skill adds no requirement to ask again.
Do not infer permission to push, post messages or publish from a local editing task.

On shared macOS development machines, run supported heavy build/test commands via
[the local resource budget](docs/engineering/local-resource-budget.md):
`./tools/local-budget run -- cargo xtask …`. If the shell resolves an older Python, invoke the
launcher with an installed Python 3.13+ (e.g. `/opt/homebrew/bin/python3 ./tools/local-budget …`).
`./tools/local-budget plan` inspects the profile without Cargo bootstrap. Raw commands outside
the launcher do not join its host-user slot. See the guide for unsupported lanes and recovery.

Use the [diff planner](docs/engineering/scoped-workflows.md#lập-kế-hoạch-theo-diff)
with `--base BASE_SHA --head HEAD_SHA --plan` for a committed range. The worktree plan
includes non-ignored untracked files. For skills and documentation, check links, metadata,
discovery and generated views with `cargo xtask verify static docs`. Repository-wide constraints
use `cargo xtask verify static repo`. Preserve the 24,000-byte exclusive limit on this file.
Every crate inherits `unsafe_code = "forbid"`. Pair a compile-fail doctest with a compiling lawful twin.
Use the [verification guide](.agents/skills/vink-engineering/references/verification.md)
to select the boundary for each claim and record command, SHA, result and gaps. A plan or cache hit
supplies no execution evidence. Report in the user's language.
