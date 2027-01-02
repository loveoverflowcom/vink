# Requirements nền tảng cho Vink

**Phiên bản:** 0.3 · **Ngày:** 30/10/2026, cập nhật 10/11/2026 · **Trạng thái:** Đề xuất phạm vi và tiêu chí nghiệm thu, chưa phải checklist đã PASS.

**Cập nhật 10/11/2026:** chủ sản phẩm chốt 15 quyết định nghiệp vụ
([DecisionDelta](product-decision-history.md)). Yêu cầu mới có ID ở
[§14](#14-quyết-định-sản-phẩm-10112026); các dòng cũ bị thay đổi được ghi chú tại chỗ, không đánh
số lại và không xóa lịch sử. Mức triển khai từng phần và bằng chứng nằm ở [§14](#14-quyết-định-sản-phẩm-10112026) và
[registry phát triển](../decisions/product-decision-coverage.md).

Các bảng có ID đặt tại [owner theo miền](../domains/README.md). Từng mục dưới đây dẫn thẳng đến yêu cầu và điều kiện nghiệm thu; [bản đồ nguồn](../references/specification-ownership.md) chỉ nơi cập nhật TOML hoặc phần diễn giải.

## 1. Mục tiêu của MVP

Chứng minh một vòng lặp hoạt động: **tác giả viết và lưu nháp tin cậy → gửi một snapshot để đăng → được kiểm duyệt → người đọc đọc và phản hồi → tác giả sửa hoặc viết tiếp**. Một tuyển tập nhỏ giúp người mới khám phá nội dung; công cụ vận hành đủ để xử lý lỗi và khiếu nại.

Requirements dưới đây triển khai [Vision](vision.md) và [Tech Stack](../architecture/technology-stack.md). Từ 03/11/2026 Vink sở hữu cả bình luận ([ADR ownership](../domains/discussion/ownership.md)); acceptance từng gắn với Discourse được thay bằng kiểm chứng tương đương tại module thảo luận của Vink, không bỏ bảo đảm nào.

## 2. Phạm vi và mức ưu tiên

| Mức | Ý nghĩa |
| --- | --- |
| Must — Pilot | Bắt buộc trước khi thử với nhóm được mời; người duyệt có thể giữ vai trò chính, AI hỗ trợ |
| Must — Beta | Bắt buộc trước khi mở public beta hoặc mở chức năng tương ứng |
| Should | Tăng giá trị nhưng có thể lùi mà không làm sai lời hứa cốt lõi |
| Later | Có hướng phát triển, không thuộc cam kết MVP |

Pilot ưu tiên tác phẩm một phần. Mô hình phải giữ định danh tác phẩm/đơn vị văn bản ổn định để bổ sung chương; UI nhiều chương cơ bản là Must khi chủ sản phẩm chọn nó làm tính năng của public beta. Không ép một bài thơ hiển thị như tiểu thuyết.

**10/11/2026 (chủ sản phẩm):** Vink hiện là mạng xã hội các **bài viết ngắn/tản văn**; tác phẩm
nhiều chương **không triển khai** (WR-04 `DEFERRED`). Bài được tổ chức bằng tuyển tập cá nhân
(COL-01..06), không phải chương. Vai trò “biên tập Tạp Chí” và “người duyệt chính sách” dưới đây
được giữ làm lịch sử: Tạp Chí hoãn (ED-02 `DEFERRED`), kiểm duyệt mặc định do trợ lý AI thực hiện
và quản trị viên (chủ sản phẩm) là cấp cao hơn (MOD-07..10). **11/11/2026:** quản trị viên ủy
quyền cho moderator theo grant (MOD-11..15); moderator không phải vai trò ngầm định của tài khoản. Người tạo tài khoản thành viên phải tự
xác nhận đủ 16 tuổi (`USER-01@r3`, 28/12/2026). Nhóm tuổi người đọc vẫn hoãn.

Các vai trò tối thiểu: khách đọc, tác giả, người duyệt chính sách, biên tập Tạp Chí và quản trị hệ thống. Một người có thể giữ nhiều vai trò trong pilot; quyền thực thi vẫn phân biệt theo hành động. Quyền biên tập, trust level hoặc có tài khoản đăng nhập không tự cấp quyền xuất bản thay tác giả.

## 3. Viết và bản thảo

Yêu cầu và điều kiện liên quan: [Bàn viết và trình soạn thảo (WR-01…WR-08)](../domains/writing/README.md#wr-01).

Không cam kết cộng tác thời gian thực hoặc offline-first trong pilot. Local recovery, nếu có, phải phân biệt với bản đã lưu server, tách theo tài khoản và có cách xóa trên thiết bị dùng chung.

**16/12/2026 · [#1141](https://github.com/loveoverflowcom/vink/issues/1141)** thay phần lựa chọn định dạng của #1106, #262, #409 và #1010.
Viết bài mở thẳng trình soạn Markdown. Mỗi lần lưu ghi một nguồn UTF-8, không lưu cây cú pháp.
Tên là H1 mở đầu. Nhãn tự suy giúp nhận diện nháp và không được ghi vào nguồn.
Nháp cũ giữ tên riêng và nghĩa nguyên văn khi lưu sang Markdown. Lịch sử và bản công khai giữ nguyên theo
[pipeline đọc #264](../domains/writing/document-format-implementation.md#2-pipeline-đọc-web). Xem [contract và giới hạn cutover](../domains/writing/document-source-format.md) và
[owner title, corpus và dependency #255](../domains/writing/title-authority.md).

[Ảnh xen giữa các đoạn · WR-08](../domains/writing/editor-images.md) là hướng đã chọn trong
[epic #1212](https://github.com/loveoverflowcom/vink/issues/1212). Tác giả vẫn viết trong lúc tải
ảnh. Ảnh theo đúng bản gửi và quyền xem từng bản. Nghiệm thu Editor, Reader và Admin Web trước
khi bắt đầu CMP Mobile. Tham chiếu ảnh không thay điều kiện có chữ của nháp và bản gửi.

## 4. Xuất bản và rút bài

Yêu cầu và điều kiện liên quan: [Xuất bản (PUB-01…PUB-03)](../domains/publication/README.md#pub-01).

PUB-03 cần định nghĩa rõ phạm vi thu hồi trong hệ thống, thời hạn xử lý và cách xử lý lỗi đồng bộ. Không coi việc xóa card ở trang chủ là hoàn tất. Không hứa thu hồi các bản sao đã được người dùng lưu bên ngoài hệ thống.

**Nghiệm thu PUB-01 (#533, giai đoạn 1).** Bàn viết lưu riêng cả nháp trống. Khi gửi duyệt,
tác giả cần tiêu đề hiển thị được và thân bài có chữ hoặc số ngoài URL. Một chữ thơ là đủ.
Markdown lấy H1 mở đầu làm tiêu đề và kiểm phần còn lại theo CommonMark. Máy chủ đối chiếu
revision đã chụp trước khi ghi ý định hoặc tạo việc duyệt. Dạng bài vẫn tùy chọn.
[Quy tắc và các ngưỡng chờ duyệt](../domains/moderation/publication-moderation.md#điều-kiện-gửi-duyệt-533).

## 5. Kiểm duyệt và AI

Yêu cầu và điều kiện liên quan: [Kiểm duyệt (MOD-01…MOD-06)](../domains/moderation/README.md#mod-01).

Kết quả `NeedsRevision` liên quan tới chính sách phải khác góp ý writing coach. Góp ý văn phong tự nguyện không trở thành điều kiện bắt buộc để được đăng. Confidence do model tự báo không được coi như xác suất đã hiệu chuẩn.

Lịch sử moderation giữ kết luận, policy/model version, thời điểm và actor cần thiết để audit; retention và quyền xem phải được quyết định. Không lưu tràn lan toàn bộ prompt hoặc nội dung riêng vào logs vận hành.

## 6. Cộng đồng và thảo luận

Yêu cầu và điều kiện liên quan: [Thảo luận (COM-01…COM-08)](../domains/discussion/README.md#com-01).

Ghi nhận văn học trên tác phẩm, bình luận gốc và phản hồi (“Thấm”/“Ưng”; đổi tên tương tác tác phẩm theo #213 ngày 15/11/2026 và tín hiệu bình luận “Hữu ích” → “Ưng” theo #359 ngày 20/11/2026) có PRD riêng với ID `LVE-FR/UC/INV`: [ghi nhận văn học](../domains/literary-endorsement/requirements.md). LVE kế thừa COM-03..08 và không đổi nghĩa của chúng; tín hiệu này không cấp quyền đăng, kiểm duyệt hay tuyển chọn.

Vink tự làm màn quản trị nhỏ cho bình luận (hàng đợi duyệt có version, lý do, báo cáo, khiếu nại) cùng màn cho tác phẩm, quyết định, appeal và curation. Discourse chỉ là tham khảo thiết kế (nguồn D3–D5 trong [Sources](../references/sources.md)); không có Discourse Admin trong hệ thống.

## 7. Khám phá, tuyển chọn và trải nghiệm đọc

Yêu cầu và điều kiện liên quan: [Khám phá và phân loại (ED-01…UX-02, DISC-CARD-01)](../domains/discovery/README.md#ed-01) · [Đọc công khai (UX-01)](../domains/public-reading/README.md#ux-01) · [Bàn viết và trình soạn thảo (UX-03)](../domains/writing/README.md#ux-03) · [Hồ sơ và Theo dõi (UX-04)](../domains/social-graph/README.md#ux-04).

## 8. Xác thực, dữ liệu và vận hành

Yêu cầu và điều kiện liên quan: [Tài khoản và xác thực (ACC-01…ACC-05)](../domains/accounts/README.md#acc-01) · [Vận hành và phục hồi (OPS-01…OPS-03)](../engineering/requirements-and-evidence.md#ops-01).

## 9. Các yêu cầu phi chức năng cần đặt ngân sách

Không đưa một số hiệu suất tùy ý thành lời hứa. Trước public beta, đo trên thiết bị/mạng mục tiêu và ghi ngưỡng được chấp thuận cho các mục sau:

| Hạng mục | Đại lượng cần đo | Điều kiện quyết định |
| --- | --- | --- |
| Reader | Thời gian tới văn bản, tải lỗi, byte ban đầu và tương tác | Tiêu chí SSR đang phát hành: đọc được văn bản trước interactivity. Delta SPA #504 chờ signoff r2: văn bản xuất hiện sau khi trình duyệt khởi động và API xác nhận quyền, shell có trạng thái tải/lỗi và hướng dẫn bật JS. Trang công khai động trả đúng status và canonical từ Worker; trang tĩnh khác trả shell 200. [ADR](../architecture/edge-frontend.md) |
| Editor | Độ trễ gõ/undo, autosave, tài liệu dài và memory | Không phá IME, selection, dấu hoặc trạng thái đã lưu |
| Moderation | Thời gian machine queue, human queue, tỷ lệ lỗi và đảo quyết định | Không đồng nhất model latency với tổng thời gian được đăng |
| Đồng bộ | Outbox age, webhook lag, topic duplicates, reconciliation lag | Có cách phát hiện và sửa trạng thái lệch |
| Thu hồi | Thời gian đóng public read, cache/snippet removal | Nêu rõ điểm hoàn tất và đường phục hồi khi một owner không phản hồi |
| Dữ liệu | RPO, RTO, retention, thời gian export | Có kết quả restore thực, bao gồm mappings và dữ liệu liên quan |
| Chi phí | Token/cost theo mục đích, retry, human minutes/case | Có quota, circuit breaker và đường chuyển xử lý thủ công |

## 10. Các tình huống nghiệm thu xuyên suốt

1. **Người mới viết thơ:** nhập bằng IME, xuống khổ, paste, lưu nháp, refresh, gửi để đăng; độc giả thấy đúng cấu trúc và tác giả thấy rõ trạng thái.
2. **Sửa sau xuất bản:** rev1 đang công khai; rev2 bị yêu cầu sửa; rev1 vẫn đọc được. Khi rev3 được duyệt, callback rev2 muộn không thay publication.
3. **Human override:** người duyệt đổi quyết định trong khi worker còn chạy; worker trả về chỉ ghi nhận kết quả lỗi thời, không đảo quyết định mới.
4. **Gửi bình luận không rõ kết quả:** bình luận đã commit nhưng phản hồi mất; gửi lại cùng khóa idempotency trả đúng bình luận cũ, không tạo bản thứ hai.
5. **Mọi cửa bình luận:** Web/native/API và tính năng edit đang bật tuân policy; đường không được hỗ trợ từ chối có chủ đích, không chỉ ẩn nút.
6. **Rút bài đã tuyển:** public read và tuyển tập không lộ nội dung đã bị rút; snippet thảo luận được xử lý; job/event cũ không tự khôi phục. (10/11/2026: “tuyển tập” hoãn; kịch bản xóa/riêng tư/gỡ nay theo PUB-04/05.)
7. **Account đổi thông tin:** đổi bút danh/email không đổi ownership; client giả `Api-Username` không gửi được thay người khác.
8. **AI hoặc phần thảo luận gián đoạn:** tác phẩm đã công khai vẫn đọc được; submissions không tự approve; người dùng biết nội dung chưa đăng/chưa gửi và có đường xử lý tiếp.

Đây là kịch bản nghiệm thu cần thực hiện khi có implementation, không phải kết quả thử đã chạy trong lần soạn tài liệu này.

## 11. Ngoài phạm vi hiện tại

Later: đồng biên tập thời gian thực; nhóm kín với ACL phức tạp; ghi chú bên lề tự re-anchor qua mọi lần sửa; chat/DM; hệ điểm/karmas; chợ bản quyền, paywall và chi trả tác giả; ứng dụng native; hệ recommendation riêng; chuyển thể audio tự động và SSO chung Cantos.

**10/11/2026:** thêm vào ngoài phạm vi hiện tại: tác phẩm nhiều chương, Tạp Chí/tuyển chọn biên
tập, age gate/ngày sinh/chính sách nhóm tuổi, audience thứ ba (unlisted, bạn bè, nhóm kín), bộ
sưu tập cộng tác, lịch sử chỉnh sửa bình luận công khai. “Hệ recommendation riêng” vẫn là Later ở
nghĩa cá nhân hóa; feed **Đề xuất** theo vote + độ mới (RANK) và **Top 100** (TOP) là phạm vi mới.

Không viết DDL cuối cùng, OpenAPI đầy đủ hoặc model Quint thực thi trong đợt requirements này. Các tài liệu đó cần theo sau quyết định phạm vi, editor schema, identity và integration spike.

**28/12/2026:** [USER-01@r3](../decisions/proposals/audience-age/USER-01.r3.toml) đưa tuổi tối thiểu vào phạm vi:
người tạo tài khoản thành viên tự xác nhận đủ 16 tuổi, kể cả khi đăng ký bằng Google. Đọc bài công
khai không hỏi tuổi. Màn đăng ký chưa có bước này. Ngày sinh, xác minh tuổi, parental consent và nhóm
tuổi người đọc vẫn ngoài phạm vi. Ngày sinh tùy chọn trên hồ sơ tác giả (§15) cần một revision mới.

## 12. Literary endorsement (LVE)

Nguồn [epic #73](https://github.com/loveoverflowcom/vink/issues/73); canonical phần lõi được promote
ngày 05/11/2026 trong LVE-PR-01. [Quyết định slice](../domains/literary-endorsement/architecture.md)
chọn policy, alternatives và contract; [registry](../domains/literary-endorsement/core.md) giữ
traceability/evidence/gaps. Snapshot handoff r1 không còn normative cho phần lõi đã promote.
Đây là yêu cầu và scope, không phải checklist production PASS. COM-07/08, MOD-01 và private/public giữ nguyên.

Yêu cầu và điều kiện liên quan: [Ghi nhận văn học (LVE-FR-01…LVE-FR-10)](../domains/literary-endorsement/README.md#lve-fr-01).

Yêu cầu và điều kiện liên quan: [Ghi nhận văn học (LVE-UC-01…LVE-UC-18)](../domains/literary-endorsement/README.md#lve-uc-01).

Vote không là điểm nghệ thuật khách quan, danh hiệu chuyên môn hay quyền publish/moderation/curation.
Downvote, sao, leaderboard, AI chấm văn, native product app không được mở bởi slice này.

> **Cập nhật 18–20/11/2026 ([Epic #305 R3](https://github.com/loveoverflowcom/vink/issues/305), [#345](https://github.com/loveoverflowcom/vink/issues/345)):** phần danh sách người đã **Thấm** công khai có phân trang (`WorkId + RevisionId`) được bổ sung tại [§16 (`NOTIF-08`)](#16-thông-báo-cộng-đồng-và-danh-sách-thấm-công-khai-notifications-v1) và đề xuất [LVE-PR-02-03-CHOICE-12@r2](../decisions/proposals/endorsement/LVE-PR-02-03-CHOICE-12.r2.toml) (`PENDING`; `LVE-PR-02-03-CHOICE-12@r1` `DESIGN_PROPOSED` vẫn hiệu lực đến khi có signoff). **Hữu ích** của bình luận bị loại khỏi phạm vi triển khai Epic Notifications (`REMOVED_FROM_SCOPE`) và giữ nguyên baseline hiện hữu. Lịch sử `LVE-FR-01..10` và `LVE-UC-01..18` giữ nguyên.

## 13. Phân loại tác phẩm (TAG)

Nguồn [epic #94](https://github.com/loveoverflowcom/vink/issues/94), lát lõi
[#95](https://github.com/loveoverflowcom/vink/issues/95) (TAG-PR-01, 08/11/2026).
[Quyết định slice](../domains/discovery/taxonomy.md) ghi thuật ngữ, CHOICE-01/02/03, đánh đổi và
điều kiện xem lại; [registry](../domains/discovery/taxonomy-core.md) giữ requirement → function → kiểm
chứng và gap. Đây là yêu cầu và scope, không phải checklist production PASS. Liên quan WR-01/03,
PUB-01..03, UX-02 và D-01/05/06/12; không đổi nghĩa của chúng hay của LVE/COM.

**Phân loại V2 (01/12/2026, [Epic #734](https://github.com/loveoverflowcom/vink/issues/734)).** Một catalog
chung thay hướng hashtag của §14.5: chủ đề có gốc và con (đúng một cha), tác giả chọn 0–1 dạng bài và
0–3 chủ đề gốc và vẫn gửi bài được khi bỏ trống thẻ; AI (0–5 con) và Admin (thêm, loại, bỏ ghi đè) gắn
chủ đề con trên đúng revision; lọc theo cha gồm bài có con hiệu lực của cha. Phân loại không đổi nội
dung, hash, revision, metadata của tác giả, quyền xuất bản, Thấm hay Reputation.
[Đặc tả V2 và truy vết Q01–Q25](../domains/discovery/taxonomy-v2.md). Registry: `USER-11@r2` và `D-15@r2`
còn **PENDING**; `USER-11@r1` vẫn là current cho tới signoff. Sáu lát #735–#740 đã tích hợp trên
`develop` (`REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`).

Yêu cầu và điều kiện liên quan: [Khám phá và phân loại (TAG-FR-01…TAG-FR-15)](../domains/discovery/README.md#tag-fr-01).

Yêu cầu và điều kiện liên quan: [Khám phá và phân loại (TAG-UC-01…TAG-UC-13)](../domains/discovery/README.md#tag-uc-01).

Yêu cầu và điều kiện liên quan: [Khám phá và phân loại (TAG-INV-01…TAG-INV-10)](../domains/discovery/README.md#tag-inv-01).

## 14. Quyết định sản phẩm 10/11/2026

Các record của `PRODUCT-DECISIONS-20261110` và `ADMIN-MODERATION-20261111` đã nhập, cùng các
revision có signoff về sau, tra tại [kho TOML](../decisions/README.md).
[DecisionDelta](product-decision-history.md) lưu snapshot của lượt 10/11 và 11/11.

<!-- vdr: active USER-02@r1 -->
<!-- vdr: active USER-08@r4 -->
<!-- vdr: active O-05@r2 -->
<!-- vdr: active O-12@r5 -->

Cột “Trạng thái” dùng nhãn của tài liệu đó: phần **luật** là `PRODUCT_CONFIRMED` trừ khi ghi khác;
cột “Đề xuất UX/dữ liệu” luôn là `DESIGN_PROPOSED`. **Hiện trạng triển khai từng phần:** `#150`, `#151`, `#157` có lõi thuần + application planning cho publication, moderation evaluator/admin và tombstone lifecycle; `#158` có PostgreSQL + HTTP API v1 cho snapshot, `request-public`, `set-private` và đọc trạng thái của tác giả ([runtime](../domains/publication/implementation.md)); `#152` có backend native username/mật khẩu trong Identity + App ([ADR D-05 §12](../domains/accounts/authentication-authority.md#12-đổi-hướng-10112026-username--mật-khẩu-là-chính)). [Auth Web](../domains/accounts/web-authentication.md) có đăng ký và đăng nhập. Các phần còn lại (sửa bình luận, xếp hạng) chưa có runtime; hashtag được thay ngày 01/12/2026 bằng [phân loại V2](../domains/discovery/taxonomy-v2.md), nền deterministic đã tích hợp qua #735–#740 (`REAL_AI=NOT_RUN`, `PUBLIC_AI_PROJECTION=OFF`). **11/11/2026** (`ADMIN-MODERATION-20261111`,
[DecisionDelta §7](product-decision-history.md#7-bổ-sung-11112026--quản-trị-kiểm-duyệt)):
admin tổng, grant moderator, nhận ca, phản đối cả quyết định của moderator, dừng tự động, điều tra
riêng và trang “Nội dung đã được ẩn” thay luật cũ của PUB-05 B, MOD-09 và MOD-10; hiện trạng
ở [registry kiểm duyệt](../domains/moderation/implementation.md). Model
và gap từng action ở [registry](../decisions/product-decision-coverage.md). Không dòng nào đổi nghĩa
của COM-07/08, MOD-01/05, INV-01..08. **30/11/2026** ([§14.8](#148-quyền-tác-giả-và-giới-hạn-kiểm-duyệt)):
bỏ gỡ cả bài của admin và điều tra riêng.

### 14.1. Audience, xuất bản và xóa (AUD, PUB)

Hành vi chi tiết: [xuất bản và kiểm duyệt](../domains/moderation/publication-moderation.md).

Yêu cầu và điều kiện liên quan: [Xuất bản (AUD-01…PUB-08)](../domains/publication/README.md#aud-01).

### 14.2. Kiểm duyệt bằng trợ lý AI, quản trị viên, moderator và phản đối (MOD-07..15)

Theo [quyết định M01–M09 ngày 28/11](https://github.com/loveoverflowcom/vink/issues/639), tác giả đọc lời nhắn đã lưu của từng quyết định trong chi tiết riêng tư. Mock nói rõ chế độ thử nghiệm, kể cả khi duyệt. Lời nhắn bằng văn bản thuần, ưu tiên 1–3 câu. Bản duyệt cũ thiếu lời nhắn chỉ hiện trạng thái. Với bản bị từ chối thiếu lý do, thông báo rõ lý do chưa được lưu. Giữ nguyên căn cứ lịch sử và ẩn danh người duyệt.

M04 hoãn hậu kiểm bài cũ khi đổi provider. M08 hoãn đánh giá lời giải thích. M05/M06 dành cho AI tương lai: khi từ chối, nêu căn cứ, đoạn liên quan và hướng xử lý nếu xác định được; khi duyệt, cảnh báo nhạy cảm chỉ mang tính tham khảo. M09 dành cho Nhận xét tương lai: dùng chung cấu trúc kết quả, với chính sách, quyền và phiên bản đích riêng. Các quy tắc gửi bản mới và can thiệp có thẩm quyền tiếp tục áp dụng.

Yêu cầu và điều kiện liên quan: [Kiểm duyệt (MOD-07…MOD-15)](../domains/moderation/README.md#mod-07).
Quyền gửi User Report V1 theo OP-05 A nằm tại [MOD-16](../domains/moderation/README.md#mod-16).
Mức duyệt và lý do biên tập của bài bot nằm tại [MOD-17](../domains/moderation/README.md#mod-17), ghi ngày 24/12/2026. App đã lưu mức và phân quyền ca; lý do biên tập chưa có.
Hành vi đích, truy vết và bằng chứng theo lát: [Kiểm duyệt cộng đồng và Vink Admin V1](../domains/moderation/community-moderation-v1.md).

### 14.3. Bình luận (COM-09..11)

Hành vi chi tiết: [sửa bình luận](../domains/discussion/comment-editing.md),
[admission](../domains/discussion/admission.md#8-hướng-đích-sau-quyết-định-10112026).

Yêu cầu và điều kiện liên quan: [Thảo luận (COM-09…COM-11)](../domains/discussion/README.md#com-09).

### 14.4. Tuyển tập cá nhân (COL)

Hành vi chi tiết: [tuyển tập](../domains/collections/specification.md).

Yêu cầu và điều kiện liên quan: [Tuyển tập (COL-01…COL-06)](../domains/collections/README.md#col-01).

### 14.5. Hashtag, Đề xuất và Top 100 (HTG, RANK, TOP)

Hành vi chi tiết: [Đề xuất và Top 100](../domains/discovery/ranking.md). Từ 01/12/2026, HTG-01..06 là
tham chiếu lịch sử có đích thay trong [phân loại V2](../domains/discovery/taxonomy-v2.md#5-disposition-htg-0106);
[đặc tả hashtag](../domains/discovery/hashtags.md) giữ lý do ngày 10/11. RANK và TOP không đổi.

Yêu cầu và điều kiện liên quan: [Khám phá và phân loại (HTG-01…TOP-04)](../domains/discovery/README.md#htg-01).

### 14.6. Tài khoản (ACC-03)

**Đích Web của [#1117](https://github.com/loveoverflowcom/vink/issues/1117).** Sau khi xác nhận phiên, Tài khoản ưu tiên [Đọc gần đây và Đã lưu](../domains/accounts/README.md#acc-04). [Tối đa 16 bài gần đây](../domains/accounts/README.md#acc-05) đồng bộ theo tài khoản, chưa có nút xóa lịch sử. Xem trước tối đa 15 bài, mỗi trang 2–4 thẻ. Cài đặt mở riêng và chứa tùy chọn giao diện. Xem [bố cục, vòng đời và phạm vi kiểm chứng](../domains/accounts/personal-library.md).

Yêu cầu và điều kiện liên quan: [Tài khoản và xác thực (ACC-03)](../domains/accounts/README.md#acc-03).

**Loại tài khoản (24/12/2026, [#1269](https://github.com/loveoverflowcom/vink/issues/1269)).** Đích sản phẩm có hai loại tài khoản: thành viên và bot. Đã có loại tài khoản, token và 12 thao tác App, mặc định tắt. Bot dành cho chương trình bên ngoài, có nhãn, dùng token có hạn thay cho đăng nhập và chỉ nộp bài để người duyệt. Các điều trong mục này về đăng nhập, mật khẩu, email và khôi phục chỉ áp cho thành viên. Yêu cầu: [ACC-06](../domains/accounts/README.md#acc-06), mức duyệt ở [MOD-17](../domains/moderation/README.md#mod-17). [Đặc tả tài khoản bot](../domains/accounts/bot-accounts.md) tách điểm đã chốt với điểm đề xuất. Ba proposal còn `PENDING`. App đã lưu mức duyệt và loại bot khỏi Ấn; nhãn và bộ lọc Thống kê chưa có.

**Đổi hướng đăng nhập (26/12/2026, [#1355](https://github.com/loveoverflowcom/vink/issues/1355)).** Đăng nhập chính là email đã xác minh và mật khẩu; bỏ tên đăng nhập ([USER-08@r3](../decisions/proposals/account/USER-08.r3.toml)). Mật khẩu mới dài 10–128 ký tự ([O-12@r5](../decisions/proposals/account/O-12.r5.toml)). Đăng ký bằng email chỉ đặt mật khẩu ([VDR-AUTH-REGISTRATION-FLOW@r3](../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r3.toml)). Thời gian chuyển cho tên cũ ở [ACC-03](../domains/accounts/README.md#acc-03). Code đã nhận mật khẩu 10–128 ký tự. Identity và App đã nhận đăng nhập bằng email và đăng ký chỉ đặt mật khẩu ([#1357](https://github.com/loveoverflowcom/vink/issues/1357)); form Web ([#1358](https://github.com/loveoverflowcom/vink/issues/1358)) và Admin ([#1359](https://github.com/loveoverflowcom/vink/issues/1359)) chưa đổi.

**Xác thực hai bước (30/12/2026, [#1452](https://github.com/loveoverflowcom/vink/issues/1452), [#1453](https://github.com/loveoverflowcom/vink/issues/1453)).** Thành viên tự chọn bật ứng dụng xác thực. Khi đã bật, mọi cách đăng nhập cần thêm mã ứng dụng hoặc mã dự phòng. Mất cả hai thì khôi phục qua email sau 7 ngày chờ; Admin do người vận hành xử lý. Mở cho mọi người cùng lúc, sau khi có đường khôi phục. Các quyết định đã ký ngày 30/12/2026, chưa triển khai. [ACC-07](../domains/accounts/README.md#acc-07), [ACC-08](../domains/accounts/README.md#acc-08), [ACC-09](../domains/accounts/README.md#acc-09), [đặc tả](../domains/accounts/two-factor-authentication.md)

**Hiện trạng `persistence-api`.** Backend native có đăng ký và đăng nhập bằng username/mật khẩu
(#152). Tài khoản có hai phương thức đăng nhập giữ cùng principal, bút danh và quyền với nội dung. Đăng ký mới yêu cầu phiên khách và đúng một địa chỉ email chuẩn hóa đã được xác minh trước khi tạo tài khoản. Mã chờ xác minh chưa cấp subject, principal hoặc phiên. Tài khoản chỉ dùng mã email vẫn hợp lệ.
[ADR D-05 §12](../domains/accounts/authentication-authority.md#12-đổi-hướng-10112026-username--mật-khẩu-là-chính)

Web có đăng nhập bằng mật khẩu và mã email ([Auth Web](../domains/accounts/web-authentication.md)). CMP còn thiếu. Fixture khôi phục đã nối Auth R5, App API, Identity, PostgreSQL và worker email. Bản phát hành vẫn đóng luồng này. [Đặc tả recovery #181](../domains/accounts/password-recovery.md) và [LayoutSpec](../domains/accounts/password-recovery-design.md) chuẩn bị luồng riêng, cùng account/principal/dữ liệu; #607 đã thay thế đề xuất email tùy chọn. Cách xử lý phiên sau reset vẫn chờ duyệt. `O-11@r1` vẫn `OPEN`, proposal r3 chưa có signoff. Production mặc định `VINK_AUTH_SIGN_IN=disabled` và D-05 vẫn `PROVISIONAL`.

### 14.7. Xóa tài khoản

Chủ sản phẩm xác nhận ngày 26/11/2026. [Quyết định nguồn #297](https://github.com/loveoverflowcom/vink/issues/297) · [Vòng đời](../domains/accounts/account-deletion.md)

Yêu cầu và điều kiện liên quan: [Tài khoản và xác thực (DEL-01…DEL-08)](../domains/accounts/README.md#del-01).

### 14.8. Quyền tác giả và giới hạn kiểm duyệt

Chủ sản phẩm đổi hướng ngày 30/11/2026 tại [#690](https://github.com/loveoverflowcom/vink/issues/690): Vink kiểm
soát quyền xuất bản, không sở hữu tác phẩm. Chỉ tác giả xóa tác phẩm. Admin và moderator từ chối xuất bản
hoặc thu hồi xuất bản bản đang công khai, nhưng không xóa tác phẩm, không đọc nội dung riêng tư theo
chức vụ và không điều tra lại bản đã thành riêng tư. “Gỡ” và “xóa” tác phẩm chỉ dành cho tác giả. Luật mới thay MOD-13 (gỡ cả bài) và MOD-15 (điều tra riêng) của 11/11/2026.
Registry ghi ở `ADM-03@r2`, `ADM-09@r2`, `ADM-10@r2`; retention, khôi phục và xóa khi bản công khai
bị thu hồi là đề xuất `O-08@r2`, `O-10@r2`, `O-17@r3`. Cả sáu revision còn `PENDING`.
[Ma trận và hợp đồng](../domains/publication/author-authority.md) ·
[DecisionDelta §8](product-decision-history.md#8-bổ-sung-30112026--quyền-tác-giả-và-giới-hạn-kiểm-duyệt)

Yêu cầu và điều kiện liên quan: [PUB-08](../domains/publication/README.md#pub-08),
[MOD-13](../domains/moderation/README.md#mod-13), [MOD-15](../domains/moderation/README.md#mod-15).

## 15. Hồ sơ tác giả và Theo dõi (Social Graph)

Từ bút danh cạnh bài viết hoặc bình luận, người đọc mở đúng tác giả ở `/@handle`, kể cả khi
có người trùng tên. Khách xem phần công khai. Thành viên có thể theo dõi rồi đọc bài của tác
giả trong **Khám phá → Đang theo dõi**. Chủ sửa hồ sơ và quyền từng trường ở **Tôi**.
Phạm vi này cụ thể hóa COM-06, UX-04 và ACC-01..03.

Bảng dùng các mục §2 của [Epic #284, R10](https://github.com/loveoverflowcom/vink/issues/284)
để truy từng luật sản phẩm R1–R9. Epic tổng hợp R1–R8 theo chủ đề và nêu đích danh ba chốt
ở R9 (giữ Identity, Handle ASCII và một lần setup + hai lần đổi). Các ID dưới đây chỉ yêu cầu
sản phẩm. [Hợp đồng liên miền](../domains/social-graph/architecture.md) và
[bảng nghiệm thu](../domains/social-graph/implementation.md) nối từng ID với owner, bất biến và phép kiểm.

Yêu cầu và điều kiện liên quan: [Hồ sơ và Theo dõi (SOC-ID-01…SOC-LIFE-02)](../domains/social-graph/README.md#soc-id-01).

Ngày 18/11/2026 chủ sản phẩm chốt mốc setup trong [#290 r2](https://github.com/loveoverflowcom/vink/issues/290).
Phần ghi vào [registry](../domains/social-graph/README.md#quyết-định-theo-revision) còn `PENDING`. Riêng SOC-PRIV-01,
`USER-01@r3` đang hoãn ngày sinh. Chỉ mở thu thập ngày sinh khi một revision mới cho phép.
Xác minh tuổi, nhóm tuổi người đọc và parental consent tiếp tục hoãn. Các phương án sản phẩm còn
mở, phụ thuộc Account và phạm vi từng lát nằm trong [hợp đồng](../domains/social-graph/architecture.md).

Ngoài roadmap Social hiện tại (`NOT_YET_PLANNED`) có Block, Remove Follower, Mute, duyệt người
theo dõi/tài khoản riêng, tắt nhận Follow, Follow kín toàn cục, bạn bè/chat/DM/danh bạ, nội dung
followers-only và xếp hạng bằng số follower. Follow Notifications thuộc Epic Notifications.
Native product app nằm ngoài phạm vi Epic Social.

## 16. Thông báo cộng đồng và danh sách Thấm công khai (Notifications v1)

Người dùng nhận thông báo gọn nhẹ cho tương tác hợp lệ và quyết định liên quan tới nội dung của
mình mà không bị ngập hay rò rỉ dữ liệu đã mất quyền; người đọc đủ quyền có thể xem danh sách đầy
đủ những người đang **Thấm** tác phẩm công khai. Phạm vi này cụ thể hóa `UX-04` và giữ nguyên
`PUB-03/05/07`, `COM-06/11`, `MOD-10..13` và `LVE-FR-01..10`, truy ngược từ
[Epic #305 R1/R2/R3](https://github.com/loveoverflowcom/vink/issues/305) (18/11/2026) và
[#345](https://github.com/loveoverflowcom/vink/issues/345). Đặc tả miền và UX hành vi bằng chữ nằm ở
[notifications.md](../domains/notifications/architecture.md), hợp đồng dữ liệu/sự kiện nằm ở
[HTTP/internal contract v1](../../services/vink-app/contracts/http/v1/notifications.md), bảng truy vết
và bàn giao nằm ở [registry phát triển](../domains/notifications/implementation.md), và các proposal TOML
chờ signoff nằm ở [kho quyết định](../domains/notifications/README.md#quyết-định-theo-revision).

Yêu cầu và điều kiện liên quan: [Thông báo (NOTIF-01…NOTIF-10)](../domains/notifications/README.md#notif-01).

**Trạng thái bốn chiều và phạm vi hoãn của §16:**
- *Quyết định sản phẩm:* `N1–N8` và `P-01..P-14` (`NOTIF-01..10`) là `PRODUCT_CONFIRMED` trong brief Epic `#305` R1–R3 (18/11/2026); proposal [VDR-NOTIFICATIONS@r1](../decisions/proposals/notifications/VDR-NOTIFICATIONS.r1.toml) đang `PENDING` chờ signoff theo `VDR-DECISION-SIGNOFF@r1`.
- *Delta ngày 20/11/2026:* Chủ sản phẩm chốt “Có, báo Ưng” và trích đoạn từ Gateway theo [#365](https://github.com/loveoverflowcom/vink/issues/365); [VDR-NOTIFICATIONS@r2](../decisions/proposals/notifications/VDR-NOTIFICATIONS.r2.toml) giữ `PENDING`.
- *Quyết định kiến trúc:* hướng `K1–K6` (`ARCHITECTURE_DIRECTION_CONFIRMED` trong brief), delta Gateway `#348`/`#365` và mở rộng `P-08` cho Thấm nằm ở [VDR-NOTIFICATIONS-CONTRACT@r1](../decisions/proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r1.toml), [VDR-NOTIFICATIONS-CONTRACT@r2](../decisions/proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r2.toml) và [LVE-PR-02-03-CHOICE-12@r2](../decisions/proposals/endorsement/LVE-PR-02-03-CHOICE-12.r2.toml) (đều `PENDING`; `LVE-PR-02-03-CHOICE-12@r1` `DESIGN_PROPOSED` vẫn đang hiện hành).
- *Mức triển khai* — App producer/relay (`#346`), Notification Service (`#347`), App Gateway inbox/quyết định riêng/Thấm công khai + trích đoạn nhận xét (`#348`/`#391`) ở mức `persistence-api`. **Ưng nhận xét** (`#365`) có producer, rollup và DTO; UI ở [registry §11](../domains/notifications/implementation.md#11-web-r4-486).
- *Bằng chứng* — [Registry Notifications](../domains/notifications/implementation.md) ghi đầy đủ bằng chứng PostgreSQL và HTTP theo từng ranh giới.
- *Hoãn (`DEFERRED`):* Follow Notifications (`#284`), gửi/soạn/sửa/rút/ủy quyền/broadcast thông báo quản trị (`P-05`), email thông báo, WebSocket/SSE, preference UI nâng cao, và mọi UI native/CMP (`P-14A`) đều `DEFERRED`. Web Push có code, chưa bật production ([NOTIF-11](../domains/notifications/README.md#notif-11)).

## 17. Lượt xem tác phẩm (Work views)

Tác giả biết bài của mình được mở đọc ở mức nào qua một con số tham khảo **Lượt xem** tại Bàn
viết. Phạm vi này trả lời [Epic #323](https://github.com/loveoverflowcom/vink/issues/323)
(P-01..P-11) qua [#340](https://github.com/loveoverflowcom/vink/issues/340). Ngày 21/11/2026,
trong phiên làm #340, chủ sản phẩm trả lời “Theo khuyến nghị” cho bộ khuyến nghị r1
(`P-01..P-11`, [VDR-WORK-VIEWS@r1](../decisions/proposals/work-views/VDR-WORK-VIEWS.r1.toml), đã
[signoff](../decisions/signoffs/work-views/VDR-WORK-VIEWS.r1.toml) cùng ngày). Ngày 25/11/2026, trong phiên
làm [#323](https://github.com/loveoverflowcom/vink/issues/323) và `#340`, chủ sản phẩm chốt
delta hiệu lực mục tiêu: yêu cầu hiển thị thân bài tối thiểu theo ngưỡng cấu hình chung mặc
định 5 giây (`5.000 ms`), chốt `OQ-1..OQ-4`, bộ luật `UX-01..UX-10` (ID cục bộ Epic #323), giữ
riêng tư chỉ tác giả thấy, triển khai 2 PR (`#340+#343` rồi `#514`), và hai quyết định cho hàng
Bàn viết (`D-01`: thứ tự cố định **Thấm → Nhận xét → Lượt xem**, `D-02`: bỏ hẳn nút/link
“Đọc” / “Đọc bản công khai”). Delta nằm ở [VDR-WORK-VIEWS@r2](../decisions/proposals/work-views/VDR-WORK-VIEWS.r2.toml)
(`PENDING` chờ signoff đúng payload/SHA-256 theo `VDR-DECISION-SIGNOFF@r1`); `@r1` giữ nguyên
lịch sử đã signoff. Định nghĩa, bảng ví dụ và vòng đời theo trạng thái nằm ở
[đặc tả nghiệp vụ](../domains/work-views/specification.md). Mức triển khai và bản đồ sang
`#341`–`#343` và `#514` nằm ở [registry phát triển](../domains/work-views/implementation.md).

Delta 07/12/2026 ([#894](https://github.com/loveoverflowcom/vink/issues/894)) áp dụng cho hiển thị VIEW-09/12. Bàn viết hiện 0 khi chưa bắt đầu thống kê hoặc tổng đã xác nhận bằng 0, giữ hai nghĩa riêng cho trình đọc màn hình. Dữ liệu lỗi/thiếu hiện “—”; metric của tác phẩm chưa từng công khai vẫn ẩn. [VDR-WORK-VIEWS@r4](../decisions/proposals/work-views/VDR-WORK-VIEWS.r4.toml) đang chờ signoff.

Ngày 18/12/2026, [r5](../decisions/proposals/work-views/VDR-WORK-VIEWS.r5.toml) và
[r6](../decisions/proposals/work-views/VDR-WORK-VIEWS.r6.toml) mở tổng Lượt xem trên
[thẻ Khám phá và hồ sơ](../domains/discovery/README.md#disc-card-01) khi bài còn được phép đọc.
[VIEW-07](../domains/work-views/README.md#view-07) quy định cách hiện cả dòng Thấm → Nhận xét → Lượt xem.
Reader chưa hiện số Lượt xem.

Các ID dưới đây giữ nguyên WR-01, UX-01, AUD-01/02, PUB-04/05/07, MOD-05, INV-08 và `O-17@r2`
(trang rút trả HTTP 200; mã HTTP không phải bằng chứng đã xem).

Yêu cầu và điều kiện liên quan: [Lượt xem (VIEW-01…VIEW-13)](../domains/work-views/README.md#view-01).

**Trạng thái bốn chiều và phần còn mở của §17:**
- *Quyết định sản phẩm:* `VIEW-01..12` bản `r1` là `PRODUCT_CONFIRMED` ngày 21/11/2026
  ([VDR-WORK-VIEWS@r1](../decisions/proposals/work-views/VDR-WORK-VIEWS.r1.toml) +
  [signoff](../decisions/signoffs/work-views/VDR-WORK-VIEWS.r1.toml)). Delta ngày 25/11/2026 (`#323`/`#340`:
  ngưỡng 5s cấu hình tập trung, `OQ-1=A`, `OQ-2`, `OQ-3A/B`, `OQ-4`, `UX-01..10`, `D-01`/`D-02`
  và lộ trình 2 PR) được chủ sản phẩm chốt trên issue; proposal
  [VDR-WORK-VIEWS@r2](../decisions/proposals/work-views/VDR-WORK-VIEWS.r2.toml) giữ trạng thái `PENDING` theo
  `VDR-DECISION-SIGNOFF@r1` chờ signoff đúng payload/SHA-256.
  [r5](../decisions/signoffs/work-views/VDR-WORK-VIEWS.r5.toml) và
  [r6](../decisions/signoffs/work-views/VDR-WORK-VIEWS.r6.toml) đều `PRODUCT_CONFIRMED`.
  r6 đang có hiệu lực. r2–r4 vẫn `PENDING`, các quy tắc r5 giữ lại từ r4 áp dụng qua r5 và r6.
- *Quyết định kiến trúc:* `#341` đề xuất `CHOICE-02 A`, `CHOICE-03`, `CHOICE-06 A` (`DESIGN_PROPOSED`);
  `#342` đề xuất `CHOICE-05 A` (`DESIGN_PROPOSED`); `#343` (PR1) đề xuất `CHOICE-01`, `CHOICE-04`
  và `CHOICE-POLICY` (chưa `Accepted`; [registry](../domains/work-views/implementation.md)).
- *Mức triển khai và bằng chứng:* xem [registry phát triển](../domains/work-views/implementation.md) cho
  đường ghi `#341`, đọc tác giả `#342`, thu nhận HTTP + tracker Reader `#343` (PR1) và giao diện
  Bàn viết `#514` (PR2). Xóa tài khoản tác giả (#550) và [xóa tác phẩm](../domains/publication/implementation.md#tác-giả-xóa-tác-phẩm-691)
  (#691) cùng xóa số liệu theo `OQ-2`. Admin gỡ cả bài bị bỏ từ 30/11/2026 (§14.8).
  Thẻ Khám phá, Đang theo dõi và hồ sơ hiện Thấm, Nhận xét, Lượt xem theo r6 (#1191).
- *Ngoài phạm vi §17:* số công khai ở Reader, danh sách người xem,
  dashboard/biểu đồ, xếp hạng, Notifications, CMP/native và admin gỡ cả bài.

## 18. Lưu bài để đọc lại (Saved Works)

**Must — Pilot · COM-05.** Ngày 21/11/2026, chủ sản phẩm mô tả mục tiêu: “Lưu lại, giống nút lưu trên youtube này, lưu những bài viết mình muốn xem lại, và mở danh sách này ở trang cá nhân của mình.” Ngày 25/11, chủ sản phẩm duyệt D1–D12, vòng đời bên dưới và phạm vi hoãn. Các mã D trong mục này thuộc riêng Epic #384. [Nguồn lựa chọn 21/11 và lời duyệt tại §8](https://github.com/loveoverflowcom/vink/issues/384).

Yêu cầu và điều kiện liên quan: [Lưu bài (SAV-01…SAV-04)](../domains/saved-works/README.md#sav-01).

**Thay đổi điểm vào ngày 15/12/2026.** Theo [SAV-02](../domains/saved-works/README.md#sav-02), Đã lưu chuyển từ tab hồ sơ sang Tài khoản. Chủ mở được danh sách trước khi đặt địa chỉ tác giả. Giữ URL cũ cho đúng chủ. Duyệt lại bài trong Đọc gần đây không tự lưu bài.

### Vòng đời và quyền tại lần đọc/ghi

Quan hệ lưu giữ định danh và thời điểm lưu, không sao chép nhan đề, tên tác giả, thẻ hoặc trích đoạn. Chỉ cho lưu khi có publication công khai đọc được tại commit. Bỏ lưu chỉ cần quyền trên quan hệ của chính mình. Hạn chế đăng/bình luận vẫn được đọc danh sách và lưu/bỏ lưu. Đình chỉ chặn theo standing hiện hành, kể cả khi quyền đổi giữa lúc gửi và commit.

| Trạng thái tại lần đọc | Dòng của chủ và điều kiện kiểm chứng |
| --- | --- |
| Công khai, đọc được | Hiện nhan đề, tác giả, thể loại và trích đoạn nếu có, cùng thời gian đăng của bản đang phục vụ. Mở Reader theo WorkId. |
| Chưa từng công khai | Không thể tạo quan hệ, kể cả với nháp của mình. |
| Từng công khai, tác giả chuyển riêng tư (PUB-07) | Hiện “Nội dung đã được ẩn” cùng tác giả và giờ đăng đầu tiên theo quy tắc chung bên dưới. |
| Tác giả xóa (PUB-04), hoặc tài khoản tác giả bị xóa (SOC-LIFE-02) | Khi Reader có trang thay thế, hiện “Nội dung đã được tác giả xoá” cùng tác giả và giờ đăng đầu tiên theo quy tắc chung bên dưới. Bỏ qua bài trả 404. |
| Bản công khai bị thu hồi sau kiểm duyệt (`O-17@r2`), dữ liệu `removed` có sẵn hoặc không tìm thấy | Bỏ qua dòng, không để ô trống hay tiết lộ lý do. Giữ quan hệ khi còn khả năng khôi phục. |
| Công khai lại, quan hệ vẫn còn | Dòng hiện lại với publication hiện tại, đúng thời điểm và vị trí lưu ban đầu. Nếu người dùng đã bỏ lưu thì không hiện lại. |
| Xóa tài khoản người lưu | Xóa mọi quan hệ **và fence** của người đó, cả quan hệ đã bỏ lưu. Quan hệ do người khác tạo tuân theo trạng thái của tác phẩm. |

Ngày 24/12/2026, chủ sản phẩm chọn giữ cả hai dòng trung tính xen với bài đọc được theo đúng thứ tự lưu ở `/me` và `/me/saved`. [Thiết kế C](../domains/accounts/personal-library.md#liên-kết-đã-lưu) dùng chung một mẫu hàng gọn, rộng bằng thẻ thường và cao theo nội dung. Chỉ câu mô tả trạng thái thay đổi. Cả hai hiện ảnh, bút danh không liên kết và giờ, ngày công khai đầu tiên nếu xác định được, không kèm nhãn. Tài khoản tác giả đã xóa chỉ còn nhãn “Tài khoản đã xóa” thay cho tên và ảnh. Không hiện nhan đề, trích đoạn, thể loại, ngày lưu hay liên kết đọc. Trên cả hai màn, nút dấu trang bỏ lưu trực tiếp như bài thường. Bấm thân thẻ mở hộp thoại giải thích trạng thái và gợi ý bỏ lưu. Đóng không thay đổi quan hệ. Chỉ bỏ dòng khi máy chủ xác nhận. [VDR-SAVED-WORKS@r3](../decisions/proposals/saved-works/VDR-SAVED-WORKS.r3.toml) vẫn `PENDING`.

### Bất biến

Yêu cầu và điều kiện liên quan: [Lưu bài (SAV-INV-01…SAV-INV-05)](../domains/saved-works/README.md#sav-inv-01).

**DEFERRED** gồm thư mục/playlist, tìm kiếm trong danh sách, ghi chú, vị trí đọc dở, offline, chia sẻ/công khai, lưu bình luận và CMP/native. Trạng thái revision TOML, hợp đồng HTTP, LayoutSpec và mức triển khai tra tại [registry Lưu bài](../domains/saved-works/implementation.md).

<a name="19-điểm-vink-reputation-v1"></a>

## 19. Ấn (Reputation V1)

[EPIC #600](https://github.com/loveoverflowcom/vink/issues/600) · Backend only. Lời chọn Q01..Q44 của
chủ sản phẩm (27–28/11/2026) nằm trong [VDR-REPUTATION@r1](../decisions/proposals/reputation/VDR-REPUTATION.r1.toml),
hướng kiến trúc trong [VDR-REPUTATION-CONTRACT@r1](../decisions/proposals/reputation/VDR-REPUTATION-CONTRACT.r1.toml)
(`PRODUCT_CONFIRMED` / `Provisional`, signoff 28/11/2026). Mức triển khai và bằng chứng tra ở
[registry](../domains/reputation/implementation.md); không coi mục nào dưới đây là đã chạy chỉ vì có trong PRD. [Đặc tả miền](../domains/reputation/specification.md) ·
[SR-01](../domains/reputation/scoring-research.md) · [hợp đồng API đọc S06](../../services/vink-app/contracts/http/v1/reputation.md).

Yêu cầu và điều kiện liên quan: [Ấn (REP-01…REP-14)](../domains/reputation/README.md#rep-01).

**Còn mở về kỹ thuật** (chọn theo bằng chứng ở từng lát): schema và lease outbox, checkpoint, nhịp snapshot
và refill, index/cursor, số đo WAL/khóa/độ trễ. Sửa nhận xét hoãn tới COM-10/LVE-FR-04. Không có UI
leaderboard hay lịch sử trong epic này.

## 20. Thống kê quản trị (Analytics R1)

[EPIC #971](https://github.com/loveoverflowcom/vink/issues/971) · Vink Admin. Quản trị viên mở **Hệ thống → Thống kê** để biết tác phẩm và chủ đề nào đang được đọc, tác phẩm nào nhận phản hồi công khai, và người tham gia cộng đồng có quay lại đóng góp hay không. Người đọc và người viết dùng Product trong cùng ngân sách mạng, mã tải và truy vấn như trước. Một đợt chạy thống kê lỗi có thể làm số liệu trễ, nhưng không cản việc đọc và viết.

Q01–Q11 của epic là quyết định phạm vi theo ủy quyền ngày 09/12/2026, ghi trong [VDR-ADMIN-ANALYTICS@r1](../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) (`PENDING` tới khi chủ sản phẩm ký đúng revision). [Đề xuất r2](../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r2.toml) (`PENDING`) làm rõ Q03. Người có ghế Staff đọc thẻ Product như mọi độc giả. Trong Thống kê chỉ có tổng Lượt xem toàn site và theo nhóm đủ mẫu, không xếp hạng lượt xem theo tên bài (VIEW-07), không dùng tín hiệu Lưu (SAV-02/03), không lưu text tìm kiếm.

Yêu cầu và điều kiện liên quan: [Thống kê quản trị (ANL-01…ANL-12)](../domains/analytics/README.md#anl-01) · [từ điển metric](../domains/analytics/metric-dictionary.md) · [registry triển khai](../domains/analytics/implementation.md).

**Ngoài R1:** nhập số Cloudflare, funnel nối nguồn với đăng ký, “ngọc ẩn”, độ sâu đọc (R2/R3 của epic).

## 21. Nét (Sketches)

[EPIC #1510](https://github.com/loveoverflowcom/vink/issues/1510) · Nét là nội dung văn học do Vink biên tập, đọc theo từng khung ngắn. Admin và Moderator tạo, chỉ Admin duyệt và đăng, mọi người đều đọc được. Nét không phải tác phẩm của thành viên và không thay Tạp Chí đang hoãn.

Nét có tab riêng ngay từ bản thử, trong thanh điều hướng Văn đàn, Nét, Bàn viết, Cá nhân. Các câu trả lời của chủ sản phẩm ngày 01 và 02/01/2027 được ghi trong [VDR-SKETCHES@r3](../decisions/proposals/sketches/VDR-SKETCHES.r3.toml) (`PRODUCT_CONFIRMED`, [signoff 02/01/2027](../decisions/signoffs/sketches/VDR-SKETCHES.r3.toml)). Chưa có mã. Mốc đầu tiên là thử 6 bản chữ.

Yêu cầu và điều kiện liên quan: [Nét (SKT-01…SKT-09)](../domains/sketches/README.md#skt-01) · [đặc tả bản thử](../domains/sketches/specification.md) · [LayoutSpec R2](../domains/sketches/layout.md) · [thiết kế kỹ thuật](../domains/sketches/technical-design.md).

**Ngoài bản thử:** tin tức, khối Nét trong Văn đàn, lướt vô hạn, tự chuyển khung, âm thanh, ứng dụng di động và dẫn tới bài của thành viên.
