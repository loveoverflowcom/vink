# Truy vết quyết định 10–11/11/2026: yêu cầu → model → code

Quyết định nằm ở [kho TOML](README.md), bối cảnh lượt chốt ở [DecisionDelta](../product/product-decision-history.md).
Trang này nối yêu cầu với invariant, scenario của model Quint và phần code còn thiếu.
[Ký hiệu và bốn chiều trạng thái](../README.md#ký-hiệu).

- Model ⇒ typecheck, simulation có biên, scenario đạt tới được và negative control (NC) vi phạm đúng invariant.
- Model ⇏ đã có code, PostgreSQL, API hay UI.
- Baseline trong pure core ⇏ `PRODUCT_CONFIRMED`. Ví dụ `O-04` vẫn `OPEN`.

Scenario, số bước và cách chạy do [README model](../../services/vink-app/behavior/target/README.md) sở hữu.
Mức triển khai chi tiết do sổ của miền sở hữu: [xuất bản](../domains/publication/implementation.md),
[kiểm duyệt](../domains/moderation/implementation.md), [tuyển tập](../domains/collections/specification.md#phạm-vi-triển-khai-và-bằng-chứng).

## Đã có code production

| Yêu cầu | Invariant | Scenario · NC | Còn thiếu |
| --- | --- | --- | --- |
| AUD-01, AUD-02, PUB-01, INV-01 | `publicNeedsEverything`, `pointerMovesLawfully`, `audienceFence` | `audience_moderation_override` · `mutatedIntentStep` | Bề mặt tác giả trên CMP |
| PUB-02, INV-02 | `failureNeverPublishes`, `decisionsAreVersionBound` | `audience_moderation_override` | |
| MOD-05, INV-08 | `privateSaveNeverEvaluated` | `audience_moderation_override` | |
| MOD-02, MOD-07, INV-03 | `refusalWritesNothing`, `evaluatorOnlyDecidesPending`, `decisionsAreVersionBound` | `audience_moderation_override` | Bộ đánh giá tiếng Việt (MOD-06) |
| MOD-03, MOD-08 | `failureNeverPublishes` | `audience_moderation_override`, `terminal_author_deletion` | |
| MOD-09, INV-03 | `adminOverrideWins` | `audience_moderation_override` · `mutatedOverrideStep` | |
| PUB-03, INV-07 | `noResurrection` | `terminal_author_deletion` | |
| PUB-06 | `privateWithdrawsReview`, `staleApprovalNeverRepublishes` | `policy_rereview` | |
| PUB-04 | `bodyOnlyWhilePublic`, `tombstoneOnlyAfterAuthorDeletesPublicWork`, `pagesKeepApprovedComments`, `othersSeeOnlyApproved` | `author_deleted_public_work` · `mutatedWithdrawnStep` | |
| PUB-05, PUB-07, COM-11 | `noExceptionForUnavailableWork`, `noNoticeFromHiddenPeriod`, `deletionIsTerminal`, `workChangesKeepComments`, `noNewTextOffPublic` | `hidden_then_public_then_deleted`, `never_public`, `legacy_removed`, `withdrawn_then_deleted`, `review_withdrawn_then_resubmitted` · `mutatedRemovedStep`, `mutatedNoticeStep` | |
| MOD-09, MOD-11 | `conclusionNeedsLiveAuthority` | `grants_and_claims` · `mutatedAuthorityStep` | |
| MOD-12 | `claimNeverStolen` | `grants_and_claims` · `mutatedClaimStep` | |
| MOD-13 | `governanceSafe`, bước `intervene` | `grants_and_claims`, `automation_and_late_results`, `scoped_snapshot_reads` | |
| MOD-10, O-15 | `oneAppealPerDecision`, `adminIsFinal` | `appeals` · `mutatedAppealStep` | |
| MOD-14 | `pausedAiWritesNothing`, `reroutedStaysHuman` | `automation_and_late_results` · `mutatedPauseStep` | |
| MOD-15 | `readsAreAuthorized` | `scoped_snapshot_reads` · `mutatedDraftReadStep`, `mutatedPrivateReadStep`, `mutatedClosedCaseReadStep`, `mutatedDeletedReadStep`, `mutatedWrongAppealReadStep` | |
| COL-01, COL-02 | `onlyOwnerWrites`, `ownUniqueMembership`, `editRequiresMatchedFence`, `publicAudienceOnly` | `permission_order_and_context`, `audience_and_lifecycle` · `mutatedPrivateLeakStep`, `mutatedAudienceStep` | |
| COL-03, COL-04 | `exactOrderedProjection`, `closedCollectionLeaksNothing`, `badgesNeedAllThree`, `eligiblePublicEmptyStillOpens` | `permission_order_and_context` · `mutatedOrStep` | |
| COL-05 | `contextUsesOnlyFilteredOrder`, `reorderIsPermutation`, `staleReorderWritesNothing` | `permission_order_and_context` | |
| COL-06 | `collectionChangesKeepWorks`, `externalWorkChangesKeepMembership`, `servedIsReadableNow` | `audience_and_lifecycle` | |

## Chỉ có model

| Yêu cầu | Invariant | Scenario · NC | Code hiện tại |
| --- | --- | --- | --- |
| COM-10, COM-02: sửa nhận xét không ghi đè chữ công khai | `pendingNeverPublic`, `acceptedEditKeepsPublicText`, `publicTextChangesOnlyByDecision` | `edit_review_override` · `mutatedOverwriteStep` | Nhận xét không sửa được, không có bảng revision |
| COM-10: dấu “Đã sửa” | `editedMarkTruthful`, `unchangedSaveLeavesNoTrace` | `edit_review_override` | Không có cờ |
| COM-10: hai tab, retry, mất ACK | `versionFence`, `receiptsAreStable` | `edit_review_override` | Receipt và version chỉ có cho lệnh gửi |
| COM-08 | `onlyWriterCreatesRevisions` | `edit_review_override` | Luật đã áp cho các lệnh hiện có |
| COM-09, MOD-09: evaluator cho nhận xét | `adminOverrideWins`, `removalTerminal` | `removal_during_review` | `premoderation.v1`: người có quyền duyệt từng nhận xét |
| LVE-FR-04, O-06: Ưng theo bản nhận xét | `votesStayWithTheirText`, `countBelongsToPublicText` | `edit_review_override` | Ưng neo theo ID nhận xét |
| RANK-01..04 | `recommendedIsOrdered`, `moreVotesNeverLower`, `newerNeverLower`, `orderIgnoresClock`, `recommendedIsEligibleOnce`, `editNeverBumps` | `recommend_and_top` | `GET /works` sắp theo `published_at` |
| TOP-01..04 | `topIgnoresRecency`, `snapshotCapped`, `snapshotIsTopOfFilteredSet`, `servedIsReadableNow`, `noRepeatAcrossPages`, `servedComesFromSnapshot` | `recommend_and_top` · `mutatedFilterLastStep`, `mutatedStaleAccessStep` | Cursor là keyset theo thời gian, không mang snapshot |

## Không có model

| Yêu cầu | Lý do | Owner |
| --- | --- | --- |
| HTG-01..06 | Lịch sử từ 01/12/2026. Phân loại V2 thay hashtag | [Phân loại V2](../domains/discovery/taxonomy-v2.md) |
| ACC-03 | Kiểm qua PostgreSQL và hai binary thật | [Auth authority](../domains/accounts/authentication-authority.md) · [khôi phục mật khẩu](../domains/accounts/password-recovery.md) |
| WR-04, ED-02, D-11 | `DEFERRED` | [PRD](../product/requirements.md) |

## Bằng chứng

Replay model qua code production: [publication core](../domains/publication/core.md),
[moderation core](../domains/moderation/core.md), [Collections](../../services/vink-app/behavior/collections/README.md).
Simulation là thực thi ngẫu nhiên có biên. Model checking bằng Apalache: `NOT_RUN`.

Kết quả lượt đặc tả 10/11/2026 (`f3af6005`, Quint 0.33.1), 12 tiêu chí nghiệm thu và bảng gap theo PR
của lượt đó nằm ở [bản ghim](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/decisions/product-decision-coverage.md).
