# Registry — quyết định sản phẩm 10/11/2026

**Nguồn:** `PRODUCT-DECISIONS-20261110` · **Quyết định và lựa chọn:**
[kho TOML](README.md) và [DecisionDelta lịch sử](../product/product-decision-history.md) · **Model:**
[`services/vink-app/behavior/target`](../../services/vink-app/behavior/target/README.md).

Registry này nối **yêu cầu → model/invariant/scenario → gap implementation** và ghi bằng chứng đã
chạy. Giữ tách bạch **bốn chiều trạng thái**: (1) quyết định sản phẩm (`PRODUCT_CONFIRMED` / `DEFERRED` / `OPEN`),
(2) quyết định kiến trúc (`DESIGN_PROPOSED` / `Provisional` / `Accepted`), (3) mức triển khai
(`core` / `persistence-api` / `worker-provider` / `web` / `cmp` / `NOT_IMPLEMENTED`), và (4) bằng chứng
đã chạy gắn SHA/boundary. Một baseline kỹ thuật trong pure core (như `O-04`) không biến điểm `OPEN`
thành `PRODUCT_CONFIRMED`.

- **Pure core + replay (`#150`, `#151`, `#157`):** hiện thực lõi publication, moderation evaluator/admin
  và tombstone access thuần, `ScriptedEvaluator` ([publication-core](../domains/publication/core.md), [moderation-core](../domains/moderation/core.md)).
