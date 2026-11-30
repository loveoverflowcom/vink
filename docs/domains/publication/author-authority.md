# Quyền tác giả và giới hạn kiểm duyệt — PUB-AUTHORITY-01 (#690)

**Phạm vi:** PR 1/3 của [#690](https://github.com/loveoverflowcom/vink/issues/690): đặc tả, quyết
định và hợp đồng cho PR sau. Lượt này không đổi code, migration, worker hay UI. Backend và vòng đời
thuộc [#691](https://github.com/loveoverflowcom/vink/issues/691); Web, thông điệp và E2E thuộc
[#692](https://github.com/loveoverflowcom/vink/issues/692). **Yêu cầu:** PUB-03..08
([Xuất bản](README.md)), MOD-09/13/15 ([Kiểm duyệt](../moderation/README.md)), COM-11
([Thảo luận](../discussion/README.md#com-11)), DEL-04/08 ([Tài khoản](../accounts/README.md#del-04)).
**Lịch sử thay đổi:** [DecisionDelta §8](../../product/product-decision-history.md#8-bổ-sung-30112026--quyền-tác-giả-và-giới-hạn-kiểm-duyệt).

<!-- vdr: active O-05@r2 -->
<!-- vdr: active O-17@r2 -->

**Bốn chiều trạng thái**

1. **Quyết định sản phẩm:** chủ sản phẩm xác nhận hướng ngày 30/11/2026 trong brief #690 (`PRODUCT_DIRECTION_CONFIRMED`,
   không phải chữ ký digest). Registry ghi hướng này ở `ADM-03@r2`, `ADM-09@r2`, `ADM-10@r2`; ba
   revision `PENDING` chờ signoff đúng revision/SHA-256. Tới lúc đó `cargo xtask decision query`
   vẫn trả r1 làm current. Các điểm chưa chốt nằm ở proposal `O-08@r2`, `O-10@r2`, `O-17@r3`
   (`PENDING`); `O-08@r1`, `O-10@r1` vẫn `OPEN`, `O-17@r2` vẫn `PRODUCT_CONFIRMED` hiện hành.
2. **Kiến trúc:** không ADR mới. Cách ghi registry theo `CHOICE-01 A` bên dưới.
3. **Triển khai:** `NOT_IMPLEMENTED` cho thay đổi này. Code hiện có các điểm lệch ở §7.
4. **Bằng chứng:** chỉ kiểm tĩnh tài liệu và registry; runtime `NOT_RUN`.

## 1. Quyết định ngày 30/11/2026

Nguyên văn của chủ sản phẩm trong #690:

> “Tôi có chút thay đổi, vì mục đích kiểm duyệt chỉ là không cho công khai, nên admin sẽ không trực tiếp đọc bài riêng tư / chỉ mình tôi của tác giả , mà chỉ ngăn công khai, xuất bản là được. Quyền gỡ là quyền của tác giả”

Diễn giải triển khai, không mở rộng quyền:

- Vink kiểm soát quyền **xuất bản**, không sở hữu tác phẩm. Chỉ tác giả chủ động xóa tác phẩm.
- Admin và moderator tác phẩm được bác bản đang công khai để thu hồi bản đó. Không ai ngoài tác
  giả xóa `WorkId`, sửa chữ, đổi audience, gửi duyệt hay công khai thay tác giả.
- Kiểm duyệt không đọc bản nháp hay nội dung “Chỉ mình tôi” theo chức vụ. Không có đặc quyền điều
  tra lại một bản đã trở thành riêng tư.
- Thu hồi công khai không đồng nghĩa xóa tác phẩm. Xóa tài khoản vẫn do chủ tài khoản yêu cầu
  theo DEL-01..08.

Giữ nguyên ngoài phần delta: DEL-01..08, `O-03@r2`, `O-05@r2`, `O-17@r2`, REP Q13/Q41
(`VDR-REPUTATION@r1`), quyền gửi revision mới và phản đối.

**CHOICE-01 A — cách ghi registry.** Mỗi luật bị thay nhận revision mới của chính ID đang mang nó
(`ADM-03`, `ADM-09`, `ADM-10`). Mỗi câu hỏi mở nhận revision đề xuất của chính ID câu hỏi
(`O-08`, `O-10`, `O-17`). Registry v1 thay luật theo ID, nên `query ADM-09` trả luật mới ngay khi
r2 có signoff. Schema không có quan hệ thay thế chéo ID (`requires`, `related_ids` chỉ truy vết).
Mỗi revision ký riêng được, tách hướng đã xác nhận khỏi đề xuất. Phương án B, một record VDR chung,
bị loại: `ADM-09@r1` vẫn current và trả luật điều tra cũ khi tra theo ID, thành hai nguồn sự thật.
Truy vết liên miền nằm ở tài liệu này và `related_ids`.

## 2. Ba trục quyền

| Trục | Người quyết | Lệnh | Kiểm duyệt không được |
| --- | --- | --- | --- |
| Sở hữu và vòng đời (`Lifecycle`) | Tác giả; chủ tài khoản qua DEL | Xóa tác phẩm | Xóa, gỡ cả bài, khôi phục |
| Audience và ý định công khai | Tác giả | Lưu bản, công khai bản r (kèm generation), Chỉ mình tôi | Đổi audience, gửi duyệt hay công khai thay tác giả |
| Quyết định theo revision và con trỏ công khai | Evaluator (chỉ nộp kết quả), moderator trong grant, admin; guard xuất bản | Duyệt/từ chối bản đã gửi; bác bản đang công khai | Quyết định trên bản chưa gửi; sửa chữ |

| Tên trong sản phẩm | Tên trong code/API | Trạng thái |
| --- | --- | --- |
| Tác giả xóa tác phẩm | `AuthorCommand::Delete`, `Lifecycle::AuthorDeleted(DeletionProvenance)` | Có ở core và luồng xóa tài khoản; chưa có route của tác giả |
| Trang thay thế | `WorkAccessPlan::AuthorTombstone`, reader `author_deleted` | Có |
| Trang ẩn | `WorkAccessPlan::AuthorHidden`, reader `hidden` | Có |
| Thu hồi bản công khai do kiểm duyệt (bác bản đang đăng) | `record_review` không-Approved trên con trỏ → `review_withdrawn`, reader `review_withdrawn` | Có |
| Gỡ cả bài (cũ) | `Publication::admin_remove`, `Lifecycle::Removed`, cột `lifecycle = 'removed'` | Thu hồi; dữ liệu cũ đọc như không tìm thấy |
| Điều tra riêng (cũ) | `domain::moderation::investigation` | Thu hồi; chỉ có ở core và model |

## 3. Phạm vi đọc của kiểm duyệt (MOD-15)

| Người đọc | Được đọc | Không được đọc |
| --- | --- | --- |
| Evaluator | Đúng snapshot của job mở từ lượt gửi duyệt (MOD-05) | Nháp, bản khác, bản sau khi job bị rút |
| Moderator `works` trong grant, không tự né | Bản đang công khai như mọi người đọc; snapshot của ca **đang mở** cho bản tác giả đã gửi duyệt | Qua ca đã kết luận/đóng, một bản không đang công khai; bản bị bác hay bị thu hồi khi không có lượt gửi hay phản đối đang mở; nháp; bản từng công khai của tác phẩm đã riêng tư hoặc đã xóa |
| Admin | Như moderator; thêm snapshot đang bị phản đối khi hồ sơ phản đối của tác giả còn mở | Như moderator; không hồ sơ điều tra |
| Moderator `comments` | Snapshot bình luận của ca; thân bài chỉ khi bài đang công khai (`plan_comment_review_context`) | Thân bài trên trang ẩn, trang thay thế, trang bị gỡ |

Quyền đọc được kiểm lại ở mỗi lần đọc. Tác giả chuyển riêng tư, xóa, rút ý định công khai; ca
hay hồ sơ đóng; người đọc mất grant hay bị khóa đều chấm dứt quyền ở lần kiểm kế tiếp. Lịch sử
quyết định giữ ID revision, digest, policy, actor, căn cứ quyền và lý do, không kèm thân bài.

## 4. Ma trận vai trò × trạng thái (AC-03)

“Người khác” gồm khách và thành viên không phải tác giả. Mã HTTP là reader hiện hành
(`GET /api/v1/works/{id}/reader`); trang thay thế, trang ẩn và trang bị gỡ có `no-store`.

| Trạng thái | Người khác ở URL cũ | Tác giả | Evaluator | Moderator `works` | Admin |
| --- | --- | --- | --- | --- | --- |
| Nháp, riêng tư chưa từng công khai | `404` như không tồn tại | Đọc/sửa; lưu bản; gửi duyệt; xóa → không để lại gì | Không | Không | Không |
| Chờ duyệt bản r, chưa có bản công khai | `404` | Như trên; Chỉ mình tôi rút job, đóng ca và phản đối | Snapshot r của job mở | Đọc r trong ca mở; duyệt/từ chối/ghi đè AI | Như moderator; nhận lại ca, kết luận phản đối |
| Công khai r1, bản r2 chờ hoặc bị từ chối | Đọc r1 | Gửi bản mới, Chỉ mình tôi, xóa | Snapshot r2 của job mở | Đọc r1 như mọi người; r2 khi ca r2 mở; từ chối r2 không chạm r1 (PUB-02); bác r1 | Như moderator |
| Công khai | Đọc bài, thảo luận theo luật thường | Gửi bản mới, Chỉ mình tôi → trang ẩn, xóa → trang thay thế | Không | Bác bản đang công khai → bị gỡ sau kiểm duyệt | Như moderator |
| Trang ẩn (tác giả chuyển riêng tư sau khi công khai) | `200` “Nội dung đã được ẩn” + bình luận đủ điều kiện | Đọc mọi bản; công khai lại (duyệt lại theo PUB-06); xóa → trang thay thế (`O-05@r2`) | Không, trừ khi tác giả gửi lại | Không đọc thân bài | Không đọc thân bài; không điều tra |
| Bị gỡ sau kiểm duyệt (`review_withdrawn`, `O-17@r2`) | `200` tên tác giả + “Bản này đã bị gỡ sau khi kiểm duyệt.” + bình luận đủ điều kiện | Gửi bản mới; phản đối quyết định của AI hoặc moderator; Chỉ mình tôi → `404`; xóa → `404` (đề xuất `O-17@r3`) | Chỉ snapshot của lượt gửi mới | Không đọc bản bị thu hồi; đọc bản mới trong ca mở | Đọc bản bị thu hồi chỉ khi hồ sơ phản đối đang mở |
| Tác giả xóa bài từng công khai (từ công khai hoặc trang ẩn) | `200` “Nội dung đã được tác giả xoá” + bình luận đủ điều kiện | Không lệnh; terminal (đề xuất `O-10@r2`) | Không | Không | Không |
| Tác giả xóa bài chưa từng công khai, riêng tư không có trang ẩn, hoặc đang bị gỡ sau kiểm duyệt | `404`, không bình luận | Không lệnh | Không | Không | Không |
| `removed` có sẵn | `404`, không bình luận | Không lệnh; chủ đã bị retire (§7) | Không | Không | Không |

**Ở URL cũ (COM-11, `O-03@r2`, `O-17@r2`).** Trên trang ẩn, trang thay thế và trang bị gỡ: người
khác đọc bình luận đã duyệt; người viết thấy thêm bình luận chờ/bị từ chối của mình và tự gỡ được;
ca bình luận đã gửi tiếp tục theo snapshot bình luận. Bình luận, phản hồi, bản sửa, Thấm và Ưng mới
bị chặn ở server. Trên trang `404`, không đọc và không ghi; bản ghi bình luận không bị xóa. Lưu bài
mới chỉ được tạo khi có publication công khai đọc được.

## 5. Chuyển trạng thái

| Từ | Actor | Lệnh | Điều kiện kiểm tại commit | Kết quả |
| --- | --- | --- | --- | --- |
| Đang hoạt động | Tác giả | Công khai r | Chủ sở hữu, standing, receipt, generation (PUB-01/06) | Theo [PUB-06](../moderation/publication-moderation.md#56-gửi-duyệt-theo-phiên-bản-pub-06) |
| Chờ duyệt r | Tác giả | Chỉ mình tôi | Generation | Job `withdrawn`, ca và phản đối đóng; kết quả muộn `withdrawn`/`case_closed`; có bản công khai thì thành trang ẩn, không thì `404` |
| Công khai r1, ca r2 mở | Moderator `works`, admin | Từ chối r2 | Grant đúng phạm vi, ca đang mở, phiên bản ca và quyết định | r2 bị từ chối; r1 giữ công khai |
| Công khai r1 | Moderator `works`, admin | Bác r1 | Grant, ca can thiệp trên đúng con trỏ hiện hành, lý do | Con trỏ rút; `review_withdrawn`; thông báo quyết định cho tác giả theo NOTIF-03 |
| Bị gỡ sau kiểm duyệt | Tác giả | Công khai bản mới r3 | Như công khai | Ca mới; khi r3 được duyệt, bài thay trang bị gỡ |
| Bị gỡ sau kiểm duyệt | Tác giả | Phản đối | Quyết định bất lợi của AI hoặc moderator, đúng phiên bản (MOD-10) | Hồ sơ mở; admin kết luận; đảo chỉ công khai lại khi ý định hiện hành trỏ đúng bản |
| Bị gỡ sau kiểm duyệt | Tác giả | Chỉ mình tôi | Generation | Đóng trang và rút tên tác giả (`O-17@r2` mục 5) |
| Đang hoạt động | Tác giả | Xóa | Chủ sở hữu, standing, receipt, generation | `AuthorDeleted(PublicTombstone)` khi đang công khai hoặc có trang ẩn; `AuthorDeleted(Hidden)` khi chưa từng công khai, riêng tư không trang ẩn, hoặc bị gỡ sau kiểm duyệt (đề xuất `O-17@r3`). Đóng job, ca và phản đối; kết quả muộn `target_gone` |
| Đang hoạt động | Chủ tài khoản qua DEL | Retire từng tác phẩm | Biên nhận DEL | Như tác giả xóa ở từng trạng thái. Hiện code ghi `removed` cho ca bị gỡ sau kiểm duyệt (§7) |
| `AuthorDeleted`, `Removed` | Bất kỳ | Mọi lệnh | — | Từ chối, không hồi sinh |
| Đang hoạt động | Moderator, admin | Gỡ cả bài | — | **Không có lệnh** |
| Bất kỳ | Admin | Mở hoặc đọc hồ sơ điều tra | — | **Không có lệnh** |

Bác bản đang công khai cần một ca trên đúng con trỏ hiện hành. Ca can thiệp mở trên bản cũ, bản
bị từ chối hay bản không còn công khai không cấp quyền đọc bản đó.

## 6. Ma trận liên miền (AC-04)

Trang ẩn và trang bị gỡ đảo được (công khai lại hoặc bản mới được duyệt). Tác giả xóa là terminal.
`removed` có sẵn chỉ sinh từ luồng xóa tài khoản (§7).

| Miền | Trang ẩn | Bị gỡ sau kiểm duyệt | Tác giả xóa | `removed` có sẵn | Tài khoản tác giả bị xóa |
| --- | --- | --- | --- | --- | --- |
| Thảo luận (COM-11) | Chỉ đọc, xử lý ca đã gửi, tự gỡ | Như trang ẩn, kèm tên tác giả (`O-17@r2`) | Trang thay thế: như trang ẩn. Không trang: thread không đọc được, bản ghi giữ | Thread không đọc được, bản ghi giữ | DEL-06 |
| Thấm/Ưng ([LVE](../literary-endorsement/architecture.md)) | `public_count` không có; chỉ tự gỡ; bản ghi giữ | Như trang ẩn | Như trang ẩn | Như không tìm thấy | DEL-05 |
| Lượt xem ([VIEW](../work-views/specification.md)) | Giữ số riêng, +0 | Giữ số riêng, +0 | Xóa số liệu (OQ-2) khi có route xóa | Số thuộc chủ đã retire, đã xóa theo #550 | Xóa |
| Lưu bài ([PRD §18](../../product/requirements.md#vòng-đời-và-quyền-tại-lần-đọcghi)) | “Nội dung đã được ẩn” + Bỏ lưu | Bỏ qua dòng, giữ quan hệ; hiện lại khi có bản công khai mới | Trang thay thế: “Nội dung đã được tác giả xoá” + Bỏ lưu. Không trang: bỏ qua dòng | Bỏ qua dòng | Theo tác phẩm; người lưu bị xóa thì dọn quan hệ |
| Khám phá, tìm kiếm, hashtag, hồ sơ, Đề xuất, Top 100 | Rời mọi danh sách | Rời mọi danh sách; trở lại với bản mới được duyệt | Rời vĩnh viễn | Không bao giờ là ứng viên | Rời; tác giả bị loại khỏi tìm kiếm |
| Thông báo ([kiến trúc](../notifications/architecture.md)) | Gateway thu hồi đường đọc; không tiêu đề/thân; không Thấm mới | Như trang ẩn; tác giả nhận `work.moderation.decided` | Bỏ tiêu đề/thân/tác giả khỏi hydration | URL và thread không tìm thấy | Đóng inbox, bỏ định danh |
| Điểm Vink (REP-03, Q13/Q41) | “Rút về”: trừ khỏi điểm hiện hành, giữ credit, không ghi âm tăng trưởng; công khai lại cộng lại | Như trang ẩn | Retire terminal, không −1 | Chủ đã retire nên bị loại khỏi output | DEL-05 |
| Xóa tài khoản (DEL-04/08) | Trang thay thế | `404`, ghi là tác giả xóa không trang (PR2 sửa `admin_remove`) | Theo lệnh xóa | Giữ nguyên | Dọn dữ liệu chính ≤ 30 ngày |
| Cache, READ-01 | Kiểm quyền trước ETag; validator cũ nhận `404`; `no-store` | Như trang ẩn | Như trang ẩn | `404` | Như tác phẩm |
| Sao lưu và khôi phục | Giữ theo chu kỳ hạ tầng | Như trang ẩn | Khôi phục phải áp lại hàng rào xóa trước khi mở traffic; không hồi sinh | Như tác giả xóa | Áp lại biên nhận DEL |

Mọi ô giữ hai bất biến: không đường nào trả thân bài, tiêu đề, metadata hay trích đoạn cho trạng
thái khác “Công khai”, và không lệnh nào biến trạng thái terminal về đang hoạt động. Bản sao lưu
không phải đường đọc cho kiểm duyệt.

**Đối chiếu Điểm Vink.** [Đặc tả Q41](../reputation/specification.md) xếp “admin gỡ” vào nhóm tạm
thời, còn Publication coi `removed` là terminal. Sau #690 không còn admin gỡ mới. Bị gỡ sau kiểm
duyệt là trường hợp “rút về” (tạm thời). Các dòng `removed` có sẵn thuộc chủ đã retire nên đã bị
loại khỏi output. Không cần delta cho Q13/Q41; PR2 không được ghi âm tăng trưởng khi đổi nhãn dữ
liệu cũ.

## 7. Nguồn trong code và điểm lệch (snapshot `develop@5ae7f13e`)

Gỡ cả bài và điều tra riêng không có route HTTP, lệnh CLI hay bảng. Lệnh `vink-app admin remove`
gỡ **ghế admin**, không phải tác phẩm.

| Điểm lệch | Nguồn | Việc của PR2 |
| --- | --- | --- |
| Xóa tài khoản gặp bài bị gỡ sau kiểm duyệt gọi `admin_remove`, ghi `lifecycle = 'removed'` | `persistence/publication/retirement.rs` (`retire_owned_work`) | Ghi tác giả xóa không trang; giữ `404`; projection Lưu bài vẫn bỏ qua dòng |
| Gỡ cả bài còn ở core và application | `Publication::admin_remove`, `WorkModeration::apply_admin_remove`, `AdminRemovalTransition`, `application::moderation::plan_work_admin_removal` | Bỏ đường ghi; giữ đọc `Removed` cho dữ liệu cũ |
| Điều tra riêng còn ở core | `domain/moderation/investigation.rs`, `InvestigationId`, chú thích `ever_public` ở `domain/publication.rs` | Bỏ module, ID và tham chiếu |
| Chi tiết ca trả thân bài cho ca đã kết luận hoặc đã đóng khi tác phẩm còn audience công khai, kể cả bản bị gỡ sau kiểm duyệt | `GET /api/v1/moderation/works/cases/{id}`, `persistence/moderation.rs` (truy vấn chi tiết ca) | Chỉ trả snapshot khi ca đang mở, hoặc bản đó đang công khai |
| Ca can thiệp mở được trên bất kỳ revision có quyết định của tác phẩm công khai | `persistence/moderation.rs` (mở ca can thiệp), `WorkModeration::apply_human_decision` | Chỉ mở trên đúng con trỏ hiện hành, hoặc trên bản tác giả đang gửi duyệt |
| Chi tiết phản đối | `persistence/appeals.rs` | Đã khớp: chỉ admin, hồ sơ mở, tác phẩm công khai và đang hoạt động |
| Lưu bài chiếu mọi `author_deleted` thành dòng trang thay thế | Migration `20261204000000_saved_works.sql` (`saved_work_targets`) | Phân biệt provenance: trang thay thế hiện dòng, không trang thì bỏ qua |

**Dữ liệu cũ.** `lifecycle = 'removed'` chỉ có thể sinh từ xóa tài khoản trên bài bị gỡ sau kiểm
duyệt; chủ đã retire và nội dung đã dọn. Không có bảng hay dòng hồ sơ điều tra. Trước khi đổi nhãn
`removed`, PR2 đếm số dòng trên môi trường đích, giữ `404` và giữ thứ tự khóa. Trigger của Điểm
Vink và projection Lưu bài phản ứng với đổi `lifecycle`. Có thể giữ `removed` như giá trị chỉ đọc
thay vì đổi nhãn. CHECK `lifecycle`/`deletion_provenance` và tham chiếu trong view/trigger cần
migration mới; không sửa migration đã áp dụng.

## 8. Đề xuất chờ duyệt và phần làm được ngay (AC-05)

| Điểm | Hiện hành | Đề xuất | PR2/PR3 làm được ngay | Chờ chủ sản phẩm |
| --- | --- | --- | --- | --- |
| Retention sau khi tác giả xóa | `O-08@r1` `OPEN`; baseline không purge tự động | `O-08@r2`: hàng rào ngay, dọn dữ liệu chính ≤ 30 ngày như DEL-08, giữ audit tối thiểu không nội dung | Hàng rào hiển thị trong commit (PUB-03/04) | Job dọn không đảo ngược |
| Khôi phục | `O-10@r1` `OPEN`; baseline terminal | `O-10@r2`: terminal cho tác giả, admin và vận hành; bị gỡ sau kiểm duyệt không terminal | Không thêm lệnh khôi phục | Chốt terminal |
| Xóa khi đang bị gỡ sau kiểm duyệt | `O-17@r2` không nêu | `O-17@r3` mục 6: `404`, `AuthorDeleted(Hidden)`, không ghi admin gỡ | Sửa provenance của luồng xóa tài khoản, giữ kết quả người dùng thấy | Route xóa của tác giả ở trạng thái này |
| Xác nhận xóa | PUB-04: xác nhận nêu không khôi phục được | `O-10@r2`: một hộp thoại, không xác thực lại | Hộp thoại và copy | Bỏ hay thêm xác thực lại |
| Thông báo | NOTIF-03 có `work.moderation.decided` | Không thêm loại thông báo mới cho xóa hoặc thu hồi | Dùng loại hiện có | — |

Không kéo dài retention hay cấp quyền đọc để chờ các quyết định này.

## 9. Thông điệp cho PR3

| Ngữ cảnh | Câu | Trạng thái |
| --- | --- | --- |
| Trang thay thế | “Nội dung đã được tác giả xoá” | Có |
| Trang ẩn | “Nội dung đã được ẩn” | Có |
| Trang bị gỡ | “Bản này đã bị gỡ sau khi kiểm duyệt.” | Có (`O-17@r2`) |
| Bàn viết, bản công khai bị thu hồi | “Bản công khai đã bị gỡ sau kiểm duyệt. Tác phẩm vẫn thuộc về bạn: bạn có thể gửi bản mới hoặc phản đối quyết định.” | Đề xuất |
| Hộp thoại xóa | Tiêu đề “Xóa tác phẩm?”; nội dung “Tác phẩm sẽ bị xóa vĩnh viễn và không khôi phục được.” Bài từng công khai thêm “Đường dẫn cũ sẽ hiện ‘Nội dung đã được tác giả xoá’ cùng các nhận xét còn hợp lệ.”; nút “Xóa vĩnh viễn” và “Hủy” | Đề xuất (`O-10@r2`) |

Không có nút “Gỡ cả bài” hay “Điều tra” ở bất kỳ màn kiểm duyệt nào. Copy cho tác giả không gọi
thu hồi công khai là “xóa”. Nhãn `Đã gỡ` của lifecycle `removed` chỉ còn cho dữ liệu cũ.

## 10. Model và kiểm thử cho PR2

- **Model:** bỏ `adminRemove` khỏi `publication.qnt`, scenario `moderation_removed` và
  counterexample `tombstone-removed-as-hidden` khỏi `tombstone.qnt`, scenario `investigation`,
  invariant `readsAreAuthorized`/`investigatorHasNoConflict` và counterexample `wrong-read` khỏi
  `governance.qnt`. Cập nhật replay và số bước ở [behavior/publication](../../../services/vink-app/behavior/publication/README.md).
  Thêm bước xóa từ trạng thái bị gỡ sau kiểm duyệt ra `Unavailable`.
- **Pure/application:** không lệnh nào tạo `Lifecycle::Removed`. `Delete` từ mỗi trạng thái cho
  đúng provenance. Kết quả muộn sau xóa là `target_gone`.
- **PostgreSQL:** xóa tài khoản với bài bị gỡ sau kiểm duyệt ghi tác giả xóa, reader `404`. Chi
  tiết ca đã kết luận hoặc đã đóng không trả thân bài. Ca can thiệp trên bản không phải con trỏ hiện
  hành bị từ chối. Chuyển riêng tư làm moderator mất quyền đọc snapshot ngay. Hồ sơ phản đối mở cho
  admin đọc đúng bản; đóng thì mất quyền. Không ghi âm tăng trưởng Điểm Vink.
- **Web/E2E (PR3):** moderator không thấy hành động gỡ cả bài. Tác giả thấy copy thu hồi khác copy
  xóa. Hộp thoại xóa không khôi phục. URL cũ đúng với từng hàng của §4.

## 11. Thứ tự và bàn giao

PR2 bắt đầu sau khi PR này vào `develop`: bỏ đường ghi gỡ cả bài và điều tra, siết đọc của kiểm
duyệt, sửa luồng xóa tài khoản, thêm route xóa cho trạng thái đã chốt. PR3 làm Web, thông điệp và E2E
theo contract của PR2. Các phần phụ thuộc đề xuất ở §8 chỉ triển khai sau signoff đúng revision.

**Tham chiếu còn dùng nhãn cũ.** Các đoạn sau mô tả trạng thái `removed` như một ca có thật. Chúng
vẫn đúng với dữ liệu cũ, và owner triển khai cập nhật khi PR2/PR3 chạm tới:
[Lượt xem](../work-views/specification.md) (OQ-4, L-14) và [registry](../work-views/implementation.md),
[Thông báo](../notifications/architecture.md) (bảng biến cố nguồn),
[Lưu bài](../saved-works/implementation.md) cùng [hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/saved-works.md),
[hashtag](../discovery/hashtags.md), [xếp hạng](../discovery/ranking.md),
[đề xuất lưu trữ nội dung](../writing/content-storage-proposal.md) và
[sổ kiến trúc D-12](../../architecture/decision-log.md). Bundle nhập và proposal đã có giữ nguyên bytes.
