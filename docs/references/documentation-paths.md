# Đối chiếu đường dẫn tài liệu

Tra đường dẫn trong issue, PR, migration và revision đã ký trước [#655](https://github.com/loveoverflowcom/vink/issues/655).
Tìm theo **tên tệp cũ**. Đọc đúng bản cũ: mở [cây trước khi di chuyển](https://github.com/loveoverflowcom/vink/tree/25b64ac91d5ba7c242de639df6bf74b1b2fda24f)
hoặc chạy `git show COMMIT:ĐƯỜNG_DẪN_CŨ`.

## Kho quyết định

| Đường dẫn cũ | Đường dẫn hiện hành |
| --- | --- |
| `decisions/README.md`, `decisions/decision-*.toml` | [`docs/decisions/`](../decisions/README.md), cùng tên tệp |
| `decisions/proposals/<ID>.r<N>.toml` | `docs/decisions/proposals/<miền>/<ID>.r<N>.toml` |
| `decisions/signoffs/<ID>.r<N>.toml` | `docs/decisions/signoffs/<miền>/<ID>.r<N>.toml` |

`<miền>` là trường `content.domain`. Lấy đường dẫn đầy đủ bằng `cargo xtask decision query <ID>@r<N>`, trường `source.path`.

## `docs/architecture/`

| Tên cũ | Hiện hành |
| --- | --- |
| `account-deletion.md` | [domains/accounts/account-deletion.md](../domains/accounts/account-deletion.md) |
| `auth-authority.md` | [domains/accounts/authentication-authority.md](../domains/accounts/authentication-authority.md) |
| `collections.md` | [domains/collections/specification.md](../domains/collections/specification.md) |
| `comment-editing.md` | [domains/discussion/comment-editing.md](../domains/discussion/comment-editing.md) |
| `content-storage-rfc.md` | [domains/writing/content-storage-proposal.md](../domains/writing/content-storage-proposal.md) |
| `decisions.md` | [architecture/decision-log.md](../architecture/decision-log.md) |
| `discovery-ranking.md` | [domains/discovery/ranking.md](../domains/discovery/ranking.md) |
| `discussion-admission.md` | [domains/discussion/admission.md](../domains/discussion/admission.md) |
| `discussion-outbox.md` | [domains/discussion/outbox.md](../domains/discussion/outbox.md) |
| `discussion-ownership.md` | [domains/discussion/ownership.md](../domains/discussion/ownership.md) |
| `discussion-reads.md` | [domains/discussion/reads.md](../domains/discussion/reads.md) |
| `document-source-format.md` | [domains/writing/document-source-format.md](../domains/writing/document-source-format.md) |
| `editor-title-authority.md` | [domains/writing/title-authority.md](../domains/writing/title-authority.md) |
| `hashtags.md` | [domains/discovery/hashtags.md](../domains/discovery/hashtags.md) |
| `identity-postgres-boundaries.md` | [architecture/identity-database-boundaries.md](../architecture/identity-database-boundaries.md) |
| `literary-endorsement.md` | [domains/literary-endorsement/architecture.md](../domains/literary-endorsement/architecture.md) |
| `moderation-ai-pilot.md` | [domains/moderation/evaluator-pilot.md](../domains/moderation/evaluator-pilot.md) |
| `notifications.md` | [domains/notifications/architecture.md](../domains/notifications/architecture.md) |
| `password-recovery.md` | [domains/accounts/password-recovery.md](../domains/accounts/password-recovery.md) |
| `product-decisions-20261110.md` | [product/product-decision-history.md](../product/product-decision-history.md) |
| `publication-moderation.md` | [domains/moderation/publication-moderation.md](../domains/moderation/publication-moderation.md) |
| `reputation.md` | [domains/reputation/specification.md](../domains/reputation/specification.md) |
| `social-graph.md` | [domains/social-graph/architecture.md](../domains/social-graph/architecture.md) |
| `tech-stack.md` | [architecture/technology-stack.md](../architecture/technology-stack.md) |
| `work-taxonomy.md` | [domains/discovery/taxonomy.md](../domains/discovery/taxonomy.md) |
| `work-views.md` | [domains/work-views/specification.md](../domains/work-views/specification.md) |

## `docs/design/`

| Tên cũ | Hiện hành |
| --- | --- |
| `README.md` | [design-system/README.md](../design-system/README.md) |
| `account-deletion.md` | [domains/accounts/account-deletion-design.md](../domains/accounts/account-deletion-design.md) |
| `account-profile-r5.md` | [domains/accounts/account-profile-design.md](../domains/accounts/account-profile-design.md) |
| `action-surfaces-desk-discovery-225.md` | [design-system/desk-and-discovery-actions.md](../design-system/desk-and-discovery-actions.md) |
| `action-surfaces-reader-discussion-226.md` | [design-system/reader-and-discussion-actions.md](../design-system/reader-and-discussion-actions.md) |
| `auth-password-web.md` | [domains/accounts/password-authentication-design.md](../domains/accounts/password-authentication-design.md) |
| `auth-reader-web.md` | [domains/accounts/reader-authentication-design.md](../domains/accounts/reader-authentication-design.md) |
| `bottom-nav-r1-131.md` | [design-system/mobile-navigation.md](../design-system/mobile-navigation.md) |
| `desk-author-feedback.md` | [domains/writing/author-feedback-design.md](../domains/writing/author-feedback-design.md) |
| `desk-server-pagination.md` | [domains/writing/desk-pagination-design.md](../domains/writing/desk-pagination-design.md) |
| `discovery-chip-260.md` | [domains/discovery/discovery-interface.md](../domains/discovery/discovery-interface.md) |
| `discovery-return-position-236.md` | [domains/discovery/return-position-design.md](../domains/discovery/return-position-design.md) |
| `discussion-submission-brief.md` | [domains/discussion/submission-design.md](../domains/discussion/submission-design.md) |
| `discussion-ui.md` | [domains/discussion/discussion-design.md](../domains/discussion/discussion-design.md) |
| `editor-format-picker-262.md` | [domains/writing/format-picker-design.md](../domains/writing/format-picker-design.md) |
| `editor-live-preview-256-257.md` | [domains/writing/live-preview-design.md](../domains/writing/live-preview-design.md) |
| `editor-r4.md` | [domains/writing/editor-layout.md](../domains/writing/editor-layout.md) |
| `editor-writing-reflow-193.md` | [domains/writing/editor-layout.md](../domains/writing/editor-layout.md) |
| `empty-artwork-258.md` | [design-system/empty-state-artwork.md](../design-system/empty-state-artwork.md) |
| `empty-artwork-cmp-261.md` | [design-system/native-empty-state-artwork.md](../design-system/native-empty-state-artwork.md) |
| `empty-artwork-desk-259.md` | [domains/writing/desk-empty-state.md](../domains/writing/desk-empty-state.md) |
| `human-time.md` | [design-system/time-formatting.md](../design-system/time-formatting.md) |
| `me-preferences-r1-209.md` | [design-system/appearance-preferences.md](../design-system/appearance-preferences.md) |
| `notifications.md` | [domains/notifications/design.md](../domains/notifications/design.md) |
| `password-recovery.md` | [domains/accounts/password-recovery-design.md](../domains/accounts/password-recovery-design.md) |
| `pen-flight-r2.md` | [domains/literary-endorsement/endorsement-animation.md](../domains/literary-endorsement/endorsement-animation.md) |
| `profile-inline-handle-480.md` | [domains/social-graph/author-address-design.md](../domains/social-graph/author-address-design.md) |
| `public-reading.md` | [domains/public-reading/design.md](../domains/public-reading/design.md) |
| `publication-author.md` | [domains/publication/author-publication-design.md](../domains/publication/author-publication-design.md) |
| `saved-works.md` | [domains/saved-works/design.md](../domains/saved-works/design.md) |
| `search-r5.md` | [domains/discovery/search-design.md](../domains/discovery/search-design.md) |
| `select-r15.md` | [design-system/select-control.md](../design-system/select-control.md) |
| `social-289.md` | [domains/social-graph/social-profile-design.md](../domains/social-graph/social-profile-design.md) |
| `social-relationship-r5.md` | [domains/social-graph/relationship-list-design.md](../domains/social-graph/relationship-list-design.md) |
| `state-and-feedback.md` | [design-system/state-and-feedback.md](../design-system/state-and-feedback.md) |
| `tag-discovery.md` | [domains/discovery/tag-discovery-design.md](../domains/discovery/tag-discovery-design.md) |
| `tag-selector.md` | [domains/discovery/tag-selection-design.md](../domains/discovery/tag-selection-design.md) |
| `ui-editor-unified-save-217.md` | [domains/writing/unified-save-design.md](../domains/writing/unified-save-design.md) |
| `ui-interaction-foundation.md` | [design-system/interaction-foundation.md](../design-system/interaction-foundation.md) |
| `visual-anchors.md` | [design-system/visual-anchors.md](../design-system/visual-anchors.md) |
| `web-microcopy-585.md` | [design-system/web-interface-language.md](../design-system/web-interface-language.md) |
| `work-views.md` | [domains/work-views/design.md](../domains/work-views/design.md) |

## `docs/design/lavender-r3-336/`

| Tên cũ | Hiện hành |
| --- | --- |
| `README.md` | [design-system/lavender-palette.md](../design-system/lavender-palette.md) |

## `docs/design/redesign-r4/`

| Tên cũ | Hiện hành |
| --- | --- |
| `desk-moderation.md` | [domains/moderation/desk-moderation-design.md](../domains/moderation/desk-moderation-design.md) |
| `how-ban-viet.md` | [domains/writing/writing-desk-design.md](../domains/writing/writing-desk-design.md) |
| `how-kham-pha.md` | [domains/discovery/discovery-design.md](../domains/discovery/discovery-design.md) |
| `layout-spec.md` | [design-system/application-layout.md](../design-system/application-layout.md) |
| `why-r4.md` | [design-system/application-layout-rationale.md](../design-system/application-layout-rationale.md) |

## `docs/development/`

| Tên cũ | Hiện hành |
| --- | --- |
| `README.md` | [engineering/README.md](../engineering/README.md) |
| `auth-action-inventory.md` | [domains/accounts/authentication-actions.md](../domains/accounts/authentication-actions.md) |
| `auth-operations.md` | [domains/accounts/authentication-operations.md](../domains/accounts/authentication-operations.md) |
| `auth-web.md` | [domains/accounts/web-authentication.md](../domains/accounts/web-authentication.md) |
| `decision-registry-rollout.md` | [decisions/registry-coverage.md](../decisions/registry-coverage.md) |
| `desk-author-feedback.md` | [domains/writing/author-feedback-implementation.md](../domains/writing/author-feedback-implementation.md) |
| `desk-compact-tham.md` | [domains/writing/desk-pagination-design.md](../domains/writing/desk-pagination-design.md) |
| `desk-pagination.md` | [domains/writing/desk-pagination-implementation.md](../domains/writing/desk-pagination-implementation.md) |
| `discovery-api.md` | [domains/discovery/discovery-api.md](../domains/discovery/discovery-api.md) |
| `discovery-ui.md` | [domains/discovery/discovery-interface.md](../domains/discovery/discovery-interface.md) |
| `discussion-core.md` | [domains/discussion/core.md](../domains/discussion/core.md) |
| `discussion-post-review.md` | [domains/discussion/post-review.md](../domains/discussion/post-review.md) |
| `discussion-web-reads.md` | [domains/discussion/web-reads.md](../domains/discussion/web-reads.md) |
| `document-source-format.md` | [domains/writing/document-format-implementation.md](../domains/writing/document-format-implementation.md) |
| `draft-http-budget.md` | [domains/writing/draft-http-budget.md](../domains/writing/draft-http-budget.md) |
| `edge-frontend.md` | [engineering/edge-frontend-implementation.md](../engineering/edge-frontend-implementation.md) |
| `endorsement-core.md` | [domains/literary-endorsement/core.md](../domains/literary-endorsement/core.md) |
| `expressions.md` | [domains/expressions/implementation.md](../domains/expressions/implementation.md) |
| `feature-map.md` | [engineering/feature-map.md](../engineering/feature-map.md) |
| `literary-domain-core.md` | [domains/writing/literary-domain-core.md](../domains/writing/literary-domain-core.md) |
| `literary-endorsement-runtime.md` | [domains/literary-endorsement/implementation.md](../domains/literary-endorsement/implementation.md) |
| `local-resource-budget.md` | [engineering/local-resource-budget.md](../engineering/local-resource-budget.md) |
| `moderation-core.md` | [domains/moderation/core.md](../domains/moderation/core.md) |
| `moderation-runtime.md` | [domains/moderation/implementation.md](../domains/moderation/implementation.md) |
| `notifications.md` | [domains/notifications/implementation.md](../domains/notifications/implementation.md) |
| `product-decisions-registry.md` | [decisions/product-decision-coverage.md](../decisions/product-decision-coverage.md) |
| `product-web-refresh.md` | [engineering/product-web-refresh.md](../engineering/product-web-refresh.md) |
| `public-conditional-reads.md` | [domains/public-reading/conditional-reads.md](../domains/public-reading/conditional-reads.md) |
| `public-read-freshness.md` | [domains/public-reading/read-freshness.md](../domains/public-reading/read-freshness.md) |
| `publication-author-web.md` | [domains/publication/author-web.md](../domains/publication/author-web.md) |
| `publication-core.md` | [domains/publication/core.md](../domains/publication/core.md) |
| `publication-runtime.md` | [domains/publication/implementation.md](../domains/publication/implementation.md) |
| `publication-state-read.md` | [domains/publication/state-read.md](../domains/publication/state-read.md) |
| `reader-ssr-boundary.md` | [domains/public-reading/server-rendering.md](../domains/public-reading/server-rendering.md) |
| `reputation-science.md` | [domains/reputation/scoring-research.md](../domains/reputation/scoring-research.md) |
| `reputation.md` | [domains/reputation/implementation.md](../domains/reputation/implementation.md) |
| `saved-works.md` | [domains/saved-works/implementation.md](../domains/saved-works/implementation.md) |
| `scoped-workflows.md` | [engineering/scoped-workflows.md](../engineering/scoped-workflows.md) |
| `social-graph.md` | [domains/social-graph/implementation.md](../domains/social-graph/implementation.md) |
| `tailwind-web-foundation.md` | [engineering/tailwind-web-foundation.md](../engineering/tailwind-web-foundation.md) |
| `taxonomy-api.md` | [domains/discovery/taxonomy-api.md](../domains/discovery/taxonomy-api.md) |
| `taxonomy-core.md` | [domains/discovery/taxonomy-core.md](../domains/discovery/taxonomy-core.md) |
| `taxonomy-editor.md` | [domains/discovery/taxonomy-editor.md](../domains/discovery/taxonomy-editor.md) |
| `taxonomy-postgres.md` | [domains/discovery/taxonomy-storage.md](../domains/discovery/taxonomy-storage.md) |
| `web-perf-baseline.md` | [engineering/web-performance-baseline.md](../engineering/web-performance-baseline.md) |
| `web-preview-boundary.md` | [engineering/web-preview-boundary.md](../engineering/web-preview-boundary.md) |
| `web-semantics.md` | [engineering/web-semantics.md](../engineering/web-semantics.md) |
| `work-views.md` | [domains/work-views/implementation.md](../domains/work-views/implementation.md) |

## `prd/`

| Tên cũ | Hiện hành |
| --- | --- |
| `literary-endorsement.md` | [domains/literary-endorsement/requirements.md](../domains/literary-endorsement/requirements.md) |
| `requirements.md` | [product/requirements.md](../product/requirements.md) |
| `vision.md` | [product/vision.md](../product/vision.md) |


## Tài liệu giữ tại owner code

| Nhóm | Lý do giữ vị trí |
| --- | --- |
| `AGENTS.md`, `CLAUDE.md`, `.agents/skills/` và liên kết discovery `.claude/skills/` | Entrypoint và metadata của agent phải đi cùng runtime tìm skill. |
| `apps/`, `packages/`, `services/` | README hướng dẫn sử dụng đúng module. Contract, Rustdoc, model, fixture, giấy phép và hướng dẫn build thuộc source thực thi chúng. |
| `infra/` và `services/postgres/` | Runbook đi cùng script, cấu hình và tài nguyên vận hành. |
| SQL migration đã phát hành, provenance của import và nội dung TOML đã ký | Giữ byte gốc để bảo toàn checksum, commit nguồn, digest và signoff. Đường dẫn trong các bản ghi này được đọc theo commit tương ứng. |
