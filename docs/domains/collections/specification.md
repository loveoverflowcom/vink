# Tuyển tập cá nhân

Yêu cầu [COL-01..06](README.md#col-01), AUD-01/02 và PUB-02/04/05/07. USER-09 và D-10/D-16 giữ phạm vi tác phẩm ngắn của chính tác giả. Ngày 30/11/2026, chủ sản phẩm chốt Q1–Q9 chọn A trong [Epic #693](https://github.com/loveoverflowcom/vink/issues/693). Đây là xác nhận nghiệp vụ. Các proposal của [registry](../../decisions/README.md#bộ-sưu-tập-cá-nhân) giữ `PENDING` đến khi có signoff cho đúng revision và SHA-256.

## Luật sản phẩm

| Câu | Lựa chọn A |
| --- | --- |
| Q1 · O-01 | Một WorkId có thể nằm trong nhiều tuyển tập. Mỗi cặp CollectionId–WorkId duy nhất; tuyển tập tham chiếu cùng tác phẩm và cùng lượt xem, nhận xét, Thấm, điểm uy tín. |
| Q2 · O-02 | Mỗi tuyển tập có thứ tự tác giả đặt. Bài mới vào cuối. Giao diện hỗ trợ kéo thả và thao tác lên/xuống, kể cả trên mobile. Lọc quyền trước khi đánh vị trí độc giả. |
| Q3 | Tác giả thêm tác phẩm còn tồn tại của mình, kể cả nháp, riêng tư, chờ duyệt. Độc giả chỉ thấy quyền đọc body của bản công khai hiện hành. |
| Q4 | Tuyển tập mới mặc định **Chỉ mình tôi**. Yêu cầu công khai gắn metadata đang gửi duyệt; việc này độc lập với audience, intent và pointer của tác phẩm. |
| Q5 | Tuyển tập công khai đủ điều kiện mở được khi không có bài nào đọc được. Hiển thị trạng thái rỗng và số đếm 0. |
| Q6 | V1 dùng Hồ sơ tác giả, Bàn viết và Reader; feed, Khám phá, search toàn hệ thống và bảng xếp hạng vẫn hoạt động theo miền hiện hành. |
| Q7 | Đọc trong một tuyển tập dùng thứ tự đã lọc của chính tuyển tập đó. Đọc độc lập chỉ hiện các tuyển tập đủ quyền, không tự chọn tuyển tập chính. |
| Q8 | Duyệt tên và mô tả khi xin công khai và khi đổi metadata công khai. Membership và reorder không tạo lượt duyệt metadata. Tái dùng kiến trúc evaluator hiện hành; ngoại lệ mock production giữ phạm vi tác phẩm. |
| Q9 | Hiện tên, mô tả tùy chọn và số bài đọc được. V1 không có ảnh bìa. |

## Danh sách của tác giả

Trong Bàn viết, số tác phẩm là số mục trong chi tiết tuyển tập của chính tác giả, kể cả nháp, bài riêng tư và tham chiếu chưa khả dụng chưa bị bỏ. Nếu có mô tả, giữ nguyên mô tả của tác giả, kể cả “Vô đề”. Nếu không có, hiển thị “N tác phẩm”, hoặc “Chưa có tác phẩm” khi N bằng 0. Khi máy chủ cũ không gửi số đếm, chỉ hiện tên.

Ví dụ, một tuyển tập có một bài công khai và hai bản nháp sẽ hiện “3 tác phẩm” trong Bàn viết khi không có mô tả. Nếu cả tuyển tập và bài công khai đều đủ điều kiện, khách chỉ thấy một tác phẩm. Không đưa số đếm của tác giả vào trang công khai hoặc bộ nhớ đệm dùng chung.

## Quyền và projection

`membership(work, collection) ∧ can_read_collection(viewer, collection) ∧ can_read_work_body_now(viewer, work)`

Cột tuyển tập công khai giả định tuyển tập còn hoạt động, owner còn đủ điều kiện và metadata được duyệt theo policy hiện hành. Publication là nguồn quyền đọc body. Kết quả đọc chỉ tính `Published(PublicWork)`, kể cả r1 còn hợp lệ khi r2 đang chờ duyệt hoặc bị từ chối (PUB-02). Hidden, AuthorDeleted, ReviewWithdrawn và tombstone không tạo item công khai, dù một route trả HTTP 200.

| Tuyển tập | Tác phẩm | Tuyển tập trong Reader độc lập | Item trong tuyển tập | Body độc lập |
| --- | --- | --- | --- | --- |
| Công khai | Đọc được | Có | Có | Có |
| Công khai | Không đọc được | Không hiện membership của bài | Không | Không |
| Riêng tư hoặc chưa đủ điều kiện | Đọc được | Không | Không | Có |
| Riêng tư hoặc chưa đủ điều kiện | Không đọc được | Không | Không | Không |

Khách và người khác nhận cùng NotFound khi tuyển tập thiếu, riêng tư, bị xóa, owner đã retired hoặc metadata chưa đủ điều kiện. Không dựng ID, tên, số đếm, link hay hint membership trên route công khai cho các tuyển tập đó. Đường owner xử lý metadata đang soạn, audience đã yêu cầu, thứ tự quản lý và quy trình duyệt của chính mình qua phiên hợp lệ; không dùng cache dùng chung hoặc export IDs tổ chức thành DTO công khai. Owner có thể tổ chức tác phẩm nháp/riêng tư còn hợp lệ theo quyền của mình; đọc tác phẩm vẫn do owner Publication/Draft xử lý. Không đưa nội dung đã xóa hoặc bị kiểm duyệt gỡ vào projection đọc.

Số đếm, vị trí hiển thị và trước/sau dùng danh sách hiện hành đã lọc theo thứ tự tác giả. Khi context không mở được hoặc work không còn thuộc projection, Reader về chế độ độc lập và thực hiện lại quyền riêng của WorkId. Trang danh sách có giới hạn ở adapter; xác minh cursor thuộc tuyển tập, có cùng thứ tự các bài đọc được và anchor vẫn đọc được trong lần đọc đó. Thay đổi chỉ tác động membership ẩn không làm cursor công khai mất hiệu lực. Tuyển tập đóng trả NotFound trước khi xử lý cursor. Cursor lệch trả một lỗi chung để đọc lại trang đầu. Snapshot chỉ sống trong request; requests sau kiểm quyền lại.

## Chuyển trạng thái lõi

| Thao tác | Điều kiện và ảnh hưởng |
| --- | --- |
| Tạo, sửa, xóa | Principal Active lấy từ phiên và kiểm lại tại commit. Xóa/hàng rào retirement đóng quyền tức thì; xóa tuyển tập không đổi Work. |
| Thêm/bỏ membership | Cùng chủ và WorkId còn sống khi thêm, kiểm lại cả hai owner ở commit. Thêm trùng hoặc bỏ mục đã vắng không đổi state. Bỏ rồi thêm lại vào cuối. Adapter giữ receipt bền cho retry xuyên qua thao tác đối nghịch, để một add cũ không tự khôi phục mục đã bỏ. |
| Reorder | CAS theo version thứ tự; add/remove cũng đổi version. Lệnh phải là hoán vị đúng toàn bộ membership lưu bền. Stale writer tải lại; không partial merge danh sách. |
| Sửa metadata | CAS theo version metadata. Lưu nháp metadata và yêu cầu duyệt là hai thao tác; mỗi lượt duyệt chứa đúng snapshot bất biến. |
| Yêu cầu công khai | Phiên Active của owner, target, version metadata và policy hiện hành. Tách intent Công khai khỏi trạng thái pending/rejected/retryable/approved. Pending hoặc approved cùng policy không sinh job thứ hai. |
| Áp quyết định metadata | Authority được xác minh ở Moderation; khóa target, version, digest, generation, EvaluationId, policy, standing và intent tại commit. Lỗi/từ chối không mở tuyển tập. Callback cũ, sai scope, claim mất hiệu lực hoặc đến sau đóng/xóa/retirement không có quyền. |
| Đóng hoặc retirement | Chuyển riêng tư hủy intent hiện tại và quyền công khai. Adapter xử lý idempotency của lệnh ý định để retry cũ không mở lại tuyển tập. Account deletion gắn hàng rào ở owner App, trước dọn theo batch; tài khoản mới không dùng lại principal. |

## Chính sách còn chờ và tích hợp

- Khi sửa một tuyển tập công khai, Q8 đã yêu cầu duyệt metadata mới. Quyền giữ lại projection **đã duyệt trước đó** trong lúc review chưa được xác nhận. Lõi tạm rút projection khi edit và chặn mọi candidate. Lát 02 có thể làm phần độc lập. Trước khi mở hành vi sửa tuyển tập đang công khai, cần xác nhận giữ bản cũ hay rút khi chờ. Lát 01 không mở runtime.
- Chỉ gửi snapshot được author chủ động yêu cầu review vào đường authority đã được phép. Q8 và hợp đồng này chưa cấp quyền gửi metadata candidate tới nhà cung cấp bên ngoài. Lát 02 cần xác định policy và capability theo [owner Moderation](../moderation/implementation.md) trước khi mở đường outbound; giữ evaluator chỉ là nguồn đề xuất, với quyết định authoritative và fencing do owner moderation chịu trách nhiệm.
- Ngưỡng tên 1–80 ký tự, mô tả tối đa 500 ký tự, trùng tên, bulk add, URL/chia sẻ, quota và purge membership là đề xuất hoặc quyết định kỹ thuật cần xác định trước khi dùng. Lõi chỉ yêu cầu tên có nội dung và giữ nguyên text. Lát 02 phải xác định giới hạn input, cấu trúc thứ tự, transaction, indices và bounded query; không coi đề xuất đó là phê duyệt quyền hay retention.
- Account: gắn với [vòng đời xóa tài khoản](../accounts/account-deletion.md), `persistence::account_deletion` và `persistence::principal::require_active`, không chờ đến lúc purge. `CollectionFacts` là dữ liệu riêng của persistence; `Collection::restore` kiểm version, membership và binding trước khi chiếu. Publication: dùng authority từ [owner xuất bản](../publication/README.md) và `ReaderWork` trong App. Moderation: đánh giá tại commit từ `application::moderation`, `persistence::evaluation` và adapter hoặc typed target có scope Collections. Không ghép Collections vào work revision, work moderation case hay mock gate chỉ vì chúng đã tồn tại.
- Lát [#695](https://github.com/loveoverflowcom/vink/issues/695) phải chứng minh authority tại commit, rollback/race, reads sau thay đổi quyền, pagination hữu hạn, cursor/context và lifecycle bằng PostgreSQL/API thật. Lát [#696](https://github.com/loveoverflowcom/vink/issues/696) sở hữu LayoutSpec và hành trình Product Web, SSR/CSR, accessibility và revalidation xuyên các bề mặt.

## Phạm vi triển khai và bằng chứng

Lát [#694](https://github.com/loveoverflowcom/vink/issues/694) sở hữu
[Domain](../../../services/vink-app/src/domain/collections.rs), [hợp đồng Application](../../../services/vink-app/src/application/collections.rs)
và [Quint/replay](../../../services/vink-app/behavior/collections/README.md). Đây là lõi thuần và hợp đồng cho adapter. Bằng chứng cấp này không chứng minh transaction SQL, HTTP, provider, cache hay browser.

Lát [#695](https://github.com/loveoverflowcom/vink/issues/695) nối PostgreSQL vào App và
[HTTP v1](../../../services/vink-app/contracts/http/v1/collections.md). Projection công khai
đọc pointer Publication trong một snapshot PostgreSQL. Thứ tự dùng vị trí nguyên, tối đa
256 membership mỗi tuyển tập. Đổi thứ tự ghi theo lô trong cùng transaction và chỉ cập nhật dòng
đổi vị trí. Receipt nằm cùng transaction để retry trả kết quả ban đầu.

Metadata gửi duyệt vào hàng chờ riêng theo binding của Collections. Ghế admin của Moderation
được kiểm lại khi ghi kết luận. Tác giả sửa xong cần gửi metadata mới, và projection tạm rút
theo baseline kín. Đường provider chờ policy/capability và đề xuất giữ projection cũ vẫn chờ
quyết định nghiệp vụ. Trạng thái revision trong registry theo đúng bản ghi hiện hành.

Bàn viết dùng [LayoutSpec R4](web-layout-r4.md) của redesign #981 cho danh sách, chi tiết,
thêm tác phẩm, Tùy chọn và xóa tuyển tập.
Trang công khai, Hồ sơ và Reader tiếp tục theo [LayoutSpec R3.2](web-layout-r3.md).
