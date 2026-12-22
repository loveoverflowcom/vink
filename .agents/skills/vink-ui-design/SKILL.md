---
name: vink-ui-design
description: Design or redesign a Vink screen, flow or component whose layout, look or copy is still open, from sketches to a chosen spec. Code for a chosen design starts at vink-leptos-web or vink-cmp-mobile, a located defect at vink-ui-fix, a review at vink-ui-inspector.
---

# Vink UI design

Owns the design choice: who the screen serves, what it emphasizes, how it reads. The
[LayoutSpec](../vink-layout-spec/SKILL.md) convention owns how a layout is written down and the renderer
skill owns code. An audit-only request observes and reports; it creates no new design.

## Pick the path

| Request | Do | Stop or continue |
| --- | --- | --- |
| Sketch or options only | The requested number of directions, each with the same inputs and the same hard state | Stop at the sketches; wait for a selection only when asked |
| New screen or substantial redesign, no direction chosen | Compare 2–3 different structures, recommend one, detail its spec | Continue into the prototype or code already authorized |
| Direction already chosen | Keep it and fill only what its spec is missing | Do not reopen the comparison |
| “Make it look better” | Compare hierarchy, spacing, tokens and states at one viewport; keep what every action means | A new behavior is a product question, not styling |
| Small change with no open design choice | One short regional spec | Repair or renderer skill does the edit |

Before the first UI code edit, generation script or preview call, publish the spec in a progress message or
linked document. This adds no approval gate: continue when the work is authorized. The spec also owns later
structural and CTA changes, so explain and update it before changing the UI again.

## Look up what this screen needs

Start from the surface's current spec in the
[LayoutSpec list](../../../docs/design-system/README.md#layoutspec-hiện-hành-theo-bề-mặt) and its requirement
in the [domain map](../../../docs/domains/README.md). Check a decision with
`cargo xtask decision query <ID>`. Open the rest only when the row applies.

| The design needs | Open |
| --- | --- |
| Roles, state names, sample text, viewports for a surface | [Surfaces and states](references/surfaces-and-states.md) |
| Color, type, shape, copy or component states | [Design system](references/design-system.md) |
| Gesture, motion, focus, IME, overlay or scroll behavior | The matching section of [interaction UX](references/interaction-ux.md) |
| Criteria for reviewing the result, or the standing of a visual reference | The matching rows of [UX quality](references/ux-quality.md) |
| An existing component or its code owner | [Source map](references/source-map.md) |
| What a publication state means | [vink-publication](../vink-publication/SKILL.md) |
| A product rule, authority or state nobody has decided | [vink-shape](../vink-shape/SKILL.md) for that question |
| A settled design that changes a documented UX or state contract | [vink-specify](../vink-specify/SKILL.md) |
| Authorized implementation | [vink-leptos-web](../vink-leptos-web/SKILL.md) or [vink-cmp-mobile](../vink-cmp-mobile/SKILL.md), only for the renderer in scope |

## Design for the literary task

Name the reader's or writer's goal, the primary content, the primary action and the state first.

| Surface | Expression | Main concern |
| --- | --- | --- |
| Bàn viết / editor | Low | Stable text, quiet tools, reliable save/snapshot/audience state |
| Reader & tombstone | Low | Vietnamese type, reading rhythm, poetry, calm navigation, truthful tombstone (`PUB-04`) |
| Xưởng Viết & discussion | Low–medium | Author feedback intent, two-tier comments, pending/edited marks (`COM-09/10`), endorsement |
| Khám phá / Bộ sưu tập | Medium | Finite discovery (`Đề xuất`, `Top 100`, form/root/child theme tags) and personal collections (`COL-01..06`) |
| Moderation / author status | Restrained | Separate audience, per-revision review outcome, current public pointer and honest appeal state |

- **Deferred since 10/11/2026** (`PRODUCT-DECISIONS-20261110`): multi-chapter works (`WR-04`), `Tạp Chí`
  curation (`ED-02`) and age policy (`D-11`). Keep them out of navigation and flows unless the user asks.
- **Target UX may precede the backend.** The spec then separates target from current behavior, sample
  fixtures from live data, and lists the runtime prerequisites (migrations, endpoints, workers, auth).
- **M3 Expressive** emphasizes the main action and keeps reading quiet. Reuse
  [UI components](../../../packages/ui-system/README.md) and Vink's Lavender roles; Cantos branding and
  player patterns stay out. A new color starts in
  [tokens.json](../../../packages/ui-system/shared/tokens.json); icons, fonts, rights and variants follow the
  [asset guide](../../../packages/ui-system/shared/assets.md). Run `cargo xtask ui-tokens` after either;
  never edit generated files.

## Text, states and access

- Use real Vietnamese samples with diacritics, long titles, author names, dialogue and poetry. Keep authored
  paragraphs, line breaks and stanza gaps at narrow widths and larger text. A poem is not a chapter list, and
  paragraphs do not each get a card.
- Write concise Vietnamese labels and accessible names, reusing the existing copy owner. Status, blockers and
  the reason for a disabled action stay visible, never only in a hover tooltip.
- Keep apart local edits, saving, saved, conflict, audience (“Chỉ mình tôi” / “Công khai”), waiting for
  evaluation, retryable or needs-admin hold, policy rejection, the current public pointer and tombstone
  deletion. Say what the person can do next without promising an SLA or an admin notification channel
  (`MOD-08`, `MOD-10`). Render facts from their owner instead of repeating authority checks.
- Discovery works with a small corpus: finite lists, a truthful empty state and a way to take part. Never
  invent users, reads, reviews or engagement. Feedback intent is context, not a score or a policy exemption.
- Plan headings and landmarks, named controls, visible focus, keyboard reach, dialog focus return and an
  alternative to every gesture. State never relies on color alone. Text enlargement and reduced motion lose no
  information and delay no action.
- On the Web writing surface, the caret is the only focus mark; follow the
  [current focus rule](../../../docs/domains/writing/editor-layout.md#focus-trên-mặt-viết-526).

## Show evidence for what you claim

A concept image is direction, not implementation. For a visual claim, capture and open the relevant state at a
named viewport, theme, locale and text scale (`cargo xtask dev`, sample data seeded first) and compare before
and after under the same scenario when a baseline exists. Check loading, empty, error, pending and success
where they apply. Measure contrast in both schemes for each changed color pair. 100% text is the layout goal;
200% is the accessibility and reflow goal and must still read clearly. Keyboard, a named screen reader and
motion each need their own observation.

Report the changed flow or component, the artifacts opened with their conditions, the visual reference and its
approval status (say so when none is approved), and the remaining gaps.
