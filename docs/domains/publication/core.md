# Publication intent core — PUB-CORE-01 (#150)

**Phạm vi:** lõi thuần và application planning; runtime ở [implementation](implementation.md). Nguồn luật là
AUD-01/02, PUB-01/02/05, MOD-05 và INV-01/02/07/08 trong [PRD](../../product/requirements.md),
[đặc tả](../moderation/publication-moderation.md), [DecisionDelta](../../product/product-decision-history.md).
Không đổi D-06/D-07/D-12 thành Accepted và không quyết định các điểm OPEN.

## Owner và lựa chọn

- **CHOICE-01 B:** aggregate `Publication`, private fields, `restore(PublicationFacts)` fallible.
  Dữ liệu được kiểm work/revision, duplicates, intent/generation, approval/pointer và terminal
  consistency trước khi dùng. Đánh đổi: restoration API lớn hơn hàm facts đơn, đổi lại caller
  không thể thay state bằng field setter hoặc Deserialize. Restore kiểm cấu trúc, không chứng
  minh authenticity/audit của một adapter cung cấp facts.
- **CHOICE-02 B:** `application::publication::plan_publication` là owner-local use case nhỏ,
  xác thực bound principal/standing rồi gọi `Publication::decide_author`. Có test caller thật cho
  r1/r2/private/stale. Chưa cần thêm command port khi chưa có persistence consumer; không đổi
  public-read port `PublicationStore` hiện hữu và không có generic save-state API.
- **CHOICE-03 B:** chuyển canonical M1 về `behavior/publication`, giữ toàn bộ scenario và hai
  negative controls; runner chung và pin Quint không đổi. Replay subset theo bảng action trong
  [owner README](../../../services/vink-app/behavior/publication/README.md), không claim whole model.

Baseline kỹ thuật được chọn, **không nâng thành PRODUCT_CONFIRMED**: tạo private ở generation 1;
accepted audience command luôn tăng generation kể cả reaffirmation; stale luôn từ chối; overflow
không plan. Inactive lifecycle chỉ là facts đầu vào, không có lệnh khôi phục/xóa/gỡ ở PR này.

## API tối thiểu cho #151

Source: [`domain/publication.rs`](../../../services/vink-app/src/domain/publication.rs) và
[`application/publication.rs`](../../../services/vink-app/src/application/publication.rs).

| API/type | Contract |
| --- | --- |
| `Snapshot` | `WorkId` + `RevisionId` + canonical `RevisionContent`; hash v1 giữ nguyên |
| `PublicationFacts` / `Publication::restore` | Audience, lifecycle, generation, exact intent, public pointer với generation đã cho phép nó, revision-bound moderation facts |
| `AuthorCommand::SaveSnapshot` | Thêm immutable snapshot Unsubmitted; không evaluation, không sửa pointer/generation |
| `RequestPublic { revision, expected }` | Owner + active + existing exact revision + current generation; rejected không plan; Unsubmitted thành Pending + EvaluationRequest; Pending/NeedsAdmin chỉ chờ; Approved promote |
| `SetPrivate { expected }` | Tăng generation; clear intent/pointer; giữ content và moderation facts |
| `AuthorTransition` / `Effects` | State mới, closed outcome, tối đa một revision/hash evaluation request và typed pointer effect; chưa dispatch/commit |
| `ReviewedRevision` / `record_review` | **Đầu vào đã admitted**, work/revision/hash, expected moderation và ReviewOutcome; kiểm binding/lifecycle/current fact rồi giữ quyết định và chạy guard cho đúng revision |
| `promotion_eligible(PublishIntent)` | Active + Public + exact current revision/generation + Approved |
| `readable_revision()` | Active + Public + pointer của revision Approved; không đòi pointer = current intent |

`ReviewedRevision` **không phải evaluator output, capability hoặc quyền admin**. #151 phải xác minh
schema, job, policy, decision version, admin override và reason trước khi gọi; `expected: Moderation`
không chống decision-version ABA và không thay được version guard của #151. Input không mang raw
provider result hay authority bit. Review một revision khác current intent chỉ lưu fact; không
được promote revision khác như side effect. Quyết định không-Approved trên revision đang public
clear đúng pointer đó; reject r2 không clear r1. Đây là application/domain seam, không có service
consumer, provider, admin role/grant hay route mới.

## Promotion khác public read

