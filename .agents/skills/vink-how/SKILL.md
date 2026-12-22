---
name: vink-how
description: Trace current Vink code to explain how a flow works, where a rule is enforced or what a test covers. Read-only; for the reason behind a design choice use vink-why.
---

# Vink how

Explain the mechanism that exists in this checkout. Source shows behavior; requirements and
architecture proposals describe intent.

## Trace one journey

1. Restate the question as one observable action and result, such as saving an edited draft while
   another tab saves first. Name the actor, entrypoint, starting state and the success or failure to
   explain. Stay on that journey instead of surveying the repository.
2. Pin branch/SHA and relevant local changes, then locate the entrypoint with `rg`. If names do not
   lead there, find its row in the [feature map](../../../docs/engineering/feature-map.md) and
   confirm it against source.
3. Follow calls and data, reading caller and callee at each boundary that affects the answer.
   For Web, separate server HTML, hydration and later browser requests; SSR public reads through
   `PublicReads` do not make an HTTP request back to the same server.
4. Identify where the guarantee lives: document validation, owner/version predicate, database
   constraint or UI state transition. A disabled button is not server authorization, and the local
   principal fixture is not production authentication.
5. Follow one relevant rejection or recovery path as well as success. For a save conflict, separate
   the stored version, the submitted version and the text still in the browser. For public reading,
   separate the publication snapshot from the working draft.

Stop when the question is answered. If the route or module is absent, explain the nearest
implemented seam and link the proposed requirement; do not invent a call chain.

| Only when the question involves | Open |
| --- | --- |
| HTTP status, error code or payload meaning | [API contract](../../../services/vink-app/contracts/http/v1/README.md) |
| Tokens, Tailwind or which stylesheet is served | [Tailwind foundation](../../../docs/engineering/tailwind-web-foundation.md) |
| The issue or spec that introduced the code | [Git history](../vink-git-workflow/references/history.md) |
| A result that reading cannot establish | [Verification guide](../vink-engineering/references/verification.md), then one focused check |

## Answer

Lead with what happens for the user, then the few boundaries that make it happen. Link exact files
or symbols. Add a short sequence diagram only when server/browser or asynchronous boundaries would
otherwise confuse. Keep these claims distinct:

- Source shows a path or guard exists.
- A named test asserts a behavior, but has not necessarily run in this session.
- A command ran on stated inputs and produced an observed result.
- A document proposes behavior the implementation does not yet provide.

End with any material unknown and the smallest check that would resolve it. An explanation request
alone does not authorize edits; if implementation was also requested, continue with
[vink-work-item](../vink-work-item/SKILL.md) without asking again.
