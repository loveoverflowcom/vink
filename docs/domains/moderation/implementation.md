# Work moderation runtime — MOD-RUNTIME-01 (#159 và phần hoàn thiện sau #170)

**Phạm vi:** lưu quyết định kiểm duyệt tác phẩm, consumer đánh giá trong `vink-worker`, ghế admin,
grant và nhóm, ca duyệt, dừng/bật tự động và trang ở URL cũ sau khi bản đang đăng bị bác
(`O-17@r2`), trang ẩn, phản đối quyết định và chi tiết kiểm duyệt dành cho tác giả. Nguồn luật: MOD-01..15, PUB-05/06, INV-08 trong [PRD](../../product/requirements.md),
[đặc tả](publication-moderation.md), [DecisionDelta](../../product/product-decision-history.md)
và [registry quyết định](../../decisions/README.md).

Bốn chiều trạng thái:

1. **Product decision:** MOD-07..15 theo DecisionDelta 10/11 và 11/11; `O-17@r2` là
   `PRODUCT_CONFIRMED`. `O-18@r1` (thời hạn grant mặc định) vẫn `OPEN`. Runtime dùng `expires_at`
   tùy chọn theo từng grant. Ngoại lệ bootstrap mock ngày 25/11/2026 ([#536](https://github.com/loveoverflowcom/vink/issues/536),
   PRD MOD-06) có nguồn là lời chủ sản phẩm trong issue. Proposal
   [`VDR-WORK-MOCK-EVALUATOR-BOOTSTRAP@r1`](../../decisions/proposals/moderation/VDR-WORK-MOCK-EVALUATOR-BOOTSTRAP.r1.toml)
   giữ `PENDING` tới khi có signoff đúng revision.
2. **Architecture decision:** không có ADR mới. Thứ tự khóa, lease và hàng ca duyệt dưới đây là
   thiết kế triển khai, không phải quyết định `Accepted`.
3. **Implementation level:** `persistence-api` + `worker-provider` (evaluator kịch bản; từ
   #536 chạy mặc định ở mọi profile, production chỉ có `approve`; OpenAI omni-moderation bật bằng
   cấu hình, [mục 3.2](#32-openai-omni-moderation)) + `web` + governance cho bình luận: reader thay thế, hàng ca tác phẩm, phản đối,
   dừng/bật tự động và kiểm quyền tại commit. ADM-01@r3 dùng bổ nhiệm cho một principal trên cả Works và Comments. Vink Admin có
   màn duyệt, ẩn, khôi phục nhận xét và màn bổ nhiệm Moderator. Bình luận chưa dùng `ReviewCase`.
4. **Verification evidence:** xem mục 7.

Lệnh nội bộ `vink-app moderator appoint|renew <principal> <RFC3339|never> <note>` và
`revoke <principal>` dùng owner `persistence::moderation::appointments`. Lệnh cấp Comments cũ
đã nghỉ. Staff HTTP dùng cùng owner để bổ nhiệm, gia hạn, thu hồi và ghi căn cứ tại commit. Owner Staff sẽ rà bỏ các trường scope
cũ khỏi DTO quản trị khi kiểm xong các caller đọc lịch sử. Trước khi xóa `GrantScope::Work` và nhánh SQL phân trang theo danh sách WorkId, owner App/Moderation phải thay oracle kế hoạch truy vấn và đối chiếu decoder Staff. Resolver V1 luôn trả toàn Vink cho bổ nhiệm hợp lệ. Nhóm và các FK giải thích quyết định
cũ được giữ. Ở Product, hồ sơ, nhận xét, phản hồi chỉ trả huy hiệu của người viết.

### Màn duyệt tác phẩm trên Product Web (#1298)

`/moderation` và `/moderation/cases/:id` dùng API hai cửa sẵn có qua cửa Product. Trang vỏ không mang dữ liệu của bài,
trình duyệt đọc sau khi phiên xác nhận `CurrentAccount.moderation.works`. Mã ở `apps/vink-web/src/pages/moderation/`,
bố cục và luật trạng thái ở [LayoutSpec R2](product-moderation-layout.md). `CaseSummary` có thêm `author_name`, `avatar`,
`excerpt`; `CaseDetail` có thêm `avatar`. Trích đoạn lấy từ đúng bản đã gửi, ảnh đại diện đi qua `public_author_attribution`.
Kiểm bằng `cargo xtask verify web --scenario moderator-review` và PG `moderation_queue`.

### User Report V1 (#800)

Mức triển khai `persistence-api` của #800 áp dụng [OP-05 A](README.md#mod-16) theo lựa chọn
của Mạnh ngày 04/12/2026. App yêu cầu phiên Product và standing Active theo [MOD-16](README.md#mod-16).
App ghim phiên bản đích khi gửi. PostgreSQL nhận biên nhận theo người gửi và key, gom báo cáo nội dung
chưa kết thúc theo phiên bản, và dùng bộ đếm hạn mức hiện có. Hàng chờ Product đòi một bổ nhiệm Moderator
còn hiệu lực. Hàng chờ Staff đòi ghế Admin và đứng riêng theo loại phản hồi hoặc chuyển cấp.
Cả hai đường kiểm lại standing và thẩm quyền dưới khóa trước commit, kèm version và lý do xử lý.
Metadata của hành động vào Nhật ký Staff. Lời gửi và lý do chi tiết chỉ qua hàng Staff tương ứng.

Hàng chuyển lên lọc theo trạng thái trước khi phân trang. Migration `20270118000000` thêm chỉ mục riêng `user_reports_escalated_status_queue` theo trạng thái và ID giảm dần, giữ chỉ mục cũ khi không lọc. Có thể hạ bằng `migrations-rollback/20270118000000_escalated_report_status.down.sql` mà không đổi hàng báo cáo. Dự trù thời gian chặn ghi khi tạo chỉ mục. Admin có thể đọc App cũ nhờ cờ khả năng trên trang đầu. Chỉ chi tiết Staff nhận email theo lô của những người được phép hiện và giờ công khai bản khác theo [hợp đồng Staff](admin-staff-contract.md#phản-hồi--881).

Migration `20261226000000` thêm báo cáo, biên nhận và lịch sử xử lý ghi nối tiếp. Dừng App và chuyển về binary cũ trước khi hạ schema. Down script từ chối khi có dữ liệu
báo cáo. Sau lần nhận đầu tiên, giữ schema và dùng roll-forward. Migration `20270117000000` mở rộng `status`/`disposition` thêm `content_changed` (theo `VDR-REPORT-RESOLUTION@r2`, #1461) và ràng buộc không áp dụng cho `account_privacy_tech`; down script `migrations-rollback/20270117000000_report_content_changed.down.sql` từ chối quay lui khi đã có bản ghi dùng `content_changed`. [Hợp đồng](../../../services/vink-app/contracts/http/v1/README.md#user-report-v1-800)
và lane `cargo xtask verify api pg --domain reports` sở hữu thao tác và phép kiểm.

## 1. Lưu trữ (`20261117000000_work_moderation_runtime.sql`)

| Bảng/cột | Nội dung |
| --- | --- |
| `work_publications` | Thêm `hidden_*`, `review_withdrawn_*`, `ever_public`, `public_epoch`; backfill theo con trỏ cũ. |
| `work_revision_moderation` | Mỗi quyết định giữ `policy_version`, provenance `moderator` (kèm `moderator_grant_id`) và `policy_rereview`. Gửi lại một quyết định pending giữ version. Mở lại approval dưới policy mới tăng đúng một version theo [quy tắc re-review và backout](../publication/implementation.md#duyệt-lại-khi-policy-thay-đổi-275). |
| `work_revision_decision_history` | Mỗi `decision_version` một dòng chỉ thêm: trạng thái, provenance, người quyết, grant, lý do, `evaluation_id`, `case_id` hoặc `appeal_id`. |
| `work_evaluation_jobs` | Thêm `leased`, `withdrawn`, `rerouted`, `quarantined`, `claim_generation`, `claimed_by`, lease, `available_at`, `attempts` / `max_attempts` (3), `scenario`, `last_error`. |
| `moderation_admin_seats` / `_audit` | CLI operator và HTTP Staff dùng cùng giao dịch cấp/thu hồi ghế. Audit ghi actor, đích và lý do khi có thay đổi. |
| `moderation_groups`, `moderation_group_members`, `moderation_grants` | Bổ nhiệm có `capability=moderator` và FK principal, tối đa một dòng chưa thu hồi mỗi người. ID cấp cũ vẫn được truy từ lịch sử. |
| `moderator_appointment_events` | Sự kiện bổ nhiệm, gia hạn, thu hồi và thời hạn. Lệnh Staff lưu principal của Admin thực hiện. Work/Comment decisions giữ actor và FK của căn cứ đã dùng. |
| `moderation_directory_audit` | Cấp, thu hồi, tạo nhóm, thêm/bớt thành viên. |
| `comment_moderation_decisions` (`20261119000000`) | Audit chỉ thêm. `CHECK` và hai FK buộc đúng dạng `legacy_grant`, `governance_grant` hoặc `admin`. Trigger khi ghi kiểm tra actor, ghế hoặc grant, capability, phạm vi và hiệu lực tại `decided_at`. Dòng legacy giữ nguyên ID grant và lịch sử. |
| `moderation_cases`, `moderation_case_notes` | Tối đa một ca mở mỗi revision. Ca gắn digest và `decision_version`. Ghi chú nội bộ chỉ được lưu khi CAS version thành công. |
| `moderation_automation_state` / `_audit` | Chế độ, version, người đổi và lý do. |

Script rollback từ chối chạy khi đã có ca, grant, nhóm, ghế admin, audit, lịch sử quyết định,
provenance chỉ con người tạo, trạng thái job mới hay trang bị gỡ đang được phục vụ.

### Hậu kiểm sau công khai (#797)

GET `post-review` trên tác phẩm hoặc nhận xét trả CAS trong ngữ cảnh của reviewer.
Product và Staff dùng cùng writer cho ba lệnh POST trong catalog. Thu hồi khóa
con trỏ đang đọc được, revision và decision version. Đích là bản đang công khai,
kể cả khi tác giả đã nộp bản mới hơn: bản mới giữ nguyên ca, ý định đăng và job
(#1281, PUB-02). Trả 409 khi bản đang công khai đã đổi hoặc đang có ca mở trên chính
bản đó. Quyết định trên bản đã xuất bản đi qua owner của ca, lịch sử và outbox
trong một giao dịch. URL Reader chuyển sang `review_withdrawn` theo O-17@r2.

Ẩn chỉ nhận bình luận đang được công khai trên bài đang đọc được. Bản ghi ẩn
giữ version, digest của định dạng và nội dung, actor, căn cứ và lý do. Gỡ của tác
giả và gỡ theo cơ chế cũ vẫn terminal. Dữ liệu lịch sử không có căn cứ ẩn mới.
Hai surface dùng chung hạn mức kỹ thuật thử nghiệm 30 thay đổi hậu kiểm/phút/người, kể cả yêu cầu reject hoặc conclude qua route cũ.
<!-- vdr: active VDR-MODERATION-COMMENT-RESTORE@r1 -->

OP-03 A cho phép Moderator khác khôi phục đúng bản trên Product; Admin thực hiện qua phiên Staff và ghế còn hiệu lực.
Writer kiểm tự né, version, hash, khả năng đọc tác phẩm và quyền ở commit. Mỗi quyết định thêm một dòng audit
với actor, căn cứ, thời điểm và lý do. Khôi phục áp dụng lại quy tắc hiển thị và outbox duyệt hiện hành. Sau lần ẩn đầu tiên, giữ lịch sử
bằng roll-forward. Trước lần đó có thể chạy down migration của #797. Dừng các
writer App cũ trong lúc nâng/hạ schema. Binary trước #797 chỉ biết ghi reject
cho lần thu hồi đầu tiên và không tạo căn cứ ẩn để khôi phục.

## 2. Thứ tự khóa

Mọi đường ghi cùng chiều với lệnh tác giả #158, discussion và endorsement
([`moderation_write`](../../../services/vink-app/src/persistence/moderation_write.rs)):

`publications` FOR UPDATE → `work_publications` FOR UPDATE → `works` FOR SHARE →
ghế Staff hoặc dòng bổ nhiệm FOR SHARE (khi người duyệt quyết định) →
`principals` FOR UPDATE (fence standing) → `moderation_automation_state` FOR SHARE →
`work_evaluation_jobs` FOR UPDATE → `moderation_cases` FOR UPDATE.

Ba hàng đầu là khóa tác phẩm (`lock_work`). Mỗi lệnh chỉ lấy phần mình cần, theo đúng chiều trên:

| Đường ghi tác phẩm | Khóa sau khóa tác phẩm |
| --- | --- |
| Gửi công khai | Tác giả → chế độ tự động → job → ca |
| Chuyển riêng tư, xóa tác phẩm | Tác giả → bản nháp (khi xóa bản nháp) → phản đối → job → ca |
| Worker nhận kết quả đánh giá | Chế độ tự động → đúng job đang giữ → ca |
| Lệnh trên ca, kết luận ca, thu hồi bài, đính chính | Ghế hoặc bổ nhiệm → người duyệt (và bot tác giả) → ca. Không ghi job còn mở |
| Kết luận phản đối | Ghế → người duyệt (và bot tác giả) → phản đối → ca |
| Đổi chế độ tự động | Không khóa tác phẩm. Ghế → Admin → chế độ tự động FOR UPDATE → mọi job còn mở → ca |
| Kiểm lại ca khi đổi quyền (`revalidate_claims`) | Không khóa tác phẩm. Các ca đang nhận, theo thứ tự ID |

Giới hạn đã biết: `POST /moderation/grants/{grant_id}/revoke` kiểm lại ca của mọi người đang nhận. Nếu
cùng lúc một kết luận đóng thêm ca thứ hai của cùng tác phẩm, hai bên có thể chờ nhau. PostgreSQL hủy
trọn một lệnh và lệnh đó trả `500`; dữ liệu không đổi và có thể gửi lại. Đường bổ nhiệm của Staff
(`/members/{principal_id}/moderator`) chỉ kiểm lại ca của đúng người bị thu hồi.

- `request-public` đọc chế độ tự động trong commit: khi đang dừng, revision vào hàng chờ người
  (`automation_paused`) và không tạo job.
- Kết luận ca đọc `work_id` của ca không khóa, rồi khóa tiền tố tác phẩm trước khi khóa ca.
- Khi tác giả là bot, lệnh của người duyệt khóa `FOR UPDATE` cả principal của bot lẫn của người duyệt, ID nhỏ
  trước ([mục đình chỉ bot](#đình-chỉ-bot-tạm-dừng-duyệt-đăng-1284)). Thành viên là tác giả thì không bị khóa.
- Dừng tự động khóa độc quyền dòng chế độ, rồi chuyển mọi job `open`/`leased` sang `rerouted`
  và mở ca cho revision còn chờ, trong cùng commit.

| Đường ghi | Thứ tự khóa liên quan tới duyệt bình luận |
| --- | --- |
| Quyết định bình luận | `FOR SHARE` trên ghế Staff hoặc dòng bổ nhiệm Product → `comments FOR UPDATE` trong phạm vi → `principals FOR UPDATE` → đọc standing bằng statement riêng → lấy `clock_timestamp()` → quyết định và audit trong một commit. |
| Thu hồi grant governance | Grant `FOR NO KEY UPDATE` → standing của admin → cập nhật grant, audit và kiểm lại ca. `FOR NO KEY UPDATE` chặn quyết định bình luận, đồng thời cho phép FK của ca lấy `FOR KEY SHARE`. |
| Gia hạn hoặc thu hồi bổ nhiệm | Khóa dòng bổ nhiệm và ghi sự kiện trong cùng giao dịch. Thu hồi kiểm lại ca đang nhận. |
| Xóa thành viên nhóm | Nhóm `FOR NO KEY UPDATE` → standing của admin → xóa thành viên, audit và kiểm lại ca. |
| Bỏ ghế admin | `DELETE` ghế → audit (FK lấy `FOR KEY SHARE` trên principal) → kiểm lại ca. Kết luận phản đối tác phẩm lấy khóa ghế trước standing để giữ cùng chiều. |
| Đình chỉ principal | Ghi suspension lấy `FOR KEY SHARE` trên principal qua FK, xung đột với standing `FOR UPDATE`. |
| Người viết tự gỡ | Khóa bình luận → standing của người viết → gỡ. |
| Worker hậu kiểm | Khóa delivery → ticket → bình luận → receipt dịch vụ. Xem [thứ tự khóa hậu kiểm](../discussion/post-review.md#khóa-và-commit). |

Nếu thay đổi quyền hoặc đình chỉ commit trước khi lấy được khóa tương ứng, lần duyệt thấy trạng thái
mới. Khi quyết định đã giữ khóa, thay đổi cạnh tranh chờ giao dịch kết thúc. Quyết định chỉ xét các
ghế hoặc bổ nhiệm đã khóa. Quyền mới xuất hiện trong lúc chờ có hiệu lực khi được khóa ở lần
kiểm kế tiếp. Grant hết hạn khi chờ bị loại tại mốc `decided_at`. Quyết định lưu chính xác căn cứ đã khóa.

Down script lấy `ACCESS EXCLUSIVE` trên bảng audit và cho phép backout khi chỉ có provenance
legacy. Sau quyết định bằng ghế admin hoặc grant governance, script từ chối để giữ lịch sử. Khi đó
dùng bản sửa hoặc migration roll-forward giữ ba dạng audit.

## 3. Consumer đánh giá trong `vink-worker`

- **Claim:** giao dịch ngắn chỉ claim khi chế độ là `enabled`. Claim tăng `claim_generation`
  và `attempts`, đặt lease (30 s). Lease hết hạn thì claim lại với cùng `EvaluationId`.
- **Evaluator** chạy ngoài giao dịch. Mặc định là evaluator kịch bản (`approve`, `reject`,
  `needs_admin`, `invalid_output`, `timeout`, `provider_error`). Kịch bản gắn bền vào job ở
  lần claim đầu.
- **Áp kết quả** trong một commit theo thứ tự khóa ở mục 2. Commit kiểm job còn `leased` bởi đúng
  `claim_generation` và `claimed_by`, đọc chế độ dưới khóa chia sẻ rồi gọi
  `apply_evaluator_result` với `EvaluatorCapability::under(mode)`. Claim đã bị thay, job bị
  reroute/rút hoặc quyết định đã có người làm đều không đổi gì. Core từ chối thì job đóng
  với mã lý do.
- **Thử lại nghiệp vụ** (`timeout`, `provider_error`): job hiện tại chuyển `failed` và `reevaluate`
  mở `EvaluationId` mới cho cùng lần gửi, mang theo số lượt. Hết 3 lượt thì revision vẫn `pending`
  và có ca `retries_exhausted`. Lease hết hạn cũng tiêu hao lượt. Lần nhận lại sau khi hết
  lượt chỉ chuyển ca sang người. Commit từ chối áp verdict vào ca đã hết lượt.
- **Không có kết quả** (không có evaluator hoặc đang dừng): job chuyển `rerouted` và người duyệt
  quyết định. Không bao giờ duyệt thay evaluator.
- **Cấu hình:** xem [mục 3.1](#31-mock-bootstrap-và-công-tắc-vận-hành-536).
- **Pilot AI đối chiếu song song (chưa triển khai):** thiết kế cho thử nghiệm AI ngoài trên môi trường
  `App + PostgreSQL` cô lập xem tại [đặc tả pilot AI kiểm duyệt tác phẩm](evaluator-pilot.md)
  (`DESIGN_PROPOSED`, `NOT_IMPLEMENTED`, proposal [`VDR-WORK-AI-MODERATION-PILOT@r2`](../../decisions/proposals/moderation/VDR-WORK-AI-MODERATION-PILOT.r2.toml) `PENDING`);
  `ClaimedJob` không mang nội dung bài. Evaluator ở [mục 3.2](#32-openai-omni-moderation) là đường riêng, không phải pilot này.
  Vì mock bật mặc định từ #536, preflight pilot phải đặt tường minh `VINK_EVALUATOR=manual` hoặc
  admin dừng tự động. Pilot không được dựa vào mặc định.

### 3.1. Mock bootstrap và công tắc vận hành (#536)

Chủ sản phẩm chốt ngày 25/11/2026: “Để tạo PR mock evaluator và cho phép, trên cả vps hay
production nếu muốn. Mặc định là bật cho mock đã, tôi sửa sau.” ([#536](https://github.com/loveoverflowcom/vink/issues/536)).
Khi operator không đặt biến nào, consumer chạy với mock kịch bản `approve` ở mọi profile, kể cả
production. Mock không đọc nội dung, không gọi mạng và không cần khóa API. Nó duyệt mọi lần gửi
công khai hợp lệ của tác phẩm. Đây **không** phải AI hay kiểm duyệt nội dung. Mọi fence vẫn giữ
nguyên: validation, auth, standing, ý định công khai, revision/digest, lease, policy, claim và
quyết định. Lưu nháp và snapshot đơn thuần không tạo job. Bình luận không đổi.

| Biến (compose) | Giá trị | Ý nghĩa |
| --- | --- | --- |
| `VINK_WORKER_EVALUATION` (`VINK_PROD_WORKER_EVALUATION` / `VINK_TEST_WORKER_EVALUATION`) | `enabled` (mặc định, cả khi rỗng), `disabled` | Dừng kỹ thuật consumer. App có cùng cấu hình chuyển lượt gửi mới sang hàng chờ người. Các job cũ đang mở chờ consumer chạy lại hoặc Admin chuyển chúng qua MOD-14. |
| `VINK_EVALUATOR` (`VINK_PROD_EVALUATOR` / `VINK_TEST_EVALUATOR`) | `mock` (mặc định), `manual`, `openai-moderation` | `openai-moderation`: xem [mục 3.2](#32-openai-omni-moderation). Với `manual`, consumer vẫn chạy nhưng không có evaluator. App mở ca `evaluator_uncertain` cho lượt gửi mới. Consumer chuyển job cũ thành `rerouted` và mở ca người. Kịch bản đã gắn khi mock còn chạy không được dùng lại. |
| `VINK_MOCK_EVALUATION_SCENARIO` | production: chỉ `approve`; local: thêm `reject`, `needs_admin`, `invalid_output`, `timeout`, `provider_error` | Kịch bản gắn vào job ở lần claim đầu. Đặt cùng `manual` thì worker từ chối khởi động. Ở production, job mang kịch bản khác `approve` được chuyển cho người duyệt. |

Giá trị khác làm `vink-worker` dừng khi khởi động (exit 2). Compose production/test lấy hai biến có
tiền tố realm từ release env và truyền cùng giá trị cho App và worker. Đặt opt-out trong
release env (`/etc/vink-prod/release.env` hoặc env render của test).

**Dừng nghiệp vụ** dùng admin dừng tự động (MOD-14, `POST /api/v1/staff/moderation/automation/mode`).
Trạng thái nằm trong `moderation_automation_state`, thắng cấu hình và còn hiệu lực qua restart vì
worker không ghi bảng này. Khi dừng, job đang chờ chuyển cho người. Bật lại chỉ áp cho lần gửi mới.
Job đã `rerouted` và ca đã nhận tiếp tục ở hàng chờ người.

**Policy Works** dùng chung CAS với MOD-14. `human` mở ca `human_policy` cho lượt gửi mới và chuyển
job đang mở hoặc đã claim sang người trong cùng giao dịch. `ai` và `hybrid` dùng mock kịch bản khi
cấu hình cho phép. Khi evaluator chưa cấu hình, hàng chờ người nhận lượt gửi mới. App trả
`work_review_policy`, `evaluator_readiness` và `work_routing`. Trạng thái `mock_#536` chỉ biểu thị
cấu hình mock; `openai_moderation_unqualified` là [mục 3.2](#32-openai-omni-moderation). Qualification `qualified_#182` cần bộ đánh giá thật đạt MOD-06 trước khi hỗ trợ.
Dừng luôn ưu tiên hơn policy. Bật lại và chọn AI/Hybrid cần xác thực lại 5 phút, lý do và CAS.

Migration `20261225000000_staff_system` ghi mặc định `hybrid` để giữ bootstrap #536 khi nâng cấp
và giữ `mode` cùng version hiện tại. Khi áp dụng ở môi trường sau, cần cập nhật cả App và worker
trước khi cho Staff thay policy. Script rollback giữ bằng chứng bằng cách từ chối nếu đã ghi
policy, ca `human_policy` hoặc actor ghế Staff theo schema mới.

**Provenance.** Từ [#798](https://github.com/loveoverflowcom/vink/issues/798), quyết định của worker
mock ghi rõ `evaluator_kind = 'ai_mock'` trên dòng lịch sử cùng `evaluation_id`. Lịch sử cũ truy
được mock nếu job đã áp kết quả và còn kịch bản mock gắn đúng quyết định. Khi thiếu bằng chứng,
API Staff trả `source_kind: null` cùng `missing_legacy_evidence: true`. `ai_real` chỉ có nghĩa
khi dấu nguồn được ghi rõ, kèm `evaluator_model`.

Log khởi động ghi `evaluation`, `evaluator` (`scripted_mock`, `manual` hoặc `openai_moderation`),
`evaluation_mock` và `ai_moderation` (`not_implemented` hoặc tên model). Mỗi job ghi `evaluator`,
`verdict`, `scenario` và outcome; không ghi nội dung bài hay secret. `/health/ready` của App giữ
`ai_moderation: not_implemented` với mock và `manual`.

**Rủi ro đã nhận:** mọi nội dung qua validation có thể lên công khai, kể cả spam hoặc vi phạm.
Đường can thiệp hiện có: admin dừng tự động, `manual`, moderator/admin bác bản đang đăng (MOD-13).
Kiểm duyệt không có lệnh xóa tác phẩm (PUB-08, 30/11/2026). Không trình bày kết quả mock là AI đã kiểm duyệt.

### 3.2. OpenAI omni-moderation

Theo yêu cầu ngày 16/12/2026 của chủ sản phẩm, đề xuất
[`VDR-WORK-OPENAI-MODERATION@r1`](../../decisions/proposals/moderation/VDR-WORK-OPENAI-MODERATION.r1.toml)
đang `PENDING`. Lúc 15:11 ICT ngày 16/12/2026, Mạnh xác nhận “Cứ bật thoải mái, tôi tự test trên domain production”.
Ngoại lệ chỉ áp dụng cho bộ đánh giá tiếng Việt MOD-06 của lượt bật này. Bộ đánh giá chưa chạy,
quyết định chưa ký. Trước khi bật phải xác nhận điều khoản xử lý dữ liệu và quyền gửi tác phẩm
cho nhà cung cấp, kiểm chứng proxy, TLS, backup và phương án quay lui theo
[runbook production](../../../infra/production/early-production.md). Thiếu điều kiện nào thì giữ tắt.

Mặc định tắt. [Client](../../../services/vink-worker/src/openai_moderation.rs) chỉ gọi
`POST https://api.openai.com/v1/moderations` với `omni-moderation-latest`. Hai giá trị này là hằng,
không có biến để đổi sang endpoint tính phí. OpenAI ghi endpoint này
[miễn phí](https://developers.openai.com/api/docs/guides/moderation), không dùng dữ liệu để train và
[không lưu](https://developers.openai.com/api/docs/guides/your-data) (đọc ngày 16/12/2026).

| Kết quả | Đường xử lý |
| --- | --- |
| Không phần nào bị gắn cờ | Duyệt, lịch sử ghi `ai_real` và `omni-moderation-latest` |
| Có phần bị gắn cờ | Ca người `evaluator_uncertain`; không tự từ chối |
| Timeout 20 giây, lỗi mạng, 4xx/5xx, hết hạn mức | Thử lại sau 30 rồi 60 giây; hết ba lượt thì ca `retries_exhausted` |
| JSON sai dạng hoặc thiếu kết quả | Ca `invalid_output` |

Worker gửi tiêu đề và nội dung của đúng bản đã gửi công khai, chia phần tối đa 8.000 ký tự. Nháp,
bình luận, thẻ, ID và tác giả không rời Vink. Ngay trước khi gửi, worker đọc lại lease, ý định công
khai, MOD-14 và chế độ duyệt. Model kiểm an toàn nội dung, không kiểm spam, bản quyền hay chất lượng
văn chương. Chất lượng tiếng Việt chưa đo (MOD-06). Hạn mức tài khoản Free là 10.000 token/phút, nên
tác phẩm rất dài có thể luôn vào hàng chờ người.

| Biến | Nơi đặt | Ý nghĩa |
| --- | --- | --- |
| `VINK_EVALUATOR=openai-moderation` (`VINK_PROD_EVALUATOR` / `VINK_TEST_EVALUATOR`) | App và worker | Bật. Đặt cùng `VINK_MOCK_EVALUATION_SCENARIO` thì App và worker từ chối khởi động |
| `VINK_OPENAI_API_KEY_FILE` (compose: `VINK_{PROD,TEST}_OPENAI_API_KEY_FILE` là đường dẫn trên host) | Chỉ worker | Tệp chứa khóa, mode `0600`, UID của worker. Thiếu tệp hoặc tệp người khác đọc được thì worker dừng với exit 2. Khóa đặt thẳng trong `VINK_OPENAI_API_KEY` bị từ chối |
| `VINK_OPENAI_PROXY` (`VINK_PROD_OPENAI_PROXY` / `VINK_TEST_OPENAI_PROXY`) | Chỉ worker | Proxy CONNECT `http://host:port`. Bắt buộc cho profile production, kể cả Compose test. Chỉ local mới được đi thẳng |

**Bật ở máy local:** lưu khóa ngoài repo với mode `0600`. Đặt evaluator cho cả hai tiến trình và đường dẫn khóa riêng cho worker.

**Bật trên production:** mạng `vink-prod-db` của worker là `--internal --disable-dns`, không ra
Internet. Các bước dưới đây chưa chạy trên host.

1. Dựng proxy CONNECT riêng theo [mẫu Resend](../../../infra/auth-mail/squid.conf.example), chỉ cho
   `api.openai.com:443` và nguồn là IP của worker. Gắn proxy vào `vink-prod-db` với IP cố định và một
   uplink riêng. Mở firewall đúng chiều worker → proxy cổng 3128.
2. Tạo `/etc/vink-prod/openai/api-key`, owner UID 10001, mode `0600`.
3. Trong `/etc/vink-prod/release.env`, đặt `VINK_PROD_EVALUATOR`, `VINK_PROD_OPENAI_API_KEY_FILE` và
   `VINK_PROD_OPENAI_PROXY` (dùng IP vì mạng tắt DNS). Tạo lại container App và worker.
4. Gửi một bài thử. Vink Admin phải báo OpenAI omni-moderation và lịch sử ghi nguồn AI.

Đổi khóa thì thay tệp rồi tạo lại container worker. Quay lui: đặt `mock` hoặc `manual` rồi tạo lại
App và worker. App ghim đường OpenAI trong `scenario` khi nhận yêu cầu công khai. Job cũ của mock không gửi ra ngoài.
Khi đổi giữa OpenAI và mock, job không khớp chuyển người duyệt. Job OpenAI mất xác nhận sau khi
nhận lease cũng chuyển người. Worker chỉ gửi lại khi giao dịch đã tạo job thử lại với ID khác.
Quyết định cũ giữ nguyên. Không quét lại bài mock đã duyệt.

### 3.3. Bản có ảnh (#1221)

[Bản có ảnh](../writing/editor-images.md#duyệt-bản-có-ảnh-1221) chuyển thẳng sang ca người duyệt theo quyền
hiện hành, kể cả khi bật AI hoặc mock. Không tạo việc đánh giá chữ. Worker không nhận nội dung bản có ảnh
kể cả từ việc cũ. Kết quả tới muộn không được duyệt thay ảnh. [Đường đọc từng ảnh](staff-router.md)
dùng lại quyền chi tiết ca hoặc hồ sơ phản đối và kiểm lại trước khi trả byte.

Khi cấu hình kho thử nghiệm, chỉ kết luận của ca còn quyền có thể duyệt cho đăng bản có ảnh.
App đọc và kiểm digest từng tệp trước giao dịch, rồi kiểm lại tập liên kết bất biến, quyền, phiên bản ca,
quyết định và ý định trong giao dịch. Thiếu ảnh hoặc lỗi kho chặn duyệt cho đăng, vẫn cho phép từ chối.
Đảo quyết định qua phản đối và sửa sai vẫn chưa mở đường duyệt ảnh. Không mở rộng ghế Staff, grant Product
hay phạm vi AI. [Đọc công khai](../writing/editor-images.md#đọc-ảnh-công-khai-1222) theo đúng con trỏ.

## 4. HTTP API (`no-store`)

| Method | Path | Quyền |
| --- | --- | --- |
| `GET` | `/api/v1/moderation/works/queue` | Product có bổ nhiệm còn hiệu lực; Staff có ghế Admin. Chỉ liệt kê ca mà người gọi có quyền và không phải tự né. |
| `GET` | `/api/v1/moderation/comments` | Staff có ghế Admin. Product cần bổ nhiệm Moderator còn hiệu lực. Lọc sẵn phạm vi tác phẩm và tự né trước `pending_total` và phân trang (`can_decide` luôn `true` trên từng mục trả về). |
| `POST` | `/api/v1/moderation/comments/{id}/decisions` | Kiểm lại standing, phạm vi, hạn và tự né (`403 moderator_recused`) sau khóa. Audit ghi provenance đã dùng. |
| `GET` | `/api/v1/moderation/works/cases/{id}` | Như trên. Trả snapshot đã gửi (`document`, `content_digest`), lịch sử ghi chú. Ca trên tác phẩm của chính mình trả `403 recused`. Ca đã kết luận hoặc đã đóng chỉ trả snapshot khi đúng bản đó đang công khai; còn lại `404` (MOD-15). |
| `POST` | `.../cases/{id}/claim`, `release`, `note`, `escalate`, `takeover` | Theo core `ReviewCase`, fence `expected_version`. |
| `POST` | `.../cases/{id}/conclude` | `approved`/`rejected` (bác cần lý do), fence ca + `DecisionVersion`. |
| `GET`/`POST` | `/api/v1/staff/moderation/grants`, `POST .../grants/{id}/revoke` | Admin. |
| `POST` | `/api/v1/staff/moderation/groups`, `.../groups/{id}/members`; `DELETE .../members/{principal}` | Admin. |
| `GET` | `/api/v1/staff/moderation/automation`; `POST .../automation/mode` | Admin. POST đổi một trong hai trường `mode` và `work_review_policy`, kèm lý do và CAS. |
| `GET` | `/api/v1/staff/system/audit`, `/api/v1/staff/system/status` | Staff Admin. Đọc các nguồn audit hiện có và số liệu vận hành đã giới hạn trường. |

Mỗi lệnh kiểm standing và ghi audit trong cùng giao dịch. Ca đã nhận gắn với đúng ID bổ nhiệm
hoặc ghế Admin ban đầu. Thu hồi bổ nhiệm hay bỏ ghế trả ca mất căn cứ về hàng chờ trong giao
dịch đó. Với hết hạn hoặc đình chỉ, lệnh tiếp theo kiểm lại căn cứ. Người giữ mất quyền nhận
`403`. Moderator đủ quyền có thể yêu cầu nhận lại ca với phiên bản mới sau khi ca về hàng chờ.
Ghi chú và lịch sử quyết định đã duyệt vẫn giữ người thực hiện và căn cứ gốc.

Các thao tác dùng ghế Admin đi qua `/api/v1/staff`. Hai cửa Works/Comments dùng chung writer,
với nguồn quyền của bề mặt tương ứng. Takeover, phản đối của nhân sự, grant, nhóm, automation
chỉ ở Staff. Chi tiết method, cache, alias và caller nằm trong
[kiểm kê #745](staff-router.md). #747 Q02–Q05 chốt Product Session và preset cho lát Moderator V1.

## 5. Trang ở URL cũ (`O-17@r2`)

- `GET /api/v1/works/{id}/publication` trả `404` ngay khi con trỏ bị rút, trước khi xét ETag.
- `GET /api/v1/works/{id}/reader` trả bản đang đăng hoặc hai dạng thay thế với `no-store`:
  `review_withdrawn` có `work_id`, `author_name`; `hidden` chỉ có `work_id`.
- Chuyển bài đang công khai sang riêng tư phục vụ “Nội dung đã được ẩn”, HTTP 200 + `noindex`.
  Không có tên tác giả, tiêu đề, thân bài hay thẻ. Bình luận đủ điều kiện vẫn đọc được, người viết
  vẫn tự gỡ được; bình luận mới bị `409 hidden_read_only`. Công khai lại theo quyết định còn hiệu
  lực thay trang ẩn bằng bản đã duyệt. Bài chưa từng công khai vẫn trả không tìm thấy.
- Web/SSR: HTTP 200, `noindex`, `no-store`, tên tác giả, tiêu đề “Bản này đã bị gỡ sau khi kiểm
  duyệt.” và thảo luận hai tầng. Không có thân bài, tiêu đề, thẻ hay metadata của bản bị gỡ. Client
  xóa cache tab và thẻ Khám phá của tác phẩm.
- Thảo luận: khách đọc bình luận đủ điều kiện. Người viết vẫn thấy và tự gỡ được bình luận của
  mình. Bình luận đã gửi vẫn được xử lý. Bình luận mới và trả lời bị chặn ở server.
- Gửi duyệt một revision mới **giữ** trang cho tới khi bản đó được duyệt và đúng ý định công khai.
  `set-private` đóng trang và rút cả tên tác giả.
- Chỉ quyết định bác (`Rejected`) mới tạo trang. Một kết quả chuyển người duyệt trên bản đang
  đăng chỉ rút con trỏ.

## 6. Phản đối quyết định tác phẩm (MOD-10)

Migration mới `20261118000000_work_appeals.sql` không sửa migration đã merge. `work_appeals`
ràng buộc duy nhất `(work_id, revision_id, decision_version)`; lịch sử quyết định tham chiếu
`appeal_id`. Rollback chỉ cho phép khi chưa có hồ sơ; không xóa lịch sử đã phát sinh.

- Tác giả gửi phản đối bản bị evaluator/moderator bác qua
  `POST /api/v1/works/{work}/revisions/{revision}/appeals`, kèm `expected_decision_version`.
  Gửi lặp hoặc đồng thời trả cùng hồ sơ. Quyết định admin là cuối cùng.
- Tác giả đọc lịch sử bằng `GET /api/v1/works/{work}/appeals`. Admin đọc hàng chờ, snapshot đã gửi
  và kết luận qua `/api/v1/staff/moderation/appeals` với `GET`, `GET .../page`,
  `GET .../{id}` và `POST .../{id}/conclude`. Mọi response là `no-store`; snapshot không vào HTML SSR. Admin tự né tác phẩm của mình.
- Adapter gọi `AppealBook` và `apply_appeal_conclusion`, khóa tác phẩm cùng thứ tự ở mục 2,
  fence standing/ghế admin/phiên bản quyết định trong commit. `uphold`/`reverse` tạo quyết định
  admin mới và lịch sử; chỉ khôi phục bản công khai khi ý định hiện hành vẫn trỏ đúng revision.
- Ca duyệt thường có phản đối đang mở trả `409 appeal_open`; admin dùng đường kết luận phản đối.
  Chuyển riêng tư đóng phản đối cùng giao dịch, chặn snapshot và mọi kết luận muộn.
- [#732](https://github.com/loveoverflowcom/vink/issues/732) thêm migration tiến
  `20261218000000_work_appeal_author_reason.sql` với cột nullable. Lý do tùy chọn giữ
  payload đầu tiên, chỉ có trong phép chiếu riêng của tác giả và admin có quyền.
- `notice = not_sent` giữ ngữ nghĩa tương thích của biên nhận nộp hồ sơ. Kết luận
  dùng cùng outbox `work.moderation.decided`; tạo trong giao dịch ghi quyết định kết
  luận. Gateway tra exact work/revision/version để đọc hồ sơ và kết quả. Đây là quyền
  đọc kết luận, độc lập với trạng thái giao của relay.

| Chuyển trạng thái | Bản ghi | Sự kiện tới tác giả |
| --- | --- | --- |
| Gửi hợp lệ, mở hồ sơ | Một hồ sơ trên quyết định gốc, lý do có thể trống | — |
| Replay đồng thời hoặc mất ACK | Trả đúng hồ sơ và lý do đầu tiên | — |
| Admin giữ nguyên | Lưu quyết định bác mới, lý do, hồ sơ và phiên bản kết luận | Một quyết định; tắt Cần xử lý |
| Admin đảo | Lưu quyết định duyệt mới; chỉ phục hồi pointer đúng ý định | Một quyết định; tắt Cần xử lý |
| Chuyển riêng tư hoặc xóa | Tự đóng hồ sơ mở; không có thao tác hủy riêng | — |
| Callback trễ, lặp kết luận, no-op, stale/final | Fence giữ lịch sử và pointer; đích lịch sử chỉ đọc | — |
| Reaffirmation cùng kết quả ngoài appeal | Lịch sử theo đường ghi hiện hành | — |

### 6.1. Lịch sử Staff và sửa sai chủ động (#798)

- `GET /api/v1/staff/moderation/history/works/{work_id}` sắp lịch sử theo thứ tự tạo revision
  rồi phiên bản quyết định. Khi có ca đã kết luận, sự kiện kèm ID và phiên bản ca. Phản đối hiển thị
  lần nộp ở phiên bản gốc và lần kết luận ở phiên bản mới. Hồ sơ tự đóng giữ mã lý do.
- `GET /api/v1/staff/moderation/history/comments/{comment_id}` sắp theo `moderation_version`.
  Các sự kiện dùng dữ liệu admission, quyết định append-only và lần giữ lại để duyệt có biên nhận.
  Hai route chỉ dành cho Staff Admin và phục vụ `no-store`. `actor_id` và `grant_id` lấy từ
  bằng chứng lúc ghi. Các dòng cũ thiếu nguồn hoặc căn cứ gắn cờ `missing_legacy_evidence`.
- Phép chiếu lịch sử đọc định danh và metadata, có thể kèm mã lý do, lý do và lời nhắn đã ghi.
  Tác phẩm riêng tư, tác phẩm bị xóa và nhận xét do tác giả gỡ chỉ trả metadata và mã có cấu trúc.
  Bản nháp chưa gửi duyệt không có sự kiện kiểm duyệt. Cả hai phép chiếu bỏ tiêu đề và văn bản gốc.
- `POST /api/v1/staff/moderation/works/{work_id}/revisions/{revision_id}/corrections` nhận
  `expected_decision_version`, `verdict` (`approved` hoặc `rejected`) và `reason`. Route dành
  cho Admin đã xác thực hai yếu tố trong 5 phút. Giao dịch kiểm lại ghế, standing, tự né, quyết
  định đã kết luận và phiên bản của đúng revision. Hồ sơ phản đối mở trả `409 appeal_open`.
  Khi còn con trỏ công khai trên revision khác, quyết định sửa sai chỉ cập nhật hồ sơ của bản đích
  và không phát thông báo. Dòng quyết định mới, con trỏ và thông báo nếu có cùng chốt trong PostgreSQL.
- Decoder Vink Admin dùng fixtures App cho bốn route phản đối và các route lịch sử, sửa sai.
  Vink Admin gọi các route này ở trang tác phẩm, nhận xét và phản đối. Quyền phân loại phản đối của Product Moderator vẫn theo OP-02
  đang mở. Các proposal `ADM-04@r3` và `O-15@r3` vẫn ở `PENDING` trong registry.

## 7. Web kiểm duyệt

Từ [#555](https://github.com/loveoverflowcom/vink/issues/555), Product Web đã bỏ màn hình quản trị.
Trang Tôi không thăm dò quyền hàng chờ. Ba URL cũ của nhân sự dẫn tới trang 404;
`/:author` chỉ phân giải hồ sơ khi segment bắt đầu bằng `@`. [Đặc tả V1](community-moderation-v1.md)
ghi trải nghiệm Moderator: Product Web có hàng chờ và màn duyệt tác phẩm tại `/moderation`; Vink
Admin có lịch sử và sửa sai.

| Đường dẫn | Người dùng và chức năng |
| --- | --- |
| `/desk?review={id}` | Tác giả mở chi tiết trong Bàn viết để xem trạng thái, lý do, lịch sử quyết định và phản đối. |
| `/ban-viet?review={id}`, `/ban-viet/{id}/kiem-duyet` | URL cũ, `301` tới `/desk?review={id}`. |
| `/moderation`, `/moderation/cases/{id}` | Moderator mở hàng chờ và màn duyệt tác phẩm. |
| `/api/v1/moderation/*`, `/api/v1/staff/moderation/*` | Sau #745, Product dùng grant theo target tại các route được mount; Admin dùng Staff. [Kiểm kê router](staff-router.md) ghi từng method, bề mặt và phép kiểm. |

Khi mở lại chi tiết hoặc sau khi gửi phản đối, Bàn viết đọc snapshot mới. Nếu kết quả ghi
không rõ hoặc xung đột, chỉ đọc để đối chiếu. “Thử lại” xuất hiện khi lượt đọc có thể phục hồi.
Đổi phiên hoặc đổi đích kết thúc quyền áp dụng kết quả của lượt trước.
Chọn audience/gửi duyệt/chuyển
riêng tư nằm ở [vùng công khai của Bàn viết](../publication/author-web.md). Chi tiết
[#477](https://github.com/loveoverflowcom/vink/issues/477) dùng chung DTO trạng thái và nhãn quyết định
với vùng đó. Khi mở chi tiết, `GET …/publication/review` trả trạng thái công khai, lịch sử quyết định
và hồ sơ phản đối từ cùng một snapshot PostgreSQL. Lịch sử chỉ trả quyết định đã kết luận, theo đúng
revision/version và phép chiếu lý do dành cho tác giả của P-12A. API dùng `no-store` và trả `404`
ngoài phạm vi sở hữu.
Mỗi quyết định kèm nguồn `decided_by` (MOD-04, [#1372](https://github.com/loveoverflowcom/vink/issues/1372)).
Quyết định của Moderator kèm bút danh và ảnh đọc từ `public_author_attribution` ngay lúc đó, áp cho cả quyết định
cũ; tài khoản đã xóa hoặc không còn hồ sơ công khai thì chỉ còn nguồn. Chi tiết quyết định trong Thông báo không có hai trường này.
URL thông báo tác phẩm thêm `revision` và `decision` vào URL chi tiết. Xem
[LayoutSpec R4.4](desk-moderation-design.md).

## 8. Rollout

Dừng tiến trình ghi cũ trước khi migrate, rồi chạy App và worker cùng phiên bản. Từ #536, consumer
chạy mặc định với mock `approve`. Không có migration hay backfill: ca người đang chờ và job đã
`rerouted` giữ nguyên. Nếu consumer từng tắt trong khi tự động vẫn bật, các job `open` tích lũy sẽ
được mock duyệt khi worker mới chạy. Trước khi deploy, đếm
`SELECT count(*) FROM work_evaluation_jobs WHERE state IN ('open', 'leased')`. Muốn người xét
backlog đó, admin dừng tự động trước (job chuyển thành ca người), rồi mới chạy worker mới. Muốn mọi
lần gửi qua người, đặt `VINK_{PROD,TEST}_EVALUATOR=manual`. Quay lui: đặt `manual` hoặc
`VINK_{PROD,TEST}_WORKER_EVALUATION=disabled` trong release env rồi tạo lại container worker. Cần theo dõi tuổi backlog
`work_evaluation_jobs`, lease quá hạn, ca `queued`, phản đối `open` và job `quarantined`.
CLI `vink-app admin add|list|remove` nhả connection trước khi đóng pool; không còn treo sau khi
đã in kết quả (nguyên nhân lane Web của merge #170 bị hủy sau timeout).

## 9. Bằng chứng và giới hạn

| Phạm vi | Lệnh hoặc suite | Kết quả ghi nhận |
| --- | --- | --- |
| Vink Admin, bốn nhóm Staff | `cargo xtask verify web --scenario admin-system --capture full` | 263 kiểm tra PASS tại `aaf5cc44a14263cb84cbe6cf5c40f26a5f023d2a` ([PR #1113](https://github.com/loveoverflowcom/vink/pull/1113)) |
| Phản đối và thông báo (#732) | `cargo xtask verify postgres app --filter work_moderation` | 29 ca PASS ([PR #757](https://github.com/loveoverflowcom/vink/pull/757)) |
| Evaluator → Thông báo → Bàn viết | `cargo xtask verify web --scenario evaluator-message --capture checks` | PASS tại `779f9dfd7ce0ef9f0d52664b66657cdbd9cd38b7` |
| Cấu hình evaluator (#536) | `evaluation_worker::tests`, `tests/postgres/work_moderation.rs` | Theo SHA của từng PR |
| Model và replay | `cargo xtask verify discussion` | Số bước ở [behavior/publication](../../../services/vink-app/behavior/publication/README.md); Apalache `NOT_RUN` |

Chưa kiểm: IME hệ điều hành, VoiceOver, thiết bị thật và nghiệm thu
[#877](https://github.com/loveoverflowcom/vink/issues/877). Chi tiết từng lượt chạy:
[bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/moderation/implementation.md#9-bằng-chứng-và-giới-hạn).

## 10. Hai queue hữu hạn (#205)

Lựa chọn kỹ thuật: [VDR-MODERATION-QUEUE-PAGINATION@r1](../../decisions/proposals/moderation/VDR-MODERATION-QUEUE-PAGINATION.r1.toml), **PENDING**. Model/replay [ReadOwner/PageChain](../../../apps/vink-web/behavior/README.md) chỉ phủ primitive; quyền/rows trong snapshot vẫn cần PostgreSQL, authority fingerprint/session clear cần browser.

Mức triển khai hiện tại `persistence-api`. Phần Web dưới đây ghi lại implementation lịch sử #205 trước khi #555 gỡ consumer staff; không thay quyết định sản phẩm hay nhận ADR Accepted.
`ADM-01@r1 PRODUCT_CONFIRMED`, `O-18@r1 OPEN`; snapshot registry tại base `6de515d`:
`cef5662c19d3db1219bab14d197b5413f203aa816c99eaa11e8f2c31688091c2`.

- Ca tác phẩm `/api/v1/moderation/works/queue/page` và admin open appeals
  `/api/v1/staff/moderation/appeals/page` trả `items`, `next_cursor`, `authority_key`.
  Mặc định 50, tối đa 100; oldest-first `(created_at,id)`; lookahead chỉ từ tập được phép.
- CHOICE-01 A: envelope trên route `/page`; route cũ giữ array hữu hạn và `Link rel=next`.
  Chỉ tương thích dạng array với bundle cũ: bundle đó bỏ qua Link và chỉ thấy trang đầu. Rollout
  cần server mới trước bundle mới và tải lại tab kiểm duyệt cũ trước khi tiếp tục duyệt. Không
  fallback lỗi thành empty. [Contract/fixtures](../../../services/vink-app/contracts/http/v1/README.md#workappeal-queue-continuation-205).
- CHOICE-02 B: transaction repeatable-read read-only; directory chỉ tải facts liên quan actor,
  `ModerationDirectory::capability_scope` tạo projection global/work IDs và SQL lọc trước limit.
  Admin/standing/expiry và rows cùng snapshot; tự né chủ nội dung/chủ tác phẩm, public-active.
  Không load tất cả ca hoặc N+1 từng ca. Phạm vi quyền đổi giữa trang có fingerprint mới; Web bỏ
  chuỗi private cũ kể cả khi actor vẫn được 200 nhờ grant khác. Cursor không giữ quyền.
- QueuePanel có owner/ticket/PageChain riêng mỗi vùng, session generation và disposal fence.
  Refresh supersede append, reset chain minh bạch; lỗi tạm giữ trang/cursor, invalid cursor cho
  restart, 401/403/404 xóa dữ liệu. Lifecycle hints chỉ đọc có backoff, không chạy lại lệnh.
  Automation/reason không remount theo paging. Detail/command vẫn có authority/version fence riêng.
  Link giữ key theo ID nhưng nhãn đọc reactive từ rows hiện tại, nên refresh cập nhật trạng thái
  ca đã được người khác nhận mà không thay phần tử link.
- Sau đo global 6.000 ca thấy sort toàn hàng (~3,966 ms ở corpus local), migration mới
  `20261121000000_moderation_queue_order.sql` thêm partial index `(created_at,id)` cho open work cases.
  Sparse grants dùng index work/revision hiện có; appeal dùng `work_appeals_open`. Backout chỉ bỏ
  derived index, không xóa queue/audit. Plan/timing là dữ liệu local, không SLA production.
  Review #223 đo thêm generic prepared plan: nullable cursor/global predicate có thể làm quét
  toàn corpus. Hai queue dùng `SET LOCAL plan_cache_mode = force_custom_plan` trong transaction
  đọc (cùng mẫu với discovery); không thay cấu hình session/pool. Regression gọi mỗi queue tám
  lần trên một connection, kiểm `pg_prepared_statements` và khôi phục setting cả khi mất quyền.

Inventory: hàng bình luận đã có PageCursor/PageLimit và không bị thay ở lát này. Author appeal
history `/works/{work}/appeals`, revision/decision history và ghi chú chi tiết vẫn theo contract
hiện có, chưa được phân trang trong #205. Không có private durable cache, SSR private payload,
offline moderation, native consumer hay thay luật grant/expiry/recusal/admin.

### Lời nhắn riêng tư của evaluator (#638)

Worker phân loại output trước giao dịch. Duyệt và từ chối cần lời nhắn hợp lệ; từ chối còn cần mã chính sách đã biết. Giới hạn kỹ thuật 600 Unicode scalar sau trim, từ chối ký tự điều khiển, điều khiển hướng chữ và dấu markup góc. Output sai đi theo `invalid_output`. Cùng giao dịch quyết định, worker ghi `evaluator_message` ở hàng lịch sử gắn evaluation ID. State đọc qua đúng khóa work/revision/decision_version. Đổi provider hoặc khởi động lại worker không tạo thêm công việc cho các bài đã duyệt.


### Phạm vi snapshot đang được xét (#691)

Work review queue và chi tiết ca chỉ chiếu bản có digest khớp với ca. Với ca đang mở, quyền đọc
trong grant còn hiệu lực cần thêm revision và decision version đúng lượt gửi hiện hành. Bản
công khai vẫn đọc được theo con trỏ. Can thiệp chỉ mở trên bản hiện công khai hoặc đang được
gửi duyệt. Admin đọc phản đối đang mở trên đúng revision và decision version bị phản đối.
Khi đổi intent, case cũ hết quyền và job cho revision cũ bị thu hồi trong transaction.
Khi tác giả chuyển riêng tư hoặc xóa, quyền hết ngay ở snapshot đọc kế tiếp. Lệnh CLI admin remove
chỉ quản lý ghế admin. Evaluator mặc định là mock theo job; `openai-moderation` gửi tiêu đề và
nội dung bản đã nộp ([mục 3.2](#32-openai-omni-moderation)).

### Mức duyệt tối thiểu theo tác phẩm và chặn đăng bài bot (#1282)

Mức triển khai `persistence-api` + worker cho lát 06B của [EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269)
([MOD-17](README.md#mod-17)). Quyết định [VDR-REVIEW-LEVEL@r2](../../decisions/proposals/moderation/VDR-REVIEW-LEVEL.r2.toml)
và [VDR-BOT-ACCOUNT@r3](../../decisions/proposals/account/VDR-BOT-ACCOUNT.r3.toml) đã được duyệt ngày 30/12/2026.

- **Lưu trữ (`20270112000000_work_review_level.sql`, CHOICE-01 A):** thêm `work_publications.min_review_level`
  (đơn điệu `automatic < moderator < admin` qua trigger `work_publications_min_review_level_monotonic`),
  `work_revision_moderation.review_level` (đơn điệu qua trigger `work_revision_moderation_review_level_monotonic`)
  và `work_revision_decision_history.review_level`. Các tác phẩm cũ mặc định `automatic`.
  Trigger `check_work_pending_transition()` và `check_work_rereview_evidence()` cho phép mở lại bản duyệt
  dưới mức khi nâng mức mà không cần tăng `policy_version`, giữ kiểm chứng 8 cột lịch sử gốc và chặn người
  không phải Admin duyệt lại ca `admin`.
- **Hàng chờ người (CHOICE-02 A):** tái dùng `CaseOrigin::HumanPolicy` (`'human_policy'`) kết hợp với
  `review_level`. Mọi lượt gửi của tài khoản `bot` hoặc tác phẩm/bản gửi ở mức khác `automatic` đi thẳng
  vào hàng chờ người ở mọi chế độ (`mock`, `hybrid`, `manual`, `openai-moderation`).
  Theo Q2, [#1286](https://github.com/loveoverflowcom/vink/issues/1286) yêu cầu bot gửi
  `review_level` và từ chối thành viên chỉ định mức. Chỉ phát lại lệnh cũ đúng biên nhận mới
  cho phép bot bỏ mức. Xem [hạn mức](../publication/implementation.md#hạn-mức-nộp-bài-của-bot).
- **Chặn con trỏ công khai (CHOICE-03 A + B):** `apply_pointer_effect` gọi `verify_pointer_review_level`
  trong Rust (kèm unit test tĩnh bảo đảm `persistence/moderation_write.rs` là nơi ghi runtime duy nhất vào
  `publications`) và trigger `publications_review_level_check` chặn trực tiếp ở PostgreSQL khi con trỏ
  thiếu quyết định duyệt tay đủ cấp.
- **Bảo vệ bản đang đọc được (CHOICE-04 A):** nộp lại bản đang công khai khi mức hiệu lực vượt quá
  quyết định duyệt trước đó trả `ReviewLevelRequiresNewRevision` (`409 review_level_requires_new_revision`),
  giữ nguyên bản đang phục vụ ở Reader. Moderator vẫn thu hồi được bản đang đọc được của tác phẩm mức `admin` (Q5).
  Khi Admin duyệt bản mới, `review_level` của bản mới lấy tối thiểu `min_review_level` hiện tại mà không tự nâng mức tác phẩm (N12).
- **Cô lập worker:** `claim_job` gọi `drain_non_automatic_jobs` (theo khóa `lock_work`) để chuyển job mở
  hoặc đang được giữ (kể cả khi lease còn hạn) của bot/mức khác `automatic` sang `rerouted`/`withdrawn`, đồng thời lọc SQL chỉ nhận `member`
  và mức `automatic`; `submitted_text` từ chối đọc nội dung bài bot hoặc mức khác `automatic`;
  `finish_answered_job` đóng job trước khi tải nội dung revision và chuyển bản còn chờ sang ca người.
  Không áp kết quả muộn hoặc thử lại. `change_automation`
  gọi `reroute_non_automatic_jobs` khi bật lại tự động.
- **Triển khai và backout:** dừng binary App và worker cũ trước khi nâng schema (`schema_state` trả `Diverged`
  với binary cũ). Giữ `VINK_AUTOMATION` tắt tới khi xong lát 06C–06E và 07. Script rollback
  `20270112000000_work_review_level.down.sql` khóa `ACCESS EXCLUSIVE` và từ chối chạy ngay khi đã tồn tại
  bất kỳ dòng nào có mức duyệt khác `automatic`.

### Phân quyền ca theo mức duyệt (#1283)

App kiểm quyền trên cả hai cửa theo [MOD-17](community-moderation-v1.md#mức-duyệt-của-bài-bot).
`ReviewActor::can_access_work_case` xét mức cao hơn giữa tác phẩm và bản nộp. Riêng Product xét bản
đang công khai theo mức của chính nó, nên bản nộp sau nâng mức tác phẩm không làm đổi hàng chờ, ca đã kết
luận hay `review_level` mà Moderator đang thấy. Hàng chờ lọc cùng điều kiện trước `LIMIT`. [Hợp đồng phân trang](../../../services/vink-app/contracts/http/v1/README.md#workappeal-queue-continuation-205)
tách cursor Staff và Product kể cả khi cùng một người dùng hai phiên.

- Khi mở lại ca trên bản đang chờ ở mức Admin, `open_work_case` trả ca do Moderator giữ về
  hàng chờ, xóa thông tin nhận và tăng phiên bản ngay trong giao dịch nộp bài. Trả ca và
  chuyển cấp giữ nguyên mức theo N12. Lệnh cũ kiểm lại sau khi lấy khóa tác phẩm.
- Product nhận `404` cho ca chờ Admin, kể cả khi mở can thiệp hoặc đọc ảnh. Ngoại lệ Q5 chỉ
  áp dụng cho ca can thiệp đang mở trên đúng bản công khai. Moderator được từ chối có lý do,
  không được duyệt lại bản đó. Lịch sử ca Admin đã kết luận vẫn ẩn khi tác phẩm công khai.
- Sau khi mức tác phẩm lên `admin`, Moderator duyệt lại bản công khai vốn ở mức `moderator` cũng nhận
  `403 insufficient_review_level`. Lời từ chối này cho biết mức đã tăng. Chủ sản phẩm
  [chấp nhận dấu vết đó](https://github.com/loveoverflowcom/vink/issues/1283#issuecomment-8136608385) ngày 28/12/2026.
- [Kiểm thử hai cửa](../../../services/vink-app/tests/postgres/work_moderation/admin_cases.rs)
  đối chiếu phản hồi, trạng thái bền vững và mất ghế. [Kiểm thử cạnh tranh](../../../services/vink-app/tests/postgres/work_moderation/review_level.rs)
  giữ khóa tác phẩm để kiểm cả hai thứ tự giữa nâng mức và Duyệt.

### Từ chối bài bot vì lý do biên tập (#1285)

[MOD-17](README.md#mod-17) và Q8 tách biên tập khỏi chính sách. App áp dụng N13 và
[N6, N7](../accounts/bot-accounts.md#1-điểm-đã-chốt-và-điểm-còn-là-đề-xuất) theo
`VDR-BOT-ACCOUNT@r3` và `VDR-REVIEW-LEVEL@r2`.

- Khi kết luận, App kiểm loại tài khoản của chủ bài và trạng thái đúng revision trong giao dịch.
  Chỉ chấp nhận `editorial` khi bác bản bot đang chờ. [Hợp đồng](../../../services/vink-app/contracts/http/v1/README.md#lý-do-từ-chối-bài-bot)
  áp dụng cho Product và Staff. Giao diện chọn loại thuộc #1292.
- Bot đọc lời nhắn, loại lý do và nguồn, không thấy hồ sơ Moderator. Bot có thể sửa rồi nộp bản mới trên
  cùng tác phẩm. App từ chối tạo phản đối cho bot. Hồ sơ cũ vẫn chịu các điều kiện kết luận của Admin.
- App lọc người nhận trước khi ghi [outbox](../../../services/vink-app/contracts/http/v1/notifications.md#11-event-envelope--chính-sách-tối-thiểu-dữ-liệu).
  Trạng thái và lịch sử quyết định của thành viên giữ quy tắc cũ.
- Áp dụng migration `20270114000000` trước khi cập nhật App và Worker. Không gửi trường mới khi còn
  máy chủ cũ vì chúng có thể bỏ qua loại lý do. [Rollback](../../../services/vink-app/migrations-rollback/20270114000000_work_rejection_kind.down.sql)
  từ chối gỡ cột nếu đã có loại được ghi ở quyết định hoặc lịch sử.
  [Kiểm thử API và tranh chấp](../../../services/vink-app/tests/postgres/work_moderation/editorial.rs) ·
  [Kiểm thử thông báo](../../../services/vink-app/tests/postgres/notification.rs).

### Đình chỉ bot tạm dừng duyệt đăng (#1284)

Theo Q7 của [EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269), khi bot bị đình chỉ thì không bản
nào của bot lên công khai. Ca đang chờ và bài đang công khai giữ nguyên. Thành viên bị đình chỉ vẫn theo luồng cũ.

| Đường có thể công khai | Khi bot đang bị đình chỉ |
| --- | --- |
| Bot nộp bài | `403 principal_suspended`, như mọi lệnh ghi của bot |
| Duyệt ca, trên Product và Staff | `409 author_suspended` |
| Admin sửa quyết định sang Duyệt | `409 author_suspended` |
| Admin kết luận phản đối theo hướng công khai | `409 author_suspended` |
| Evaluator | Không nhận bài bot (#1282) |

- **Quy tắc:** `ApprovalHold` trong lõi từ chối mọi lần duyệt, kể cả lần duyệt không đổi con trỏ, vì quyết định đã
  ghi có thể được dùng lại về sau. Từ chối ca, sửa sang Từ chối và thu hồi vẫn chạy. Lệnh bị từ chối không ghi gì:
  ca giữ trạng thái, version và ghi chú.
- **Khóa (CHOICE-01 A):** `require_active_reviewer` khóa principal của bot ngay sau khóa tác phẩm và căn cứ của người
  duyệt. Lệnh đình chỉ lấy `FOR KEY SHARE` trên cùng dòng nên hoặc commit xong trước khi lần duyệt đọc trạng thái,
  hoặc chờ lần duyệt kết thúc. Hai principal luôn khóa theo ID tăng dần, giống lệnh theo dõi, nên người duyệt đang
  theo dõi bot hoặc mở ca khác của bot không tạo vòng chờ.
- Lệnh cấp ghế, bổ nhiệm hoặc đổi thành viên nhóm trên Staff đã khóa Admin. Các lệnh này đọc loại tài khoản
  bất biến trước khi khóa đích, để không chờ bot đang giữ khóa và cần khóa cùng Admin khi duyệt bài.
  Với thành viên, khóa đích và khóa ngoại vẫn bảo vệ trước thay đổi đồng thời.
- **Chốt cuối:** `apply_pointer_effect` kiểm lại trạng thái bot trước khi ghi con trỏ. Đường mới quên hỏi sẽ báo lỗi
  nội bộ và không công khai bài. Chưa có trigger PostgreSQL cho quy tắc này.
- **Mở lại:** không ghi con trỏ nào. Lần duyệt kế tiếp xét lại người duyệt, mức, revision và ý định đăng.
- **Token:** thu hồi hoặc xoay token chỉ ghi ở Identity, App không đổi dòng nào của ca, mức hay con trỏ.
- **Hiển thị:** tóm tắt và chi tiết ca của Staff có `author_standing` (`active` hoặc `suspended`) cho mọi tác giả.
  Product không có trường này. Không cửa nào trả lý do đình chỉ. Giao diện Vink Admin thuộc
  [#1292](https://github.com/loveoverflowcom/vink/issues/1292).

[Kiểm thử](../../../services/vink-app/tests/postgres/work_moderation/suspended_bot.rs) đi qua từng đường, giữ rào
PostgreSQL ở cả hai thứ tự và chạy lặp năm lệnh chéo nhau trên cùng một bot.
[Kịch bản App và Identity](../../../xtask/src/identity/email_code/automation_edge.rs) đối chiếu ca, mức duyệt,
ý định đăng và con trỏ trước và sau khi thu hồi rồi thay token.