- **Quản trị kiểm duyệt (`ADMIN-MODERATION-20261111`):** core thuần cho admin/grant/nhóm, ca, phản đối,
  dừng tự động, điều tra riêng, trang ẩn và gửi duyệt theo phiên bản; replay đủ 64/64 bước M1, 53/53
  bước M3, 105/105 bước M4 quản trị (`governance.qnt`, thay `appeal.qnt`) và 24 bước
  `evaluator-vectors.json` ([ADMIN-CORE-01](../domains/moderation/core.md#admin-moderation-core--admin-core-01),
  [PUB-HIDDEN-01](../domains/publication/core.md#trang-ẩn-và-gửi-duyệt-theo-phiên-bản--pub-hidden-01)).
  [Runtime](../domains/moderation/implementation.md) có worker local/test, phản đối, chế độ duyệt
  và các cửa Product/Staff. Hướng điều tra riêng đã được bỏ theo #690. Phạm vi hiện hành của
  từng bề mặt nằm ở [kiểm kê route](../domains/moderation/staff-router.md).
- **Persistence + API tác giả (`#158`):** hiện thực migration `20261116000000_work_publication_persistence`,
  `persistence::publication` và HTTP API v1 cho chụp snapshot, `request-public` (ghi job `open`),
  `set-private` và đọc trạng thái của tác giả ([publication-runtime](../domains/publication/implementation.md)).
- **Auth backend (`persistence-api`).** Đăng ký và đăng nhập bằng username/mật khẩu có từ PR #156
  (#152). [#710](https://github.com/loveoverflowcom/vink/pull/710) bỏ luồng thêm mật khẩu sau đăng
  nhập. Hiện trạng và các mốc trước đó ở [ADR D-05](../domains/accounts/authentication-authority.md).

Bằng chứng “model” nghĩa là typecheck + simulation có biên + scenario + negative
control của Quint, không phải code, PostgreSQL, API hay trình duyệt. Registry của code đang chạy vẫn ở
[discussion-core](../domains/discussion/core.md), [endorsement-core](../domains/literary-endorsement/core.md),
[taxonomy-core](../domains/discovery/taxonomy-core.md) và không bị sửa để khớp hướng đích.

## 1. Yêu cầu → model → gap

Scenario viết dạng `model/scenario`; số trong ngoặc là bước trong `*-vectors.json`.

### 1.1. Audience, xuất bản, kiểm duyệt, quản trị viên (M1)

| Yêu cầu | Invariant (`publication.qnt`) | Scenario / negative control | Implementation và gap |
| --- | --- | --- | --- |
| AUD-01, AUD-02, PUB-01, INV-01 | `publicNeedsEverything`, `pointerMovesLawfully`, `audienceFence` | `audience_moderation_override` (4–12 công khai sau kết quả hợp lệ; 33–35 được duyệt nhưng không công khai; 18, 28 tab cũ `stale`). NC `mutatedIntentStep` | **Pure core #150 + #151 + #157** (replay 64/64 bước M1); **PostgreSQL + HTTP API tác giả #158** (`work_publications`, `/snapshots`, `/publication/request-public`, `/publication/set-private`, `/publication/state`, backfill `legacy_bootstrap`). Worker và đọc ca theo [runtime](../domains/moderation/implementation.md); [Product Web](../domains/publication/author-web.md) có vùng Công khai, gửi duyệt và chuyển riêng tư. CMP còn thiếu |
| PUB-02, INV-02 | `failureNeverPublishes`, `decisionsAreVersionBound` | (13–16) r1 công khai khi r2 bị từ chối | **Pure core #150 + #151** (`readable_revision` không đòi current intent = pointer; r1/r2 unit + replay) + **persistence/API #158** (r1 giữ công khai khi chụp/gửi r2, `set-private` xóa con trỏ và trả `404` cả với `If-None-Match` cũ). Worker/người duyệt đã ghi quyết định mới; `/publication` vẫn `404` khi rút, còn `/reader` trả trang thay thế khi hợp lệ |
| MOD-05, INV-08 | `privateSaveNeverEvaluated` | (1–2) lưu riêng không tạo evaluation | **Pure core #150 + #151** (`SaveSnapshot` trả `ticket = None`; `RawEvaluatorOutput` từ chối trường lạ và phân loại output sai thành `InvalidOutput` → `NeedsAdmin`) + **persistence/API #158** (`POST /snapshots` không tạo dòng `work_evaluation_jobs`). Có evaluator kịch bản trong worker local/test; chưa có provider ngoài |
| MOD-02, MOD-07, INV-03 | `refusalWritesNothing`, `evaluatorOnlyDecidesPending`, `decisionsAreVersionBound` | (6–12, 21) timeout, trùng, sai revision, job lạ, sai policy; `evaluator-vectors.json` đủ chín loại | **Pure core + mock #151:** `EvaluationTarget`, `EvaluationTicket`, `EvaluatorResult`, `validate_evaluation_result`, `ScriptedEvaluator` (đủ 9 lớp `ScriptKind`); replay 15 bước publication consumer + 9 bước comment contract. Runtime có `work_evaluation_jobs`, lịch sử quyết định và worker consumer với fence claim/version/chế độ tự động |
| MOD-03, MOD-08 | `failureNeverPublishes` | (6, 23) `retryable`, `needs_admin`; `moderation_removal` (3–5) | **Pure core #151:** `Timeout` / `ProviderError` đóng job sang `Failed` (`retryable`), giữ nguyên `Pending` và pointer; `reevaluate` đòi `EvaluationId` mới. Runtime retry tối đa 3 lượt, cấp EvaluationId mới, hết lượt vào ca người duyệt; Web có hàng ca |
| MOD-09, INV-03 | `adminOverrideWins`, `evaluatorOnlyDecidesPending` | (24–26) admin duyệt, kết quả AI muộn `overridden`; (2) `not_submitted`. NC `mutatedOverrideStep` | **Pure core #151:** `AdminAuthority` hẹp gắn `(actor, work)`, `DecisionVersion`, `DecisionReason`, `apply_admin_decision` + replay NC `mutatedOverrideStep`. **`ADMIN-MODERATION-20261111`:** moderator trong grant (`apply_human_decision`, `DecisionBy::Moderator`), M4 replay. Runtime có bảng grant/người/nhóm, CLI ghế admin và HTTP cấp quyền bền vững |
| PUB-03, INV-07 | `noResurrection` | (37–40) sau khi xóa: lệnh tác giả, admin và kết quả AI đều không hồi sinh; `moderation_removal` (8–11) | **Pure core #157:** `decide_author(Delete)` và `apply_admin_remove` là transition sản xuất thật, replay đủ 64/64 bước của M1. [#707](https://github.com/loveoverflowcom/vink/pull/707) nối xóa của tác giả vào PostgreSQL và HTTP, giới hạn người duyệt ở quyền xuất bản; xem [runtime](../domains/publication/implementation.md#tác-giả-xóa-tác-phẩm-691) |

### 1.2. Xóa bài và tombstone (M3)

| Yêu cầu | Invariant (`tombstone.qnt`) | Scenario / negative control | Implementation và gap |
| --- | --- | --- | --- |
| PUB-04 | `bodyOnlyWhilePublic`, `tombstoneOnlyAfterAuthorDeletesPublicWork`, `tombstoneKeepsApprovedComments`, `othersSeeOnlyApproved` | `author_deleted_public_work` (8: khách thấy trang thay thế + bình luận 1; người viết thấy thêm bình luận của mình) | **Pure core #157:** `Lifecycle::AuthorDeleted(DeletionProvenance::PublicTombstone(pointer))`, `WorkAccessPlan::AuthorTombstone { last_pointer }` cho phép đọc thread cũ; `plan_comment_view` và `check_comment_submission` kiểm barrier. [#707](https://github.com/loveoverflowcom/vink/pull/707) và [#757](https://github.com/loveoverflowcom/vink/pull/757) nối lệnh xóa, projection tombstone và Reader API/SSR/Web |
| PUB-05, PUB-07, COM-11 | `noExceptionForUnavailableWork`, `noNoticeFromHiddenPeriod`, `deletionIsTerminal` | `hidden_then_public_then_deleted`, `never_public`, `moderation_removed`. NC `mutatedRemovedStep`, `mutatedNoticeStep` | **Pure core #157 + `ADMIN-MODERATION-20261111`:** bài đang công khai chuyển riêng tư → `WorkAccessPlan::AuthorHidden` (“Nội dung đã được ẩn” + bình luận, `HiddenReadOnly`); chưa từng công khai hoặc admin gỡ → `Unavailable`; xóa từ trang ẩn để lại tombstone (đóng O-05); `should_notify_author`. Replay 53/53 bước + 3 NC (thêm `ReviewWithdrawn`). **#159:** loader đọc và lưu `hidden`, `review_withdrawn`, `ever_public`, `public_epoch`; trang sau kiểm duyệt (`O-17@r2`) có ở API/SSR/Web ([moderation-runtime](../domains/moderation/implementation.md)). **Sau #170:** reader hidden API/SSR/Web `200` + `noindex` + `no-store`, chặn ghi mới nhưng giữ đọc/tự gỡ; tombstone của tác giả có từ [#707](https://github.com/loveoverflowcom/vink/pull/707) và [#757](https://github.com/loveoverflowcom/vink/pull/757) |
| PUB-05 (không xóa bình luận theo bài; `O-03@r2` `PRODUCT_CONFIRMED`) | `workChangesKeepComments`, `noNewTextOffPublic` | (9) `tombstone_read_only`; (12) người viết gỡ bình luận của mình | **Pure core #157 + #165 (`O-03@r2` đã `PRODUCT_CONFIRMED` ở mức sản phẩm):** `check_comment_submission` từ chối `TombstoneReadOnly`, `check_own_comment_removal` cho phép người viết tự gỡ trên `AuthorTombstone`. Hàng bình luận không bị xóa. [Browser `review`](../../apps/vink-web/e2e/review-withdrawn-smoke.mjs) kiểm Reader tombstone giữ bình luận đủ quyền, chặn thêm nhận xét và cho chính người viết tự gỡ |

### 1.3. Bộ sưu tập (M2)

[Model Quint và Rust replay](../../services/vink-app/behavior/collections/README.md) dùng
lõi Collections và contract đọc của App ở lát [#694](https://github.com/loveoverflowcom/vink/issues/694).

| Yêu cầu | Invariant hoặc oracle | Scenario |
| --- | --- | --- |
| COL-01/02 | `onlyOwnerWrites`, `ownUniqueMembership`, `membershipDoesNotReview`, `approvedMetadataOnly` | Owner/foreign, draft/private, duplicate; audience; metadata duyệt/sửa/từ chối/retired |
| COL-03/04 | `exactOrderedProjection`, `closedCollectionLeaksNothing`, `badgesNeedAllThree`, `eligiblePublicEmptyStillOpens` | Bảng quyền, bộ rỗng công khai, tombstone, pending và approval cũ |
| COL-05 | `contextUsesOnlyFilteredOrder`, `reorderIsPermutation`, `staleReorderWritesNothing` | Một bài thuộc hai bộ; bỏ qua bài không đọc được, stale reorder |
| COL-06 | `collectionChangesKeepWorks`, `externalWorkChangesKeepMembership`, `servedIsReadableNow` | Xóa bộ giữ work, đọc lại projection hiện hành và cursor cũ |

Nguồn triển khai [#695](https://github.com/loveoverflowcom/vink/issues/695) và [#696](https://github.com/loveoverflowcom/vink/issues/696) ghi PostgreSQL, HTTP, ghế Admin xét metadata và Product Web. Phạm vi provider và câu hỏi giữ bản đang hiển thị trong khi xét metadata mới nằm ở [đặc tả Bộ sưu tập](../domains/collections/specification.md).

### 1.4. Sửa bình luận và kiểm duyệt bình luận (M4)

| Yêu cầu | Invariant (`comment_edit.qnt`) | Scenario / negative control | Implementation và gap |
| --- | --- | --- | --- |
| COM-10 (không ghi đè chữ công khai), COM-02 | `pendingNeverPublic`, `acceptedEditKeepsPublicText`, `publicTextChangesOnlyByDecision` | `edit_review_override` (6) bản sửa chờ, người khác vẫn đọc bản 1. NC `mutatedOverwriteStep` | **Chưa có.** `lifecycle.rs`: “Editing does not exist”; không có bảng revision bình luận |
| COM-10 (dấu “Đã sửa”, lưu không đổi) | `editedMarkTruthful`, `unchangedSaveLeavesNoTrace` | (10) `reaffirmed` không tạo bản/dấu; (17) bản sửa bị từ chối, không dấu; (23) bản viết lại công khai có dấu | **Chưa có** cờ/dấu |
| COM-10 (hai tab, retry, ACK) | `versionFence`, `receiptsAreStable`, `refusalWritesNothing` | (7–9, 11) `replayed`, `key_reused`, `stale` | **Chưa có.** Receipt và version tồn tại cho lệnh **gửi**, chưa cho sửa |
| COM-08 | `onlyWriterCreatesRevisions` | (5) tác giả bài sửa → `not_comment_writer` | Quyền “tác giả không sửa/xóa lời người khác” đã có cho các lệnh hiện hữu; lệnh sửa chưa có |
| COM-09, MOD-09 | `adminOverrideWins`, `removalTerminal` | (20) `superseded`, (24) `overridden`; `removal_during_review` (7) `target_gone` | **Chưa có** evaluator cho bình luận; policy hiệu lực là `premoderation.v1` với người có grant |
| LVE-FR-04 (O-06) | `votesStayWithTheirText`, `countBelongsToPublicText` | (23) bản viết lại công khai: tổng 0, vote cũ vẫn lưu | “Hữu ích” hiện neo ID bình luận (bình luận bất biến); neo theo bản là đề xuất, chưa có |

### 1.5. Đề xuất và Top 100 (M5)

| Yêu cầu | Invariant (`discovery.qnt`) | Scenario / negative control | Implementation và gap |
| --- | --- | --- | --- |
| RANK-01, RANK-03 | `recommendedIsOrdered`, `moreVotesNeverLower`, `newerNeverLower`, `orderIgnoresClock` | `recommend_and_top` (3–7) vote nâng bài cũ dần lên | **Chưa có.** `GET /works` sắp theo `published_at`; không có khóa xếp hạng |
| RANK-02, RANK-04 | `recommendedIsEligibleOnce`, `editNeverBumps` | (9) bài mất quyền đọc rời danh sách; (18) sửa không bump | **Chưa có.** Tổng LVE theo revision hiện tại đã có và là đầu vào dự kiến |
| TOP-01, TOP-02 | `topIgnoresRecency`, `snapshotCapped` | (4) hai danh sách khác đầu: Top `[1,4,3]`, Đề xuất `[4,3,1,2]` | **Chưa có** |
| TOP-03 | `snapshotIsTopOfFilteredSet` | (8) lọc trước rồi mới lấy trần. NC `mutatedFilterLastStep` | **Chưa có** |
| TOP-04 | `servedIsReadableNow`, `noRepeatAcrossPages`, `servedComesFromSnapshot` | (9–10) bài bị ẩn giữa hai trang bị bỏ; (13–16) vote đổi, không lặp; (21–22) `refresh_required`. NC `mutatedStaleAccessStep` | **Chưa có** cursor mang snapshot; cursor hiện tại là keyset theo thời gian |

### 1.6. Quản trị kiểm duyệt (M4 `governance.qnt`, thay `appeal.qnt`)

| Yêu cầu | Invariant (`governance.qnt`) | Scenario / negative control | Implementation và gap |
| --- | --- | --- | --- |
| MOD-09, MOD-11 | `conclusionNeedsLiveAuthority` | `grants_and_claims` (grant/thu hồi/nhóm/hạn/tự né). NC `mutatedAuthorityStep` | **Pure core:** `ModerationDirectory`, `VerifiedAuthority`, `AdminSeat`; replay + `governance_tests`. ADM-01@r3: Product kiểm bổ nhiệm trực tiếp Works + Comments toàn Vink; grant/nhóm cũ chỉ còn giá trị lịch sử. CLI nội bộ hỗ trợ bổ nhiệm, gia hạn và thu hồi. Staff HTTP quản lý thành viên thuộc #796 |
| MOD-12 | `claimNeverStolen` | `grants_and_claims` (tranh ca `stale_case`, `basis_changed`, `authority_lost`). NC `mutatedClaimStep` | **Pure core:** `ReviewCase` (fence `CaseVersion` + phiên bản quyết định). Đã có bảng ca/ghi chú, CAS HTTP và Web cho tác phẩm; ca bình luận chưa có |
| MOD-13 | (trong `governanceSafe`) | `intervene`; ẩn/khôi phục bình luận | **Core:** `apply_human_decision`, `discussion::hide`. Tác phẩm có API mở ca can thiệp/kết luận; ẩn/khôi phục bình luận theo governance mới chưa nối runtime. **30/11/2026 (#690):** gỡ cả bài bị bỏ; `apply_admin_remove` và bước `admin_remove` của model chờ PR2 bỏ, scenario đọc dữ liệu `removed` có sẵn giữ lại; ca can thiệp mở được trên bản không phải con trỏ hiện hành là lệch |
| MOD-10, O-15 | `oneAppealPerDecision` | `appeals` (`appeal_replayed`, `upheld`, `reversed`, `final_decision`, đóng khi riêng tư). NC `mutatedAppealStep` | **Pure core:** `AppealBook`, `apply_appeal_conclusion`; `Notice::NotSent`. Đã có `work_appeals`, API và Web tác giả/admin; kênh thông báo chưa có |
| MOD-14 | `pausedAiWritesNothing` | `automation_and_late_results` (`paused`, `rerouted`, `automation_paused`). NC `mutatedPauseStep` | **Pure core:** `Automation`, `reroute_to_humans`, `JobState::Rerouted`. Runtime đọc chế độ trong commit claim/apply/request-public; dừng chuyển việc sang người |
| MOD-15 | `readsAreAuthorized` | `investigation` (`read_audited`, `never_public`, `expired`, `condition_lapsed`). NC `mutatedReadStep` | **30/11/2026 (#690):** yêu cầu đổi thành phạm vi đọc của kiểm duyệt; điều tra riêng bị bỏ. PR2 bỏ core `Investigation` và hành động điều tra trong model nhưng giữ invariant `readsAreAuthorized` theo nghĩa mới, thay `mutatedReadStep` bằng negative control cho bản nháp, bản riêng tư, ca đã đóng, bản đã xóa và revision khác khi phản đối; chưa từng có bảng hay runtime. [PUB-AUTHORITY-01](../domains/publication/author-authority.md#7-nguồn-trong-code-và-điểm-lệch-snapshot-develop5ae7f13e) ghi ca lỗi ở baseline trước #691. [Runtime hiện hành](../domains/moderation/implementation.md#phạm-vi-snapshot-đang-được-xét-691) kiểm lại quyền, intent, revision, digest và decision version trước khi chiếu snapshot |
| PUB-06 | (M1 `policy_rereview`) | `make_private` → `withdrawn`; công khai lại theo policy | **Pure core:** `decide_author_with`, `JobState::Withdrawn`, `DecisionBy::PolicyRereview`. SQL ghi `withdrawn`; riêng tư đóng ca/phản đối |

### 1.7. Không có model

| Yêu cầu | Vì sao không model | Đặc tả | Implementation và gap |
| --- | --- | --- | --- |
| HTG-01..06 (lịch sử từ 01/12/2026) | Quyền của hashtag là hệ quả của “chỉ index bài đủ điều kiện” (đã có trong M1/M5); phần còn lại là hàm thuần trên chuỗi, hợp unit test hơn. Hướng được thay bằng [phân loại V2](../domains/discovery/taxonomy-v2.md): luật cây và nguồn theo revision là tập hữu hạn nhỏ, kiểm bằng unit vét cạn | [hashtag (lịch sử)](../domains/discovery/hashtags.md) | Không triển khai hashtag. V2: #735–#740 đã tích hợp trên `develop` ([V2](../domains/discovery/taxonomy-v2.md)); AI thật (`REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`) và signoff r2 còn mở |
| ACC-03 | Auth được kiểm qua PostgreSQL và hai binary thật | [ADR D-05 §12](../domains/accounts/authentication-authority.md#12-đổi-hướng-10112026-username--mật-khẩu-là-chính) | `persistence-api` và [`web`](../domains/accounts/web-authentication.md) cho đăng ký và đăng nhập. `O-12@r2` đã áp dụng. Bỏ thêm mật khẩu sau đăng nhập theo [#703](https://github.com/loveoverflowcom/vink/issues/703). [Khôi phục](../domains/accounts/password-recovery.md) có runtime qua fixture, mặc định đóng ở App và Identity. `O-11@r1` vẫn `OPEN`, head `O-11@r3` còn `PENDING` |
| WR-04, ED-02, D-11 | `DEFERRED` | — | Không triển khai |

## 2. Acceptance của lượt tài liệu/model

| AC | Trạng thái | Căn cứ |
| --- | --- | --- |
| AC-01 15 quyết định được ánh xạ | Đạt | [DecisionDelta §2](../product/product-decision-history.md#2-decisiondelta), requirements §14, decision log |
| AC-02 Phân biệt nhãn trạng thái | Đạt | DecisionDelta §1; mỗi đặc tả có dòng trạng thái và mục hiện trạng |
| AC-03 Username/mật khẩu là hướng chính, hiện trạng mã email đúng | Đạt (tài liệu) | ADR D-05 §12, D-05, ACC-03 |
| AC-04 AI auto-approval và admin override có version/authority | Đạt (model) | M1, M4 (`comment_edit`), M4 quản trị (`governance`); contract evaluator; không gì được gửi đi |
| AC-05 Xóa ≠ riêng tư ≠ kiểm duyệt gỡ | Đạt (pure core #157) | M3 + negative control; `Lifecycle::AuthorDeleted(DeletionProvenance)` và `WorkAccessPlan` replay 41/41 bước |
| AC-06 AND bộ sưu tập × bài, có bảng chân trị và negative test | Đạt (model) | M2 + negative control |
| AC-07 Sửa bình luận có revision, kiểm duyệt, dấu | Đạt (model) | M4 + negative control |
| AC-08 Đề xuất và Top 100 là hai policy | Đạt (model) | M5 + hai negative control |
| AC-09 Hashtag không đồng nhất với taxonomy; không triển khai nhóm tuổi/nhiều chương/Tạp Chí | Đạt (tài liệu) | hashtags.md, D-09/10/11 |
| AC-10 Quint chạy được, có scenario đạt tới và negative control | Xem mục 3 | — |
| AC-11 Baseline không bị làm yếu | Xem mục 3 | Không file nào trong `behavior/discussion` hay test replay bị sửa |
| AC-12 Kế hoạch PR tiếp theo | Đạt | [DecisionDelta §6.2](../product/product-decision-history.md#62-thứ-tự-pr-runtime-đề-xuất) |

“Đạt (model)” nghĩa là hành vi được đặc tả và model chạy; **không** phải tính năng đã có.

## 3. Bằng chứng đã chạy (lượt đặc tả/model 10/11/2026)

Bản ghi lịch sử của lượt đưa 6 model đích vào repo ngày 10/11/2026 trên base
`origin/develop@f3af6005b09372cf699953c93f88e116a23e5466` (bằng chứng của các PR triển khai sau xem tại
[publication-core](../domains/publication/core.md), [moderation-core](../domains/moderation/core.md),
[publication-runtime](../domains/publication/implementation.md) và [ADR D-05 §12](../domains/accounts/authentication-authority.md#12-đổi-hướng-10112026-username--mật-khẩu-là-chính)).
Môi trường: macOS 26.5.2 (arm64), Node.js v26.12.0, npm 11.20.0, Quint **0.33.1** (pin + lockfile
của `behavior/discussion`), backend `typescript`, rustc 1.99.1. Không chạy PostgreSQL hoặc trình duyệt và không gọi provider AI.

| Lệnh | Kết quả | Phạm vi và giới hạn |
| --- | --- | --- |
| `node services/vink-app/behavior/target/verify.mjs` | **PASS** | 6 model typecheck; 6 simulation `step` seed `41`, 1.000 samples × ≤ 40 transition; 11 scenario xác định đạt đủ outcome và điều kiện non-vacuity; 9 negative control vi phạm đúng invariant với counterexample được kiểm nội dung; 16 file vectors/counterexample không drift. Thực thi ngẫu nhiên có biên, **không** vét cạn |
| `cargo xtask verify discussion` | **PASS** (5/5 bước) | Baseline không đổi: sáu model thảo luận + drift fixture; 52 test Rust qua, gồm đủ 10 test replay bắt buộc (`REPLAYS`). Bước mới “target specifications (not implemented)” chạy runner ở dòng trên. PASS của lane **không** có nghĩa hành vi đích đã được triển khai |
| `cargo xtask verify quick` | **PASS** (9/9 bước) | Kiểm token UI, manifest biểu cảm, fmt, clippy server/wasm/UI preview, 45 doctest, 568 unit/contract test không cần database và kiểm tra repository (gồm skill, link và ranh giới module) |
| Model checking (Apalache) | NOT_RUN | Không có trong toolchain của repo |
| `verify postgres`, `verify web`, `verify kani`, `verify expressions` | NOT_APPLICABLE | PR không đổi SQL, migration, API, UI, harness Kani hay model biểu cảm |
| Rust replay của model đích | NOT_IMPLEMENTED | Chưa có code production cho các hành vi này |
| GitHub CI | NOT_RUN | Bảng này ghi kết quả kiểm thử cục bộ trước khi mở PR |

Negative control tối thiểu của đề bài và nơi thỏa:

| Yêu cầu của đề bài | Mutant | Invariant vi phạm | Counterexample |
| --- | --- | --- | --- |
| Đổi AND bộ sưu tập/bài thành OR → leak | `collections.qnt` `mutatedOrStep` | `closedCollectionLeaksNothing` (transition 3) | `collections-or-counterexample.json` |
| Chiếu metadata đang chờ | `collections.qnt` `mutatedPendingStep` | `approvedMetadataOnly` (transition 2) | `collections-pending-counterexample.json` |
| Áp duyệt metadata cũ | `collections.qnt` `mutatedStaleStep` | `approvedMetadataOnly` (transition 5) | `collections-stale-counterexample.json` |
| Bỏ guard revision hoặc admin override → AI cũ thắng sai | `publication.qnt` `mutatedOverrideStep` | `adminOverrideWins` (transition 4) | `publication-late-result-counterexample.json` |
| Đồng nhất admin gỡ với tác giả ẩn → link cũ làm lộ | `tombstone.qnt` `mutatedRemovedStep` | `noExceptionForUnavailableWork` (transition 4) | `tombstone-removed-as-hidden-counterexample.json` |
| (thêm) Công khai lại báo quyết định trong lúc ẩn | `tombstone.qnt` `mutatedNoticeStep` | `noNoticeFromHiddenPeriod` (transition 5) | `tombstone-hidden-notice-counterexample.json` |
| Đưa pending edit vào public projection | `comment_edit.qnt` `mutatedOverwriteStep` | `pendingNeverPublic` (transition 2) | `comment_edit-overwrite-counterexample.json` |
| Chỉ kiểm quyền lúc tạo ranking snapshot | `discovery.qnt` `mutatedStaleAccessStep` | `servedIsReadableNow` (transition 3) | `discovery-stale-access-counterexample.json` |
| (thêm) Approval của r1 công khai r1 dù ý định trỏ r2 | `publication.qnt` `mutatedIntentStep` | `pointerMovesLawfully` (transition 5) | `publication-moved-intent-counterexample.json` |
| (thêm) Lấy top toàn cục rồi mới lọc | `discovery.qnt` `mutatedFilterLastStep` | `snapshotIsTopOfFilteredSet` (transition 2) | `discovery-filter-after-cap-counterexample.json` |
| (thêm) Retry phản đối mở hồ sơ thứ hai | `governance.qnt` `mutatedAppealStep` | `oneAppealPerDecision` (transition 4) | `governance-duplicate-appeal-counterexample.json` |
| (thêm) Kết luận sau khi mất quyền | `governance.qnt` `mutatedAuthorityStep` | `conclusionNeedsLiveAuthority` (transition 6) | `governance-lost-authority-counterexample.json` |
| (thêm) Giật ca bằng phiên bản cũ | `governance.qnt` `mutatedClaimStep` | `claimNeverStolen` (transition 6) | `governance-stolen-claim-counterexample.json` |
| (thêm) Kết quả AI ghi khi đang dừng | `governance.qnt` `mutatedPauseStep` | `pausedAiWritesNothing` (transition 3) | `governance-paused-result-counterexample.json` |
| (thêm) Điều tra đọc bản chưa từng công khai | `governance.qnt` `mutatedReadStep` | `readsAreAuthorized` (transition 3) | `governance-wrong-read-counterexample.json` |

Mỗi mutant giữ nguyên mọi semantics khác và typecheck được; lỗi parse/type không được tính là
negative control. Không invariant nào dựa vào antecedent không đạt tới: runner đòi các state làm
đúng antecedent xuất hiện trong scenario.

## 4. Gap kiểm thử và triển khai còn lại (hiện trạng nhánh `develop`)

- **Model & Rust replay:** M1 (64/64 bước), M3 (53/53 bước) và M4 quản trị (105/105 bước) ở
  `behavior/publication` replay 100% qua pure core cùng 24 bước `evaluator-vectors.json` qua
  `ScriptedEvaluator` (`#150`, `#151`, `#157`, `ADMIN-MODERATION-20261111`; xem
  [publication-core](../domains/publication/core.md) và [moderation-core](../domains/moderation/core.md)).
  Collections M2 có replay lõi và hợp đồng đọc; hai model còn lại trong `behavior/target`
  (`comment_edit.qnt`, `discovery.qnt`) có bằng chứng model.
- **Persistence và HTTP API.** [Publication](../domains/publication/implementation.md) có snapshot,
  intent công khai, chuyển riêng tư, xóa tác phẩm và projection Reader. [Kiểm duyệt](../domains/moderation/implementation.md)
  có worker, quyết định/lịch sử, phạm vi ca và phản đối. [Bộ sưu tập](../domains/collections/specification.md)
  có PostgreSQL và HTTP. [Phân loại V2](../domains/discovery/taxonomy-v2.md) có catalog, public reads
  và Playground. Phần sửa nhận xét (`COM-10`) và policy Đề xuất/Top 100 theo M5 vẫn cần triển khai.
- **UI và trình duyệt.** [Feature Map](../engineering/feature-map.md) ghi điểm vào và lane cho
  Công khai, xóa/tombstone, Bộ sưu tập, chủ đề gốc/con và Auth Web. CMP chưa có auth sản phẩm.
- **AI evaluator & vận hành:** Chưa có bộ đánh giá tiếng Việt (MOD-06), chưa có provider AI thật hay
  kênh thông báo quản trị viên. Đã có đặc tả kiến trúc và hợp đồng dữ liệu cho pilot đối chiếu song song
  trên môi trường cô lập tại [đặc tả pilot AI kiểm duyệt tác phẩm](../domains/moderation/evaluator-pilot.md)
  (`DESIGN_PROPOSED`, `NOT_IMPLEMENTED`, proposal [`VDR-WORK-AI-MODERATION-PILOT@r2`](proposals/moderation/VDR-WORK-AI-MODERATION-PILOT.r2.toml) `PENDING`).
- **Model checking (Apalache):** NOT_RUN. Simulation là thực thi ngẫu nhiên có biên, không vét cạn.