| Facts | Promote | Đọc hiện hành |
| --- | --- | --- |
| r1 Approved + pointer r1, intent r2 Pending/Rejected/NeedsAdmin, Public/Active | r2 không đủ; r1 không được promote bằng intent r2 | r1 |
| r2 Approved + exact current intent r2 | r2 | r2 sau transition |
| Private, không intent, callback Approved của r2 đã admitted | Không | Không; quyết định Approved được giữ |
| Intent generation cũ, revision lạ/khác work, owner sai | Refusal, không plan/effect | Không đổi state cũ |
| AuthorDeleted/Removed | Không | Không; không có lệnh hồi sinh |

## Bằng chứng

Unit test ở `domain::publication::tests`, `application::publication::tests` và replay trong
`cargo xtask verify discussion`. Bảng AC và lượt chạy của #150:
[bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/publication/core.md#acceptance-và-evidence).

## Tích hợp tiếp

[#151](../moderation/core.md) (`domain::moderation`, `application::moderation`) nối contract evaluator,
`ScriptedEvaluator` (9 lớp `evaluator-vectors.json`), guard precedence, `DecisionVersion` và
`AdminAuthority` vào `Publication::record_review`, mở rộng replay M1 lên 46/51 bước cùng cả hai
negative control (`mutatedIntentStep`, `mutatedOverrideStep`).

## Delete/remove lifecycle và tombstone access — PUB-LIFECYCLE-01 (#157)

**Phạm vi:** Core delete/remove lifecycle, typed deletion provenance, và typed access projection
(`PublicBody(Snapshot)` | `AuthorTombstone { last_pointer }` | `Unavailable`), cùng tầng application
planning kết hợp với `domain::discussion::visibility`.

**30/11/2026 ([#690](https://github.com/loveoverflowcom/vink/issues/690)):** chủ sản phẩm bỏ gỡ cả bài của admin
(PUB-08). PR2 giữ Lifecycle::Removed để decode dữ liệu terminal cũ. Lệnh xóa
tác phẩm của tác giả ghi AuthorDeleted, với provenance gắn quyền đọc URL cũ.

### Lựa chọn thiết kế

- **CHOICE-01 A (Typed Deletion Provenance):**
  `Lifecycle::AuthorDeleted(DeletionProvenance)` với hai variant:
  `DeletionProvenance::PublicTombstone(PublicPointer)` và `DeletionProvenance::Hidden`.
  Loại bỏ trạng thái vô lý ở mức kiểu dữ liệu (như `Removed` mang tombstone pointer), bảo đảm
  dữ liệu lịch sử thiếu/sai hỏng sẽ fail-closed khi restore.
- **CHOICE-02 A (Typed Access Plan):**
  `Publication::access_plan()` trả về `WorkAccessPlan<'a>` đóng gói logic kiểm tra quyền truy cập:
  `PublicBody(&'a Snapshot)`, `AuthorTombstone { last_pointer }`, hoặc `Unavailable`.
  Các hàm planning ở tầng application (`plan_work_access`, `plan_comment_view`, `check_comment_submission`)
  tiêu thụ kiểu này mà không cần lặp lại điều kiện rẽ nhánh.

### Core transitions & Application Seam

| API / Method | Hợp đồng và hành vi |
| --- | --- |
| `decide_author(Delete)` | Owner + active lifecycle; xoá pointer và intent; chuyển audience sang `Private`; tăng `intent_generation`; ghi nhận `DeletionProvenance::PublicTombstone` nếu tại thời điểm xóa bài có readable revision approved, hoặc `Hidden` nếu chưa từng công khai hoặc đang riêng tư |
| `Publication::access_plan()` | `PublicBody(&Snapshot)` khi active + public + readable pointer; `AuthorTombstone` khi author deleted có tombstone; `AuthorHidden` khi tác giả chuyển riêng tư bài từng công khai; `ReviewWithdrawn` khi bản công khai bị thu hồi; `Unavailable` trong mọi trường hợp khác (riêng tư, deleted hidden, moderation removed) |
| `plan_work_access` | Application entry point trả về `WorkAccessPlan` |
| `plan_comment_view` | Nếu thread không accessible (`Unavailable`), trả về `CommentView::Unavailable`; nếu là tombstone hoặc public body, chuyển tiếp sang `visibility::view` |
| `check_comment_submission` | Barrier chống gửi bình luận: `PublicBody` cho phép gửi; `AuthorTombstone` trả lỗi `TombstoneReadOnly`; `Unavailable` trả lỗi `WorkUnavailable` |
| `check_own_comment_removal` | Cổng mức tác phẩm cho người viết tự gỡ bình luận: cho phép trên `PublicBody` và `AuthorTombstone` (baseline được xác nhận ở `O-03@r2`, `PRODUCT_CONFIRMED`); `Unavailable` trả `WorkUnavailable`. Lifecycle của bình luận vẫn do `CommentState` quyết định |

## Trang ẩn và gửi duyệt theo phiên bản — PUB-HIDDEN-01

**Phạm vi:** `ADMIN-MODERATION-20261111` cho PUB-05 (sửa), PUB-06, PUB-07, COM-11
([DecisionDelta §7](../../product/product-decision-history.md#7-bổ-sung-11112026--quản-trị-kiểm-duyệt),
[đặc tả §6](../moderation/publication-moderation.md#6-xóa-riêng-tư-gỡ-trang-ẩn-và-tombstone)). Chỉ có
core thuần, application planning, model và replay ở tài liệu này; phạm vi runtime nằm bên dưới.

### Core

- `PublicationFacts` thêm `hidden` (pointer cuối khi tác giả chuyển một bài đang công khai sang riêng
  tư), `ever_public` (các revision từng đọc được) và `public_epoch` (`PublicEpoch`, tăng mỗi lần bài
  trở lại công khai).
- `WorkAccessPlan::AuthorHidden { last_pointer }`: URL cũ chỉ hiện “Nội dung đã được ẩn” và bình luận
  đủ điều kiện; thân bài, metadata, snippet và listing biến mất. Bài chưa từng công khai hoặc bị admin
  gỡ vẫn là `Unavailable`.
- Xóa từ trang ẩn của bài từng công khai để lại tombstone (`DeletionProvenance::PublicTombstone`), giữ
  bình luận (đóng O-05); bài chưa từng công khai không để lại gì.
- `Publication::should_notify_author`: khi công khai lại chỉ báo sự kiện mới hơn `public_epoch` hiện
  hành (không báo quyết định đã có trong lúc ẩn).
- Gửi duyệt theo phiên bản (PUB-06) do `WorkModeration::decide_author_with` sở hữu: chỉ yêu cầu
  công khai mở ca; chuyển riêng tư thu hồi job (`JobState::Withdrawn`) và báo caller đóng ca/phản đối;
  công khai lại dùng quyết định còn hiệu lực đúng snapshot + policy, policy đổi → lượt mới
  ([moderation-core](../moderation/core.md#admin-moderation-core--admin-core-01)).

### Application

- `check_comment_submission` trả `TombstoneWriteError::HiddenReadOnly` trên trang ẩn (đọc, xử lý ca đã
  gửi và tự gỡ vẫn được; tạo mới/sửa/tương tác bị chặn). `TombstoneWriteError::as_str` cho mã ổn định.
- `plan_comment_review_context`: người duyệt bình luận chỉ thấy thân bài khi bài đang công khai
  (`WithWork`), còn lại `CommentOnly`.

### Bằng chứng

M1 (NC `pointerMovesLawfully`) và M3 (NC `noExceptionForUnavailableWork`, `noNoticeFromHiddenPeriod`,
`bodyOnlyWhilePublic`) replay qua production; scenario và số bước ở
[behavior/publication](../../../services/vink-app/behavior/publication/README.md). Unit test trong
`domain::publication::tests` và `application::publication::tests`.

### Persistence gap (#158 → đợt tích hợp)

#159 ([moderation-runtime](../moderation/implementation.md)) thêm migration cho `hidden_*`, `review_withdrawn_*`,
`ever_public`, `public_epoch`, policy theo từng quyết định và trạng thái job `withdrawn`/`rerouted`;
`load_paired_state` đọc đủ các fact này. Phần hoàn thiện sau #170 phục vụ trang ẩn qua reader
API/SSR/Web (`200`, `noindex`, `no-store`), chặn bình luận mới và giữ đọc/tự gỡ bình luận.
`set-private` rút job, đóng ca và phản đối trong cùng commit. Tác giả xóa bài qua
`POST /api/v1/works/{work_id}/delete`; kiểm duyệt không có lệnh xóa (PUB-08).
