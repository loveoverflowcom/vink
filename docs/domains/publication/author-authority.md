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
   không phải chữ ký digest). Registry ghi hướng này ở `ADM-03@r3`, `ADM-09@r2`, `ADM-10@r2`; ba
   revision `PENDING` chờ signoff đúng revision/SHA-256. Tới lúc đó `cargo xtask decision query`
   vẫn trả r1 làm current. `O-08@r2` và `O-10@r2` `PRODUCT_CONFIRMED` ngày 25/12/2026.
   Điểm chưa chốt còn ở proposal `O-17@r3` (`PENDING`); `O-17@r2` vẫn `PRODUCT_CONFIRMED` hiện hành.
   Review [PR #697](https://github.com/loveoverflowcom/vink/pull/697) đồng ý hướng của sáu revision và
   đề nghị các chỉnh sửa đã đưa vào payload hiện tại; review đó không phải signoff.
2. **Kiến trúc:** không ADR mới. Cách ghi registry theo `CHOICE-01 A` bên dưới.
3. **Triển khai:** Backend #691 dùng luồng xóa và phạm vi đọc ở [registry Publication](implementation.md#tác-giả-xóa-tác-phẩm-691). §7 ghi hiện trạng lịch sử trước #691.
4. **Bằng chứng:** Phần PR1 kiểm tĩnh tài liệu và registry. PR2 ghi lệnh, SHA và phạm vi bằng chứng trong [#691](https://github.com/loveoverflowcom/vink/issues/691).

## 1. Quyết định ngày 30/11/2026

Nguyên văn của chủ sản phẩm trong #690:

> “Tôi có chút thay đổi, vì mục đích kiểm duyệt chỉ là không cho công khai, nên admin sẽ không trực tiếp đọc bài riêng tư / chỉ mình tôi của tác giả , mà chỉ ngăn công khai, xuất bản là được. Quyền gỡ là quyền của tác giả”

Diễn giải triển khai, không mở rộng quyền:

- Vink kiểm soát quyền **xuất bản**, không sở hữu tác phẩm. Chỉ tác giả chủ động xóa tác phẩm.
- Admin và moderator tác phẩm từ chối xuất bản bản được gửi duyệt và thu hồi xuất bản bản đang công
  khai. Không ai ngoài tác giả xóa `WorkId`, sửa chữ, đổi audience, gửi duyệt hay công khai thay tác giả.
- Kiểm duyệt không đọc bản nháp hay nội dung “Chỉ mình tôi” theo chức vụ. Không có đặc quyền điều
  tra lại một bản đã trở thành riêng tư.
- Thu hồi xuất bản không đồng nghĩa xóa tác phẩm. Xóa tài khoản vẫn do chủ tài khoản yêu cầu
  theo DEL-01..08.

Giữ nguyên ngoài phần delta: DEL-01..08, `O-03@r2`, `O-05@r2`, `O-17@r2`, REP Q13/Q41
(`VDR-REPUTATION@r1`), quyền gửi revision mới và phản đối. Không cần hạ tầng mới.

**Thuật ngữ.** Hành động kiểm duyệt trên tác phẩm không dùng chữ “gỡ”. Identifier nội bộ giữ nguyên khi
vẫn đúng nghiệp vụ (`ReviewWithdrawn`, `review_withdrawn`).

| Cách gọi cũ | Dùng | Ai |
| --- | --- | --- |
| Từ chối kiểm duyệt | Từ chối xuất bản | Evaluator (kết quả), moderator, admin |
| Bác bản đang đăng, admin gỡ tác phẩm | Thu hồi xuất bản | Moderator `works`, admin |
| Gỡ cả bài, gỡ toàn bộ tác phẩm | Xóa tác phẩm | Chỉ tác giả |
| Ẩn tác phẩm | Chỉ mình tôi (trang ở URL cũ vẫn là “trang ẩn”) | Tác giả |
| “Bản này đã bị gỡ sau khi kiểm duyệt.” | “Bản công khai đã bị thu hồi sau kiểm duyệt.” (đề xuất `O-17@r3`) | Trang ở URL cũ |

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
| Sở hữu và vòng đời (`Lifecycle`) | Tác giả; chủ tài khoản qua DEL | Xóa tác phẩm | Xóa tác phẩm, khôi phục |
| Audience và ý định công khai | Tác giả | Lưu bản, công khai bản r (kèm generation), Chỉ mình tôi | Đổi audience, gửi duyệt hay công khai thay tác giả |
| Quyết định theo revision và con trỏ công khai | Evaluator (chỉ nộp kết quả), moderator trong grant, admin; guard xuất bản | Duyệt hoặc từ chối xuất bản bản đã gửi; thu hồi xuất bản bản đang công khai | Quyết định trên bản chưa gửi; sửa chữ |

| Tên trong sản phẩm | Tên trong code/API | Trạng thái |
| --- | --- | --- |
| Tác giả xóa tác phẩm | AuthorCommand::Delete, Lifecycle::AuthorDeleted(DeletionProvenance) | HTTP POST /api/v1/works/{work_id}/delete dùng chung writer với account retirement |
| Trang thay thế | `WorkAccessPlan::AuthorTombstone`, reader `author_deleted` | Có |
| Trang ẩn | `WorkAccessPlan::AuthorHidden`, reader `hidden` | Có |
| Thu hồi xuất bản, trang thu hồi xuất bản | `record_review` không-Approved trên con trỏ → `review_withdrawn`, `WorkAccessPlan::ReviewWithdrawn` | Có |
| Gỡ cả bài (cũ) | `Publication::admin_remove`, `Lifecycle::Removed`, cột `lifecycle = 'removed'` | Thu hồi; dữ liệu cũ đọc như không tìm thấy |
| Điều tra riêng (cũ) | `domain::moderation::investigation` | Đã bỏ khỏi core và model ở #691 |

## 3. Phạm vi đọc của kiểm duyệt (MOD-15)

| Trạng thái của revision | Moderator `works` | Admin |
| --- | --- | --- |
| Nháp riêng tư, bản chưa gửi duyệt | Không | Không |
| Đang được gửi duyệt hợp lệ, ca mở trong phạm vi, không tự né | Có, đúng snapshot đó | Có, đúng snapshot đó |
| Đang công khai | Có, như mọi người đọc | Có, như mọi người đọc |
| Đã từ chối xuất bản hoặc đã thu hồi, ca đã đóng | Không | Không |
| Tác giả chuyển “Chỉ mình tôi” | Không, kể cả bản từng công khai | Không |
| Tác giả chủ động phản đối, hồ sơ còn mở | Không | Chỉ admin có quyền kết luận, đúng snapshot bị phản đối; không đọc revision khác hay lịch sử revision |
| Tác giả đã xóa | Không | Không |

Evaluator chỉ nhận snapshot của job mở (MOD-05). Moderator `comments` đọc snapshot nhận xét của ca;
thân bài chỉ khi bài đang công khai (`plan_comment_review_context`).

Quyền đọc được kiểm lại ở mỗi lần đọc. Tác giả chuyển riêng tư, xóa, rút ý định công khai; ca
hay hồ sơ đóng; người đọc mất grant hay bị khóa đều chấm dứt quyền ở lần kiểm kế tiếp. Không đường
đọc nào là ngoại lệ: API, CLI, xuất dữ liệu, log hay bản sao lưu. Lịch sử quyết định giữ ID
revision, digest, policy, actor, căn cứ quyền và mã lý do, không kèm thân bài.

[Lịch sử dành cho Vink Admin](../moderation/community-moderation-v1.md#lịch-sử-và-dữ-liệu-được-xem)
dùng metadata theo #747. Tra lịch sử không gia hạn quyền đọc thân bài sau khi ca hay hồ sơ đóng.

## 4. Ma trận vai trò × trạng thái (AC-03)

“Người khác” gồm khách và thành viên không phải tác giả. Mã HTTP là reader hiện hành
(`GET /api/v1/works/{id}/reader`). Trang thay thế, trang ẩn và trang thu hồi trả `200` với `noindex`
và `no-store` (PUB-04 bỏ đề xuất `410` cũ).

| Trạng thái | Người khác ở URL cũ | Tác giả | Evaluator | Moderator `works` | Admin |
| --- | --- | --- | --- | --- | --- |
| Nháp, riêng tư chưa từng công khai | `404` như không tồn tại | Đọc/sửa; lưu bản; gửi duyệt; xóa → không để lại gì | Không | Không | Không |
| Chờ duyệt bản r, chưa có bản công khai | `404` | Như trên; Chỉ mình tôi rút job, đóng ca và phản đối | Snapshot r của job mở | Đọc r trong ca mở; duyệt, từ chối xuất bản, ghi đè AI | Như moderator; nhận lại ca |
| Công khai r1, bản r2 chờ hoặc bị từ chối | Đọc r1 | Gửi bản mới, Chỉ mình tôi, xóa | Snapshot r2 của job mở | Đọc r1 như mọi người; r2 khi ca r2 mở; từ chối r2 không chạm r1 (PUB-02); thu hồi xuất bản r1 | Như moderator |
| Công khai | Đọc bài, thảo luận theo luật thường | Gửi bản mới; Chỉ mình tôi → trang ẩn; xóa → trang thay thế | Không | Thu hồi xuất bản | Như moderator |
| Trang ẩn (tác giả chuyển Chỉ mình tôi sau khi công khai) | `200` “Nội dung đã được ẩn” + nhận xét đủ điều kiện | Đọc mọi bản; công khai lại (duyệt lại theo PUB-06); xóa → trang thay thế (`O-05@r2`) | Không, trừ khi tác giả gửi lại | Không đọc thân bài | Không đọc thân bài; không điều tra |
| Bị thu hồi xuất bản (`review_withdrawn`, `O-17@r2`) | `200` tên tác giả + câu thông báo + nhận xét đủ điều kiện | Gửi bản mới; phản đối quyết định của AI hoặc moderator; Chỉ mình tôi → `404`; xóa → `404` (đề xuất `O-17@r3`) | Chỉ snapshot của lượt gửi mới | Không đọc bản bị thu hồi; đọc bản mới trong ca mở | Đọc bản bị thu hồi chỉ khi hồ sơ phản đối đang mở |
| Tác giả xóa bài đang công khai hoặc đang ở trang ẩn | `200` “Nội dung đã được tác giả xoá” + nhận xét đủ điều kiện | Không lệnh; terminal (`O-10@r2`) | Không | Không | Không |
| Tác giả xóa bài chưa từng công khai, riêng tư không có trang ẩn, hoặc bị thu hồi xuất bản | `404`, không đọc nhận xét | Không lệnh | Không | Không | Không |
| `removed` có sẵn | `404`, không đọc nhận xét | Không lệnh; chủ đã bị retire (§7) | Không | Không | Không |

Câu thông báo trên trang thu hồi hiện là “Bản này đã bị gỡ sau khi kiểm duyệt.” (`O-17@r2`). Đề xuất
`O-17@r3` đổi thành “Bản công khai đã bị thu hồi sau kiểm duyệt.”; PR3 chỉ đổi copy sau signoff.

**Ở URL cũ (COM-11, `O-03@r2`, `O-17@r2`).** Trên trang ẩn, trang thay thế và trang thu hồi: người
khác đọc nhận xét đã duyệt; người viết thấy thêm nhận xét chờ/bị từ chối của mình và tự gỡ được;
ca nhận xét đã gửi tiếp tục theo snapshot nhận xét. Nhận xét, phản hồi, bản sửa, Thấm và Ưng mới
bị chặn ở server. Trên trang `404`, không đọc và không ghi. Lưu bài mới chỉ được tạo khi có
publication công khai đọc được.

### Tác giả là tài khoản bot

Quy tắc đích từ [#1269](https://github.com/loveoverflowcom/vink/issues/1269) ngày 24/12/2026, `NOT_IMPLEMENTED`. Bot là tác giả của
tác phẩm mình nộp và theo ma trận trên, trừ các khác biệt sau. Nguồn: [ACC-06](../accounts/README.md#acc-06),
[MOD-17](../moderation/README.md#mod-17). Quyền của Moderator cần bổ nhiệm Product còn hiệu lực. Quyền của Admin cần ghế và phiên Staff hợp lệ. Ghế Admin không cấp quyền kiểm duyệt trên Product.

Các điểm [N5, N7, N8 và N13](../accounts/bot-accounts.md#1-điểm-đã-chốt) đã chốt ngày 25/12/2026. Ở mọi trạng thái bot không được đổi cài đặt bình luận, mở phản đối hay xóa vĩnh viễn. Thu hồi bản công khai vẫn cần lý do chính sách.

| Trạng thái | Bot | Evaluator | Moderator `works` | Admin |
| --- | --- | --- | --- | --- |
| Nháp, riêng tư | Đọc, sửa, chụp bản, nộp kèm mức duyệt. Không xóa vĩnh viễn (N8) | Không | Không | Không |
| Chờ duyệt bản r, mức `moderator` | Đọc trạng thái, chuyển riêng tư | Không, ở mọi chế độ duyệt | Đọc r trong ca mở. Duyệt hoặc từ chối, kể cả vì lý do biên tập | Như Moderator, qua phiên Staff |
| Chờ duyệt bản r, mức `admin` | Như trên. Nộp lại ở mức thấp hơn vẫn cần Admin | Không | Không thấy, đọc, nhận hay quyết định ca | Đọc r trong ca mở. Duyệt hoặc từ chối |
| Công khai r1, bản r2 chờ mức `admin` | Như trên | Không | Đọc r1 như mọi người. Thu hồi r1, kể cả khi Admin đã duyệt. Không biết có r2 | Thu hồi r1. Duyệt hoặc từ chối r2 |
| Bị từ chối hoặc bị thu hồi | Đọc lý do, sửa rồi nộp bản mới cùng tác phẩm. Không phản đối (N7) | Không | Theo mức của bản mới | Theo mức của bản mới |
| Bot bị đình chỉ | Từ chối ngay yêu cầu tiếp theo. Mở lại không tự đăng | Không | Chỉ thấy ca mức `moderator`, không được duyệt đăng. Vẫn được thu hồi đúng bản công khai, kể cả bản do Admin duyệt | Giữ ca ở cả hai mức, tạm dừng đăng. Vẫn được thu hồi đúng bản công khai |

Với mọi tác giả, thu hồi r1 không phụ thuộc vào việc r2 đang chờ: r2 giữ nguyên ca và ý định đăng (PUB-02, MOD-13).
Tại `cd810c77`, `post_review_version` và `unpublish_work` còn đòi bản đang công khai trùng bản tác giả nộp gần nhất,
nên chưa thu hồi được r1 trong trường hợp này. [#1281](https://github.com/loveoverflowcom/vink/issues/1281) sửa độ lệch đó.

## 5. Chuyển trạng thái

| Từ | Actor | Lệnh | Điều kiện kiểm tại commit | Kết quả |
| --- | --- | --- | --- | --- |
| Đang hoạt động | Tác giả | Công khai r | Chủ sở hữu, standing, receipt, generation (PUB-01/06) | Theo [PUB-06](../moderation/publication-moderation.md#56-gửi-duyệt-theo-phiên-bản-pub-06) |
| Chờ duyệt r | Tác giả | Chỉ mình tôi | Generation | Job `withdrawn`, ca và phản đối đóng; kết quả muộn `withdrawn`/`case_closed`; có bản công khai thì thành trang ẩn, không thì `404` |
| Công khai r1, ca r2 mở | Moderator `works`, admin | Từ chối xuất bản r2 | Grant đúng phạm vi, ca đang mở, phiên bản ca và quyết định | r2 bị từ chối; r1 giữ công khai |
| Công khai r1 | Moderator `works`, admin | Thu hồi xuất bản r1 | Grant, ca can thiệp trên đúng con trỏ hiện hành, lý do | Con trỏ rút; `review_withdrawn`; tác giả nhận `work.moderation.decided` (NOTIF-03) |
| Bị thu hồi xuất bản | Tác giả | Công khai bản mới r3 | Như công khai | Ca mới; khi r3 được duyệt, bài thay trang thu hồi |
| Bị thu hồi xuất bản | Tác giả | Phản đối | Quyết định bất lợi của AI hoặc moderator, đúng phiên bản (MOD-10) | Hồ sơ mở; admin kết luận; đảo chỉ công khai lại khi ý định hiện hành trỏ đúng bản |
| Bị thu hồi xuất bản | Tác giả | Chỉ mình tôi | Generation | Đóng trang và rút tên tác giả (`O-17@r2` mục 5) |
| Đang hoạt động | Tác giả | Xóa | Phiên hợp lệ, chủ sở hữu, standing, receipt, generation | Provenance và URL theo bảng dưới. Đóng job, ca và phản đối; kết quả muộn `target_gone` |
| Đang hoạt động | Chủ tài khoản qua DEL | Retire từng tác phẩm | Biên nhận DEL | Như tác giả xóa ở từng trạng thái. Hiện code ghi `removed` cho bài bị thu hồi xuất bản (§7) |
| `AuthorDeleted`, `Removed` | Bất kỳ | Mọi lệnh | — | Từ chối, không hồi sinh |
| Đang hoạt động | Moderator, admin | Xóa tác phẩm | — | **Không có lệnh** |
| Bất kỳ | Admin | Mở hoặc đọc hồ sơ điều tra | — | **Không có lệnh** |

Thu hồi xuất bản cần một ca trên đúng con trỏ hiện hành. Ca can thiệp mở trên bản cũ, bản bị từ
chối hay bản không còn công khai không cấp quyền đọc bản đó.

**Sau khi tác giả xóa**

| Trạng thái trước khi xóa | Provenance | URL cũ | Đọc nhận xét qua URL cũ | Trạng thái quyết định |
| --- | --- | --- | --- | --- |
| Nháp hoặc riêng tư, chưa từng công khai | `AuthorDeleted(Hidden)` | `404` | Không | `PUB-05` D |
| Đang công khai | `AuthorDeleted(PublicTombstone)` | Trang thay thế | Có | `PUB-04` |
| Đang ở trang ẩn | `AuthorDeleted(PublicTombstone)` | Trang thay thế | Có | `O-05@r2` |
| Bị thu hồi xuất bản | `AuthorDeleted(Hidden)` | `404` | Không | Đề xuất `O-17@r3` |

Không đọc được nhận xét qua URL cũ không có nghĩa là xóa nhận xét. Bản ghi nhận xét của người khác không
bị xóa hay sửa theo tác phẩm và giữ vòng đời riêng.

## 6. Ma trận liên miền (AC-04)

Trang ẩn và trang thu hồi đảo được (công khai lại hoặc bản mới được duyệt). Tác giả xóa là terminal.
`removed` có sẵn chỉ sinh từ luồng xóa tài khoản (§7).

| Miền | Trang ẩn | Bị thu hồi xuất bản | Tác giả xóa | `removed` có sẵn | Tài khoản tác giả bị xóa |
| --- | --- | --- | --- | --- | --- |
| Thảo luận (COM-11) | Chỉ đọc, xử lý ca đã gửi, tự gỡ | Như trang ẩn, kèm tên tác giả (`O-17@r2`) | Trang thay thế: như trang ẩn. `404`: thread không đọc được, bản ghi giữ | Thread không đọc được, bản ghi giữ | DEL-06 |
| Thấm/Ưng ([LVE](../literary-endorsement/architecture.md)) | `public_count` không có; chỉ tự gỡ; bản ghi giữ | Như trang ẩn | Như trang ẩn | Như không tìm thấy | DEL-05 |
| Lượt xem ([VIEW](../work-views/specification.md)) | Giữ số riêng, +0 | Giữ số riêng, +0 | Xóa số liệu (OQ-2) khi có route xóa | Số thuộc chủ đã retire, đã xóa theo #550 | Xóa |
| Lưu bài ([PRD §18](../../product/requirements.md#vòng-đời-và-quyền-tại-lần-đọcghi)) | “Nội dung đã được ẩn” + Bỏ lưu | Bỏ qua dòng, giữ quan hệ | Trang thay thế: “Nội dung đã được tác giả xoá” + Bỏ lưu. `404`: bỏ qua dòng | Bỏ qua dòng | Theo tác phẩm; người lưu bị xóa thì dọn quan hệ |
| Khám phá, tìm kiếm, lọc chủ đề, hồ sơ, Đề xuất, Top 100 | Rời mọi danh sách | Rời mọi danh sách; trở lại với bản mới được duyệt | Rời vĩnh viễn | Không bao giờ là ứng viên | Rời; tác giả bị loại khỏi tìm kiếm |
| Thông báo ([kiến trúc](../notifications/architecture.md)) | Gateway thu hồi đường đọc; không tiêu đề/thân; không Thấm mới | Như trang ẩn; tác giả nhận `work.moderation.decided` | Bỏ tiêu đề/thân/tác giả khỏi hydration | URL và thread không tìm thấy | Đóng inbox, bỏ định danh |
| Điểm Vink — Impact (Thấm trên tác phẩm) | “Rút về”: trừ khỏi I hiện hành, park, không ghi âm tăng trưởng; công khai lại cộng lại | Như trang ẩn; khi có bản công khai mới chỉ entitlement còn anchor hợp lệ được cộng lại | Retire terminal, không −1 | Chủ đã retire nên bị loại khỏi output | DEL-05 |
| Điểm Vink — Contribution (Ưng trên nhận xét) | Theo quyền đọc và eligibility riêng của nhận xét | Như trang ẩn | Trang thay thế: như trang ẩn. `404`: nhận xét mất quyền đọc, retire, không −1 | Như `404` | DEL-05 |
| Xóa tài khoản (DEL-04/08) | Trang thay thế | `404`, ghi tác giả xóa không trang (PR2 sửa `admin_remove`) | Theo lệnh xóa | Giữ nguyên | Dọn dữ liệu chính ≤ 30 ngày |
| Cache, READ-01 | Kiểm quyền trước ETag; validator cũ nhận `404`; `no-store` | Như trang ẩn | Như trang ẩn | `404` | Như tác phẩm |
| Sao lưu và khôi phục | Giữ theo chu kỳ hạ tầng | Như trang ẩn | Khôi phục phải áp lại hàng rào xóa trước khi mở traffic; không hồi sinh | Như tác giả xóa | Áp lại biên nhận DEL |

Mọi ô giữ hai bất biến: không đường nào trả thân bài, tiêu đề, metadata hay trích đoạn cho trạng
thái khác “Công khai”, và không lệnh nào biến trạng thái terminal về đang hoạt động. Bản sao lưu
không phải đường đọc cho kiểm duyệt.

**Lưu bài.** Ví dụ: độc giả lưu tác phẩm A. A bị thu hồi xuất bản, dòng của A rời danh sách Đã lưu
nhưng quan hệ lưu còn. Tác giả gửi bản mới và bản đó được duyệt: A hiện lại ở đúng thời điểm lưu ban
đầu, nếu độc giả chưa bỏ lưu. Không sinh thông báo riêng cho việc này.

**Điểm Vink.** Impact (I) đếm Thấm trên tác phẩm; Contribution (C) đếm Ưng trên nhận xét. Hai phần xét
eligibility riêng theo [đặc tả](../reputation/specification.md) §3–§5. Thu hồi xuất bản là sự kiện
trung tính “rút về” với I. C không mất chỉ vì bài bị thu hồi khi nhận xét vẫn đọc được trên trang thu
hồi. [Đặc tả Q41](../reputation/specification.md) xếp “admin gỡ” vào nhóm tạm thời, còn Publication
coi `removed` là terminal. Sau #690 không còn admin gỡ mới, và các dòng `removed` có sẵn thuộc chủ đã
retire nên đã bị loại khỏi output. Không cần delta cho Q13/Q41; PR2 không được ghi âm tăng trưởng
khi chuyển dữ liệu cũ.

## 7. Nguồn trong code và điểm lệch (snapshot `develop@5ae7f13e`)

Gỡ cả bài và điều tra riêng không có route HTTP, lệnh CLI hay bảng. Lệnh `vink-app admin remove`
gỡ **ghế admin**, không phải tác phẩm.

| Điểm lệch | Nguồn | Việc của PR2 |
| --- | --- | --- |
| Xóa tài khoản gặp bài bị thu hồi xuất bản gọi `admin_remove`, ghi `lifecycle = 'removed'` | `persistence/publication/retirement.rs` (`retire_owned_work`) | Ghi tác giả xóa không trang; giữ `404`; projection Lưu bài vẫn bỏ qua dòng |
| Lệnh gỡ cả bài còn ở core và application | `Publication::admin_remove`, `WorkModeration::apply_admin_remove`, `AdminRemovalTransition`, `application::moderation::plan_work_admin_removal` | Bỏ đường ghi; giữ đọc `Removed` cho dữ liệu cũ |
| Điều tra riêng còn ở core | `domain/moderation/investigation.rs`, `InvestigationId`, chú thích `ever_public` ở `domain/publication.rs` | Bỏ module, ID và tham chiếu |
| Chi tiết ca trả thân bài cho ca đã kết luận hoặc đã đóng khi tác phẩm còn audience công khai, kể cả bản bị thu hồi | `GET /api/v1/moderation/works/cases/{id}`, `persistence/moderation.rs` (truy vấn chi tiết ca) | Chỉ trả snapshot khi ca đang mở, hoặc bản đó đang công khai |
| Ca can thiệp mở được trên bất kỳ revision có quyết định của tác phẩm công khai | `persistence/moderation.rs` (mở ca can thiệp), `WorkModeration::apply_human_decision` | Chỉ mở trên đúng con trỏ hiện hành, hoặc trên bản tác giả đang gửi duyệt |
| Chi tiết phản đối | `persistence/appeals.rs` | Đã khớp: chỉ admin, hồ sơ mở, tác phẩm công khai và đang hoạt động; giữ giới hạn đúng snapshot bị phản đối |
| Lưu bài chiếu mọi `author_deleted` thành dòng trang thay thế | Migration `20261204000000_saved_works.sql` (`saved_work_targets`) | Phân biệt provenance: trang thay thế hiện dòng, `404` thì bỏ qua |

**Dữ liệu cũ.** `lifecycle = 'removed'` trên `develop` chỉ có thể sinh từ xóa tài khoản trên bài bị
thu hồi xuất bản; chủ đã retire và nội dung đã dọn. Không có bảng hay dòng hồ sơ điều tra. Mặc định giữ
`removed` là legacy terminal, chỉ đọc, `404`. Chỉ đổi nhãn một dòng sang tác giả xóa khi có bằng chứng
nguyên nhân cho đúng dòng đó, ví dụ biên nhận xóa tài khoản của chủ tác phẩm (`O-10@r2`).
Trước khi đổi, PR2 đếm số dòng trên môi trường đích, giữ `404` và thứ tự khóa. Trigger Điểm Vink và
projection Lưu bài phản ứng với đổi `lifecycle`. CHECK `lifecycle`/`deletion_provenance` và tham chiếu
trong view/trigger cần migration mới; không sửa migration đã áp dụng.

## 8. Đề xuất chờ duyệt và phần làm được ngay (AC-05)

| Điểm | Hiện hành | Đề xuất | PR2/PR3 làm được ngay | Chờ chủ sản phẩm |
| --- | --- | --- | --- | --- |
| Retention sau khi tác giả xóa | `O-08@r2` `PRODUCT_CONFIRMED` 25/12/2026; runtime chưa dọn | `O-08@r2`: hàng rào ngay; dọn ngay khi khả thi, chậm nhất 30 ngày như DEL-08 | Hàng rào hiển thị trong commit (PUB-03/04); kiểm kê nơi có bản sao nội dung | Đã chốt; job dọn chưa triển khai |
| Khôi phục | `O-10@r2` `PRODUCT_CONFIRMED` 25/12/2026 | `O-10@r2`: không thùng rác, hoàn tác hay khôi phục; `removed` cũ giữ legacy trừ khi có bằng chứng; thu hồi xuất bản không terminal | Không thêm lệnh khôi phục | Đã chốt |
| Trang thu hồi và xóa khi bị thu hồi xuất bản | `O-17@r2`: câu “Bản này đã bị gỡ sau khi kiểm duyệt.”; xóa không nêu | `O-17@r3`: câu “Bản công khai đã bị thu hồi sau kiểm duyệt.”; xóa → `404`, `AuthorDeleted(Hidden)`, bản ghi nhận xét giữ | Sửa provenance của luồng xóa tài khoản, giữ kết quả người dùng thấy | Đổi copy; route xóa của tác giả ở trạng thái này |
| Xác nhận xóa | PUB-04: xác nhận nêu không khôi phục được | `O-10@r2`: một hộp thoại, không hỏi mật khẩu hay mã | Hộp thoại; kiểm phiên và quyền sở hữu tại server | Đã chốt: không xác thực lại |
| Thông báo | NOTIF-03 có `work.moderation.decided` | Không thêm loại thông báo mới cho xóa, thu hồi hay Lưu bài | Dùng loại hiện có | — |

**Phạm vi dọn dữ liệu (`O-08@r2`)**

| Dữ liệu | Xử lý |
| --- | --- |
| Bản nháp, nội dung, mọi revision | Xóa |
| Tiêu đề, metadata snapshot, thẻ, ảnh riêng của tác phẩm | Xóa |
| Lượt xem | Xóa (OQ-2) |
| Lời nhắn và lý do kiểm duyệt dạng văn bản, payload job đánh giá, ca, hồ sơ phản đối, outbox, cache, log ứng dụng | Xóa mọi bản sao nội dung; log không được chứa nội dung ngay từ đầu |
| Nhận xét của người khác | Giữ theo vòng đời riêng |
| Nhận xét của chính tác giả bài | `O-08@r2` chưa nêu. Đề xuất `O-08@r3` và `O-09@r3` (`PENDING`): giữ, ghi là “Tác giả” trên trang thay thế và trang ẩn |
| Lịch sử quyết định kiểm duyệt | Giữ tối thiểu: mã lý do, actor, căn cứ quyền, policy, phiên bản; không thân bài hay trích đoạn |
| `WorkId`, provenance, thời điểm, ID và digest revision, con trỏ tombstone, receipt | Giữ tối thiểu, không nội dung, để chống hồi sinh và replay |
| Bản sao lưu hạ tầng | Theo chu kỳ hiện hành; khôi phục phải áp lại hàng rào xóa |

Dọn ngay khi khả thi; 30 ngày là hạn tối đa, không phải thời gian giữ có chủ đích. Không kéo dài
retention hay cấp quyền đọc để chờ các quyết định này.

## 9. Thông điệp cho PR3

| Ngữ cảnh | Câu | Trạng thái |
| --- | --- | --- |
| Trang thay thế | “Nội dung đã được tác giả xoá” | Có |
| Trang ẩn | “Nội dung đã được ẩn” | Có |
| Trang thu hồi | Hiện “Bản này đã bị gỡ sau khi kiểm duyệt.”; đề xuất “Bản công khai đã bị thu hồi sau kiểm duyệt.” | Đổi sau signoff `O-17@r3` |
| Thông báo cho tác giả khi bị thu hồi (`work.moderation.decided`) | Tiêu đề “Đã thu hồi xuất bản”; nội dung “Tác phẩm vẫn thuộc về bạn. Bạn có thể chỉnh sửa và gửi duyệt lại.”; liên kết “Xem lý do” mở chi tiết quyết định (P-12A) | `DESIGN_PROPOSED` |
| Bàn viết, bản công khai bị thu hồi | “Bản công khai đã bị thu hồi sau kiểm duyệt. Tác phẩm vẫn thuộc về bạn: bạn có thể gửi bản mới hoặc phản đối quyết định.” | `DESIGN_PROPOSED` |
| Hộp thoại xóa | Tiêu đề “Xóa tác phẩm?”; nội dung “Tác phẩm và các phiên bản của bạn sẽ bị xóa vĩnh viễn. Bạn không thể hoàn tác hành động này.”; nút “Hủy” và “Xóa vĩnh viễn” | Chốt theo `O-10@r2` |

Câu về URL cũ trong hộp thoại, nếu có, theo provenance thực tế ở §5: chỉ bài đang công khai hoặc đang
ở trang ẩn mới để lại trang thay thế cùng nhận xét; bài bị thu hồi xuất bản hay chưa từng công khai thì
URL cũ trả không tìm thấy. Component và token do PR3 chọn. Không thùng rác, không Undo.

Không có nút xóa tác phẩm, “Gỡ cả bài” hay “Điều tra” ở bất kỳ màn kiểm duyệt nào. Copy cho tác giả
không gọi thu hồi xuất bản là “xóa” hay “gỡ”. Nhãn `Đã gỡ` của lifecycle `removed` chỉ còn cho dữ liệu cũ.

## 10. Model và kiểm thử cho PR2

Bỏ chức năng không được làm giảm độ bao phủ. Mỗi quyền bị bỏ cần negative control chứng minh không
còn đường nào thực hiện được.

- **Model:** bỏ `adminRemove` khỏi `publication.qnt`. Trong `tombstone.qnt`, giữ scenario đọc dữ liệu
  `removed` có sẵn (`Unavailable`) nhưng bỏ bước tạo `removed`. Thêm bước xóa từ trạng thái bị thu hồi
  xuất bản ra `Unavailable`. Trong `governance.qnt`, bỏ hành động mở và đọc hồ sơ điều tra nhưng
  **giữ** invariant `readsAreAuthorized` với nghĩa MOD-15 mới: mọi lần đọc thân bài của kiểm duyệt phải
  là bản đang công khai, snapshot của ca mở trong phạm vi, hoặc snapshot đang bị phản đối với admin
  khi hồ sơ mở. Thay counterexample `governance-wrong-read` bằng negative control đọc bản nháp, bản
  riêng tư, bản qua ca đã đóng, bản đã xóa và revision khác khi phản đối. Cập nhật replay và số bước ở
  [behavior/publication](../../../services/vink-app/behavior/publication/README.md).
- **Pure/application:** không lệnh nào tạo `Lifecycle::Removed`. `Delete` từ mỗi trạng thái cho
  đúng provenance theo §5. Kết quả muộn sau xóa là `target_gone`.
- **PostgreSQL:**
  - Xóa tài khoản với bài bị thu hồi xuất bản ghi tác giả xóa, reader `404`.
  - Chi tiết ca đã kết luận hoặc đã đóng không trả thân bài của bản không còn công khai.
  - Ca can thiệp trên bản không phải con trỏ hiện hành bị từ chối.
  - Chuyển riêng tư làm moderator mất quyền đọc snapshot ngay.
  - Hồ sơ phản đối mở cho admin đọc đúng bản bị phản đối; moderator, hồ sơ đóng hay revision khác bị từ chối.
  - Mọi endpoint và lệnh CLI đọc của kiểm duyệt có negative control cho bản nháp, bản riêng tư và bản đã xóa.
  - Không ghi âm tăng trưởng Điểm Vink.
  - Sau khi dọn, lời nhắn, payload job và log không còn bản sao nội dung.
- **Web/E2E (PR3):** moderator không thấy hành động xóa tác phẩm hay điều tra. Tác giả thấy copy thu
  hồi khác copy xóa. Hộp thoại xóa không có hoàn tác. URL cũ đúng với từng hàng của §4 và §5.

## 11. Thứ tự và bàn giao

PR2 bắt đầu sau khi PR này vào `develop`: bỏ đường ghi gỡ cả bài và điều tra, siết đọc của kiểm
duyệt, sửa luồng xóa tài khoản, thêm route xóa cho trạng thái đã chốt. PR3 làm Web, thông điệp và E2E
theo contract của PR2. Các phần phụ thuộc đề xuất ở §8 chỉ triển khai sau signoff đúng revision.

**Tham chiếu còn dùng nhãn cũ.** Các đoạn sau mô tả trạng thái `removed` như một ca có thật. Chúng
vẫn đúng với dữ liệu cũ, và owner triển khai cập nhật khi PR2/PR3 chạm tới:
[Lượt xem](../work-views/specification.md) (OQ-4, L-14) và [registry](../work-views/implementation.md),
[Thông báo](../notifications/architecture.md) (bảng biến cố nguồn),
[Lưu bài](../saved-works/implementation.md) cùng [hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/saved-works.md),
[phân loại V2](../discovery/taxonomy-v2.md), [xếp hạng](../discovery/ranking.md),
[đề xuất lưu trữ nội dung](../writing/content-storage-proposal.md) và
[sổ kiến trúc D-12](../../architecture/decision-log.md). Bundle nhập và proposal đã có giữ nguyên bytes.
